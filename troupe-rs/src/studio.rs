//! Troupe: una squadra di agenti AI che trasforma un'idea in un video. Qui c'è il lavoro vero: gli agenti,
//! le tavole, le clip, l'audio e il montaggio. Tutto quello che si sa di un film sta nella sua «bibbia» (bibbia.json).

use std::path::{Path, PathBuf};

use base64::prelude::*;
use serde_json::{json, Value};

use crate::agenti::{Agente, AGENTI};
use crate::audio::{self, Cosa};
use crate::base::*;
use crate::motori::{self, Disegno, Motore, Ripresa};
use crate::registro::{self, log};
use crate::tempi::Pezzo;
use crate::{consumi, fermate, fornitori, istruzioni, lingue, rx, tempi, testo_locale};

// --- Le scelte della pagina Modelli --------------------------------------------------------
// I nomi HIGGSFIELD_* sono quelli delle prime versioni: li leggiamo ancora se ci sono.

fn primo_env(nomi: &[&str]) -> String {
    nomi.iter().map(|n| env(n)).find(|v| !v.is_empty()).unwrap_or_default()
}

pub fn motore() -> &'static dyn Motore {
    motori::motore(&env_o("TROUPE_MOTORE_VIDEO", motori::predefinito())).unwrap_or(&motori::ABBONAMENTO)
}

/// Separato da quello delle clip, si possono fare le tavole gratis sul proprio computer e girare altrove.
pub fn motore_immagini() -> &'static dyn Motore {
    motori::motore(&env("TROUPE_MOTORE_IMMAGINI")).unwrap_or_else(motore)
}

pub fn modello_video() -> String {
    primo_env(&["TROUPE_MODELLO_VIDEO", "HIGGSFIELD_VIDEO_MODEL"])
}

pub fn modello_immagini() -> String {
    primo_env(&["TROUPE_MODELLO_IMMAGINI", "HIGGSFIELD_IMAGE_MODEL"])
}

/// Se il modello lo permette, la tavola dello storyboard diventa il primo fotogramma della clip.
fn parti_da_storyboard() -> bool {
    env_o("TROUPE_PARTI_DA_STORYBOARD", "si") == "si"
}

fn crediti_per_secondo() -> f64 {
    primo_env(&["TROUPE_CREDITI_PER_SECONDO", "HIGGSFIELD_CREDITI_PER_SECONDO"]).parse().unwrap_or(0.0)
}

fn ritentativi() -> usize {
    env("TROUPE_RITENTATIVI").parse().unwrap_or(1)
}

/// Una tavola sbagliata diventa una clip sbagliata: il controllo lo segnala prima di girare; rifarla da solo è facoltativo.
fn ritentativi_tavole() -> usize {
    env("TROUPE_RITENTATIVI_TAVOLE").parse().unwrap_or(0)
}

/// "a-parte": clip mute, voci e suoni generati da soli e mixati al montaggio; "modello": l'audio del modello video.
fn vuole_audio_a_parte() -> bool {
    env_o("TROUPE_AUDIO", "a-parte") == "a-parte"
}

/// Con l'audio a parte, le inquadrature con una battuta si girano con un modello che muove la bocca sulla voce.
fn modello_labiale() -> String {
    let m = env_o("TROUPE_MODELLO_LABIALE", "seedance_2_0_mini");
    if m == "no" { String::new() } else { m }
}

/// L'AI scelta nella pagina Modelli, se ha la sua chiave; altrimenti la prima che ne ha una.
pub fn fornitore_attivo() -> Option<&'static str> {
    let scelto = env("TROUPE_PROVIDER").trim().to_lowercase();
    if scelto == "locale" {
        // chi sceglie il locale non vuole che il film finisca, a pagamento, su un'altra AI
        return (!testo_locale::modello().is_empty()).then_some("locale");
    }
    if let Some(a) = fornitori::di_abbonamento(&scelto) {
        return Some(a.id);
    }
    let con_chiave = |a: &&fornitori::Api| !env(a.chiave).is_empty();
    fornitori::di_api(&scelto).filter(con_chiave).or_else(|| fornitori::API.iter().find(con_chiave)).map(|a| a.id)
}

/// Il modello degli agenti, per ricordare quanto ci mette.
fn chi_scrive() -> String {
    fornitore_attivo().map(|c| format!("{c}|{}", modello_di(c))).unwrap_or_default()
}

pub fn modello_di(fornitore: &str) -> String {
    if fornitore == "locale" { testo_locale::modello() } else { fornitori::modello(fornitore) }
}

pub fn configurazione() -> Value {
    let (m, i) = (motore(), motore_immagini());
    let con_crediti = |r: &str| audio::scelto(r).is_some_and(|(x, m)| x.id == "higgsfield-abbonamento" && x.pronto(&m));
    json!({
        "cervello": fornitore_attivo().map(fornitori::nome), "fornitore": fornitore_attivo(),
        "motore_video": m.id(), "motore_nome": m.nome(), "video_collegato": m.configurato(), "video_arriva": video_arriva(), "motore_manuale": m.manuale(),
        "motore_immagini": i.id(), "motore_immagini_nome": i.nome(), "immagini_collegate": i.configurato(), "motore_immagini_manuale": i.manuale(),
        "audio_a_parte": audio_a_parte(),
        "audio": {"voci": audio::attivo("voci"), "suoni": audio::attivo("suoni"), "musica": audio::attivo("musica")},
        "audio_a_crediti": con_crediti("voci") || con_crediti("suoni"),
        "modello_video": modello_video(), "modello_immagini": modello_immagini(), "ffmpeg": ha_ffmpeg(),
    })
}

// --- Parlare con il modello che scrive -----------------------------------------------------

pub fn tipo_immagine(p: &Path) -> Option<&'static str> {
    Some(match estensione(p).as_str() {
        ".jpg" | ".jpeg" => "image/jpeg",
        ".png" => "image/png",
        ".webp" => "image/webp",
        ".gif" => "image/gif",
        _ => return None,
    })
}

/// Le immagini servono al controllo qualità (fotogrammi) e agli agenti che guardano i materiali.
fn chiedi_al_modello(sistema: &str, messaggio: &str, immagini: &[PathBuf]) -> R<String> {
    fermate::controlla()?;
    let foto = immagini.iter().map(|p| Ok((tipo_immagine(p).unwrap_or("image/jpeg"), BASE64_STANDARD.encode(std::fs::read(p)?)))).collect::<R<Vec<_>>>()?;
    let Some(chi) = fornitore_attivo() else { return detto("Gli agenti non sono collegati: scegli chi scrive dalla pagina Modelli.") };
    let (testo, letti, scritti) = match (fornitori::di_api(chi), fornitori::di_abbonamento(chi)) {
        (Some(a), _) => fornitori::chiedi_api(a, sistema, messaggio, &foto)?,
        (_, Some(a)) => fornitori::chiedi_abbonamento(a, sistema, messaggio, &foto)?,
        _ => testo_locale::chiedi(sistema, messaggio, &foto)?,
    };
    consumi::registra(chi, &modello_di(chi), letti, scritti, registro::progetto().as_deref());
    Ok(testo)
}

/// I modelli a volte avvolgono il JSON in ```json ... ```, ci ragionano prima o lo commentano dopo: qui resta solo lui.
fn estrai_json(testo: &str) -> R<Value> {
    let testo = rx!(r"(?s)<think>.*?</think>").replace_all(testo, "");
    let testo = rx!(r"(?s)```(?:json)?\s*(.*?)```").captures(&testo).map(|c| c.get(1).unwrap().as_str()).unwrap_or(&testo);
    let testo = &testo[testo.find(['{', '[']).unwrap_or(0)..];
    // dentro le virgolette certi modelli vanno a capo davvero: per il JSON è un errore, per noi no
    let (mut pulito, mut fra_virgolette, mut protetto) = (String::with_capacity(testo.len()), false, false);
    for c in testo.chars() {
        if fra_virgolette && (c as u32) < 0x20 {
            pulito.push_str(&format!("\\u{:04x}", c as u32));
            continue;
        }
        fra_virgolette ^= c == '"' && !protetto;
        protetto = c == '\\' && !protetto;
        pulito.push(c);
    }
    match serde_json::Deserializer::from_str(&pulito).into_iter::<Value>().next() {
        Some(Ok(v)) if v.is_object() => Ok(v),
        Some(Err(e)) => Err(e.into()),
        _ => detto("la risposta non è un oggetto JSON"),
    }
}

/// La risposta già letta. I modelli locali sbagliano più spesso il formato, e riprovare non costa niente.
fn chiedi_json(sistema: &str, messaggio: &str, immagini: &[PathBuf]) -> R<Value> {
    let tentativi = match fornitore_attivo() { Some("locale") => 3, Some("anthropic" | "openai") => 1, _ => 2 };
    for _ in 1..tentativi {
        if let Ok(v) = estrai_json(&chiedi_al_modello(sistema, messaggio, immagini)?) {
            return Ok(v);
        }
        log("   ↩️  Risposta scritta male: la richiedo");
    }
    estrai_json(&chiedi_al_modello(sistema, messaggio, immagini)?).map_err(|_| Errore::Detto("il modello ha risposto in un formato che non si legge: riprova".into()))
}

// --- Tipi di video ---------------------------------------------------------------------------

/// Regole che valgono per tutta la troupe. Il racconto con personaggi è il caso normale; gli altri tipi aggirano i punti
/// deboli dei modelli video (volti da tenere uguali, dialoghi, interazioni). Le regole stanno in ISTRUZIONI, «tipo_<id>».
/// Accetta la bibbia o le sole impostazioni.
fn regole_tipo(v: &Value) -> String {
    let i = if v.get("impostazioni").is_some() { &v["impostazioni"] } else { v };
    let chiave = format!("tipo_{}", s(i, "tipo_video"));
    if crate::agenti::ISTRUZIONI.iter().any(|x| x.chiave == chiave) { istruzioni::testo(&chiave) } else { String::new() }
}

// --- Materiali del cliente: foto di personaggi e luoghi, moodboard, prodotto, documenti ---------

pub static USI_MATERIALE: [(&str, &str); 5] =
    [("personaggio", "Personaggio"), ("ambiente", "Ambiente / location"), ("stile", "Stile / moodboard"), ("prodotto", "Prodotto / logo"), ("documento", "Documento / testo")];
const MAX_IMMAGINI_PER_AGENTE: usize = 8;

fn uso(id: &str) -> &'static str {
    USI_MATERIALE.iter().find(|u| u.0 == id).map_or("Documento / testo", |u| u.1)
}

/// Salva il file in <progetto>/materiali e restituisce la voce da mettere nella bibbia.
pub fn aggiungi_materiale(cartella: &Path, nome: &str, dati: &[u8], uso: &str, nota: &str, personaggio: &str) -> R<Value> {
    let materiali = cartella.join("materiali");
    std::fs::create_dir_all(&materiali)?;
    let base = Path::new(nome);
    let pulito = rx!(r"[^A-Za-z0-9_-]+").replace_all(&radice(base), "-").trim_matches('-').to_string();
    let (pulito, est) = (if pulito.is_empty() { "materiale".into() } else { pulito }, estensione(base));
    let mut file = materiali.join(format!("{pulito}{est}"));
    let mut n = 2;
    while file.exists() {
        file = materiali.join(format!("{pulito}-{n}{est}"));
        n += 1;
    }
    std::fs::write(&file, dati)?;

    let uso = if USI_MATERIALE.iter().any(|u| u.0 == uso) { uso } else { "documento" };
    let mut voce = json!({"file": nome_file(&file), "uso": uso, "nota": nota, "tipo": "altro"});
    if !personaggio.is_empty() {
        voce["personaggio"] = personaggio.into();
    }
    let nota_ai_modelli = tipo_immagine(&file).is_some();
    if nota_ai_modelli || est == ".heic" || est == ".heif" {
        // Copia leggera per gli agenti: le foto del telefono superano i limiti dei modelli.
        let copia = materiali.join(".ai").join(format!("{}.jpg", radice(&file)));
        std::fs::create_dir_all(materiali.join(".ai"))?;
        if let Some(sips) = trova_programma("sips") {
            let mut c = comando(sips);
            c.args(["-Z", "1568", "-s", "format", "jpeg"]).arg(&file).arg("--out").arg(&copia);
            let _ = esegui(c, None, None);
        }
        if copia.exists() || nota_ai_modelli {
            voce["tipo"] = "immagine".into();
        }
    } else if est == ".txt" || est == ".md" {
        voce["tipo"] = "testo".into();
        voce["testo"] = taglia(&String::from_utf8_lossy(dati), 30000).into();
    } else if est == ".pdf" {
        match testo_pdf(dati.to_vec()) {
            Some(t) => {
                voce["testo"] = taglia(&t, 30000).into();
                voce["tipo"] = "testo".into();
            }
            None => log(format!("⚠️  Non riesco a leggere il PDF {}", nome_file(&file))),
        }
    }
    Ok(voce)
}

/// In un thread suo: un PDF rovinato può far inciampare chi lo legge, e il film deve andare avanti.
fn testo_pdf(dati: Vec<u8>) -> Option<String> {
    std::thread::Builder::new().stack_size(8 << 20).spawn(move || pdf_extract::extract_text_from_mem(&dati).ok()).ok()?.join().ok()?
}

fn immagine_per_agenti(cartella: &Path, voce: &Value) -> Option<PathBuf> {
    let nome = s(voce, "file");
    let copia = cartella.join("materiali/.ai").join(format!("{}.jpg", radice(Path::new(nome))));
    if copia.exists() {
        return Some(copia);
    }
    let originale = cartella.join("materiali").join(nome);
    (tipo_immagine(&originale).is_some() && originale.exists() && peso(&originale) < 4_500_000).then_some(originale)
}

fn contesto_cliente(impostazioni: &Value, materiali: &[Value]) -> String {
    let mut righe = vec![];
    let fisse: Vec<String> = impostazioni.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null() && *v != "").map(|(k, v)| format!("- {k}: {}", parola(v))).collect();
    if !fisse.is_empty() {
        righe.push("IMPOSTAZIONI SCELTE DAL CLIENTE (sono decise, non chiederle):".to_string());
        righe.extend(fisse);
    }
    for v in materiali {
        if vero(&v["testo"]) {
            righe.push(format!("\nDOCUMENTO DEL CLIENTE «{}» {}:\n{}", s(v, "file"), s(v, "nota"), s(v, "testo")));
        } else if v["tipo"] == "immagine" {
            righe.push(format!("- Il cliente ha fornito un'immagine ({}): {}", uso(s(v, "uso")), s(v, "nota")));
        }
    }
    righe.join("\n")
}

// --- Esecuzione della troupe -------------------------------------------------------------------

