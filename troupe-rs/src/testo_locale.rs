//! Modelli di scrittura sul tuo computer (o su un altro della tua rete): niente chiave, niente costi a consumo.
//!
//! Il modello può averlo scaricato Troupe (vedi modelli.rs) oppure stare in un altro programma.
//! In quel caso vanno bene tutti i server compatibili con l'API di OpenAI: Ollama, LM Studio, llama.cpp, vLLM, Jan...
//! Ollama lo riconosciamo e gli parliamo con la sua API: solo così si può decidere quanto testo tiene a mente.
//! Di fabbrica ne tiene poco e taglia il resto senza dirlo, e la bibbia di un film non ci sta.

use serde_json::{json, Value};

use crate::base::*;
use crate::{fermate, modelli};

const ATTESA: f64 = 3600.0; // un modello grande su un computer piccolo può metterci molto

/// Tipo e contenuto in base64.
pub type Foto = (&'static str, String);
/// Il testo e i token letti e scritti.
pub type Detta = (String, i64, i64);

/// "troupe": un modello scaricato dalla pagina Modelli; "server": Ollama, LM Studio o un altro programma.
pub fn dove() -> String {
    env_o("TROUPE_LOCALE_DOVE", "troupe")
}

/// L'indirizzo base, senza /v1: lo accettiamo scritto in tutti e due i modi.
fn indirizzo() -> String {
    let u = env_o("TROUPE_LOCALE_URL", "http://localhost:11434");
    let u = u.trim().trim_end_matches('/');
    u.strip_suffix("/v1").unwrap_or(u).into()
}

pub fn modello() -> String {
    env("TROUPE_LOCALE_MODELLO")
}

fn contesto() -> i64 {
    env("TROUPE_LOCALE_CONTESTO").parse().unwrap_or(32768)
}

/// `nostro`: l'indirizzo del motore acceso da Troupe; vuoto = quello delle impostazioni.
fn chiedi_a(percorso: &str, corpo: Option<&Value>, attesa: f64, nostro: &str) -> R<Value> {
    let (chiave, base) = (env("TROUPE_LOCALE_CHIAVE"), if nostro.is_empty() { indirizzo() } else { nostro.into() });
    let autorizza = format!("Bearer {chiave}");
    let mut testa = vec![("Content-Type", "application/json")];
    if !chiave.is_empty() {
        testa.push(("Authorization", &autorizza));
    }
    let corpo = corpo.map(|c| c.to_string());
    let esito = chiama(if corpo.is_some() { "POST" } else { "GET" }, &format!("{base}{percorso}"), &testa, corpo.as_deref().map(str::as_bytes), attesa).and_then(json_di);
    esito.map_err(|e| {
        Errore::Detto(match e {
            Rete::Stato(c, t) => format!("il modello locale ha risposto {c}: {}", taglia(&t, 400)),
            Rete::Giu(_) if !nostro.is_empty() => "il modello si è spento a metà lavoro, forse la memoria non bastava: prova una versione più leggera".into(),
            Rete::Giu(t) => format!("il modello locale non risponde su {}: apri Ollama, LM Studio o il programma che usi ({t})", indirizzo()),
        })
    })
}

fn e_ollama() -> bool {
    // anche altri server rispondono a /api/version: Ollama si riconosce dal suo elenco di modelli
    chiedi_a("/api/tags", None, 5.0, "").is_ok_and(|r| r.get("models").is_some())
}

/// I modelli già pronti in Ollama o in un altro programma.
pub fn elenca_modelli() -> R<Vec<Value>> {
    if e_ollama() {
        let voci = chiedi_a("/api/tags", None, 10.0, "")?;
        let gb = |m: &Value| if n(m, "size") > 0 { format!("{:.1} GB", n(m, "size") as f64 / 1e9) } else { String::new() };
        return Ok(lista(&voci, "models").iter().map(|m| json!({"id": m["name"], "nome": m["name"], "nota": gb(m)})).collect());
    }
    let voci = chiedi_a("/v1/models", None, 10.0, "")?;
    Ok(lista(&voci, "data").iter().map(|m| json!({"id": m["id"], "nome": m["id"], "nota": ""})).collect())
}

fn non_vede<T>(nome: &str) -> R<T> {
    Err(Errore::SenzaVista(format!("{nome} non guarda le immagini")))
}

pub fn chiedi(sistema: &str, messaggio: &str, foto: &[Foto]) -> R<Detta> {
    // Un token vale 3-4 caratteri: qui stiamo prudenti, e lasciamo posto alla risposta.
    let servono = (sistema.chars().count() + messaggio.chars().count()) as i64 / 3 + 4096;
    if servono > contesto() {
        return detto(format!("il lavoro della troupe non sta nella memoria del modello locale (servono circa {servono} token, ne ha {}): alza «Memoria di lavoro» in Impostazioni", contesto()));
    }
    if dove() == "troupe" {
        if let Some(v) = modelli::trova(&modello()).filter(|v| !foto.is_empty() && !vero(&v["vede"])) {
            return non_vede(s(&v, "nome"));
        }
        let _scrivo = modelli::InScrittura::nuova();
        return fermate::spegnendo(modelli::smetti_di_scrivere, || compatibile(sistema, messaggio, foto, &modelli::accendi(&modello(), contesto())?));
    }
    if e_ollama() { ollama(sistema, messaggio, foto) } else { compatibile(sistema, messaggio, foto, "") }
}

fn ollama(sistema: &str, messaggio: &str, foto: &[Foto]) -> R<Detta> {
    let scheda = chiedi_a("/api/show", Some(&json!({"model": modello()})), 10.0, "")?;
    let sa = |c: &str| lista(&scheda, "capabilities").iter().any(|x| x == c);
    if !foto.is_empty() && !sa("vision") {
        return non_vede(&modello());
    }
    let mut utente = json!({"role": "user", "content": messaggio});
    if !foto.is_empty() {
        utente["images"] = foto.iter().map(|f| f.1.as_str()).collect();
    }
    let mut corpo = json!({"model": modello(), "stream": false, "format": "json", "options": {"num_ctx": contesto()}, "messages": [{"role": "system", "content": sistema}, utente]});
    if sa("thinking") {
        corpo["think"] = false.into(); // il ragionamento ad alta voce riempie la memoria e rallenta di molto
    }
    let r = chiedi_a("/api/chat", Some(&corpo), ATTESA, "")?;
    if r["done_reason"] == "length" {
        return detto("il modello locale ha finito lo spazio a metà risposta: alza «Memoria di lavoro» in Impostazioni");
    }
    Ok((st(&r["message"], "content"), n(&r, "prompt_eval_count"), n(&r, "eval_count")))
}

/// Il messaggio come lo vogliono le API nella lingua di OpenAI: con le foto diventa un elenco.
pub fn contenuto(messaggio: &str, foto: &[Foto]) -> Value {
    if foto.is_empty() {
        return messaggio.into();
    }
    let mut c: Vec<Value> = foto.iter().map(|(t, f)| json!({"type": "image_url", "image_url": {"url": format!("data:{t};base64,{f}")}})).collect();
    c.push(json!({"type": "text", "text": messaggio}));
    c.into()
}

fn compatibile(sistema: &str, messaggio: &str, foto: &[Foto], nostro: &str) -> R<Detta> {
    let mut corpo = json!({"model": modello(), "stream": false, "messages": [{"role": "system", "content": sistema}, {"role": "user", "content": contenuto(messaggio, foto)}]});
    if !nostro.is_empty() {
        corpo["response_format"] = json!({"type": "json_object"}); // llama.cpp obbliga il modello a scrivere JSON; altri server rifiutano la richiesta
    }
    let r = match chiedi_a("/v1/chat/completions", Some(&corpo), ATTESA, nostro) {
        // non c'è un modo comune per chiedere se un modello vede: lo dice l'errore
        Err(e) if !foto.is_empty() && ["image", "vision", "multimodal", "mmproj"].iter().any(|p| e.to_string().to_lowercase().contains(p)) => return non_vede(&modello()),
        altro => altro?,
    };
    let Some(scelta) = lista(&r, "choices").first().filter(|_| !vero(&r["error"])) else {
        return detto(format!("il modello locale non ha risposto: {}", if vero(&r["error"]) { &r["error"] } else { &r }));
    };
    if scelta["finish_reason"] == "length" {
        return detto(format!("il modello locale ha finito lo spazio a metà risposta: {}", if nostro.is_empty() { "aumenta il contesto nel programma che lo fa girare" } else { "alza «Memoria di lavoro» in Impostazioni" }));
    }
    Ok((st(&scelta["message"], "content"), n(&r["usage"], "prompt_tokens"), n(&r["usage"], "completion_tokens")))
}