fn esegui_agente(agente: &Agente, bibbia: &mut Value, nota: &str, cartella: Option<&Path>) -> R<()> {
    log(format!("🎬 {} al lavoro...", agente.nome));
    let mut lavoro = bibbia.clone();
    for c in ["ultima_modifica", "da_riportare"] {
        togli_campo(&mut lavoro, c); // la cronologia non serve agli agenti
    }
    let mut messaggio = format!("BIBBIA DI PRODUZIONE:\n{}", json_testo(&lavoro));
    drop(lavoro);

    let (mut immagini, mut didascalie) = (vec![], vec![]);
    let viste = lista(bibbia, "materiali").iter().filter(|v| v["tipo"] == "immagine" && agente.vede.contains(&s(v, "uso"))).collect();
    for v in a_giro(viste, |v| if vero(&v["personaggio"]) { st(v, "personaggio") } else { st(v, "file") }) {
        if let Some(p) = cartella.and_then(|c| immagine_per_agenti(c, v)).filter(|_| immagini.len() < MAX_IMMAGINI_PER_AGENTE) {
            immagini.push(p);
            let mut d = format!("Immagine {}: {}", immagini.len(), uso(s(v, "uso")));
            if vero(&v["personaggio"]) {
                d += &format!(" {}", s(v, "personaggio"));
            }
            if vero(&v["nota"]) {
                d += &format!(" – {}", s(v, "nota"));
            }
            didascalie.push(d);
        }
    }
    let allegate = if didascalie.is_empty() { String::new() } else { format!("\n\nIMMAGINI ALLEGATE DAL CLIENTE (nell'ordine):\n{}", didascalie.join("\n")) };
    messaggio += &allegate;

    let gira = matches!(agente.chiave, "regia" | "prompt" | "supervisione" | "continuity");
    let vincoli = if gira { vincoli_video() } else { String::new() };
    if !vincoli.is_empty() {
        messaggio += &format!("\n\n{vincoli}");
    }
    let lingua = lingua_film(bibbia);
    if !lingua.is_empty() && matches!(agente.chiave, "dialoghi" | "script_doctor" | "prompt" | "supervisione" | "continuity") {
        messaggio += &format!("\n\nLINGUA DEL FILM: {lingua}. Tutto il parlato (battute e voce narrante) è in {lingua} e solo in {lingua}: nessuna parola in altre lingue, nessun sottotitolo.");
    }
    if !nota.is_empty() {
        messaggio += &format!("\n\nRICHIESTA DI MODIFICA DEL CLIENTE (ha la priorità):\n{nota}");
    }
    let mut sistema = format!("{}\n\nIl tuo ruolo: {}.\n{}", istruzioni::completa("regole"), agente.nome, istruzioni::completa(agente.chiave));
    let regole = regole_tipo(bibbia);
    if !regole.is_empty() {
        sistema += &format!("\n\n{regole}");
    }
    sistema += &lingue::regola(&bibbia["impostazioni"]);
    let mut risultato = match chiedi_json(&sistema, &messaggio, &immagini) {
        Err(Errore::SenzaVista(e)) => {
            log(format!("   🙈 {e}: {} lavora senza le foto del cliente", agente.nome));
            chiedi_json(&sistema, &messaggio.replace(&allegate, ""), &[])?
        }
        altro => altro?,
    };
    if risultato.as_object().is_some_and(|o| o.len() == 1) && risultato[agente.chiave].is_object() {
        risultato = risultato[agente.chiave].take(); // a volte il modello incarta la risposta: {"regia": {...}}
    }
    for c in agente.sostituisce {
        if let Some(v) = togli_campo(&mut risultato, c) {
            bibbia[*c] = v;
        }
    }
    bibbia[agente.chiave] = risultato;
    if gira {
        allunga_per_le_battute(bibbia);
        if agente.chiave != "regia" {
            togli_nomi(bibbia)?;
        }
    }
    Ok(())
}

pub fn lingua_film(bibbia: &Value) -> String {
    let scelta = st(&bibbia["impostazioni"], "lingua_dialoghi");
    let l = if scelta.is_empty() { st(&bibbia["brief"], "lingua_dialoghi") } else { scelta };
    l.trim().into()
}

/// «Iside: ...» → («Iside», «...»). I due punti contano solo se sono all'inizio.
fn chi_e_cosa(battuta: &str) -> (&str, &str) {
    battuta.split_once(':').filter(|(chi, _)| chi.chars().count() < 40).unwrap_or(("", battuta))
}

/// Quanto serve per dire una battuta: parole a ritmo di dialogo, più un secondo di respiro.
fn secondi_per_battuta(battuta: &str) -> i64 {
    let parole = chi_e_cosa(battuta).1.split_whitespace().count();
    if parole == 0 { 0 } else { (parole as f64 / 2.5).ceil() as i64 + 1 }
}

/// Il regista a volte sbaglia i conti: ogni inquadratura dura almeno quanto le sue battute, arrotondando alla prima
/// durata che il modello video sa fare.
pub fn allunga_per_le_battute(bibbia: &mut Value) {
    let battute: Vec<(i64, i64)> = dentro(bibbia, "regia", "inquadrature").iter().map(|i| (n(i, "numero"), secondi_per_battuta(&st(i, "battuta")))).collect();
    let mut durate = info_modello_video().map(|i| motori::durate_di(&i)).unwrap_or_default();
    durate.sort();
    for parte in ["regia", "prompt"] {
        // le durate le decide il regista: i prompt non possono accorciarle
        let regia: Vec<(i64, i64)> = if parte == "prompt" { dentro(bibbia, "regia", "inquadrature").iter().map(|i| (n(i, "numero"), n(i, "durata_secondi"))).collect() } else { vec![] };
        for i in dentro_mut(bibbia, parte, "inquadrature") {
            let numero = n(i, "numero");
            let di = |v: &[(i64, i64)]| v.iter().rev().find(|x| x.0 == numero).map_or(0, |x| x.1);
            let (servono, attuale) = (di(&battute).max(di(&regia)), n(i, "durata_secondi"));
            if servono <= attuale {
                continue;
            }
            let nuova = durate.iter().find(|d| **d >= servono).or(durate.last()).copied().unwrap_or(servono);
            if nuova > attuale {
                if parte == "regia" {
                    log(format!("   ⏱️  Inquadratura #{numero}: {attuale}s → {nuova}s, per dire tutta la battuta"));
                }
                i["durata_secondi"] = nuova.into();
            }
        }
    }
}

/// Come chiamare ogni personaggio nei prompt video: «the elf woman with silver hair» al posto di «Iside».
/// Se il casting non le ha scritte (film delle prime versioni), le chiediamo una volta e le salviamo.
fn descrizioni_brevi(bibbia: &mut Value) -> R<Vec<(String, String)>> {
    let personaggi = dentro(bibbia, "casting", "personaggi");
    if personaggi.iter().any(|p| !vero(&p["descrizione_breve_en"])) {
        let sistema = "Per ogni personaggio scrivi 3-6 parole in inglese che lo distinguono dagli altri a colpo d'occhio, \
                       senza nomi propri (es. \"the elf woman with silver hair\"). Rispondi SOLO con JSON: {\"<nome>\": \"<descrizione>\"}";
        let schede: serde_json::Map<String, Value> = personaggi.iter().map(|p| (st(p, "nome"), st(p, "scheda_visiva_en").into())).collect();
        let risposta = chiedi_json(sistema, &Value::Object(schede).to_string(), &[])?;
        for p in dentro_mut(bibbia, "casting", "personaggi") {
            let breve = st(&risposta, s(p, "nome"));
            if !vero(&p["descrizione_breve_en"]) && !breve.is_empty() {
                p["descrizione_breve_en"] = breve.into();
            }
        }
    }
    let tutti = dentro(bibbia, "casting", "personaggi").iter();
    Ok(tutti.map(|p| (st(p, "nome"), st(p, "descrizione_breve_en"))).filter(|p| !p.1.is_empty()).collect())
}

/// Sostituisce una parola intera, senza badare alle maiuscole e tenendo il genitivo inglese («Iside's»).
/// Niente se la parola non c'è.
fn cambia_parola(testo: &str, parola: &str, con: &str) -> Option<String> {
    let uguali = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let (t, p): (Vec<char>, Vec<char>) = (testo.chars().collect(), parola.chars().collect());
    let apice = |c: Option<&char>| matches!(c, Some('\'' | '’'));
    let confine = |i: usize| t.get(i).is_none_or(|c| !di_parola(*c));
    let (mut nuovo, mut i, mut trovata) = (String::with_capacity(testo.len()), 0, false);
    while i < t.len() {
        let inizia = i == 0 || !(di_parola(t[i - 1]) || apice(t.get(i - 1)));
        let fine = i + p.len();
        if inizia && fine <= t.len() && t[i..fine].iter().zip(&p).all(|(a, b)| uguali(*a, *b)) {
            let genitivo = apice(t.get(fine)) && matches!(t.get(fine + 1), Some('s' | 'S')) && confine(fine + 2);
            if genitivo || confine(fine) {
                trovata = true;
                nuovo.push_str(con);
                i = fine;
                continue;
            }
        }
        nuovo.push(t[i]);
        i += 1;
    }
    trovata.then_some(nuovo)
}

/// Gli agenti scappano spesso coi nomi dei personaggi, che il modello video non conosce: li sostituiamo con la descrizione
/// breve. Le battute tra virgolette restano come sono.
pub fn togli_nomi(bibbia: &mut Value) -> R<()> {
    const CAMPI: [&str; 3] = ["prompt", "primo_fotogramma", "ultimo_fotogramma"];
    let testi: String = dentro(bibbia, "prompt", "inquadrature").iter().flat_map(|i| CAMPI.map(|c| s(i, c))).collect::<Vec<_>>().join(" ");
    let mut parole: Vec<(String, Vec<String>)> = nomi_di(bibbia, "casting")
        .into_iter()
        .map(|nome| {
            let ws = nome.split(|c: char| c.is_whitespace() || ",()".contains(c)).filter(|w| w.chars().count() > 2).map(String::from).collect();
            (nome, ws)
        })
        .collect();
    if !parole.iter().flat_map(|p| &p.1).any(|w| cambia_parola(&testi, w, "").is_some()) {
        return Ok(());
    }
    let descrizioni = descrizioni_brevi(bibbia)?;
    parole.iter_mut().for_each(|p| p.1.sort_by_key(|w| std::cmp::Reverse(w.chars().count())));
    for i in dentro_mut(bibbia, "prompt", "inquadrature") {
        for campo in CAMPI {
            let prima = st(i, campo);
            let mut nuovo = String::new();
            for (pezzo, detto) in fuori_dalle_virgolette(&prima) {
                let mut pezzo = pezzo.to_string();
                for (nome, ws) in parole.iter().filter(|_| !detto) {
                    if let Some((_, breve)) = descrizioni.iter().find(|d| d.0 == *nome) {
                        for w in ws {
                            pezzo = cambia_parola(&pezzo, w, breve).unwrap_or(pezzo);
                        }
                    }
                }
                nuovo += &pezzo;
            }
            if nuovo != prima {
                log(format!("   🏷️  Inquadratura #{}: tolgo i nomi dei personaggi dal {}", n(i, "numero"), campo.replace('_', " ")));
                i[campo] = nuovo.into();
            }
        }
    }
    Ok(())
}

/// Il testo a pezzi: per ognuno, se è una battuta tra virgolette.
fn fuori_dalle_virgolette(testo: &str) -> Vec<(&str, bool)> {
    let (mut pezzi, mut qui) = (vec![], 0);
    for m in rx!("«[^»]*»|\"[^\"]*\"").find_iter(testo) {
        pezzi.extend([(&testo[qui..m.start()], false), (m.as_str(), true)]);
        qui = m.end();
    }
    pezzi.push((&testo[qui..], false));
    pezzi
}

/// Esegue la catena dall'agente `da` in poi, o solo gli agenti di `solo`. Con una nota, chi viene dopo si adegua alla modifica.
pub fn lavora_troupe(bibbia: &mut Value, da: usize, nota: &str, cartella: Option<&Path>, solo: Option<&[String]>, mut quando_tocca: impl FnMut(usize, &mut Value) -> R<()>) -> R<()> {
    let chi: Vec<(usize, &Agente)> = AGENTI.iter().enumerate().filter(|(n, a)| *n >= da && solo.is_none_or(|x| x.iter().any(|c| c == a.chiave))).collect();
    let pezzi: Vec<Pezzo> = chi.iter().map(|(_, a)| (a.nome.into(), format!("agente|{}|{}", chi_scrive(), a.chiave))).collect();
    for (quale, (n, agente)) in chi.iter().enumerate() {
        tempi::segna(quale + 1, &pezzi);
        tempi::fa(agente.breve);
        quando_tocca(*n, bibbia)?;
        let nota = if nota.is_empty() || *n == da { nota.to_string() } else { format!("Un collega ha appena applicato questa modifica: {nota}") };
        esegui_agente(agente, bibbia, &nota, cartella)?;
    }
    Ok(())
}

fn da_produttore(istruzioni_sue: &str, impostazioni: Option<&Value>) -> String {
    let base = format!("{}\n\nIl tuo ruolo: Produttore.\n{istruzioni_sue}", istruzioni::completa("regole"));
    impostazioni.map_or(base.clone(), |i| format!("{base}\n\n{}{}", regole_tipo(i), lingue::regola(i)))
}

/// Il produttore legge la richiesta di modifica e la affida al primo agente che deve rifare il lavoro.
pub fn scegli_agente(nota: &str, bibbia: &Value) -> R<(usize, String)> {
    let ruoli: Vec<String> = AGENTI.iter().map(|a| format!("- {}: {}. {}", a.chiave, a.nome, istruzioni::testo(a.chiave).lines().next().unwrap_or(""))).collect();
    let sue = format!("{}\nAGENTI:\n{}\n{}", istruzioni::testo("produttore_modifiche"), ruoli.join("\n"), istruzioni::fisso("produttore_modifiche"));
    let sistema = da_produttore(&sue, None) + &lingue::regola(&bibbia["impostazioni"]);
    let r = chiedi_json(&sistema, &format!("RICHIESTA: {nota}\n\nTITOLO: {}", s(&bibbia["brief"], "titolo")), &[])?;
    Ok((AGENTI.iter().position(|a| r["agente"] == a.chiave).unwrap_or(0), st(&r, "motivo")))
}

pub fn domande_produttore(idea: &str, impostazioni: &Value, materiali: &[Value]) -> R<Vec<Value>> {
    let sistema = da_produttore(&istruzioni::completa("produttore_domande"), Some(impostazioni));
    Ok(lista(&chiedi_json(&sistema, &format!("IDEA: {idea}\n\n{}", contesto_cliente(impostazioni, materiali)), &[])?, "domande").to_vec())
}

pub fn brief_produttore(idea: &str, risposte: &[(String, String)], impostazioni: &Value, materiali: &[Value]) -> R<Value> {
    let sistema = da_produttore(&istruzioni::completa("produttore_brief"), Some(impostazioni));
    let dette: Vec<String> = risposte.iter().map(|(d, r)| format!("D: {d}\nR: {r}")).collect();
    let mut brief = chiedi_json(&sistema, &format!("IDEA: {idea}\n\n{}\n\n{}", contesto_cliente(impostazioni, materiali), dette.join("\n")), &[])?;
    // Durata e formato decisi dal cliente non si discutono.
    for c in ["durata_secondi", "formato"] {
        if vero(&impostazioni[c]) {
            brief[c] = impostazioni[c].clone();
        }
    }
    Ok(brief)
}

// --- Script leggibile per l'approvazione -----------------------------------------------------------

pub fn script_markdown(b: &Value) -> String {
    let e = lingue::t; // le etichette, nella lingua di chi legge
    let p = |v: &Value, c: &str| parola(&v[c]);
    let br = &b["brief"];
    let titolo = if br["titolo"].is_null() { e("Senza titolo") } else { p(br, "titolo") };
    let mut righe = vec![
        format!("# {titolo}"), String::new(), format!("_{}_", st(br, "logline")), String::new(),
        format!("**{}:** {}s, **{}:** {}, **{}:** {}", e("Durata"), p(br, "durata_secondi"), e("Formato"), p(br, "formato"), e("Tono"), p(br, "tono")), String::new(), format!("## {}", e("Personaggi")),
    ];
    for x in dentro(b, "sceneggiatura", "personaggi") {
        let scheda = dentro(b, "casting", "personaggi").iter().rfind(|c| c["nome"] == x["nome"]).unwrap_or(&NIENTE);
        righe.push(format!("- **{}**, {}: {}", p(x, "nome"), st(x, "ruolo"), st(x, "carattere")));
        righe.push(format!("  - {}: {}", e("Aspetto"), st(scheda, "scheda_visiva_en")));
        righe.push(format!("  - {}: {}", e("Recitazione"), st(scheda, "recitazione")));
        for c in dentro(b, "art_department", "costumi").iter().filter(|c| c["personaggio"] == x["nome"]) {
            righe.push(format!("  - {}: {} _({}: {})_", e("Costume"), p(c, "costume_en"), e("Scene").to_lowercase(), if c["scene"].is_null() { e("tutte") } else { p(c, "scene") }));
        }
    }
    righe.extend([String::new(), format!("## {}", e("Scene"))]);
    for x in dentro(b, "sceneggiatura", "scene") {
        let ambiente = dentro(b, "art_department", "ambienti").iter().rfind(|a| a["scena"] == x["numero"]).map(|a| st(a, "ambiente_en")).unwrap_or_default();
        righe.push(format!("**{}. {} — {}**  \n{}  \n_{}: {ambiente}_", p(x, "numero"), p(x, "luogo"), p(x, "momento"), p(x, "cosa_succede"), e("Ambiente")));
    }
    let battute = dentro(b, "dialoghi", "battute");
    if !battute.is_empty() {
        righe.extend([String::new(), format!("## {}", e("Dialoghi"))]);
        righe.extend(battute.iter().map(|d| format!("- ({} {}) **{}** _{}_: \"{}\"", e("scena"), p(d, "scena"), p(d, "personaggio"), st(d, "tono"), p(d, "battuta"))));
    }
    let f = &b["fotografia"];
    righe.extend([
        String::new(), "## Look".into(), format!("- **{}:** {}", e("Stile"), p(f, "stile_generale")), format!("- **Palette:** {}", p(f, "palette")),
        format!("- **Look:** {}", p(f, "pellicola_o_look")), format!("- **Grading:** {}", p(f, "color_grading")), format!("- **{}:** {}", e("Luci"), p(&b["luci"], "schema_generale")),
        String::new(), format!("## {}", e("Inquadrature")),
    ]);
    for i in dentro(b, "regia", "inquadrature") {
        let della = |parte: &str, campo: &str| dentro(b, parte, "inquadrature").iter().rfind(|x| x["numero"] == i["numero"]).map(|x| st(x, campo)).unwrap_or_default();
        righe.push(format!("### #{}, {} {}, {}s", p(i, "numero"), e("scena"), p(i, "scena"), p(i, "durata_secondi")));
        righe.push(format!("{}, {}: {}", p(i, "piano"), p(i, "movimento_camera"), p(i, "azione")));
        if vero(&i["recitazione"]) {
            righe.push(format!("_{}: {}_", e("Recitazione"), p(i, "recitazione")));
        }
        if vero(&i["battuta"]) {
            righe.push(format!("> {}", p(i, "battuta")));
        }
        righe.push(format!("- **{}:** {}", e("Luce"), della("luci", "luce")));
        righe.push(format!("- **{}:** `{}`", e("Prompt video"), della("prompt", "prompt")));
        righe.push(String::new());
    }
    for (chiave, titolo) in [("script_doctor", "Note dello script doctor"), ("continuity", "Note di continuity")] {
        let note = dentro(b, chiave, "note");
        if !note.is_empty() {
            righe.push(format!("## {}", e(titolo)));
            righe.extend(note.iter().map(|n| format!("- {}", parola(n))));
            righe.push(String::new());
        }
    }
    righe.join("\n")
}

// --- Chi compare in un'inquadratura, e con che faccia --------------------------------------------------

fn info_modello_video() -> Option<Value> {
    let m = modello_video();
    if m.is_empty() { None } else { motore().modello(&m) }
}

fn info_modello_immagini() -> Option<Value> {
    let m = modello_immagini();
    if m.is_empty() { None } else { motore_immagini().modello(&m) }
}

/// Cosa sa fare il modello video scelto: regista e prompt engineer devono restarci dentro.
fn vincoli_video() -> String {
    let Some(info) = info_modello_video() else { return String::new() };
    let d = motori::durate_di(&info);
    let testo = match d.as_slice() {
        [] => String::new(),
        [uno] => format!("Ogni inquadratura può durare solo {uno} secondi."),
        [primo, .., ultimo] if d.len() > 2 && d.windows(2).all(|w| w[1] == w[0] + 1) => format!("Ogni inquadratura deve durare tra {primo} e {ultimo} secondi (numeri interi)."),
        [prima @ .., ultimo] => format!("Ogni inquadratura può durare solo {} o {ultimo} secondi.", prima.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")),
    };
    let formati: Vec<&str> = lista(&info, "formati").iter().filter_map(Value::as_str).collect();
    let formati = if formati.is_empty() { String::new() } else { format!(" Formati supportati: {}.", formati.join(", ")) };
    format!("MODELLO VIDEO SCELTO: {}. {testo}{formati}", s(&info, "nome"))
}

/// L'inquadratura con quel numero in una parte della bibbia (regia, prompt, luci...).
fn inquadratura<'a>(bibbia: &'a Value, parte: &str, numero: i64) -> &'a Value {
    dentro(bibbia, parte, "inquadrature").iter().find(|i| n(i, "numero") == numero).unwrap_or(&NIENTE)
}

pub fn regia_di(bibbia: &Value, numero: i64) -> &Value {
    inquadratura(bibbia, "regia", numero)
}

pub fn primo_nome(nome: &str) -> String {
    nome.trim().split(|c: char| c.is_whitespace() || c == ',' || c == '(').next().unwrap_or("").to_lowercase() // "Fèixū (Fei)" -> "fèixū"
}

pub fn nomi_di(bibbia: &Value, parte: &str) -> Vec<String> {
    dentro(bibbia, parte, "personaggi").iter().map(|p| st(p, "nome")).collect()
}

/// Se un personaggio è in un'inquadratura: dal nome nella regia, o dalla descrizione breve che lo sostituisce nel prompt.
pub fn compare(bibbia: &Value, nome: &str, numero: i64) -> bool {
    let regia = regia_di(bibbia, numero);
    let testo = [s(regia, "azione"), s(regia, "battuta"), s(regia, "recitazione"), s(inquadratura(bibbia, "prompt", numero), "prompt")].join(" ").to_lowercase();
    let breve = dentro(bibbia, "casting", "personaggi").iter().find(|p| p["nome"] == nome).map(|p| st(p, "descrizione_breve_en").to_lowercase()).unwrap_or_default();
    testo.contains(&primo_nome(nome)) || !breve.is_empty() && testo.contains(&breve)
}

/// Di chi è una foto: quella caricata nella sua scheda lo dice, per le altre vale il nome scritto nella nota.
pub fn personaggi_della_foto(bibbia: &Value, voce: &Value) -> Vec<String> {
    if voce["tipo"] != "immagine" || voce["uso"] != "personaggio" {
        return vec![];
    }
    if vero(&voce["personaggio"]) {
        return vec![st(voce, "personaggio")];
    }
    let nota = s(voce, "nota").to_lowercase();
    let mut nomi = nomi_di(bibbia, "casting");
    if nomi.is_empty() {
        nomi = nomi_di(bibbia, "sceneggiatura");
    }
    nomi.retain(|x| !primo_nome(x).is_empty() && nota.contains(&primo_nome(x)));
    nomi
}

/// Quando le foto sono più dei posti: prima una a testa, poi la seconda di ciascuno.
fn a_giro<T>(voci: Vec<T>, di_chi: impl Fn(&T) -> String) -> Vec<T> {
    let mut viste: Vec<String> = vec![];
    let mut turni: Vec<(usize, T)> = voci
        .into_iter()
        .map(|v| {
            let chi = di_chi(&v);
            let turno = viste.iter().filter(|x| **x == chi).count();
            viste.push(chi);
            (turno, v)
        })
        .collect();
    turni.sort_by_key(|t| t.0);
    turni.into_iter().map(|t| t.1).collect()
}

const PRODOTTO: &str = "il prodotto";

/// Le foto caricate dal cliente da passare al motore, ognuna con chi mostra: il prodotto sempre, i personaggi solo se
/// compaiono nell'inquadratura. Quelle della stessa persona stanno vicine. `tieni_un_posto`: ne lascia uno per lo stile,
/// se c'è una foto in più dello stesso personaggio a cui rinunciare.
fn foto_di_scena(bibbia: &Value, cartella: &Path, numero: i64, massimo: usize, tieni_un_posto: bool) -> Vec<(PathBuf, String)> {
    let mut foto = vec![];
    for v in lista(bibbia, "materiali").iter().filter(|v| v["tipo"] == "immagine") {
        let chi = match s(v, "uso") {
            "prodotto" => Some(PRODOTTO.to_string()),
            "personaggio" => personaggi_della_foto(bibbia, v).into_iter().find(|x| compare(bibbia, x, numero)),
            _ => None,
        };
        if let Some((chi, file)) = chi.and_then(|c| Some((c, immagine_per_agenti(cartella, v)?))) {
            foto.push((file, chi));
        }
    }
    let mut foto = a_giro(foto, |f| f.1.clone());
    foto.truncate(massimo);
    let mut persone: Vec<String> = vec![];
    for f in &foto {
        if !persone.contains(&f.1) {
            persone.push(f.1.clone());
        }
    }
    if tieni_un_posto && foto.len() == massimo && massimo > persone.len() {
        foto.pop();
    }
    let posto = |chi: &str| persone.iter().position(|p| p == chi).unwrap_or(0);
    foto.sort_by_key(|f| posto(&f.1));
    foto.into_iter()
        .map(|(file, chi)| {
            let breve = dentro(bibbia, "casting", "personaggi").iter().find(|p| p["nome"] == chi.as_str()).map(|p| st(p, "descrizione_breve_en")).filter(|b| !b.is_empty());
            let detto = if chi == PRODOTTO { "the product".into() } else { breve.unwrap_or_else(|| format!("character {}", posto(&chi) + 1)) };
            (file, detto)
        })
        .collect()
}

/// Quale foto mostra chi: con più foto della stessa persona il modello non deve disegnarne due.
fn legenda(foto: &[(PathBuf, String)]) -> String {
    let righe: Vec<String> = foto.iter().enumerate().map(|(n, (_, chi))| format!("Reference image {}: {chi}.", n + 1)).collect();
    let mut ripetuti: Vec<&String> = foto.iter().map(|f| &f.1).filter(|c| foto.iter().filter(|f| f.1 == **c).count() > 1).collect();
    ripetuti.sort();
    ripetuti.dedup();
    let avvisi: String = ripetuti.iter().map(|c| format!(" All the images of {c} show the SAME one subject from different angles: draw it only once.")).collect();
    righe.join(" ") + &avvisi
}

// --- Tavole --------------------------------------------------------------------------------------------

pub fn nome_tavola(numero: i64) -> String {
    format!("storyboard_{numero:02}.jpg")
}

/// Lo storyboard ha due vignette per inquadratura: dove parte la clip (la tavola) e dove arriva.
pub fn nome_fine(numero: i64) -> String {
    format!("fine_{numero:02}.jpg")
}

pub fn nome_clip(numero: i64) -> String {
    format!("clip_{numero:02}.mp4")
}

/// La tavola è il primo fotogramma della clip (il video parte da lì): non il momento clou, l'inizio.
/// Come usare la tavola vicina: le tavole dello stesso luogo devono sembrare lo stesso posto visto da un altro punto.
fn regola_legame(stesso_luogo: Option<bool>) -> String {
    const LUOGO: &str = "It is the SAME physical place, moments apart, seen from a different camera position: keep the same materials and construction \
                         (shape, size and color of every block, brick, step, wall and surface), the same weather, snow, fog and time of day, \
                         and the same costumes, vehicles and props";
    const STILE: &str = "Match exactly its rendering style, level of realism, color palette, textures and lighting quality, so the two frames look shot by the same camera";
    let luogo = match stesso_luogo {
        Some(true) => format!(" {LUOGO}."),
        Some(false) => " It shows a different location: do not copy its place.".into(),
        None => format!(" If the frame described below is set in that same location: {LUOGO}."),
    };
    format!(" Exception: the LAST reference image is a neighbouring frame of this same film. {STILE}.{luogo} \
             This is a different shot: the camera has moved somewhere else. Take camera position, angle, distance, framing and where people stand only from the description below, \
             never from that image. Repeating its composition is an error.")
}

/// Due inquadrature sono nello stesso luogo? Nei film scritti prima che lo scenografo desse un nome ai luoghi non si sa.
fn stesso_luogo(bibbia: &Value, una: i64, altra: i64) -> Option<bool> {
    let luogo = |numero: i64| {
        let scena = &regia_di(bibbia, numero)["scena"];
        dentro(bibbia, "art_department", "ambienti").iter().find(|a| a["scena"] == *scena).map(|a| st(a, "luogo").trim().to_lowercase()).filter(|l| !l.is_empty())
    };
    Some(luogo(una)? == luogo(altra)?)
}

/// La vignetta d'arrivo nasce da quella di partenza: stessa ripresa, qualche secondo dopo.
fn regola_arrivo(secondi: i64) -> String {
    format!(" Exception: the LAST reference image is the FIRST frame of this same shot. Draw the LAST frame of the shot, {secondi} seconds later, \
             when the camera move and the action are complete. Same place, same construction and materials, same people, costumes, weather, light, \
             rendering style and film look: it is one continuous take. What must change is what the description says: camera position, \
             framing and where the subjects are. It must read clearly as a later moment, not as a copy of the reference.")
}

/// Cosa mostra la vignetta d'arrivo. I film scritti prima non ce l'hanno: si usa la «fine» decisa dal regista.
fn descrivi_arrivo(i: &Value, regia: &Value) -> String {
    let scritto = st(i, "ultimo_fotogramma");
    if !scritto.is_empty() {
        return scritto;
    }
    format!("the last frame of the shot described below, after the camera move is complete.\nWHAT IS IN FRAME AT THE END: {}\n\nSHOT: {}", st(regia, "fine"), st(i, "prompt"))
}

fn prompt_tavola(i: &Value, formato: &str, legame: &str, foto: &str) -> String {
    let mut regole = format!(
        "A single cinematic film still, {formato} frame: no collage, no split panels, no character sheet, no text, \
         no subtitles, no lettering, no names painted on objects, no signs. Reference images, if any, are only for the characters' faces, bodies and costumes: \
         never copy their composition, pose or background."
    );
    if !foto.is_empty() {
        regole += &format!(" {foto}");
    }
    regole += legame;
    if let Some(arrivo) = i["arrivo"].as_str() {
        return format!("{regole}\n\nFRAME: {arrivo}");
    }
    if vero(&i["primo_fotogramma"]) {
        return format!("{regole}\n\nFRAME: {}", st(i, "primo_fotogramma"));
    }
    format!("{regole} Show the very FIRST frame of the shot described below, before any action happens: characters in their starting position and state.\n\nSHOT: {}", st(i, "prompt"))
}

/// Tutte le inquadrature, oppure solo quelle indicate (per rifarne una sola).
pub fn scelte(bibbia: &Value, numeri: &[i64]) -> Vec<Value> {
    dentro(bibbia, "prompt", "inquadrature").iter().filter(|i| numeri.is_empty() || numeri.contains(&n(i, "numero"))).cloned().collect()
}

fn formato_di(bibbia: &Value) -> String {
    let f = st(&bibbia["brief"], "formato");
    if f.is_empty() { "16:9".into() } else { f }
}

/// Una tavola già fatta (e aggiornata) lega le altre: un film, non quattro. Si prende la più vicina dello stesso luogo, meglio
/// se viene prima. Quelle ancora da rifare in questo giro non contano: porterebbero avanti il look che si sta cambiando.
fn tavola_vicina(bibbia: &Value, cartella: &Path, numero: i64, foto: usize, da_rifare: &[i64]) -> Option<(i64, PathBuf)> {
    let info = info_modello_immagini().filter(|i| vero(&i["riferimenti"]))?;
    if info["max_riferimenti"].as_i64().is_some_and(|m| foto as i64 + 1 > m) {
        return None;
    }
    let scelta = la_piu_vicina(bibbia, cartella, numero, da_rifare)?;
    Some((scelta, cartella.join(nome_tavola(scelta))))
}

fn la_piu_vicina(bibbia: &Value, cartella: &Path, numero: i64, da_rifare: &[i64]) -> Option<i64> {
    let vecchie = superati(bibbia, cartella);
    let numeri = dentro(bibbia, "prompt", "inquadrature").iter().map(|i| n(i, "numero"));
    let fatte = numeri.filter(|x| *x != numero && !da_rifare.contains(x) && cartella.join(nome_tavola(*x)).exists() && !vecchie.contains(&nome_tavola(*x)));
    fatte.min_by_key(|x| (stesso_luogo(bibbia, *x, numero) == Some(false), (x - numero).abs(), *x > numero))
}

/// Quali vignette disegnare, in ordine di lettura: inizio e fine di ogni inquadratura. Con `mancanti` restano quelle già buone.
pub fn vignette(bibbia: &Value, cartella: &Path, numeri: &[i64], parte: &str, mancanti: bool) -> Vec<(i64, bool)> {
    let vecchie = superati(bibbia, cartella);
    let buona = |nome: String| cartella.join(&nome).exists() && !vecchie.contains(&nome);
    let mut v = vec![];
    for i in scelte(bibbia, numeri) {
        let x = n(&i, "numero");
        let inizio = parte != "fine" && !(mancanti && buona(nome_tavola(x)));
        // rifatto l'inizio, la fine di prima non è più la stessa ripresa
        let fine = parte != "inizio" && (inizio || !(mancanti && buona(nome_fine(x))));
        v.extend(inizio.then_some((x, false)).into_iter().chain(fine.then_some((x, true))));
    }
    v
}

// --- I tentativi: nessuno si perde, e se il controllo li boccia tutti resta il meno peggio ----------------

/// Di che cosa sono i tentativi: la vignetta di inizio, quella di fine o la clip di un'inquadratura.
#[derive(Clone, Copy, PartialEq)]
pub enum Pezzetto {
    Inizio(i64),
    Fine(i64),
    Clip(i64),
}

impl Pezzetto {
    pub fn numero(self) -> i64 {
        let (Self::Inizio(x) | Self::Fine(x) | Self::Clip(x)) = self;
        x
    }

    pub fn file(self) -> String {
        match self {
            Self::Inizio(x) => nome_tavola(x),
            Self::Fine(x) => nome_fine(x),
            Self::Clip(x) => nome_clip(x),
        }
    }

    pub fn rapporto(self) -> &'static str {
        if matches!(self, Self::Clip(_)) { "controllo_qualita.json" } else { "controllo_tavole.json" }
    }

    fn tentativo(self, quale: i64) -> String {
        let file = self.file();
        let (nome, est) = file.rsplit_once('.').unwrap();
        format!("tentativi/{nome}_{quale}.{est}")
    }

    fn sua(self, voce: &Value) -> bool {
        voce["inquadratura"] == self.numero() && (voce["parte"] == "fine") == matches!(self, Self::Fine(_))
    }

    /// Il campo del film col prompt di quel disegno. Quello della clip il controllo non lo cambia.
    fn campo(self) -> Option<&'static str> {
        match self {
            Self::Inizio(_) => Some("primo_fotogramma"),
            Self::Fine(_) => Some("ultimo_fotogramma"),
            Self::Clip(_) => None,
        }
    }

    fn prompt(self, bibbia: &Value) -> Value {
        let i = dentro(bibbia, "prompt", "inquadrature").iter().find(|x| x["numero"] == self.numero());
        self.campo().and_then(|c| i?.get(c)).cloned().unwrap_or("".into())
    }
}

pub fn leggi_rapporto(cartella: &Path, che: Pezzetto) -> Vec<Value> {
    leggi_json(&cartella.join(che.rapporto())).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

fn scrivi_rapporto(cartella: &Path, che: Pezzetto, rapporto: &[Value]) -> R<()> {
    scrivi_sicuro(&cartella.join(che.rapporto()), &json_bello(&json!(rapporto), 2))
}

/// Quello appena arrivato si mette da parte. Al primo se ne vanno quelli del giro di prima, col loro rapporto.
fn conserva(cartella: &Path, che: Pezzetto, quale: i64, rapporto: &mut Vec<Value>) -> R<()> {
    if quale == 1 {
        dimentica(cartella, che);
        rapporto.retain(|v| !che.sua(v));
    }
    std::fs::create_dir_all(cartella.join("tentativi"))?;
    copia_con_data(&cartella.join(che.file()), &cartella.join(che.tentativo(quale)))
}

fn dimentica(cartella: &Path, che: Pezzetto) {
    (1..).map(|q| cartella.join(che.tentativo(q))).take_while(|f| f.exists()).for_each(|f| via(&f));
}

/// La data dice se una tavola è più vecchia del suo prompt: la copia tiene quella dell'originale.
fn copia_con_data(da: &Path, a: &Path) -> R<()> {
    std::fs::copy(da, a)?;
    std::fs::File::options().write(true).open(a)?.set_modified(da.metadata()?.modified()?)?;
    Ok(())
}

fn segna_scelto(rapporto: &mut [Value], che: Pezzetto, quale: i64) {
    for v in rapporto.iter_mut().filter(|v| che.sua(v)) {
        v["scelto"] = (v["tentativo"] == quale).into();
    }
}

/// Aggiunge al rapporto l'esito dell'ultimo arrivato, che per ora è quello che si vede.
fn nel_rapporto(rapporto: &mut Vec<Value>, cartella: &Path, che: Pezzetto, quale: i64, prompt: Value, esito: &Value) -> R<()> {
    let mut voce = json!({"inquadratura": che.numero(), "tentativo": quale, "prompt": prompt});
    match che {
        Pezzetto::Inizio(_) => voce["parte"] = "inizio".into(),
        Pezzetto::Fine(_) => voce["parte"] = "fine".into(),
        Pezzetto::Clip(_) => {}
    }
    for (k, v) in esito.as_object().into_iter().flatten() {
        voce[k.as_str()] = v.clone();
    }
    rapporto.push(voce);
    segna_scelto(rapporto, che, quale);
    scrivi_rapporto(cartella, che, rapporto)
}

/// Il tentativo coi difetti meno gravi; a pari merito l'ultimo, che nasce dal prompt corretto più volte.
fn migliore(rapporto: &[Value], che: Pezzetto) -> Option<i64> {
    let peso = |v: &Value| if vero(&v["ok"]) { -1.0 } else { v["gravita"].as_f64().or_else(|| v["gravita"].as_str()?.parse().ok()).unwrap_or(10.0).clamp(0.0, 10.0) };
    rapporto.iter().filter(|v| che.sua(v)).min_by(|a, b| peso(a).total_cmp(&peso(b)).then(n(b, "tentativo").cmp(&n(a, "tentativo")))).map(|v| n(v, "tentativo"))
}

/// Mette nel film un altro tentativo, col prompt che l'ha disegnato: così la tavola e le sue parole restano d'accordo.
pub fn usa_tentativo(bibbia: &mut Value, cartella: &Path, rapporto: &mut [Value], che: Pezzetto, quale: i64) -> R<()> {
    let (da, a) = (cartella.join(che.tentativo(quale)), cartella.join(che.file()));
    let Some(voce) = rapporto.iter().find(|v| che.sua(v) && v["tentativo"] == quale).filter(|_| da.exists()).cloned() else {
        return Err(Errore::Http(404, "Questo tentativo non c'è più.".into()));
    };
    copia_con_data(&da, &a)?;
    if let Some(campo) = che.campo() {
        // se il prompt l'ha riscritto una persona dopo questi tentativi, resta il suo e la tavola risulta vecchia
        let adesso = che.prompt(bibbia);
        if rapporto.iter().any(|v| che.sua(v) && v["prompt"] == adesso) {
            if let Some(i) = dentro_mut(bibbia, "prompt", "inquadrature").iter_mut().find(|x| x["numero"] == che.numero()).filter(|_| adesso != voce["prompt"]) {
                i[campo] = voce["prompt"].clone();
            }
            salva(bibbia, cartella)?;
            std::fs::File::options().write(true).open(&a)?.set_modified(std::time::SystemTime::now())?;
        }
    }
    segna_scelto(rapporto, che, quale);
    scrivi_rapporto(cartella, che, rapporto)
}

/// Finito il giro: se sono stati bocciati tutti, resta il migliore. Un tentativo solo è già il file del film.
fn chiudi_tentativi(bibbia: &mut Value, cartella: &Path, rapporto: &mut [Value], che: Pezzetto, bocciati: bool) -> R<()> {
    if !cartella.join(che.tentativo(2)).exists() {
        dimentica(cartella, che);
        if bocciati {
            log("   ✋ Resta così: guardala tu, e rifalla solo se non ti convince");
        }
        return Ok(());
    }
    if let Some(quale) = migliore(rapporto, che).filter(|_| bocciati) {
        usa_tentativo(bibbia, cartella, rapporto, che, quale)?;
        log(format!("   ✋ Nessun tentativo passa il controllo: resta il {quale}, coi difetti meno gravi. Puoi sceglierne un altro"));
    }
    Ok(())
}

/// Un file messo a mano non è nessuno dei tentativi, e il controllo non l'ha visto.
pub fn messo_a_mano(cartella: &Path, che: Pezzetto) -> R<()> {
    let mut rapporto = leggi_rapporto(cartella, che);
    if rapporto.iter().any(|v| che.sua(v)) {
        segna_scelto(&mut rapporto, che, 0);
        scrivi_rapporto(cartella, che, &rapporto)?;
    }
    Ok(())
}

fn problemi(esito: &Value) -> String {
    lista(esito, "problemi").iter().map(parola).collect::<Vec<_>>().join("; ")
}

fn di_nuovo(tentativo: usize) -> String {
    if tentativo > 0 { format!(" (tentativo {})", tentativo + 1) } else { String::new() }
}

/// Due immagini per inquadratura, inizio e fine: costano molto meno di un video e mostrano subito se il film funziona.
/// Restituisce quante vignette sono arrivate davvero.
pub fn genera_storyboard(bibbia: &mut Value, cartella: &Path, da_fare: &[(i64, bool)]) -> R<usize> {
    let (motore, modello) = (motore_immagini(), modello_immagini());
    if !motore.configurato() || modello.is_empty() {
        log(format!("ℹ️  Per lo storyboard collega {} e scegli il modello per le immagini.", motore.nome()));
        return Ok(0);
    }
    let (formato, controllo_attivo, volte) = (formato_di(bibbia), ha_ffmpeg(), 1 + ritentativi_tavole());
    let mut rapporto = leggi_rapporto(cartella, Pezzetto::Inizio(0));
    let nome = |numero: i64, arrivo: bool| format!("Tavola {numero}, {}", if arrivo { "fine" } else { "inizio" });
    let pezzi: Vec<Pezzo> = da_fare.iter().map(|(x, arrivo)| (nome(*x, *arrivo), format!("tavola|{}|{modello}|{}", motore.id(), env("TROUPE_LOCALE_RISOLUZIONE")))).collect();
    let info = info_modello_immagini();
    let posti = info.as_ref().and_then(|i| i["max_riferimenti"].as_u64()).map_or(6, |p| p.min(6) as usize);
    let usa_foto = info.is_some_and(|i| vero(&i["riferimenti"]));
    let mut fatte = 0;
    for (quale, &(numero, arrivo)) in da_fare.iter().enumerate() {
        tempi::segna(quale + 1, &pezzi);
        let Some(mut i) = scelte(bibbia, &[numero]).into_iter().next() else { continue };
        let (partenza, file) = (cartella.join(nome_tavola(numero)), cartella.join(if arrivo { nome_fine(numero) } else { nome_tavola(numero) }));
        if arrivo && !partenza.exists() {
            log(format!("   ❌ La fine dell'inquadratura {numero} si disegna dall'inizio, che non c'è"));
            tempi::fallito();
            continue;
        }
        let chiave = if arrivo { "ultimo_fotogramma" } else { "primo_fotogramma" };
        if arrivo {
            i["arrivo"] = descrivi_arrivo(&i, regia_di(bibbia, numero)).into();
        }
        let ritratti = foto_di_scena(bibbia, cartella, numero, posti, true);
        let chi_sono = legenda(&ritratti);
        let mut foto: Vec<PathBuf> = ritratti.into_iter().map(|r| r.0).collect();
        if !foto.is_empty() {
            log(format!("   🧑 Foto di riferimento per questa inquadratura: {}", foto.len()));
        }
        let mut legame = String::new();
        let da_rifare: Vec<i64> = da_fare[quale..].iter().filter(|x| !x.1).map(|x| x.0).collect();
        if arrivo && usa_foto {
            foto.truncate(posti.saturating_sub(1));
            foto.push(partenza);
            legame = regola_arrivo(n(&i, "durata_secondi"));
        } else if arrivo {
            log("   ℹ️  Questo modello non guarda altre immagini: la fine può non somigliare all'inizio");
        } else if let Some((vicina, file)) = tavola_vicina(bibbia, cartella, numero, foto.len(), &da_rifare) {
            log(format!("   🎨 Collegata alla tavola {vicina}"));
            legame = regola_legame(stesso_luogo(bibbia, vicina, numero));
            foto.push(file);
        }
        let mut segnalati: Vec<String> = vec![];
        let che = if arrivo { Pezzetto::Fine(numero) } else { Pezzetto::Inizio(numero) };
        let mut bocciati = false;
        for tentativo in 0..volte {
            let quale = tentativo as i64 + 1;
            fermate::controlla()?;
            tempi::fa(if tentativo > 0 { format!("Rifaccio la tavola {numero}, tentativo {} di {volte}", tentativo + 1) } else { format!("Disegno la tavola {numero}") });
            log(format!("🖼️  Storyboard #{numero}, {}{}...", if arrivo { "fine" } else { "inizio" }, di_nuovo(tentativo)));
            let prompt = prompt_tavola(&i, &formato, &legame, &chi_sono);
            if !motore.genera_immagine(&Disegno { modello: &modello, prompt: &prompt, formato: &formato, riferimenti: foto.clone() }, &file)? {
                log(format!("   ❌ Tavola #{numero} non arrivata"));
                tempi::fallito();
                break;
            }
            log(format!("   ✅ {}", nome_file(&file)));
            fatte += (tentativo == 0) as usize;
            conserva(cartella, che, quale, &mut rapporto)?;
            if !controllo_attivo {
                break;
            }
            log("   🔍 Controllo della tavola...");
            tempi::fa(format!("Controllo la tavola {numero}"));
            let esito = match controllo_tavola(&file, &i, bibbia, &segnalati) {
                Err(Errore::SenzaVista(e)) => {
                    log(format!("   🙈 {e}: la tavola controllala tu"));
                    bocciati = false;
                    break;
                }
                altro => altro?,
            };
            nel_rapporto(&mut rapporto, cartella, che, quale, che.prompt(bibbia), &esito)?;
            bocciati = !vero(&esito["ok"]);
            if !bocciati {
                log("   👍 La tavola è quella che chiede la regia");
                break;
            }
            log(format!("   👎 {}", problemi(&esito)));
            // finiti i tentativi il prompt resta quello della tavola che si vede: decide chi guarda, non il controllo
            if tentativo + 1 == volte {
                tempi::bocciato();
                break;
            }
            segnalati.push(problemi(&esito));
            let corretto = st(&esito, "primo_fotogramma_corretto");
            if !corretto.is_empty() {
                i[if arrivo { "arrivo" } else { chiave }] = corretto.clone().into();
                if let Some(nella_bibbia) = dentro_mut(bibbia, "prompt", "inquadrature").iter_mut().find(|x| x["numero"] == i["numero"]) {
                    nella_bibbia[chiave] = corretto.into();
                }
                salva(bibbia, cartella)?; // prima di ridisegnarla: così la tavola nuova risulta fatta con questo prompt
            }
        }
        chiudi_tentativi(bibbia, cartella, &mut rapporto, che, bocciati)?;
    }
    log(format!("📁 Storyboard: {fatte} vignette fatte"));
    Ok(fatte)
}

/// Guarda la tavola prima di girare: se è proprio sbagliata, la clip lo erediterà.
/// Restituisce l'esito e, se serve, un primo fotogramma riscritto per rifarla.
fn controllo_tavola(tavola: &Path, i: &Value, bibbia: &Value, segnalati: &[String]) -> R<Value> {
    let regia = regia_di(bibbia, n(i, "numero"));
    // niente movimento né regole del tipo di video: farebbero giudicare a un'immagine ferma quello che succede dopo
    let arrivo = i["arrivo"].as_str();
    let campi: &[&str] = if arrivo.is_some() { &["fine"] } else { &["inizio", "piano"] };
    let richiesta: serde_json::Map<String, Value> = campi.iter().filter(|c| vero(&regia[**c])).map(|c| (c.to_string(), regia[*c].clone())).collect();
    let sistema = istruzioni::completa("controllo_tavole");
    let prompt = match arrivo {
        Some(a) => a.to_string(),
        None if vero(&i["primo_fotogramma"]) => st(i, "primo_fotogramma"),
        None => st(i, "prompt"),
    };
    let mut messaggio = format!("RICHIESTA DEL REGISTA:\n{}\n\nPROMPT DELLA TAVOLA:\n{prompt}", json_testo(&richiesta.into()));
    if !segnalati.is_empty() {
        messaggio += &format!("\n\nDIFETTI DEI TENTATIVI PRECEDENTI, che questa tavola doveva risolvere:\n- {}", segnalati.join("\n- "));
    }
    let tmp = Provvisoria::nuova(&std::env::temp_dir(), "troupe-")?;
    let piccola = tmp.0.join("tavola.jpg"); // le tavole pesano diversi MB: agli agenti basta una copia ridotta
    ffmpeg(["-i".as_ref(), tavola.as_os_str(), "-vf".as_ref(), "scale=-2:1024".as_ref(), piccola.as_os_str()])?;
    let mut esito = chiedi_json(&(sistema + &lingue::regola(&bibbia["impostazioni"])), &messaggio, &[piccola])?;
    // una bocciatura senza un difetto non dice cosa correggere: vale come approvata
    if !vero(&esito["ok"]) && problemi(&esito).trim().is_empty() {
        esito["ok"] = true.into();
    }
    Ok(esito)
}

// --- Quanto costa -----------------------------------------------------------------------------------------

pub fn stima_budget(bibbia: &Value, numeri: &[i64]) -> Value {
    let inquadrature = scelte(bibbia, numeri);
    let secondi: i64 = inquadrature.iter().map(|i| n(i, "durata_secondi")).sum();
    let al_secondo = Some(crediti_per_secondo()).filter(|c| *c > 0.0);
    let crediti = al_secondo.map(|c| c * secondi as f64);
    json!({"clip": inquadrature.len(), "secondi": secondi, "crediti": crediti, "crediti_max": crediti.filter(|c| *c > 0.0).map(|c| c * (1 + ritentativi()) as f64),
           "ritentativi": ritentativi(), "crediti_per_secondo": al_secondo})
}

/// Come stima_budget, ma chiede al motore il costo di ogni clip (l'abbonamento Higgsfield lo sa dire).
pub fn stima_esatta(bibbia: &Value, numeri: &[i64]) -> Value {
    let mut base = stima_budget(bibbia, numeri);
    let (formato, modello, labiale, a_parte) = (formato_di(bibbia), modello_video(), modello_labiale(), audio_a_parte());
    let costi: Option<Vec<f64>> = scelte(bibbia, numeri)
        .iter()
        .filter(|_| !modello.is_empty())
        .map(|i| {
            let parla = a_parte && !labiale.is_empty() && battuta_di(regia_di(bibbia, n(i, "numero"))).is_some();
            motore().stima_crediti(if parla { &labiale } else { &modello }, &formato, n(i, "durata_secondi"))
        })
        .collect();
    let costi = costi.filter(|c| !c.is_empty());
    base["esatta"] = costi.is_some().into();
    if let Some(c) = costi {
        let crediti = arrotonda(c.iter().sum(), 2);
        base["crediti"] = crediti.into();
        base["crediti_max"] = arrotonda(crediti * (1 + ritentativi()) as f64, 2).into();
    }
    base["saldo"] = motore().stato()["saldo"].take();
    base
}

// --- Audio a parte: voci e suoni generati da soli, mixati al montaggio ------------------------------------------

pub fn audio_a_parte() -> bool {
    vuole_audio_a_parte() && (audio::attivo("voci") || audio::attivo("suoni"))
}

/// Se la clip va girata muta. Senza chi fa le voci, una clip parlata tiene l'audio del modello: muta perderebbe la battuta.
fn suono_a_parte(bibbia: &Value, cartella: &Path, numero: i64) -> bool {
    if !vuole_audio_a_parte() {
        return false;
    }
    if battuta_di(regia_di(bibbia, numero)).is_some() {
        return audio::attivo("voci") || registrata(cartella, numero).exists();
    }
    audio::attivo("suoni")
}

/// La battuta recitata da una persona vera e caricata per questa inquadratura: vince sempre su quella generata.
pub fn registrata(cartella: &Path, numero: i64) -> PathBuf {
    cartella.join(format!("registrata_{numero:02}.mp3"))
}

pub const NARRATORE: &str = "Voce narrante";

/// «Iside: «Ottimo...»» → ("Iside", "Ottimo..."). Senza nome davanti è la voce narrante.
pub fn battuta_di(regia: &Value) -> Option<(String, String)> {
    let battuta = st(regia, "battuta");
    let (chi, testo) = chi_e_cosa(battuta.trim());
    let testo = testo.trim_matches([' ', '\n', '\t', '«', '»', '"', '“', '”', '\'']);
    let chi = chi.trim();
    (!testo.is_empty()).then(|| (if chi.is_empty() { NARRATORE } else { chi }.into(), testo.into()))
}

pub fn personaggi_che_parlano(bibbia: &Value) -> Vec<String> {
    let mut nomi = nomi_di(bibbia, "casting");
    if dentro(bibbia, "regia", "inquadrature").iter().filter_map(battuta_di).any(|b| b.0 == NARRATORE) {
        nomi.push(NARRATORE.into());
    }
    nomi
}

/// La voce del personaggio: per nome intero o per il primo nome («Fèixū (Fei)» risponde anche a «Fèixū»).
fn voce_di(bibbia: &Value, chi: &str) -> Option<String> {
    let voci = bibbia["voci"].as_object()?;
    let trovata = voci.get(chi).filter(|v| vero(v)).or_else(|| voci.iter().find(|(x, _)| primo_nome(x) == primo_nome(chi)).map(|x| x.1))?;
    trovata.as_str().filter(|v| !v.is_empty()).map(String::from)
}

/// Il casting delle voci: ogni personaggio che parla ha una voce fissa per tutto il film. Le scelte del cliente restano,
/// finché la voce esiste: cambiando servizio, chi aveva una voce dell'altro ne riceve una nuova.
fn assegna_voci(bibbia: &mut Value) -> R<()> {
    let parlano = personaggi_che_parlano(bibbia);
    if parlano.is_empty() {
        return Ok(());
    }
    let voci = audio::voci()?;
    let c_e = |v: &str| voci.iter().find(|x| x["id"] == v);
    let mancanti: Vec<String> = parlano.into_iter().filter(|p| voce_di(bibbia, p).is_none_or(|v| c_e(&v).is_none())).collect();
    if voci.is_empty() || mancanti.is_empty() {
        return Ok(());
    }
    let scheda = |nome: &str| dentro(bibbia, "casting", "personaggi").iter().find(|p| p["nome"] == nome).map_or("narratore del film".into(), |p| st(p, "scheda_visiva_en"));
    let schede: serde_json::Map<String, Value> = mancanti.iter().map(|x| (x.clone(), scheda(x).into())).collect();
    let elenco: Vec<Value> = voci.iter().map(|v| json!({"id": v["id"], "nome": v["nome"]})).collect();
    let messaggio = format!("PERSONAGGI:\n{}\n\nVOCI DISPONIBILI:\n{}", Value::Object(schede), Value::Array(elenco));
    let risposta = chiedi_json(&istruzioni::completa("voci"), &messaggio, &[])?;
    for nome in mancanti {
        let id = s(&risposta["voci"], &nome);
        if let Some(v) = c_e(id) {
            assicura(bibbia, "voci", json!({}))[&nome] = id.into();
            log(format!("🎙️  Voce di {nome}: {}", s(v, "nome")));
        }
    }
    Ok(())
}

/// Cosa si sente, senza voci: dal prompt engineer, oppure dalla parte «Audio:» del prompt.
fn suono_di(i: &Value) -> String {
    if vero(&i["suono"]) {
        return st(i, "suono");
    }
    let audio = s(i, "prompt").split_once("Audio:").map_or("", |x| x.1);
    let frasi: Vec<&str> = audio.split(['.', ';']).map(str::trim).filter(|f| !f.is_empty() && !rx!("(?i)speak|voice|dialogue|music|subtitle|«").is_match(f)).collect();
    if frasi.is_empty() { "subtle room tone and ambient sound".into() } else { frasi.join(", ") }
}

fn labiale(cartella: &Path, numero: i64) -> PathBuf {
    cartella.join(format!("labiale_{numero:02}.wav"))
}

/// La clip ha seguito questa voce: rifarla la scollerebbe dalla bocca.
fn girata_col_labiale(cartella: &Path, numero: i64) -> bool {
    match (quando(&cartella.join(nome_clip(numero))), quando(&labiale(cartella, numero))) {
        (Some(clip), Some(voce)) => voce <= clip,
        _ => false,
    }
}

/// Voce (se c'è una battuta) e suoni d'ambiente per ogni inquadratura. Restituisce quante inquadrature hanno tutto.
pub fn genera_audio(bibbia: &mut Value, cartella: &Path, numeri: &[i64]) -> R<usize> {
    if audio::attivo("voci") {
        assegna_voci(bibbia)?;
        salva(bibbia, cartella)?;
    }
    let da_fare = scelte(bibbia, numeri);
    let ((v, vm), (x, xm)) = (audio::firma("voci"), audio::firma("suoni"));
    let pezzi: Vec<Pezzo> = da_fare.iter().map(|i| (format!("Audio {}", n(i, "numero")), format!("audio|{v}:{vm}|{x}:{xm}"))).collect();
    let mut fatti = 0;
    for (quale, i) in da_fare.iter().enumerate() {
        fermate::controlla()?;
        tempi::segna(quale + 1, &pezzi);
        let numero = n(i, "numero");
        tempi::fa(format!("Faccio i suoni dell'inquadratura {numero}"));
        log(format!("🔊 Audio #{numero}..."));
        if !suono_a_parte(bibbia, cartella, numero) {
            log("   ℹ️  Resta l'audio della clip");
            fatti += 1;
            continue;
        }
        let suono = cartella.join(format!("suono_{numero:02}.mp3"));
        let mut completa = !audio::attivo("suoni") || audio::genera(&Cosa::Suono { testo: &suono_di(i), durata: decimale(&i["durata_secondi"]) }, &suono)?;
        if registrata(cartella, numero).exists() {
            log("   🎙️  La voce è quella che hai registrato tu");
        } else if girata_col_labiale(cartella, numero) {
            log("   👄 La voce resta quella del labiale: per cambiarla si rigira la clip");
        } else if let Some((chi, testo)) = battuta_di(regia_di(bibbia, numero)) {
            completa &= genera_battuta(bibbia, &chi, &testo, &voce_generata(cartella, numero), codice_film(bibbia))?;
        }
        if completa {
            log(format!("   ✅ audio #{numero}"));
            fatti += 1;
        } else {
            log(format!("   ❌ Audio #{numero} non arrivato"));
            tempi::fallito();
        }
    }
    Ok(fatti)
}

fn voce_generata(cartella: &Path, numero: i64) -> PathBuf {
    cartella.join(format!("voce_{numero:02}.mp3"))
}

fn voce_doppiata(cartella: &Path, lingua: &str, numero: i64) -> PathBuf {
    cartella.join(format!("voce_{lingua}_{numero:02}.mp3"))
}

pub fn codice_film(bibbia: &Value) -> &'static str {
    Some(audio::codice_lingua(&lingua_film(bibbia))).filter(|c| !c.is_empty()).unwrap_or("it")
}

fn genera_battuta(bibbia: &Value, chi: &str, testo: &str, file: &Path, lingua: &str) -> R<bool> {
    let Some(voce) = voce_di(bibbia, chi) else {
        log(format!("   ⚠️  {chi} non ha una voce: scegline una nel cast"));
        return Ok(false);
    };
    fermate::controlla()?;
    log(format!("   🎙️  {chi}: «{testo}»"));
    tempi::fa(format!("Registro la voce di {chi}"));
    audio::genera(&Cosa::Voce { testo, voce: &voce, lingua }, file)
}

fn ffprobe(argomenti: &[&str], file: &Path) -> String {
    let mut c = comando("ffprobe");
    c.args(["-v", "error"]).args(argomenti).args(["-of", "csv=p=0"]).arg(file);
    esegui(c, None, None).map(|u| u.testo.trim().to_string()).unwrap_or_default()
}

pub fn durata_file(file: &Path) -> f64 {
    ffprobe(&["-show_entries", "format=duration"], file).parse().unwrap_or(0.0)
}

fn ha_audio(file: &Path) -> bool {
    !ffprobe(&["-select_streams", "a", "-show_entries", "stream=index"], file).is_empty()
}

/// La battuta parte dopo mezzo secondo, o prima se no non ci sta.
fn attacco_voce(durata: f64, voce: f64) -> f64 {
    (durata - voce - 0.2).clamp(0.0, 0.5)
}

fn t(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Gli argomenti di ffmpeg scritti in fila; quelli con gli spazi sono i file.
fn fila(argomenti: &str) -> impl Iterator<Item = String> + '_ {
    argomenti.split(' ').map(String::from)
}

/// La voce già al suo posto nel tempo della clip: il modello muove la bocca proprio lì, e il mix la mette uguale.
fn voce_per_labiale(voce: &Path, durata: f64, uscita: &Path) -> R<()> {
    let ritardo = (attacco_voce(durata, durata_file(voce)) * 1000.0) as i64;
    let resto = format!("-af adelay={ritardo}:all=1,apad -t {durata:.3} -ar 48000 -ac 1");
    ffmpeg(["-i".into(), t(voce)].into_iter().chain(fila(&resto)).chain([t(uscita)]))
}

const VELOCITA_MASSIMA: f64 = 1.35; // oltre, una voce accelerata si riconosce

struct VoceNelTempo {
    file: PathBuf,
    ritardo: f64,
    velocita: f64,
    /// Da quando a quando si parla.
    parla: (f64, f64),
}

fn numero_clip(clip: &Path) -> i64 {
    radice(clip).rsplit('_').next().and_then(|x| x.parse().ok()).unwrap_or(0)
}

/// Quale voce va su questa clip, quando e a che velocità.
fn voce_nel_tempo(clip: &Path, durata: f64, lingua: &str) -> Option<VoceNelTempo> {
    let (numero, cartella) = (numero_clip(clip), clip.parent()?);
    let (mia, labiale) = (registrata(cartella, numero), labiale(cartella, numero));
    let file = if !lingua.is_empty() { voce_doppiata(cartella, lingua, numero) } else if mia.exists() { mia.clone() } else { voce_generata(cartella, numero) };
    // girata col labiale: la voce è quella già messa a tempo che il modello ha seguito, a meno di una registrazione arrivata dopo
    let a_tempo = lingua.is_empty() && girata_col_labiale(cartella, numero) && quando(&mia).is_none_or(|m| Some(m) <= quando(&labiale));
    if !file.exists() {
        return a_tempo.then_some(VoceNelTempo { file: labiale, ritardo: 0.0, velocita: 1.0, parla: (0.0, durata) });
    }
    let lunga = durata_file(&file);
    let velocita = if a_tempo { 1.0 } else { (lunga / (durata - 0.1).max(0.1)).clamp(1.0, VELOCITA_MASSIMA) }; // se non ci sta, si affretta un po'
    let attacco = attacco_voce(durata, lunga / velocita);
    let parla = (attacco, durata.min(attacco + lunga / velocita));
    Some(VoceNelTempo { file: if a_tempo { labiale } else { file }, ritardo: if a_tempo { 0.0 } else { attacco }, velocita, parla })
}

/// La clip con il suo audio finale: suoni d'ambiente sotto, voce sopra. Senza file a parte resta l'audio del modello.
fn mixa(clip: &Path, uscita: &Path, durata: f64, voce: Option<&VoceNelTempo>) -> R<()> {
    let suono = con_nome(clip, &format!("suono_{}.mp3", radice(clip).rsplit('_').next().unwrap_or("")));
    let (mut ingressi, mut rami, mut etichette) = (vec!["-i".to_string(), t(clip)], vec![], String::new());
    if suono.exists() {
        ingressi.extend(["-i".into(), t(&suono)]);
        // i generatori danno volumi molto diversi: ambiente sempre allo stesso livello, sotto la voce
        rami.push("[1:a]loudnorm=I=-27:TP=-3,aresample=48000[s]".to_string());
        etichette += "[s]";
    }
    if let Some(v) = voce {
        ingressi.extend(["-i".into(), t(&v.file)]);
        rami.push(format!("[{}:a]atempo={:.3},loudnorm=I=-16:TP=-1.5,aresample=48000,adelay={}:all=1[v]", ingressi.len() / 2 - 1, v.velocita, (v.ritardo * 1000.0) as i64));
        etichette += "[v]";
    }
    if rami.is_empty() && ha_audio(clip) {
        rami.push("[0:a]anull[m]".into());
        etichette += "[m]";
    }
    if rami.is_empty() {
        // muta e senza suoni: una traccia di silenzio, se no il montaggio non unisce le clip
        ingressi.extend(fila(&format!("-f lavfi -t {durata:.3} -i anullsrc=r=48000:cl=stereo -map 0:v -map 1:a")));
    } else {
        let grafo = format!("{};{etichette}amix=inputs={}:normalize=0,apad,atrim=0:{durata:.3}[a]", rami.join(";"), rami.len());
        ingressi.extend(["-filter_complex".into(), grafo]);
        ingressi.extend(fila("-map 0:v -map [a]"));
    }
    let resto = format!("-c:v libx264 -pix_fmt yuv420p -r 24 -c:a aac -ar 48000 -ac 2 -t {durata:.3}");
    ffmpeg(ingressi.into_iter().chain(fila(&resto)).chain([t(uscita)]))
}

// --- Musica: un brano solo sotto tutto il film ---------------------------------------------------------------------

/// L'ambiente sta a -27, le voci a -16.
pub const VOLUMI: [(&str, i32); 3] = [("bassa", -30), ("media", -25), ("alta", -20)];
const SOTTO_LE_VOCI: f64 = 0.35; // quanto resta della musica mentre qualcuno parla

/// La musica sotto il film: si abbassa mezzo secondo prima di una battuta, risale dopo, e sfuma alla fine.
fn stendi_musica(film: &Path, musica: &Path, uscita: &Path, parlato: &[(f64, f64)], volume: &str) -> R<()> {
    let durata = durata_file(film);
    let rampe: Vec<String> = parlato.iter().map(|(a, b)| format!("clip(min((t-{:.2})/0.4,({:.2}-t)/0.6),0,1)", a - 0.4, b + 0.6)).collect();
    let guadagno = if rampe.is_empty() { "1".into() } else { format!("1-{:.2}*min(1,{})", 1.0 - SOTTO_LE_VOCI, rampe.join("+")) };
    let livello = VOLUMI.iter().find(|v| v.0 == volume).map_or(-25, |v| v.1);
    let grafo = format!(
        "[1:a]loudnorm=I={livello}:TP=-3,aresample=48000,volume=eval=frame:volume='{guadagno}',\
         afade=t=in:d=0.5,afade=t=out:st={:.2}:d=2[m];[0:a][m]amix=inputs=2:normalize=0:duration=first,alimiter=limit=0.95:level=false[a]",
        (durata - 2.0).max(0.0)
    );
    let ingressi = ["-i".into(), t(film), "-stream_loop".into(), "-1".into(), "-i".into(), t(musica), "-filter_complex".into(), grafo];
    let resto = format!("-map 0:v -map [a] -c:v copy -c:a aac -ar 48000 -ac 2 -t {durata:.3} -movflags +faststart");
    ffmpeg(ingressi.into_iter().chain(fila(&resto)).chain([t(uscita)]))
}

/// Un brano lungo quanto il film. La troupe traduce la storia, e la richiesta del cliente, in parole da compositore.
pub fn genera_musica(bibbia: &mut Value, cartella: &Path, richiesta: &str) -> R<bool> {
    let br = &bibbia["brief"];
    let scene: Vec<&Value> = dentro(bibbia, "sceneggiatura", "scene").iter().map(|x| &x["cosa_succede"]).collect();
    let storia = json!({"titolo": br["titolo"], "logline": br["logline"], "tipo_video": br["tipo_video"], "stile": br["stile"], "tono": br["tono"], "scene": scene});
    log("🎼 Penso alla musica...");
    let (chi, quale) = audio::firma("musica");
    tempi::segna(1, &[("Musica".into(), format!("musica|{chi}|{quale}"))]);
    tempi::fa("Penso a che musica ci sta bene");
    let richiesta = richiesta.trim();
    let messaggio = format!("FILM:\n{storia}\n\nRICHIESTA DEL CLIENTE: {}", if richiesta.is_empty() { "nessuna, decidi tu" } else { richiesta });
    let prompt = st(&chiedi_json(&istruzioni::completa("musica"), &messaggio, &[])?, "musica").trim().to_string();
    if prompt.is_empty() {
        return detto("la troupe non ha descritto nessuna musica: riprova");
    }
    log(format!("   🎵 {prompt}"));
    tempi::fa("Compongo la musica");
    let durata = dentro(bibbia, "prompt", "inquadrature").iter().map(|i| decimale(&i["durata_secondi"])).sum();
    if !audio::genera(&Cosa::Musica { testo: &prompt, durata }, &cartella.join("musica.mp3"))? {
        return Ok(false);
    }
    let musica = assicura(bibbia, "musica", json!({}));
    assicura(musica, "volume", "media".into());
    musica["richiesta"] = richiesta.into();
    musica["prompt"] = prompt.into();
    musica["caricata"] = "".into();
    salva(bibbia, cartella)?;
    Ok(true)
}

// --- Doppiaggio: lo stesso film in un'altra lingua, rifacendo solo le voci -------------------------------------------

/// Numero dell'inquadratura, chi parla e cosa dice, nell'ordine del film.
pub fn battute_film(bibbia: &Value) -> Vec<(i64, String, String)> {
    let numeri = dentro(bibbia, "prompt", "inquadrature").iter().map(|i| n(i, "numero"));
    numeri.filter_map(|x| battuta_di(regia_di(bibbia, x)).map(|(chi, testo)| (x, chi, testo))).collect()
}

pub fn doppiaggio_vecchio(bibbia: &Value, lingua: &str) -> bool {
    let fatte = &bibbia["doppiaggi"][lingua]["battute"];
    let adesso = battute_film(bibbia);
    fatte.as_object().map_or(0, |o| o.len()) != adesso.len() || adesso.iter().any(|(x, _, testo)| fatte[x.to_string()]["originale"] != testo.as_str())
}

/// Traduce le battute, le fa dire alle stesse voci e monta film_<lingua>.mp4. Restituisce quante battute sono arrivate.
pub fn doppia(bibbia: &mut Value, cartella: &Path, lingua: &str) -> R<usize> {
    let battute = battute_film(bibbia);
    assegna_voci(bibbia)?;
    let prima = bibbia["doppiaggi"][lingua]["battute"].clone();
    let invariata = |(x, chi, testo): &&(i64, String, String)| {
        let b = &prima[x.to_string()];
        b["originale"] == testo.as_str() && b["voce"].as_str() == voce_di(bibbia, chi).as_deref() && voce_doppiata(cartella, lingua, *x).exists()
    };
    // dopo un ritocco si rifanno solo le battute cambiate; se non è cambiato niente, chi preme Rifai le vuole tutte nuove
    let mut da_fare: Vec<_> = battute.iter().filter(|b| !invariata(b)).collect();
    if da_fare.is_empty() {
        da_fare = battute.iter().collect();
    }
    let nome = audio::lingua(lingua).unwrap_or(lingua);
    log(format!("🌍 Traduco {} battute in {nome}...", da_fare.len()));
    tempi::fa(format!("Traduco le battute in {nome}"));
    let (chi_voci, quale) = audio::firma("voci");
    let pezzi: Vec<Pezzo> = da_fare.iter().map(|b| (format!("Battuta {}", b.0), format!("battuta|{chi_voci}|{quale}"))).collect();
    let elenco: Vec<Value> = da_fare
        .iter()
        .map(|(x, chi, testo)| json!({"numero": x, "personaggio": chi, "testo": testo, "secondi": inquadratura(bibbia, "prompt", *x)["durata_secondi"]}))
        .collect();
    let sistema = format!("Lingua del doppiaggio: {nome}.\n{}", istruzioni::completa("doppiaggio"));
    let risposta = chiedi_json(&sistema, &json!({"film": bibbia["brief"]["logline"], "battute": elenco}).to_string(), &[])?;
    let tradotta = |x: i64| {
        let b = lista(&risposta, "battute").iter().rfind(|b| n(b, "numero") == x)?;
        Some(st(b, "testo").trim_matches([' ', '\n', '«', '»', '"', '“', '”']).to_string()).filter(|t| !t.is_empty())
    };
    let mut fatte = json!({});
    for b in battute.iter().filter(|b| !da_fare.contains(b)) {
        fatte[b.0.to_string()] = prima[b.0.to_string()].clone();
    }
    let mut buone = battute.len() - da_fare.len();
    let mut fermato = false;
    for (quale, (x, chi, originale)) in da_fare.iter().enumerate() {
        tempi::segna(quale + 1, &pezzi);
        let Some(testo) = tradotta(*x) else {
            log(format!("   ❌ La battuta #{x} non è stata tradotta"));
            tempi::fallito();
            continue;
        };
        match genera_battuta(bibbia, chi, &testo, &voce_doppiata(cartella, lingua, *x), lingua) {
            Err(Errore::Fermato) => {
                fermato = true;
                break;
            }
            Ok(true) => {
                fatte[x.to_string()] = json!({"originale": originale, "testo": testo, "voce": voce_di(bibbia, chi)});
                buone += 1;
            }
            altro => {
                altro?;
                log(format!("   ❌ Battuta #{x} non arrivata"));
                tempi::fallito();
            }
        }
    }
    assicura(bibbia, "doppiaggi", json!({}))[lingua] = json!({"battute": fatte}); // le riuscite restano: ripremendo si rifanno solo le altre
    salva(bibbia, cartella)?;
    if fermato {
        return Err(Errore::Fermato);
    }
    fermate::controlla()?;
    if buone == battute.len() {
        monta(bibbia, cartella, lingua)?;
    }
    Ok(buone)
}

// --- Clip --------------------------------------------------------------------------------------------------------------

const LIMITE_PROMPT: usize = 1500; // Kling taglia oltre i 2500 caratteri: teniamo margine

/// Dove deve arrivare la clip: sulla sua vignetta di fine; senza, sull'inizio di quella dopo se la scena è la stessa.
fn arrivo_clip(bibbia: &Value, cartella: &Path, numero: i64) -> Option<PathBuf> {
    let nome = nome_fine(numero);
    let sua = cartella.join(&nome);
    if parti_da_storyboard() && sua.exists() && !superati(bibbia, cartella).contains(&nome) {
        return Some(sua);
    }
    tavola_dopo(bibbia, cartella, numero)
}

/// Il modello video sa finire su un'immagine data?
pub fn video_arriva() -> bool {
    info_modello_video().is_some_and(|i| vero(&i["fine"]))
}

/// Se l'inquadratura dopo è nella stessa scena, la clip finisce sulla sua tavola: niente salti tra una e l'altra.
fn tavola_dopo(bibbia: &Value, cartella: &Path, numero: i64) -> Option<PathBuf> {
    // l'ordine è questo: una aggiunta dopo ha un numero più alto
    let numeri: Vec<i64> = dentro(bibbia, "prompt", "inquadrature").iter().map(|i| n(i, "numero")).collect();
    let seguente = *numeri.get(numeri.iter().position(|x| *x == numero)? + 1)?;
    let (dopo, adesso) = (regia_di(bibbia, seguente), regia_di(bibbia, numero));
    let file = cartella.join(nome_tavola(seguente));
    let legate = parti_da_storyboard() && dopo.is_object() && adesso.is_object() && dopo["scena"] == adesso["scena"] && file.exists();
    (legate && !superati(bibbia, cartella).contains(&nome_tavola(seguente))).then_some(file)
}

/// Un prompt troppo lungo viene tagliato dal modello video, e la fine (battuta, audio) si perde.
fn accorcia_prompt(prompt: String, da_tavola: bool) -> R<String> {
    let lungo = prompt.chars().count();
    if lungo <= LIMITE_PROMPT {
        return Ok(prompt);
    }
    log(format!("   ✂️  Prompt di {lungo} caratteri: lo accorcio, se no il modello ne taglia la fine"));
    let aspetto = if da_tavola {
        "La clip parte da un'immagine che mostra già aspetto dei personaggi, costumi e luogo: togli quelle descrizioni"
    } else {
        "Riassumi l'aspetto di personaggi e luogo in poche parole"
    };
    let sistema = format!(
        "Riduci questo prompt video sotto i {} caratteri, in inglese. {aspetto} e tieni intere azione, recitazione, battuta tra virgolette con la lingua, \
         audio e movimento di camera. Niente nomi propri. Rispondi SOLO con JSON: {{\"prompt\": \"\"}}",
        LIMITE_PROMPT - 300
    );
    let corto = st(&chiedi_json(&sistema, &prompt, &[])?, "prompt");
    let buono = !corto.is_empty() && corto.chars().count() <= LIMITE_PROMPT;
    Ok(if buono { corto } else { taglia(&prompt, LIMITE_PROMPT).into() })
}

/// Guarda alcuni fotogrammi della clip e dice se è da rifare, proponendo un prompt corretto.
fn controllo_qualita(clip: &Path, prompt: &str, bibbia: &Value) -> R<Value> {
    let messaggio = format!("PROMPT USATO:\n{prompt}\n\nSCHEDE PERSONAGGI:\n{}", json_testo(&bibbia["casting"]["personaggi"]));
    let tmp = Provvisoria::nuova(&std::env::temp_dir(), "troupe-")?;
    ffmpeg(["-i".into(), t(clip)].into_iter().chain(fila("-vf fps=1/2,scale=768:-2 -frames:v 4")).chain([t(&tmp.0.join("f_%d.jpg"))]))?;
    let fotogrammi: Vec<PathBuf> = nomi(&tmp.0).iter().map(|x| tmp.0.join(x)).collect();
    if fotogrammi.is_empty() {
        return Ok(json!({"ok": true, "problemi": ["nessun fotogramma estratto, controllo saltato"]}));
    }
    chiedi_json(&(istruzioni::completa("controllo_clip") + &lingue::regola(&bibbia["impostazioni"])), &messaggio, &fotogrammi)
}

/// Per girare col labiale serve la voce prima della clip: la registriamo e la mettiamo a tempo.
fn prepara_labiale(bibbia: &mut Value, cartella: &Path, i: &Value) -> R<Option<PathBuf>> {
    let numero = n(i, "numero");
    let mut voce = registrata(cartella, numero);
    if voce.exists() {
        log("   🎙️  Uso la voce che hai registrato tu, per il labiale");
    } else {
        assegna_voci(bibbia)?;
        voce = voce_generata(cartella, numero);
        let (chi, testo) = battuta_di(regia_di(bibbia, numero)).unwrap_or_default();
        if !genera_battuta(bibbia, &chi, &testo, &voce, codice_film(bibbia))? {
            log("   ⚠️  Voce non arrivata: giro senza labiale");
            return Ok(None);
        }
    }
    let uscita = labiale(cartella, numero);
    voce_per_labiale(&voce, decimale(&i["durata_secondi"]), &uscita)?;
    Ok(Some(uscita))
}

/// Gira le clip; restituisce quante sono arrivate davvero.
pub fn genera_video(bibbia: &mut Value, cartella: &Path, numeri: &[i64]) -> R<usize> {
    let (motore, scelto, labiale, volte) = (motore(), modello_video(), modello_labiale(), 1 + ritentativi());
    let (inquadrature, formato, qualita) = (scelte(bibbia, numeri), formato_di(bibbia), env_o("TROUPE_QUALITA_VIDEO", "pro"));
    let qc_attivo = ha_ffmpeg();
    if !qc_attivo {
        log("ℹ️  Senza ffmpeg salto il controllo qualità: installalo per averlo.");
    }
    let mut rapporto = leggi_rapporto(cartella, Pezzetto::Clip(0));
    let pezzi: Vec<Pezzo> = inquadrature
        .iter()
        .map(|i| (format!("Clip {}", n(i, "numero")), format!("clip|{}|{scelto}|{qualita}|{}|{}s", motore.id(), env("TROUPE_LOCALE_RISOLUZIONE"), parola(&i["durata_secondi"]))))
        .collect();
    let mut riuscite = vec![];
    for (quale, i) in inquadrature.iter().enumerate() {
        fermate::controlla()?;
        tempi::segna(quale + 1, &pezzi);
        let numero = n(i, "numero");
        let (file, tavola) = (cartella.join(nome_clip(numero)), cartella.join(nome_tavola(numero)));
        let da_tavola = parti_da_storyboard() && tavola.exists();
        let arrivo = if da_tavola { arrivo_clip(bibbia, cartella, numero) } else { None };
        if arrivo.is_some() && !video_arriva() {
            log("   ℹ️  Questo modello video parte dalla prima vignetta, ma non sa arrivare all'ultima: segue solo le parole");
        }
        let mut prompt = accorcia_prompt(st(i, "prompt"), da_tavola)?;
        let muto = suono_a_parte(bibbia, cartella, numero);
        let parla = muto && motore.audio() && !labiale.is_empty() && battuta_di(regia_di(bibbia, numero)).is_some();
        let voce = if parla { prepara_labiale(bibbia, cartella, i)? } else { None };
        let che = Pezzetto::Clip(numero);
        let mut bocciati = false;
        for tentativo in 0..volte {
            let quale = tentativo as i64 + 1;
            fermate::controlla()?;
            tempi::fa(if tentativo > 0 { format!("Rigiro la clip {numero}, tentativo {} di {volte}", tentativo + 1) } else { format!("Giro la clip {numero}") });
            log(format!("🎥 Inquadratura #{numero}{}...", di_nuovo(tentativo)));
            let ripresa = Ripresa {
                modello: if voce.is_some() { &labiale } else { &scelto },
                prompt: &prompt,
                formato: &formato,
                durata: n(i, "durata_secondi"),
                immagine: da_tavola.then(|| tavola.clone()),
                fine: arrivo.clone(),
                riferimenti: foto_di_scena(bibbia, cartella, numero, 4, false).into_iter().map(|f| f.0).collect(),
                muto,
                qualita: qualita.clone(),
                voce: voce.clone(),
            };
            if !motore.genera_video(&ripresa, &file)? {
                log(format!("   ❌ Clip #{numero} non arrivata"));
                tempi::fallito();
                break;
            }
            log(format!("   ✅ {}", nome_file(&file)));
            if !muto {
                // parla la clip: voci e suoni fatti per quella di prima non servono più
                for vecchio in ["suono", "voce"] {
                    via(&cartella.join(format!("{vecchio}_{numero:02}.mp3")));
                }
            }
            if tentativo == 0 {
                riuscite.push(numero);
            }
            conserva(cartella, che, quale, &mut rapporto)?;
            if !qc_attivo {
                break;
            }
            log("   🔍 Controllo qualità...");
            tempi::fa(format!("Controllo la clip {numero}"));
            let esito = match controllo_qualita(&file, &prompt, bibbia) {
                Err(Errore::SenzaVista(e)) => {
                    log(format!("   🙈 {e}: la clip controllala tu"));
                    bocciati = false;
                    break;
                }
                altro => altro?,
            };
            nel_rapporto(&mut rapporto, cartella, che, quale, prompt.clone().into(), &esito)?;
            bocciati = !vero(&esito["ok"]);
            if !bocciati {
                log("   👍 Approvata");
                break;
            }
            log(format!("   👎 {}", problemi(&esito)));
            if tentativo + 1 == volte {
                tempi::bocciato();
            }
            if vero(&esito["prompt_corretto"]) {
                prompt = st(&esito, "prompt_corretto");
            }
        }
        chiudi_tentativi(bibbia, cartella, &mut rapporto, che, bocciati)?;
    }
    if audio_a_parte() && !riuscite.is_empty() {
        genera_audio(bibbia, cartella, &riuscite)?;
    }
    // Si rimonta sempre tutto il film, anche quando si è rifatta una sola inquadratura.
    rimonta(bibbia, cartella)?;
    Ok(riuscite.len())
}

// --- Montaggio ------------------------------------------------------------------------------------------------------------

pub fn clip_girate(bibbia: &Value, cartella: &Path) -> Vec<PathBuf> {
    dentro(bibbia, "prompt", "inquadrature").iter().map(|i| cartella.join(nome_clip(n(i, "numero")))).filter(|c| c.exists()).collect()
}

/// Il film e le sue versioni doppiate, con le voci, i suoni e la musica che ci sono adesso. Non genera niente.
pub fn rimonta(bibbia: &Value, cartella: &Path) -> R<()> {
    monta(bibbia, cartella, "")?;
    for lingua in bibbia["doppiaggi"].as_object().into_iter().flat_map(|o| o.keys()) {
        if cartella.join(format!("film_{lingua}.mp4")).exists() {
            monta(bibbia, cartella, lingua)?;
        }
    }
    Ok(())
}

fn monta(bibbia: &Value, cartella: &Path, lingua: &str) -> R<()> {
    let clip = clip_girate(bibbia, cartella);
    if clip.len() < 2 {
        return Ok(());
    }
    tempi::finisci();
    tempi::fa("Monto il film");
    if !ha_ffmpeg() {
        log("ℹ️  Installa ffmpeg per unire le clip in automatico.");
        return Ok(());
    }
    let finale = cartella.join(if lingua.is_empty() { "film.mp4".into() } else { format!("film_{lingua}.mp4") });
    let musica = cartella.join("musica.mp3");
    let tmp = Provvisoria::nuova(cartella, ".montaggio-")?;
    // Ogni clip col suo audio finale e tutte con gli stessi codec: poi si uniscono.
    let (mut elenco, mut parlato, mut inizio) = (String::new(), vec![], 0.0);
    for c in &clip {
        let durata = durata_file(c);
        let voce = voce_nel_tempo(c, durata, lingua);
        mixa(c, &tmp.0.join(nome_file(c)), durata, voce.as_ref())?;
        elenco += &format!("file '{}'\n", nome_file(c));
        if let Some(v) = &voce {
            parlato.push((inizio + v.parla.0, inizio + v.parla.1));
        } else if battuta_di(regia_di(bibbia, numero_clip(c))).is_some() {
            parlato.push((inizio, inizio + durata)); // parla la clip, non si sa quando
        }
        inizio += durata;
    }
    let (file_elenco, mut unito) = (tmp.0.join("clip.txt"), tmp.0.join("unito.mp4"));
    std::fs::write(&file_elenco, elenco)?;
    ffmpeg(fila("-f concat -safe 0 -i").chain([t(&file_elenco)]).chain(fila("-c copy -movflags +faststart")).chain([t(&unito)]))?;
    if musica.exists() {
        let sotto = tmp.0.join("con_musica.mp4");
        stendi_musica(&unito, &musica, &sotto, &parlato, s(&bibbia["musica"], "volume"))?;
        unito = sotto;
    }
    std::fs::rename(unito, &finale)?;
    log(format!("🎞️  Film montato: {}", finale.display()));
    Ok(())
}

// --- Il film sul disco --------------------------------------------------------------------------------------------------------

/// Copia della bibbia prima di una modifica, in <film>/versioni: serve per annullarla.
pub fn salva_versione(bibbia: &Value, cartella: &Path) -> R<String> {
    let versioni = cartella.join("versioni");
    std::fs::create_dir_all(&versioni)?;
    let nome = format!("{}.json", data_e_ora());
    let mut copia = bibbia.clone();
    togli_campo(&mut copia, "ultima_modifica");
    scrivi_sicuro(&versioni.join(&nome), &json_bello(&copia, 2))?;
    Ok(nome)
}

/// Cosa ha cambiato una modifica: quali parti del lavoro, quali scene e quali battute del copione.
pub fn confronta(prima: &Value, dopo: &Value) -> Value {
    let cambiati: Vec<&str> = AGENTI.iter().filter(|a| prima[a.chiave] != dopo[a.chiave]).map(|a| a.nome).collect();
    let vecchie = dentro(prima, "sceneggiatura", "scene");
    let scene: Vec<&Value> = dentro(dopo, "sceneggiatura", "scene").iter().filter(|x| vecchie.iter().rfind(|v| v["numero"] == x["numero"]) != Some(x)).map(|x| &x["numero"]).collect();
    let (di_prima, di_adesso) = (dentro(prima, "dialoghi", "battute"), dentro(dopo, "dialoghi", "battute"));
    let stessa = |a: &Value, b: &Value| a["personaggio"] == b["personaggio"] && a["battuta"] == b["battuta"];
    let battute: Vec<usize> = di_adesso.iter().enumerate().filter(|(_, b)| !di_prima.iter().any(|v| stessa(v, b))).map(|x| x.0).collect();
    let tolte = di_prima.len().saturating_sub(di_adesso.len()); // una battuta riscritta non è tolta
    let copione = !scene.is_empty() || !battute.is_empty() || tolte > 0;
    json!({"cambiati": cambiati, "scene": scene, "battute": battute, "battute_tolte": tolte, "copione_cambiato": copione})
}

/// Il primo agente che non ha ancora lavorato: niente se il film è completo.
pub fn primo_mancante(bibbia: &Value) -> Option<usize> {
    AGENTI.iter().position(|a| bibbia.get(a.chiave).is_none() && !a.facoltativo)
}

/// Ricorda quando è cambiato il prompt di ogni inquadratura: tavole e clip fatte prima sono superate.
/// La tavola dipende solo dal primo fotogramma; la clip da tutto (e dalla tavola da cui parte).
fn segna_aggiornati(bibbia: &mut Value, vecchia: &Value) {
    for i in dentro_mut(bibbia, "prompt", "inquadrature") {
        let prima = inquadratura(vecchia, "prompt", n(i, "numero"));
        if !vero(prima) {
            continue;
        }
        // gli agenti riscrivono le inquadrature e non sanno di questi campi: si portano avanti
        for campo in ["aggiornato", "aggiornato_tavola", "aggiornato_fine"] {
            if prima.get(campo).is_some() && i.get(campo).is_none() {
                i[campo] = prima[campo].clone();
            }
        }
        let cambiato = |c: &str| prima[c] != i[c];
        let (tavola, fine) = (cambiato("primo_fotogramma"), cambiato("ultimo_fotogramma"));
        let clip = tavola || fine || cambiato("prompt") || cambiato("durata_secondi");
        if fine {
            i["aggiornato_fine"] = ora().into();
        }
        if clip {
            i["aggiornato"] = ora().into();
            if tavola {
                i["aggiornato_tavola"] = i["aggiornato"].clone();
            } else if i.get("aggiornato_tavola").is_none() {
                i["aggiornato_tavola"] = prima.get("aggiornato").cloned().unwrap_or(0.into());
            }
        }
    }
}

/// Tavole e clip più vecchie dell'ultimo cambio del loro prompt.
pub fn superati(bibbia: &Value, cartella: &Path) -> Vec<String> {
    let mut vecchi = vec![];
    for i in dentro(bibbia, "prompt", "inquadrature") {
        let clip = &i["aggiornato"];
        for (nome, cambio) in [(nome_tavola(n(i, "numero")), i.get("aggiornato_tavola").unwrap_or(clip)), (nome_clip(n(i, "numero")), clip)] {
            if vero(cambio) && quando(&cartella.join(&nome)).is_some_and(|q| q < decimale(cambio)) {
                vecchi.push(nome);
            }
        }
        // la fine è il seguito di quell'inizio: se l'inizio è stato rifatto dopo, non è più la stessa ripresa
        let (inizio, fine) = (cartella.join(nome_tavola(n(i, "numero"))), nome_fine(n(i, "numero")));
        if quando(&cartella.join(&fine)).is_some_and(|q| q < decimale(&i["aggiornato_fine"]) || quando(&inizio).is_some_and(|x| q < x)) {
            vecchi.push(fine);
        }
    }
    vecchi
}

pub fn salva(bibbia: &mut Value, cartella: &Path) -> R<()> {
    std::fs::create_dir_all(cartella)?;
    let file = cartella.join("bibbia.json");
    segna_aggiornati(bibbia, &leggi_json(&file).unwrap_or_default());
    scrivi_sicuro(&file, &json_bello(bibbia, 2))?;
    if primo_mancante(bibbia).is_none() {
        std::fs::write(cartella.join("script.md"), script_markdown(bibbia))?;
    }
    Ok(())
}

pub fn nome_cartella(titolo: &str) -> String {
    let n = rx!("[^a-z0-9]+").replace_all(&titolo.to_lowercase(), "-").trim_matches('-').to_string();
    if n.is_empty() { "progetto".into() } else { n }
}

// --- Dal terminale ------------------------------------------------------------------------------------------------------------

fn chiedi_qui(domanda: &str) -> R<String> {
    use std::io::Write;
    print!("{domanda}");
    std::io::stdout().flush()?;
    let mut riga = String::new();
    if std::io::stdin().read_line(&mut riga)? == 0 {
        return Err(Errore::Fermato);
    }
    Ok(riga.trim().into())
}

/// «a» approva il copione, «q» esce; in mezzo si può chiedere una modifica o fare le tavole.
fn ciclo_approvazione(bibbia: &mut Value, cartella: &Path) -> R<bool> {
    let riga = "=".repeat(70);
    loop {
        println!("\n{riga}\n{}\n{riga}\n\n📄 Script salvato in {}", script_markdown(bibbia), cartella.join("script.md").display());
        println!("\n[a] approva e genera   [m] chiedi una modifica   [s] storyboard (immagini di prova)   [q] esci (il progetto resta salvato)");
        match chiedi_qui("> ")?.to_lowercase().as_str() {
            "a" => return Ok(true),
            "q" => return Ok(false),
            "s" => {
                genera_storyboard(bibbia, cartella, &vignette(bibbia, cartella, &[], "", false))?;
                chiedi_qui(&format!("\nGuarda le immagini in {}, poi premi Invio per tornare allo script...", cartella.display()))?;
            }
            "m" => {
                AGENTI.iter().enumerate().for_each(|(n, a)| println!("  {}. {}", n + 1, a.nome));
                match chiedi_qui("A chi la chiedi? (numero) > ")?.parse::<usize>() {
                    Ok(da) if (1..=AGENTI.len()).contains(&da) => {
                        lavora_troupe(bibbia, da - 1, &chiedi_qui("Cosa vuoi cambiare? > ")?, Some(cartella), None, |_, _| Ok(()))?;
                        salva(bibbia, cartella)?;
                    }
                    _ => println!("Numero non valido."),
                }
            }
            _ => {}
        }
    }
}

pub fn terminale(riprendi: Option<PathBuf>, mut prova: bool) -> R<()> {
    if !prova && (!motore().configurato() || modello_video().is_empty()) {
        println!("ℹ️  {} non è pronto (manca il collegamento o il modello video): uso la modalità prova.", motore().nome());
        prova = true;
    }
    let (mut bibbia, cartella) = if let Some(c) = riprendi {
        (leggi_json(&c.join("bibbia.json"))?, c)
    } else {
        let idea = chiedi_qui("💡 Raccontami la tua idea per il video:\n> ")?;
        println!("\n🎩 Il produttore studia l'idea...");
        let mut risposte = vec![];
        for d in domande_produttore(&idea, &NIENTE, &[])? {
            let d = parola(&d);
            let r = chiedi_qui(&format!("\n🎩 Produttore: {d}\n> "))?;
            risposte.push((d, r));
        }
        let brief = brief_produttore(&idea, &risposte, &NIENTE, &[])?;
        let cartella = output().join(nome_cartella(s(&brief, "titolo")));
        let mut bibbia = json!({"idea": idea, "brief": brief});
        println!("\n👥 La troupe si mette al lavoro:");
        lavora_troupe(&mut bibbia, 0, "", None, None, |_, _| Ok(()))?;
        salva(&mut bibbia, &cartella)?;
        (bibbia, cartella)
    };
    if !ciclo_approvazione(&mut bibbia, &cartella)? {
        return Ok(());
    }
    if prova {
        println!("\n🧪 Modalità prova: nessuna chiamata a {}, nessun credito consumato.", motore().nome());
        for i in dentro(&bibbia, "prompt", "inquadrature") {
            println!("\n#{} ({}s, {})\n{}", parola(&i["numero"]), parola(&i["durata_secondi"]), formato_di(&bibbia), s(i, "prompt"));
        }
        return Ok(());
    }
    let b = stima_budget(&bibbia, &[]);
    println!("\n💰 Budget: {} clip, {} secondi di video.", b["clip"], b["secondi"]);
    match b["crediti"].as_f64() {
        Some(c) => println!("   Stima: ~{c:.0} crediti, fino a ~{:.0} se il controllo qualità rigenera tutto.", decimale(&b["crediti_max"])),
        None => println!("   (Imposta TROUPE_CREDITI_PER_SECONDO nel .env per avere una stima dei crediti.)"),
    }
    if chiedi_qui("Procedo con la generazione? [s/n] > ")?.to_lowercase() == "s" {
        genera_video(&mut bibbia, &cartella, &[])?;
    } else {
        println!("Generazione annullata: il progetto resta salvato, puoi riprenderlo con --riprendi.");
    }
    Ok(())
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn legge_il_json_dei_modelli() {
        let v = estrai_json("<think>{no}</think>Ecco:\n```json\n{\"a\": \"riga\nsotto \\\"x\\\"\"}\n```").unwrap();
        assert_eq!(v["a"], "riga\nsotto \"x\"");
        assert_eq!(estrai_json("{\"a\": 1} e un commento").unwrap()["a"], 1);
        assert!(estrai_json("niente").is_err());
        assert!(estrai_json("[1]").is_err());
    }

    #[test]
    fn nomi_e_battute() {
        assert_eq!(cambia_parola("Iside's hand, ISIDE and Isidea", "Iside", "the elf").unwrap(), "the elf's hand, the elf and Isidea");
        assert_eq!(cambia_parola("l'Iside", "Iside", "x"), None);
        assert_eq!(battuta_di(&json!({"battuta": "Iside: «Ottimo...»"})), Some(("Iside".into(), "Ottimo...".into())));
        assert_eq!(battuta_di(&json!({"battuta": "«C'era una volta»"})), Some((NARRATORE.into(), "C'era una volta".into())));
        assert_eq!(battuta_di(&json!({"battuta": ""})), None);
        assert_eq!((secondi_per_battuta("Iside: uno due tre"), secondi_per_battuta("")), (3, 0));
        assert_eq!(primo_nome("Fèixū (Fei)"), "fèixū");
    }

    #[test]
    fn i_nomi_spariscono_dai_prompt_ma_non_dalle_battute() {
        let mut b = json!({"casting": {"personaggi": [{"nome": "Iside", "descrizione_breve_en": "the elf woman"}]},
                           "prompt": {"inquadrature": [{"numero": 1, "prompt": "Iside walks and says «Iside sono io»"}]}});
        togli_nomi(&mut b).unwrap();
        assert_eq!(b["prompt"]["inquadrature"][0]["prompt"], "the elf woman walks and says «Iside sono io»");
    }

    #[test]
    fn foto_a_giro() {
        assert_eq!(a_giro(vec!["a1", "a2", "b1", "a3", "b2"], |v| v[..1].into()), ["a1", "b1", "a2", "b2", "a3"]);
        let foto = [("1".into(), "x".to_string()), ("2".into(), "x".into())];
        assert!(legenda(&foto).contains("draw it only once"));
    }

    #[test]
    fn ogni_tavola_si_lega_alla_piu_vicina_dello_stesso_luogo() {
        let c = std::env::temp_dir().join(format!("troupe-{}", a_caso(8)));
        std::fs::create_dir_all(&c).unwrap();
        for x in 1..=4 {
            std::fs::write(c.join(nome_tavola(x)), "x").unwrap();
        }
        let inquadrature: Vec<Value> = (1..=4).map(|x| json!({"numero": x, "scena": x})).collect();
        let ambienti: Vec<Value> = ["Voragine", "campo base", "campo base", "voragine"].iter().enumerate().map(|(x, l)| json!({"scena": x + 1, "luogo": l})).collect();
        let b = json!({"regia": {"inquadrature": inquadrature}, "prompt": {"inquadrature": inquadrature}, "art_department": {"ambienti": ambienti}});
        assert_eq!(la_piu_vicina(&b, &c, 4, &[4]), Some(1)); // lontana, ma stesso posto
        assert_eq!(la_piu_vicina(&b, &c, 3, &[3, 4]), Some(2));
        assert_eq!(la_piu_vicina(&b, &c, 1, &[1, 2, 3, 4]), None); // si rifà tutto: la prima riparte da zero
        let senza = json!({"regia": b["regia"], "prompt": b["prompt"]});
        assert_eq!((la_piu_vicina(&senza, &c, 3, &[3]), stesso_luogo(&senza, 2, 3)), (Some(2), None));
        std::fs::remove_dir_all(&c).unwrap();
    }

    #[test]
    fn dei_bocciati_resta_il_migliore_e_si_cambia_idea() {
        let c = std::env::temp_dir().join(format!("troupe-{}", a_caso(8)));
        std::fs::create_dir_all(&c).unwrap();
        let mut b = json!({"prompt": {"inquadrature": [{"numero": 1, "prompt": "P", "primo_fotogramma": "uno"}]}});
        salva(&mut b, &c).unwrap();
        let (che, tavola) = (Pezzetto::Inizio(1), c.join(nome_tavola(1)));
        let mut r = vec![json!({"inquadratura": 1, "parte": "fine", "tentativo": 1, "ok": true}), json!({"inquadratura": 1, "tentativo": 1, "ok": true})];
        for (q, (prompt, gravita)) in [("uno", 6), ("due", 3), ("tre", 8)].into_iter().enumerate() {
            b["prompt"]["inquadrature"][0]["primo_fotogramma"] = prompt.into();
            salva(&mut b, &c).unwrap();
            std::fs::write(&tavola, prompt).unwrap();
            conserva(&c, che, q as i64 + 1, &mut r).unwrap();
            nel_rapporto(&mut r, &c, che, q as i64 + 1, che.prompt(&b), &json!({"ok": false, "problemi": ["x"], "gravita": gravita})).unwrap();
        }
        assert_eq!(r.len(), 4); // la vignetta di fine non c'entra, l'esito vecchio se n'è andato
        chiudi_tentativi(&mut b, &c, &mut r, che, true).unwrap();
        let adesso = |b: &Value| (std::fs::read_to_string(&tavola).unwrap(), st(&b["prompt"]["inquadrature"][0], "primo_fotogramma"), superati(b, &c));
        assert_eq!(adesso(&b), ("due".into(), "due".into(), vec![]));
        usa_tentativo(&mut b, &c, &mut r, che, 3).unwrap();
        assert_eq!(adesso(&b), ("tre".into(), "tre".into(), vec![]));
        assert_eq!(leggi_rapporto(&c, che).iter().filter(|v| vero(&v["scelto"])).map(|v| n(v, "tentativo")).collect::<Vec<_>>(), [3]);
        // il prompt riscritto da una persona non si tocca
        b["prompt"]["inquadrature"][0]["primo_fotogramma"] = "mio".into();
        std::thread::sleep(std::time::Duration::from_millis(20));
        salva(&mut b, &c).unwrap();
        usa_tentativo(&mut b, &c, &mut r, che, 1).unwrap();
        assert_eq!(adesso(&b), ("uno".into(), "mio".into(), vec![nome_tavola(1)]));
        assert!(usa_tentativo(&mut b, &c, &mut r, che, 9).is_err());
        // senza voto vince l'ultimo, un tentativo solo non lascia copie
        assert_eq!(migliore(&[json!({"inquadratura": 2, "tentativo": 1}), json!({"inquadratura": 2, "tentativo": 2})], Pezzetto::Clip(2)), Some(2));
        conserva(&c, che, 1, &mut r).unwrap();
        chiudi_tentativi(&mut b, &c, &mut r, che, false).unwrap();
        assert_eq!(std::fs::read_dir(c.join("tentativi")).unwrap().count(), 0);
        std::fs::remove_dir_all(&c).unwrap();
    }

    #[test]
    fn inizio_e_fine_in_ordine_di_lettura() {
        let c = std::env::temp_dir().join(format!("troupe-{}", a_caso(8)));
        std::fs::create_dir_all(&c).unwrap();
        let b = json!({"prompt": {"inquadrature": [{"numero": 1}, {"numero": 2}]}});
        assert_eq!(vignette(&b, &c, &[], "", false), [(1, false), (1, true), (2, false), (2, true)]);
        std::fs::write(c.join(nome_tavola(1)), "x").unwrap();
        assert_eq!(vignette(&b, &c, &[], "", true), [(1, true), (2, false), (2, true)]);
        std::fs::write(c.join(nome_fine(1)), "x").unwrap();
        assert_eq!(vignette(&b, &c, &[1], "", true), []);
        assert_eq!(vignette(&b, &c, &[1], "fine", false), [(1, true)]);
        // rifatto l'inizio, la fine di prima è di un'altra ripresa
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(c.join(nome_tavola(1)), "y").unwrap();
        assert_eq!(superati(&b, &c), [nome_fine(1)]);
        assert_eq!(vignette(&b, &c, &[1], "", true), [(1, true)]);
        // i film di prima non hanno «ultimo_fotogramma»: vale la fine scritta dal regista
        assert!(descrivi_arrivo(&json!({"prompt": "P"}), &json!({"fine": "F"})).contains("AT THE END: F"));
        assert_eq!(descrivi_arrivo(&json!({"ultimo_fotogramma": "U"}), &json!({"fine": "F"})), "U");
        std::fs::remove_dir_all(&c).unwrap();
    }

    #[test]
    fn segna_solo_quello_che_cambia() {
        let vecchia = json!({"prompt": {"inquadrature": [{"numero": 1, "prompt": "a", "primo_fotogramma": "f", "aggiornato": 5.0}, {"numero": 2, "prompt": "b"}]}});
        let mut nuova = json!({"prompt": {"inquadrature": [{"numero": 1, "prompt": "c", "primo_fotogramma": "f"}, {"numero": 2, "prompt": "b"}]}});
        segna_aggiornati(&mut nuova, &vecchia);
        let i = &nuova["prompt"]["inquadrature"];
        assert!(i[0]["aggiornato"].as_f64().unwrap() > 5.0);
        assert_eq!(i[0]["aggiornato_tavola"], 5.0);
        assert!(i[1].get("aggiornato").is_none());
    }
}
