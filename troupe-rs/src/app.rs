//! Quello che la pagina può chiedere a Troupe: ogni indirizzo e cosa risponde.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use base64::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::agenti::AGENTI;
use crate::base::*;
use crate::impostazioni::{mestiere, scrittore_di_troupe, NESSUNO, RUOLI};
use crate::lavori::{self, avvia, libero, occupato, Lavoro};
use crate::motori::{self, Motore, MOTORI};
use crate::registro::{self, log};
use crate::server::{Domanda, Esito};
use crate::{audio, consumi, flussi, fornitori, impostazioni, istruzioni, lingue, modelli, ritocchi, rx, studio, tempi, testo_locale};

type Testo<'a> = Cow<'a, str>;

pub fn rispondi(d: &Domanda) -> R<Esito> {
    let strada: Vec<&str> = d.strada.iter().map(String::as_str).collect();
    // chi chiede solo com'è fatta la risposta (HEAD) segue la strada di chi la vuole intera
    let metodo = if d.metodo == "HEAD" { "GET" } else { &d.metodo };
    let v = match (metodo, strada.as_slice()) {
        ("GET", ["api", "impostazioni"]) => impostazioni::leggi(),
        ("PUT", ["api", "impostazioni"]) => {
            #[derive(Deserialize)]
            struct Nuove {
                #[serde(default)]
                valori: BTreeMap<String, String>,
                #[serde(default)]
                cancella: Vec<String>,
            }
            let c: Nuove = d.corpo()?;
            impostazioni::salva(&c.valori, &c.cancella)?;
            impostazioni::leggi()
        }
        ("GET", ["api", "istruzioni"]) => istruzioni::elenco().into(),
        ("PUT", ["api", "istruzioni", chiave]) => {
            #[derive(Deserialize)]
            struct Nuove {
                #[serde(default)]
                testo: String,
            }
            istruzioni::salva(chiave, &d.corpo::<Nuove>()?.testo)?
        }
        ("GET", ["api", "consumi"]) => leggi_consumi(),
        ("GET", ["api", "stato"]) => stato(),
        ("GET", ["api", "motori"]) => MOTORI.iter().map(|m| descrivi_motore(*m)).collect(),
        ("POST", ["api", "motori", id, "accedi"]) => {
            match fornitori::di_abbonamento(id) {
                Some(a) => fornitori::accedi(a)?,
                None if *id == motori::ABBONAMENTO.id() => motori::ABBONAMENTO.accedi()?,
                None => return http(404, "Questo motore non ha un accesso da browser."),
            }
            json!({"ok": true})
        }
        // il catalogo non richiede la chiave: si può scegliere il modello prima ancora di collegarsi
        ("GET", ["api", "motori", id, "modelli"]) => {
            let Some(m) = motori::motore(id) else { return http(404, "Motore sconosciuto.") };
            let forza = ["true", "1", "on", "yes"].contains(&d.parametro("aggiorna").to_lowercase().as_str());
            m.catalogo(forza).or_else(|e| http(502, format!("Non riesco a leggere il catalogo di {}: {e}", m.nome())))?
        }
        ("GET" | "POST", ["api", "archivio", resto @ ..]) => archivio(d, metodo, resto)?,
        ("POST", ["api", "flussi"]) => {
            #[derive(Deserialize)]
            struct Flusso {
                nome: String,
                contenuto: String,
            }
            let f: Flusso = d.corpo()?;
            flussi::aggiungi(&f.nome, &f.contenuto).or_else(|e| http(400, format!("«{}»: {e}.", f.nome)))?
        }
        ("DELETE", ["api", "flussi", nome]) => {
            flussi::togli(nome);
            json!({"ok": true})
        }
        ("GET", ["api", "progetti"]) => elenco_progetti().into(),
        ("POST", ["api", "progetti"]) => crea_progetto(d.corpo()?)?,
        ("POST", ["api", "domande"]) => domande(d.corpo()?)?,
        ("GET", ["api", "progetti", p, "esporta", tipo]) => return esporta(p, tipo, d.parametro("lingua")),
        (_, ["api", "progetti", p, resto @ ..]) => progetto(d, metodo, p, resto)?,
        ("GET", ["api", "voci"]) => {
            let lingue: Value = audio::LINGUE.iter().map(|l| (l.0.to_string(), l.1.into())).collect::<serde_json::Map<_, _>>().into();
            json!({"voci": audio::voci()?, "lingue": lingue})
        }
        ("GET", ["assaggi", nome]) => return file_o_niente(output().join(".assaggi").join(solo_nome(nome))),
        ("GET", ["api", "lavori"]) => {
            let campi = ["id", "nome", "stato", "fase", "fatti", "byte", "ferma", "cede", "errore"];
            let arrivano: Value = modelli::elenco_scaricamenti()
                .iter()
                .filter(|x| x["stato"] == "in_corso" || x["stato"] == "in_coda")
                .map(|x| Value::Object(campi.iter().map(|c| (c.to_string(), x[*c].clone())).collect()))
                .collect();
            json!({"film": lavori::in_corso(titolo_film), "modelli": arrivano})
        }
        ("GET", ["api", "lavori", id]) => lavori::stato(id)?,
        ("POST", ["api", "lavori", id, "ferma"]) => {
            lavori::ferma(id);
            json!({"ok": true})
        }
        ("POST", ["api", "importa"]) => importa(d.corpo()?)?,
        ("GET", ["media", p, resto @ ..]) => return media(p, resto),
        ("GET", ["lingua.json"]) => return Ok(Esito::dati("lingua.json", lingue::pagina(d.testa("accept-language")).into_bytes())),
        ("GET", altro) => return pagina(altro),
        _ => return http(405, "Method Not Allowed"),
    };
    Ok(Esito::json(&v))
}

// --- Pagine e file ------------------------------------------------------------------

static PAGINE: [(&str, &[u8]); 9] = [
    ("index.html", include_bytes!("../../troupe/web/index.html")),
    ("style.css", include_bytes!("../../troupe/web/style.css")),
    ("pagina.js", include_bytes!(concat!(env!("OUT_DIR"), "/pagina.js"))),
    ("pagina_bg.wasm", include_bytes!(concat!(env!("OUT_DIR"), "/pagina_bg.wasm"))),
    ("fonts/fonts.css", include_bytes!("../../troupe/web/fonts/fonts.css")),
    ("fonts/archivo-normal-400.woff2", include_bytes!("../../troupe/web/fonts/archivo-normal-400.woff2")),
    ("fonts/courier-prime-italic-400.woff2", include_bytes!("../../troupe/web/fonts/courier-prime-italic-400.woff2")),
    ("fonts/courier-prime-normal-400.woff2", include_bytes!("../../troupe/web/fonts/courier-prime-normal-400.woff2")),
    ("fonts/courier-prime-normal-700.woff2", include_bytes!("../../troupe/web/fonts/courier-prime-normal-700.woff2")),
];

/// Le pagine stanno dentro il programma; con TROUPE_WEB si leggono da una cartella, per lavorarci.
fn pagina(strada: &[&str]) -> R<Esito> {
    let nome = strada.join("/");
    let nome = if nome.is_empty() { "index.html" } else { &nome };
    let cartella = env("TROUPE_WEB");
    if !cartella.is_empty() {
        let p = sotto(Path::new(&cartella), nome.split('/'))?;
        if p.is_file() {
            return Ok(Esito::file(p)); // pagina.js e il suo WebAssembly li prepara `cargo build`: lì non ci sono
        }
    }
    PAGINE.iter().find(|p| p.0 == nome).map_or_else(|| http(404, "Not Found"), |p| Ok(Esito::dati(nome, p.1)))
}

fn file_o_niente(p: PathBuf) -> R<Esito> {
    if p.is_file() { Ok(Esito::file(p)) } else { http(404, "Not Found") }
}

/// Un percorso che resta dentro la cartella, qualunque cosa ci sia scritto.
fn sotto<'a>(cartella: &Path, pezzi: impl Iterator<Item = &'a str>) -> R<PathBuf> {
    let mut p = cartella.to_path_buf();
    for pezzo in pezzi {
        let mut c = Path::new(pezzo).components();
        match (c.next(), c.next()) {
            (Some(Component::Normal(x)), None) if x == pezzo && !pezzo.contains('\\') => p.push(x),
            _ => return http(404, "Not Found"),
        }
    }
    Ok(p)
}

fn media(progetto: &str, resto: &[&str]) -> R<Esito> {
    let c = cartella(progetto)?;
    let file = sotto(&c, resto.iter().copied())?;
    // anche passando da un collegamento non si esce dal film
    match (file.canonicalize(), c.canonicalize()) {
        (Ok(f), Ok(c)) if f.starts_with(&c) => file_o_niente(file),
        _ => http(404, "Not Found"),
    }
}

// --- Chi lavora -----------------------------------------------------------------------

fn stato() -> Value {
    let mut v = studio::configurazione();
    v["agenti"] = ["Produttore"].into_iter().chain(AGENTI.iter().map(|a| a.nome)).map(|n| json!({"nome": n})).collect();
    v["usi_materiale"] = studio::USI_MATERIALE.iter().map(|u| (u.0.to_string(), u.1.into())).collect::<serde_json::Map<_, _>>().into();
    v
}

fn leggi_consumi() -> Value {
    let budget = env("TROUPE_BUDGET_MENSILE").parse().ok().filter(|b| *b > 0.0);
    let mut r = consumi::riepilogo(budget);
    for voce in lista_mut(&mut r, "per_film") {
        let p = st(voce, "progetto");
        let titolo = titolo_film(&p);
        voce["titolo"] = if p.is_empty() { "Prima del titolo: domande e brief".into() } else if titolo.is_empty() { p } else { titolo }.into();
    }
    r["modello"] = modello_adesso("scrittura").map_or(Value::Null, |mut m| {
        m["prezzo"] = studio::fornitore_attivo().filter(|_| m["accesso"] == "api").and_then(|chi| consumi::prezzo(&fornitori::modello(chi))).map_or(Value::Null, |p| json!(p));
        m
    });
    r
}

fn descrivi_motore(m: &dyn Motore) -> Value {
    let abbonamento = m.id() == motori::ABBONAMENTO.id(); // l'unico con l'accesso da browser, e l'unico che sa dire quanto costa una clip
    let mut v = json!({"id": m.id(), "nome": m.nome(), "descrizione": m.descrizione(), "manuale": m.manuale(), "con_chiavi": !m.chiavi().is_empty(),
                       "accesso": abbonamento, "audio": m.audio(), "flussi": m.id() == "comfyui", "stima": abbonamento});
    if let (Some(o), Value::Object(stato)) = (v.as_object_mut(), m.stato()) {
        o.extend(stato);
    }
    v
}

/// Chi fa oggi questo mestiere, comunque ci si arrivi.
fn modello_adesso(tipo: &str) -> Option<Value> {
    if tipo == "scrittura" {
        let chi = studio::fornitore_attivo()?;
        let modello = studio::modello_di(chi);
        if chi == "locale" {
            let nome = modelli::trova(&modello).filter(|_| testo_locale::dove() == "troupe").map_or(modello, |v| st(&v, "nome"));
            return Some(json!({"accesso": "locale", "nome": nome, "dove": "sul tuo computer"}));
        }
        if let Some(a) = fornitori::di_abbonamento(chi) {
            let nome = a.modelli.iter().find(|m| m.0 == modello).map_or(modello.as_str(), |m| m.1);
            let nome = if chi == "claude-code" { format!("{} {nome}", a.nome) } else { nome.into() };
            return Some(json!({"accesso": "abbonamento", "nome": nome, "dove": format!("abbonamento {}", a.nome)}));
        }
        let nome = if modello.is_empty() { "modello da scegliere" } else { &modello };
        return Some(json!({"accesso": "api", "nome": nome, "dove": format!("{}, API", fornitori::nome(chi))}));
    }
    if RUOLI.contains(&tipo) {
        let (x, modello) = audio::scelto(tipo).filter(|(x, m)| x.pronto(m))?;
        let nome = if x.id == "troupe" { modelli::trova(&modello).map(|v| st(&v, "nome")) } else { x.elenco(tipo).iter().find(|m| m.0 == modello).map(|m| m.1.into()) };
        let dove = if x.id == "troupe" { "sul tuo computer" } else { x.nome };
        return Some(json!({"accesso": x.accesso, "motore": x.id, "nome": nome.unwrap_or(modello), "dove": dove}));
    }
    let (m, scelto) = chi_gira(tipo);
    if m.manuale() {
        return Some(json!({"accesso": "abbonamento", "motore": m.id(), "nome": "a mano", "dove": "i file li carichi tu"}));
    }
    if scelto.is_empty() {
        return None;
    }
    let nome = m.modello(&scelto).map(|i| st(&i, "nome")).filter(|n| !n.is_empty()).unwrap_or(scelto);
    Some(json!({"accesso": m.accesso(), "nome": nome, "dove": if m.id() == "troupe" { "sul tuo computer" } else { m.nome() }}))
}

fn chi_gira(tipo: &str) -> (&'static dyn Motore, String) {
    if tipo == "immagini" { (studio::motore_immagini(), studio::modello_immagini()) } else { (studio::motore(), studio::modello_video()) }
}

// --- La pagina Modelli ------------------------------------------------------------------

fn leggi_archivio() -> Value {
    let di_troupe = |tipo: &str| match tipo {
        "scrittura" => if scrittore_di_troupe() { testo_locale::modello() } else { String::new() },
        "immagini" | "video" => { let (m, x) = chi_gira(tipo); if m.id() == "troupe" { x } else { String::new() } }
        _ => audio::scelto(tipo).filter(|x| x.0.id == "troupe").map(|x| x.1).unwrap_or_default(),
    };
    let tipi = ["scrittura", "immagini", "video"].into_iter().chain(RUOLI);
    let in_uso: Value = tipi.clone().map(|t| (t.to_string(), di_troupe(t).into())).collect::<serde_json::Map<_, _>>().into();
    let adesso: Value = tipi.map(|t| (t.to_string(), modello_adesso(t).unwrap_or_default())).collect::<serde_json::Map<_, _>>().into();
    json!({"modelli": modelli::scaricati(""), "scaricamenti": modelli::elenco_scaricamenti(), "in_uso": in_uso, "consigliati": modelli::consigliati(),
           "adesso": adesso, "memoria": memoria(), "libero": modelli::libero()})
}

fn archivio(d: &Domanda, metodo: &str, resto: &[&str]) -> R<Value> {
    #[derive(Deserialize)]
    struct Quale {
        id: String,
    }
    let id = || d.corpo::<Quale>().map(|q| q.id);
    Ok(match (metodo, resto) {
        ("GET", []) => leggi_archivio(),
        ("GET", ["servizi"]) => servizi(d.parametro("tipo"), d.parametro("accesso"))?.into(),
        ("GET", ["cerca"]) => modelli::cerca(d.parametro("q").trim(), Some(d.parametro("tipo")).filter(|t| !t.is_empty()).unwrap_or("scrittura"))?.into(),
        ("GET", ["versioni"]) => modelli::versioni(d.parametro("repo"))?,
        ("POST", ["usa"]) => usa_modello(d.corpo()?)?,
        ("POST", ["scarica"]) => {
            #[derive(Deserialize)]
            struct Versione {
                repo: String,
                file: String,
            }
            let v: Versione = d.corpo()?;
            modelli::scarica(&v.repo, &v.file)?
        }
        ("POST", ["ferma"]) => { modelli::ferma(&id()?); json!({"ok": true}) }
        ("POST", ["anticipa"]) => { modelli::anticipa(&id()?); json!({"ok": true}) }
        ("POST", ["butta"]) => { modelli::butta(&id()?); json!({"ok": true}) }
        ("POST", ["elimina"]) => {
            let id = id()?;
            modelli::elimina(&id);
            let scritti = ["TROUPE_LOCALE_MODELLO", "TROUPE_MODELLO_IMMAGINI", "TROUPE_MODELLO_VIDEO"].map(String::from).into_iter().chain(RUOLI.map(|r| audio::variabili(r).1));
            let orfane: Vec<String> = scritti.filter(|c| env(c) == id).collect();
            if !orfane.is_empty() {
                impostazioni::salva(&BTreeMap::new(), &orfane)?;
            }
            leggi_archivio()
        }
        ("GET", _) => return http(404, "Not Found"),
        _ => return http(405, "Method Not Allowed"),
    })
}

#[derive(Deserialize)]
struct DaUsare {
    id: String,
    #[serde(default = "di_troupe")]
    motore: String,
    /// Serve solo per i modelli di un servizio: quelli scaricati lo sanno da soli.
    #[serde(default)]
    tipo: String,
}

fn di_troupe() -> String {
    "troupe".into()
}

/// Mette al lavoro un modello, scaricato o di un servizio, ciascuno nel suo mestiere, senza toccare gli altri.
fn usa_modello(c: DaUsare) -> R<Value> {
    let (motore, id) = (c.motore.as_str(), c.id.as_str());
    let tipo = if motore == "troupe" {
        let Some(voce) = modelli::trova(id) else { return http(404, "Questo modello non è più sul computer.") };
        st(&voce, "tipo")
    } else {
        c.tipo.clone()
    };
    let mut valori: BTreeMap<String, String> = BTreeMap::new();
    let mut metti = |k: &str, v: &str| drop(valori.insert(k.into(), v.into()));
    match tipo.as_str() {
        ruolo if RUOLI.contains(&ruolo) => {
            if motore != "troupe" && motore != NESSUNO && !audio::servizio(motore).is_some_and(|x| x.elenco(ruolo).iter().any(|m| m.0 == id)) {
                return http(400, "Questo servizio non ha un modello così.");
            }
            let (chi, quale) = audio::variabili(ruolo);
            metti(&chi, motore);
            metti(&quale, id);
            if ruolo != "musica" && motore != NESSUNO {
                metti("TROUPE_AUDIO", "a-parte"); // se no la scelta non si sentirebbe
            }
        }
        "scrittura" if fornitori::di_api(motore).is_some() || fornitori::di_abbonamento(motore).is_some() => {
            metti("TROUPE_PROVIDER", motore);
            metti(&fornitori::variabile_modello(motore), id);
        }
        "scrittura" => {
            metti("TROUPE_PROVIDER", "locale");
            metti("TROUPE_LOCALE_DOVE", if motore == "server" { "server" } else { "troupe" });
            metti("TROUPE_LOCALE_MODELLO", id);
        }
        // a mano: il modello di prima resta scritto, per quando si torna
        "immagini" => {
            metti("TROUPE_MOTORE_IMMAGINI", motore);
            if motore != "manuale" {
                metti("TROUPE_MODELLO_IMMAGINI", id);
            }
        }
        "video" => {
            metti("TROUPE_MOTORE_IMMAGINI", studio::motore_immagini().id()); // se le tavole seguivano le clip, restano dov'erano
            metti("TROUPE_MOTORE_VIDEO", motore);
            if motore != "manuale" {
                metti("TROUPE_MODELLO_VIDEO", id);
            }
        }
        _ => return http(400, "Che mestiere deve fare questo modello?"),
    }
    impostazioni::salva(&valori, &[])?;
    Ok(leggi_archivio())
}

/// L'elenco cambia di rado: per un quarto d'ora vale quello già letto, così cambiare scheda è immediato.
fn modelli_api(a: &'static fornitori::Api) -> Result<Vec<Value>, Rete> {
    type Letto = (&'static str, String, f64, Vec<Value>);
    static ELENCHI: Mutex<Vec<Letto>> = Mutex::new(Vec::new());
    let chiave = env(a.chiave);
    if let Some(e) = chiudi(&ELENCHI).iter().find(|e| e.0 == a.id && e.1 == chiave && ora() - e.2 < 900.0) {
        return Ok(e.3.clone());
    }
    let voci = fornitori::elenca_modelli(a)?;
    let mut elenchi = chiudi(&ELENCHI);
    elenchi.retain(|e| e.0 != a.id);
    elenchi.push((a.id, chiave, ora(), voci.clone()));
    Ok(voci)
}

fn servizio(id: &str, nome: &str, collegato: bool, voci: Result<Vec<Value>, String>, altro: Value) -> Value {
    let (voci, errore) = voci.map_or_else(|e| (vec![], if collegato { e } else { String::new() }), |v| (v, String::new()));
    let mut v = json!({"motore": id, "nome": nome, "collegato": collegato, "errore": errore, "modelli": voci, "testo": "", "saldo": null, "accedi": false,
                       "installa": "", "guida": "", "chiavi": [], "in_uso": ""});
    if let (Some(o), Value::Object(altro)) = (v.as_object_mut(), altro) {
        o.extend(altro);
    }
    v
}

/// I modelli che non scarica Troupe: quelli dei servizi (abbonamento o API) e dei programmi già sul computer.
fn servizi(tipo: &str, accesso: &str) -> R<Vec<Value>> {
    if !["scrittura", "immagini", "video"].iter().chain(&RUOLI).any(|t| *t == tipo) || !["locale", "abbonamento", "api"].contains(&accesso) {
        return http(400, "Tipo di modello o di accesso sconosciuto.");
    }
    let chiave = |variabile: &str, etichetta: &str, aiuto: &str| json!({"variabile": variabile, "etichetta": etichetta, "aiuto": aiuto, "impostata": !env(variabile).is_empty()});
    let terne = |elenco: &[(&str, &str, &str)]| -> Vec<Value> { elenco.iter().map(|(i, n, nota)| json!({"id": i, "nome": n, "nota": nota})).collect() };
    if tipo == "scrittura" {
        let attivo = studio::fornitore_attivo();
        let suo = |id: &str| if attivo == Some(id) { studio::modello_di(id) } else { String::new() };
        return Ok(match accesso {
            "api" => insieme(6, fornitori::API, |a| {
                let c_e = !env(a.chiave).is_empty();
                let voci = if c_e { modelli_api(a).map_err(|e| fornitori::errore_di(&e)) } else { Ok(vec![]) };
                servizio(a.id, a.nome, c_e, voci, json!({"chiavi": [chiave(a.chiave, &format!("Chiave {}", a.nome), "")], "guida": a.dove, "testo": a.offre, "in_uso": suo(a.id)}))
            }),
            "abbonamento" => insieme(2, fornitori::ABBONAMENTI, |a| {
                let x = fornitori::stato(a);
                let installa = if x.installato { "" } else { a.tramite };
                servizio(a.id, a.nome, x.collegato, Ok(terne(a.modelli)), json!({"testo": a.spiega, "guida": a.guida, "accedi": x.installato, "installa": installa, "in_uso": suo(a.id)}))
            }),
            _ => {
                let voci = testo_locale::elenca_modelli().unwrap_or_default();
                let in_uso = if testo_locale::dove() == "server" { suo("locale") } else { String::new() };
                if voci.is_empty() { vec![] } else { vec![servizio("server", "Ollama o un altro programma", true, Ok(voci), json!({"in_uso": in_uso}))] }
            }
        });
    }
    if RUOLI.contains(&tipo) {
        let scelto = audio::scelto(tipo);
        let voci = audio::SERVIZI.iter().filter(|x| x.accesso == accesso && !x.elenco(tipo).is_empty()).map(|x| {
            let stato = if accesso == "abbonamento" { motori::motore(x.id).map(|m| m.stato()).unwrap_or_default() } else { json!({"collegato": x.pronto("")}) };
            let in_uso = scelto.as_ref().filter(|c| c.0.id == x.id).map_or("", |c| &c.1);
            let chiavi: Vec<Value> = x.chiave.iter().map(|c| chiave(c.0, c.1, "")).collect();
            servizio(x.id, x.nome, vero(&stato["collegato"]), Ok(terne(x.elenco(tipo))),
                json!({"saldo": stato["saldo"], "accedi": accesso == "abbonamento", "guida": x.guida, "chiavi": chiavi, "in_uso": in_uso}))
        });
        return Ok(voci.collect());
    }
    let (scelto, in_uso) = chi_gira(tipo);
    let mut v = vec![];
    for m in MOTORI.iter().filter(|m| m.id() != "troupe" && !m.manuale() && m.accesso() == accesso) {
        let stato = if m.chiavi().is_empty() { m.stato() } else { json!({"collegato": m.configurato()}) };
        let collegato = vero(&stato["collegato"]);
        if accesso == "locale" && !collegato {
            continue;
        }
        let voci = m.catalogo(false).map(|c| lista(&c, tipo).to_vec()).map_err(|e| fornitori::errore_chiaro(None, &e.to_string()));
        let chiavi: Vec<Value> = m.chiavi().iter().map(|c| chiave(c.0, c.1, c.2)).collect();
        v.push(servizio(m.id(), m.nome(), collegato, voci, json!({"testo": s(&stato, "testo"), "saldo": stato["saldo"], "accedi": m.id() == motori::ABBONAMENTO.id(),
            "chiavi": chiavi, "in_uso": if scelto.id() == m.id() { in_uso.as_str() } else { "" }})));
    }
    Ok(v)
}

// --- I film --------------------------------------------------------------------------------

fn cartella(progetto: &str) -> R<PathBuf> {
    match sotto(&output(), std::iter::once(progetto)) {
        Ok(c) if c.join("bibbia.json").exists() => Ok(c),
        _ => http(404, "Progetto non trovato."),
    }
}

fn apri(progetto: &str) -> R<(PathBuf, Value)> {
    let c = cartella(progetto)?;
    let b = leggi_json(&c.join("bibbia.json"))?;
    Ok((c, b))
}

/// Il film, solo se la troupe non ci sta già lavorando.
fn apri_libero(progetto: &str) -> R<(PathBuf, Value)> {
    libero(progetto)?;
    apri(progetto)
}

fn cartella_libera(titolo: &str) -> PathBuf {
    let base = studio::nome_cartella(titolo);
    let mut c = output().join(&base);
    let mut n = 2;
    while c.exists() {
        c = output().join(format!("{base}-{n}"));
        n += 1;
    }
    c
}

fn titolo_film(progetto: &str) -> String {
    if progetto.is_empty() {
        return String::new();
    }
    leggi_json(&output().join(progetto).join("bibbia.json")).map(|b| st(&b["brief"], "titolo")).unwrap_or_default()
}

fn titolo_o(bibbia: &Value, altrimenti: &str) -> String {
    bibbia["brief"].get("titolo").map_or(altrimenti.into(), parola)
}

fn numeri_di(bibbia: &Value) -> Vec<i64> {
    dentro(bibbia, "prompt", "inquadrature").iter().map(|i| n(i, "numero")).collect()
}

/// Le tavole e le clip delle inquadrature tolte restano su disco, per annullare, ma non fanno più parte del film.
fn solo_del_film(bibbia: &Value, mut nomi: Vec<String>) -> Vec<String> {
    let numeri = numeri_di(bibbia);
    nomi.retain(|x| rx!(r"^(?:storyboard|fine|clip|voce|suono|registrata)_(?:[a-z]+_)?(\d+)\.").captures(x).is_none_or(|m| m[1].parse().is_ok_and(|x| numeri.contains(&x))));
    nomi
}

fn elenco_progetti() -> Vec<Value> {
    let mut film: Vec<(f64, String)> = nomi(&output()).into_iter().filter(|x| !x.starts_with('.')).filter_map(|x| Some((quando(&output().join(&x).join("bibbia.json"))?, x))).collect();
    film.sort_by(|a, b| b.0.total_cmp(&a.0));
    film.into_iter().filter_map(|(modificato, id)| riassunto(&id, modificato)).collect()
}

/// Un film nell'elenco: quanto basta per mostrare a che fase è. Uno rovinato si salta, gli altri si vedono lo stesso.
fn riassunto(id: &str, modificato: f64) -> Option<Value> {
    let c = output().join(id);
    let b = leggi_json(&c.join("bibbia.json")).inspect_err(|e| eprintln!("{id}: {e}")).ok()?;
    let ci_sono = nomi(&c);
    let quali = |inizio: &str, fine: &str| solo_del_film(&b, ci_sono.iter().filter(|x| x.starts_with(inizio) && x.ends_with(fine)).cloned().collect());
    let (tavole, clip) = (quali("storyboard_", ".jpg"), quali("clip_", ".mp4"));
    let superati = studio::superati(&b, &c); // fatte col prompt vecchio: contano come da rifare
    let buone = |v: &[String]| v.iter().filter(|x| !superati.contains(x)).count();
    Some(json!({
        "id": id, "titolo": titolo_o(&b, id), "logline": st(&b["brief"], "logline"),
        "film": c.join("film.mp4").exists() && !superati.iter().any(|x| x.starts_with("clip_")),
        "superati": superati, "in_lavorazione": occupato(id).is_some(), "copertina": tavole.first(), "immagini": tavole, "modificato": modificato,
        "completo": studio::primo_mancante(&b).is_none(), "inquadrature": dentro(&b, "prompt", "inquadrature").len(), "tavole": tavole.iter().filter(|x| buone(&[x.to_string(), x.replace("storyboard_", "fine_")]) == 2 && ci_sono.contains(&x.replace("storyboard_", "fine_"))).count(), "clip": buone(&clip),
    }))
}

fn dettaglio(progetto: &str) -> R<Value> {
    let (c, bibbia) = apri(progetto)?;
    let materiali: Vec<Value> = lista(&bibbia, "materiali")
        .iter()
        .map(|voce| {
            let anteprima = format!("materiali/.ai/{}.jpg", radice(Path::new(s(voce, "file"))));
            let mut v = voce.clone();
            togli_campo(&mut v, "testo");
            v["ha_testo"] = vero(&voce["testo"]).into();
            v["personaggi"] = studio::personaggi_della_foto(&bibbia, voce).into();
            v["anteprima"] = if c.join(&anteprima).exists() { anteprima.into() } else if voce["tipo"] == "immagine" { format!("materiali/{}", s(voce, "file")).into() } else { Value::Null };
            v
        })
        .collect();
    let file = nomi(&c).into_iter().filter(|x| !x.starts_with('.') && [".mp4", ".jpg", ".md", ".mp3"].iter().any(|e| x.ends_with(e))).collect();
    let rapporto = |nome: &str| leggi_json(&c.join(nome)).unwrap_or_else(|_| json!([]));
    let doppiaggi: Vec<Value> = bibbia["doppiaggi"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.keys())
        .map(|l| json!({"codice": l, "nome": audio::lingua(l).unwrap_or(l), "pronto": c.join(format!("film_{l}.mp4")).exists(), "vecchio": studio::doppiaggio_vecchio(&bibbia, l)}))
        .collect();
    let mut v = json!({
        "id": progetto, "bibbia": null, "materiali": materiali, "file": solo_del_film(&bibbia, file), "superati": studio::superati(&bibbia, &c),
        "controllo_qualita": rapporto("controllo_qualita.json"), "controllo_tavole": rapporto("controllo_tavole.json"), "doppiaggi": doppiaggi,
        "budget": studio::stima_budget(&bibbia, &[]), "lavoro": occupato(progetto), "da_completare": studio::primo_mancante(&bibbia),
    });
    v["bibbia"] = bibbia;
    v["tentativi"] = nomi(&c.join("tentativi")).into();
    Ok(v)
}

#[derive(Deserialize)]
struct Materiale<'a> {
    nome: String,
    #[serde(borrow, default)]
    dati: Testo<'a>,
    #[serde(default = "documento")]
    uso: String,
    #[serde(default)]
    nota: String,
    /// Prima del caricamento, per far domande sensate al produttore.
    #[serde(default)]
    testo: Option<String>,
    /// Di chi è la foto, quando si carica dalla sua scheda.
    #[serde(default)]
    personaggio: String,
}

fn documento() -> String {
    "documento".into()
}

/// Il contenuto di un file mandato dalla pagina: base64, con o senza «data:...;base64,» davanti.
fn da_base64(nome: &str, dati: &str) -> R<Vec<u8>> {
    BASE64_STANDARD.decode(dati.split_once(',').map_or(dati, |x| x.1)).or_else(|_| http(400, format!("Il file {nome} non è leggibile.")))
}

fn salva_materiali(c: &Path, materiali: &[Materiale]) -> R<Vec<Value>> {
    materiali.iter().map(|m| studio::aggiungi_materiale(c, &m.nome, &da_base64(&m.nome, &m.dati)?, &m.uso, &m.nota, &m.personaggio)).collect()
}

#[derive(Deserialize)]
struct NuovoFilm<'a> {
    idea: String,
    #[serde(default)]
    risposte: Vec<(String, String)>,
    #[serde(default)]
    impostazioni: Value,
    #[serde(borrow, default)]
    materiali: Vec<Materiale<'a>>,
}

fn domande(c: NuovoFilm) -> R<Value> {
    if c.idea.trim().is_empty() {
        return http(400, "Scrivi prima la tua idea.");
    }
    let materiali: Vec<Value> = c.materiali.iter().map(|m| {
        json!({"file": m.nome, "uso": m.uso, "nota": m.nota, "tipo": if m.testo.as_deref().is_some_and(|t| !t.is_empty()) { "testo" } else { "immagine" }, "testo": m.testo})
    }).collect();
    registro::usa_progetto(None); // il film non esiste ancora
    Ok(json!({"domande": studio::domande_produttore(&c.idea, &c.impostazioni, &materiali)?}))
}

fn crea_progetto(corpo: NuovoFilm) -> R<Value> {
    if corpo.idea.trim().is_empty() {
        return http(400, "Scrivi prima la tua idea.");
    }
    // I materiali vanno salvati subito; la cartella prende il nome del film quando il produttore sceglie il titolo.
    let provvisoria = Provvisoria::nuova(&output(), ".nuovo-")?;
    let voci = salva_materiali(&provvisoria.0, &corpo.materiali)?;
    let impostazioni = if corpo.impostazioni.is_null() { json!({}) } else { corpo.impostazioni };
    let (idea, risposte) = (corpo.idea, corpo.risposte);
    avvia("troupe", None, move |lavoro| {
        lavoro.segna("agente", 0);
        log("🎩 Il produttore scrive il brief...");
        tempi::fa("Il produttore scrive il brief");
        let brief = studio::brief_produttore(&idea, &risposte, &impostazioni, &voci)?;
        let titolo = brief.get("titolo").map_or("progetto".into(), parola);
        let mut bibbia = json!({"idea": idea, "impostazioni": impostazioni, "materiali": voci, "brief": brief});
        let c = {
            static UNO_ALLA_VOLTA: Mutex<()> = Mutex::new(());
            let _solo = chiudi(&UNO_ALLA_VOLTA);
            let c = cartella_libera(&titolo);
            std::fs::rename(&provvisoria.0, &c)?;
            c
        };
        lavoro.e_di(&nome_file(&c));
        fai_lavorare(lavoro, &mut bibbia, &c, 0)
    })
}

/// La troupe dall'agente `da` in poi. Salvato a ogni passo: se un agente fallisce, il lavoro fatto non va perso e si può riprendere.
fn fai_lavorare(lavoro: &Lavoro, bibbia: &mut Value, c: &Path, da: usize) -> R<()> {
    studio::lavora_troupe(bibbia, da, "", Some(c), None, |n, b| {
        lavoro.segna("agente", n + 1);
        studio::salva(b, c)
    })?;
    studio::salva(bibbia, c)
}

#[derive(Deserialize, Default)]
struct Scelta {
    #[serde(default)]
    numeri: Option<Vec<i64>>,
    /// Quale vignetta: «inizio», «fine» o, vuoto, tutte e due.
    #[serde(default)]
    parte: String,
    /// Solo le vignette che mancano o sono fatte col prompt vecchio.
    #[serde(default)]
    mancanti: bool,
}

impl Scelta {
    /// Nessun numero vuol dire tutte.
    fn numeri(self) -> Vec<i64> {
        self.numeri.unwrap_or_default()
    }
}

/// Tutto quello che si fa su un film.
fn progetto(d: &Domanda, metodo: &str, p: &str, resto: &[&str]) -> R<Value> {
    match (metodo, resto) {
        ("GET", []) => dettaglio(p),
        ("PATCH", []) => {
            #[derive(Deserialize)]
            struct Nuovo {
                titolo: String,
            }
            let titolo = d.corpo::<Nuovo>()?.titolo.trim().to_string();
            let (c, mut bibbia) = apri_libero(p)?;
            if titolo.is_empty() {
                return http(400, "Il titolo non può essere vuoto.");
            }
            bibbia["brief"]["titolo"] = titolo.into();
            studio::salva(&mut bibbia, &c)?;
            Ok(json!({"id": p}))
        }
        // non cancella davvero: sposta il film nel cestino, output/.cestino
        ("DELETE", []) => {
            libero(p)?;
            let cestino = output().join(".cestino");
            std::fs::create_dir_all(&cestino)?;
            std::fs::rename(cartella(p)?, cestino.join(format!("{p}-{}", data_e_ora())))?;
            Ok(json!({"ok": true}))
        }
        ("POST", ["modifica"]) => modifica(p, d.corpo()?),
        ("PUT", ["testi"]) => {
            #[derive(Deserialize)]
            struct Ritocco {
                dove: String,
                valore: String,
                #[serde(default)]
                prima: Option<String>,
            }
            #[derive(Deserialize)]
            struct Ritocchi {
                ritocchi: Vec<Ritocco>,
            }
            let r = d.corpo::<Ritocchi>()?.ritocchi;
            a_mano(p, |b| {
                let mut cose = String::new();
                for (n, r) in r.iter().enumerate() {
                    let cosa = ritocchi::cambia(b, &r.dove, &r.valore, r.prima.as_deref())?;
                    cose += &if n == 0 { cosa } else { format!(" e {}", ritocchi::minuscola(&cosa)) };
                }
                Ok(cose)
            })
        }
        ("POST", ["parti"]) => {
            #[derive(Deserialize)]
            struct Nuova {
                cosa: String,
                #[serde(default)]
                dati: serde_json::Map<String, Value>,
            }
            let Nuova { cosa, dati } = d.corpo()?;
            let mut dati = Value::Object(dati);
            if cosa == "inquadratura" {
                // mai un numero già usato: porterebbe con sé la tavola e la clip di quella tolta
                let (c, b) = apri(p)?;
                let usati = nomi(&c).into_iter().filter_map(|x| rx!(r"^(?:storyboard|fine|clip|voce|suono|registrata)_(\d+)\.").captures(&x)?[1].parse().ok());
                dati["numero"] = (usati.chain(numeri_di(&b)).max().unwrap_or(0) + 1).into();
            }
            a_mano(p, |b| ritocchi::aggiungi(b, &cosa, &dati))
        }
        ("POST", ["parti", "togli"]) => {
            #[derive(Deserialize)]
            struct Via {
                cosa: String,
                quale: Value,
            }
            let v: Via = d.corpo()?;
            a_mano(p, |b| ritocchi::togli(b, &v.cosa, &v.quale))
        }
        ("POST", ["riporta"]) => riporta(p),
        ("POST", ["annulla"]) => annulla(p),
        // fa ripartire la troupe da dove si era fermata (per esempio dopo un errore o una chiave mancante)
        ("POST", ["riprendi"]) => {
            let (c, mut bibbia) = apri(p)?;
            let Some(da) = studio::primo_mancante(&bibbia) else { return http(400, "La troupe ha già finito questo film.") };
            avvia("troupe", Some(p), move |lavoro| fai_lavorare(lavoro, &mut bibbia, &c, da))
        }
        ("POST", ["duplica"]) => {
            let (c, mut bibbia) = apri(p)?;
            let titolo = format!("{} (copia)", titolo_o(&bibbia, p));
            let nuova = cartella_libera(&titolo);
            copia_cartella(&c, &nuova)?;
            bibbia["brief"]["titolo"] = titolo.into();
            studio::salva(&mut bibbia, &nuova)?;
            Ok(json!({"id": nome_file(&nuova)}))
        }
        (_, ["materiali", resto @ ..]) => materiali(d, metodo, p, resto),
        ("POST", ["stima"]) => Ok(studio::stima_esatta(&apri(p)?.1, &d.corpo_facoltativo::<Scelta>()?.numeri())),
        ("POST", ["storyboard"]) => {
            let scelta = d.corpo_facoltativo::<Scelta>()?;
            let (parte, mancanti, numeri) = (scelta.parte.clone(), scelta.mancanti, scelta.numeri());
            richiedi_motore(false)?;
            let (c, mut bibbia) = apri(p)?;
            richiedi_prompt(&bibbia, &numeri)?;
            let da_fare = studio::vignette(&bibbia, &c, &numeri, &parte, mancanti);
            avvia("storyboard", Some(p), move |lavoro| {
                let fatti = studio::genera_storyboard(&mut bibbia, &c, &da_fare)?;
                lavoro.conta(da_fare.len(), fatti);
                Ok(())
            })
        }
        ("POST", ["genera"]) => {
            let numeri = d.corpo_facoltativo::<Scelta>()?.numeri();
            richiedi_motore(true)?;
            let (c, mut bibbia) = apri(p)?;
            richiedi_prompt(&bibbia, &numeri)?;
            avvia("video", Some(p), move |lavoro| {
                let fatti = rimontando(&mut bibbia, &c, |b| studio::genera_video(b, &c, &numeri))?;
                lavoro.conta(studio::scelte(&bibbia, &numeri).len(), fatti);
                Ok(())
            })
        }
        ("PUT", ["voci"]) => {
            let v: Voce = d.corpo()?;
            let (c, mut bibbia) = apri_libero(p)?;
            let scelte = assicura(&mut bibbia, "voci", json!({}));
            if v.voce.is_empty() {
                togli_campo(scelte, &v.personaggio); // la sceglie la troupe
            } else {
                scelte[v.personaggio] = v.voce.into();
            }
            studio::salva(&mut bibbia, &c)?;
            dettaglio(p)
        }
        // come suona una voce mentre dice la prima battuta del personaggio
        ("POST", ["voci", "assaggio"]) => {
            let v: Voce = d.corpo()?;
            let bibbia = apri(p)?.1;
            let battuta = studio::battute_film(&bibbia).into_iter().find(|b| b.1 == v.personaggio).map_or("Ciao, questa è la voce che stai scegliendo per il tuo film.".into(), |b| b.2);
            Ok(match audio::anteprima(&v.voce, &battuta, studio::codice_film(&bibbia), &output().join(".assaggi"))? {
                audio::Assaggio::Indirizzo(url) => json!({"url": url}),
                audio::Assaggio::File(f) => json!({"url": format!("/assaggi/{}", nome_file(&f))}),
            })
        }
        // rifà voci e suoni (costano pochissimo) e rimonta il film, senza rigirare le clip
        ("POST", ["audio"]) => {
            let numeri = d.corpo_facoltativo::<Scelta>()?.numeri();
            if !studio::audio_a_parte() {
                return http(400, "Nessuno fa voci e suoni: scegli un modello in Modelli, alla voce Audio, e tieni «A parte» nelle Impostazioni.");
            }
            let (c, mut bibbia) = apri(p)?;
            avvia("audio", Some(p), move |lavoro| {
                let fatti = rimontando(&mut bibbia, &c, |b| studio::genera_audio(b, &c, &numeri))?;
                lavoro.conta(studio::scelte(&bibbia, &numeri).len(), fatti);
                studio::rimonta(&bibbia, &c)
            })
        }
        // via la voce registrata: torna quella generata, se c'è
        ("DELETE", ["registrata", numero]) => {
            let numero = numero_intero(numero)?;
            let (c, bibbia) = apri_libero(p)?;
            via(&studio::registrata(&c, numero));
            in_montaggio(p, bibbia, c)
        }
        (_, ["musica"]) => musica(d, metodo, p),
        (_, ["doppiaggio", resto @ ..]) => doppiaggio(d, metodo, p, resto),
        ("POST", ["tentativo", tipo, numero, quale]) => scegli_tentativo(p, tipo, numero_intero(numero)?, numero_intero(quale)?),
        ("POST", ["carica", tipo, numero]) => carica_file(p, tipo, numero_intero(numero)?, d.corpo()?),
        ("GET", _) => http(404, "Not Found"),
        _ => http(405, "Method Not Allowed"),
    }
}

fn numero_intero(testo: &str) -> R<i64> {
    testo.parse().or_else(|_| http(422, "Il numero dell'inquadratura non è valido."))
}

fn copia_cartella(da: &Path, a: &Path) -> R<()> {
    std::fs::create_dir_all(a)?;
    for f in std::fs::read_dir(da)?.flatten() {
        let (qui, la) = (f.path(), a.join(f.file_name()));
        if qui.is_dir() { copia_cartella(&qui, &la)? } else { std::fs::copy(qui, la).map(drop)? }
    }
    Ok(())
}

// --- Modifiche ------------------------------------------------------------------------------

#[derive(Deserialize)]
struct Modifica {
    /// -1: decide il produttore a chi affidarla.
    agente: i64,
    nota: String,
}

fn ultima_modifica(richiesta: &str, affidata_a: &str, motivo: &str, versione: &str, prima: &Value, dopo: &Value) -> Value {
    let mut u = json!({"quando": ora(), "richiesta": richiesta, "affidata_a": affidata_a, "motivo": motivo, "versione": versione});
    if let (Some(o), Value::Object(cambiato)) = (u.as_object_mut(), studio::confronta(prima, dopo)) {
        o.extend(cambiato);
    }
    u
}

fn modifica(p: &str, corpo: Modifica) -> R<Value> {
    if !(-1..AGENTI.len() as i64).contains(&corpo.agente) || corpo.nota.trim().is_empty() {
        return http(400, "Scegli un agente e scrivi cosa cambiare.");
    }
    let (c, mut bibbia) = apri(p)?;
    avvia("troupe", Some(p), move |lavoro| {
        lavoro.segna("tutto_o_niente", true); // si salva alla fine: fermarlo lascia il film com'era
        let prima = bibbia.clone();
        let versione = studio::salva_versione(&bibbia, &c)?;
        let (da, motivo) = if corpo.agente < 0 {
            lavoro.segna("agente", 0);
            log("🎩 Il produttore legge la richiesta…");
            tempi::fa("Il produttore decide a chi affidare la richiesta");
            let (da, motivo) = studio::scegli_agente(&corpo.nota, &bibbia)?;
            log(format!("🎩 La affida a: {}. {motivo}", AGENTI[da].nome));
            (da, motivo)
        } else {
            (corpo.agente as usize, String::new())
        };
        studio::lavora_troupe(&mut bibbia, da, &corpo.nota, Some(&c), None, |n, _| {
            lavoro.segna("agente", n + 1);
            Ok(())
        })?;
        // Cosa è cambiato davvero: la pagina lo evidenzia e permette di annullare.
        bibbia["ultima_modifica"] = ultima_modifica(&corpo.nota, AGENTI[da].nome, &motivo, &versione, &prima, &bibbia);
        ritocchi::riportato(&mut bibbia, &AGENTI[da..].iter().map(|a| a.chiave).collect::<Vec<_>>());
        studio::salva(&mut bibbia, &c)
    })
}

/// Applica un ritocco e tiene da parte com'era prima, per annullarlo.
fn a_mano(p: &str, funzione: impl FnOnce(&mut Value) -> R<String>) -> R<Value> {
    let (c, mut bibbia) = apri_libero(p)?;
    let prima = bibbia.clone();
    let cosa = funzione(&mut bibbia)?;
    if bibbia != prima {
        bibbia["ultima_modifica"] = json!({"quando": ora(), "richiesta": cosa, "a_mano": true, "affidata_a": "te", "versione": studio::salva_versione(&prima, &c)?,
                                           "cambiati": [], "scene": [], "battute": [], "battute_tolte": 0, "copione_cambiato": false});
        studio::salva(&mut bibbia, &c)?;
        rimonta_se_serve(p, &prima, bibbia, c)?;
    }
    dettaglio(p)
}

/// Se ora il film è fatto di altre clip si rimonta in sottofondo. Non costa niente.
fn rimonta_se_serve(p: &str, prima: &Value, dopo: Value, c: PathBuf) -> R<()> {
    if studio::clip_girate(prima, &c) != studio::clip_girate(&dopo, &c) && ha_ffmpeg() {
        in_montaggio(p, dopo, c)?;
    }
    Ok(())
}

/// Rimonta in sottofondo, solo se un film c'è già.
fn in_montaggio(p: &str, bibbia: Value, c: PathBuf) -> R<Value> {
    avvia("montaggio", Some(p), move |_| if c.join("film.mp4").exists() { studio::rimonta(&bibbia, &c) } else { Ok(()) })
}

/// Se il lavoro viene fermato, il film si rimonta comunque con quello che era già arrivato.
fn rimontando<T>(bibbia: &mut Value, c: &Path, funzione: impl FnOnce(&mut Value) -> R<T>) -> R<T> {
    let esito = funzione(bibbia);
    if matches!(esito, Err(Errore::Fermato)) && c.join("film.mp4").exists() && ha_ffmpeg() {
        studio::rimonta(bibbia, c)?;
    }
    esito
}

/// La troupe porta nel resto del film quello che il cliente ha cambiato a mano: lavorano solo gli agenti che servono.
fn riporta(p: &str) -> R<Value> {
    let (c, mut bibbia) = apri(p)?;
    let chi = ritocchi::chi_adegua(&bibbia);
    let Some(primo) = AGENTI.iter().find(|a| chi.first().is_some_and(|x| x == a.chiave)) else { return http(400, "Non c'è niente da riportare: il film è già in pari.") };
    avvia("troupe", Some(p), move |lavoro| {
        lavoro.segna("tutto_o_niente", true);
        let (prima, versione, nota) = (bibbia.clone(), studio::salva_versione(&bibbia, &c)?, ritocchi::richiesta(&bibbia));
        let richiesta = format!("Riporta nel film quello che ho cambiato a mano: {}", ritocchi::cose(&bibbia, ", "));
        studio::lavora_troupe(&mut bibbia, 0, &nota, Some(&c), Some(&chi), |n, _| {
            lavoro.segna("agente", n + 1);
            Ok(())
        })?;
        bibbia["ultima_modifica"] = ultima_modifica(&richiesta, primo.nome, "", &versione, &prima, &bibbia);
        ritocchi::riportato(&mut bibbia, &chi.iter().map(String::as_str).collect::<Vec<_>>());
        studio::salva(&mut bibbia, &c)
    })
}

/// Torna alla versione salvata prima dell'ultima modifica.
fn annulla(p: &str) -> R<Value> {
    let (c, mut bibbia) = apri_libero(p)?;
    let ultima = bibbia["ultima_modifica"].clone();
    let file = c.join("versioni").join(solo_nome(s(&ultima, "versione")));
    if !file.is_file() {
        return http(400, "Non c'è una modifica da annullare.");
    }
    let mut prima = leggi_json(&file)?;
    // le foto non fanno parte della modifica: quelle caricate dopo restano, quelle tolte non tornano (il file non c'è più)
    let (nomi_ora, nomi_prima) = (studio::nomi_di(&bibbia, "sceneggiatura"), studio::nomi_di(&prima, "sceneggiatura"));
    for voce in lista_mut(&mut bibbia, "materiali") {
        let di = lista(&prima, "materiali").iter().find(|v| v["file"] == voce["file"]).map(|v| st(v, "personaggio")).filter(|x| !x.is_empty());
        let era = || nomi_ora.iter().position(|x| nomi_ora.len() == nomi_prima.len() && voce["personaggio"] == x.as_str()).map(|n| nomi_prima[n].clone());
        if let Some(chi) = di.or_else(era) {
            voce["personaggio"] = chi.into();
        }
    }
    prima["materiali"] = bibbia.get("materiali").cloned().unwrap_or(json!([]));
    let vecchi = dentro(&prima, "prompt", "inquadrature").to_vec();
    studio::salva(&mut prima, &c)?;
    // col prompt di prima tornano buone anche la tavola e la clip fatte prima della modifica
    for (i, era) in dentro_mut(&mut prima, "prompt", "inquadrature").iter_mut().zip(vecchi) {
        for (campo, nome) in [("aggiornato_tavola", studio::nome_tavola(n(i, "numero"))), ("aggiornato_fine", studio::nome_fine(n(i, "numero"))), ("aggiornato", studio::nome_clip(n(i, "numero")))] {
            if quando(&c.join(nome)).is_none_or(|q| q < decimale(&ultima["quando"])) {
                i[campo] = era.get(campo).cloned().unwrap_or(0.into());
            }
        }
    }
    studio::salva(&mut prima, &c)?;
    rimonta_se_serve(p, &bibbia, prima, c)?;
    dettaglio(p)
}

fn materiali(d: &Domanda, metodo: &str, p: &str, resto: &[&str]) -> R<Value> {
    match (metodo, resto) {
        ("POST", []) => {
            #[derive(Deserialize)]
            struct Nuovi<'a> {
                #[serde(borrow)]
                materiali: Vec<Materiale<'a>>,
            }
            let nuovi = d.corpo::<Nuovi>()?.materiali;
            let (c, mut bibbia) = apri_libero(p)?;
            let voci = salva_materiali(&c, &nuovi)?;
            if let Some(v) = assicura(&mut bibbia, "materiali", json!([])).as_array_mut() {
                v.extend(voci);
            }
            if studio::primo_mancante(&bibbia).is_none() {
                for m in nuovi.iter().filter(|m| !m.personaggio.is_empty()) {
                    ritocchi::da_riportare(&mut bibbia, &format!("Le foto di {}", m.personaggio), "casting");
                }
            }
            studio::salva(&mut bibbia, &c)?;
        }
        ("PATCH", [nome]) => {
            #[derive(Deserialize)]
            struct Nota {
                nota: String,
            }
            let nota = d.corpo::<Nota>()?.nota;
            let (c, mut bibbia) = apri_libero(p)?;
            let Some(voce) = lista_mut(&mut bibbia, "materiali").iter_mut().find(|v| v["file"] == *nome) else { return http(404, "Materiale non trovato.") };
            voce["nota"] = nota.trim().into();
            studio::salva(&mut bibbia, &c)?;
        }
        ("DELETE", [nome]) => {
            let (c, mut bibbia) = apri_libero(p)?;
            if let Some(v) = assicura(&mut bibbia, "materiali", json!([])).as_array_mut() {
                v.retain(|v| v["file"] != *nome);
            }
            let nome = solo_nome(nome);
            if !nome.is_empty() {
                via(&c.join("materiali").join(&nome));
                via(&c.join("materiali/.ai").join(format!("{}.jpg", radice(Path::new(&nome)))));
            }
            studio::salva(&mut bibbia, &c)?;
        }
        _ => return http(405, "Method Not Allowed"),
    }
    dettaglio(p)
}

// --- Girare ----------------------------------------------------------------------------------

fn richiedi_motore(per_il_video: bool) -> R<()> {
    let (motore, modello) = chi_gira(if per_il_video { "video" } else { "immagini" });
    if motore.manuale() {
        return http(400, "Con il motore «a mano» tavole e clip le generi tu: copia il prompt e carica il file nell'inquadratura.");
    }
    if !motore.configurato() {
        return http(400, format!("{} non è collegato. {}. Lo sistemi in Modelli.", motore.nome(), s(&motore.stato(), "testo")));
    }
    if modello.is_empty() {
        return http(400, if per_il_video { "Manca il modello video: sceglilo in Modelli." } else { "Manca il modello per lo storyboard: sceglilo in Modelli." });
    }
    Ok(())
}

/// Un'inquadratura appena aggiunta non ha ancora un prompt: generarla spenderebbe crediti per niente.
fn richiedi_prompt(bibbia: &Value, numeri: &[i64]) -> R<()> {
    let vuote: Vec<String> = studio::scelte(bibbia, numeri).iter().filter(|i| st(i, "prompt").trim().is_empty()).map(|i| parola(&i["numero"])).collect();
    if vuote.is_empty() {
        return Ok(());
    }
    http(400, format!("Manca il prompt dell'inquadratura {}: scrivilo o fallo scrivere alla troupe con «Riporta nel film».", vuote.join(", ")))
}

#[derive(Deserialize)]
struct Voce {
    personaggio: String,
    voce: String,
}

fn richiedi_audio(ruolo: &str) -> R<()> {
    if !audio::attivo(ruolo) {
        return http(400, format!("Nessuno fa {}: scegli un modello in Modelli, alla voce Audio.", mestiere(ruolo)));
    }
    if !ha_ffmpeg() {
        return http(400, "Per l'audio serve ffmpeg: installalo e riprova.");
    }
    Ok(())
}

fn musica(d: &Domanda, metodo: &str, p: &str) -> R<Value> {
    match metodo {
        "POST" => {
            #[derive(Deserialize)]
            struct Richiesta {
                #[serde(default)]
                richiesta: String,
            }
            let richiesta = d.corpo::<Richiesta>()?.richiesta;
            richiedi_audio("musica")?;
            let (c, mut bibbia) = apri(p)?;
            avvia("musica", Some(p), move |lavoro| {
                let fatta = studio::genera_musica(&mut bibbia, &c, &richiesta)?;
                lavoro.conta(1, fatta as usize);
                if fatta && c.join("film.mp4").exists() { studio::rimonta(&bibbia, &c) } else { Ok(()) }
            })
        }
        "PUT" => {
            #[derive(Deserialize)]
            struct Volume {
                volume: String,
            }
            let volume = d.corpo::<Volume>()?.volume;
            if !studio::VOLUMI.iter().any(|v| v.0 == volume) {
                return http(400, "Il volume può essere basso, medio o alto.");
            }
            let (c, mut bibbia) = apri_libero(p)?;
            assicura(&mut bibbia, "musica", json!({}))["volume"] = volume.into();
            studio::salva(&mut bibbia, &c)?;
            in_montaggio(p, bibbia, c)
        }
        "DELETE" => {
            let (c, mut bibbia) = apri_libero(p)?;
            via(&c.join("musica.mp3"));
            togli_campo(&mut bibbia, "musica");
            studio::salva(&mut bibbia, &c)?;
            in_montaggio(p, bibbia, c)
        }
        _ => http(405, "Method Not Allowed"),
    }
}

fn doppiaggio(d: &Domanda, metodo: &str, p: &str, resto: &[&str]) -> R<Value> {
    match (metodo, resto) {
        ("POST", []) => {
            #[derive(Deserialize)]
            struct Quale {
                lingua: String,
            }
            let codice = d.corpo::<Quale>()?.lingua;
            richiedi_audio("voci")?;
            let (c, mut bibbia) = apri(p)?;
            let Some(nome) = audio::lingua(&codice).filter(|_| codice != studio::codice_film(&bibbia)) else { return http(400, "Scegli una lingua diversa da quella del film.") };
            if studio::battute_film(&bibbia).is_empty() {
                return http(400, "In questo film non parla nessuno: non c'è niente da doppiare.");
            }
            if !c.join("film.mp4").exists() {
                return http(400, "Prima monta il film: il doppiaggio rifà le voci su quello.");
            }
            if !audio::scelto("voci").is_some_and(|(x, m)| x.parla(&m, &codice)) {
                return http(400, format!("Il modello delle voci non parla {nome}: scegline un altro in Modelli."));
            }
            avvia("doppiaggio", Some(p), move |lavoro| {
                let fatti = studio::doppia(&mut bibbia, &c, &codice)?;
                lavoro.conta(studio::battute_film(&bibbia).len(), fatti);
                Ok(())
            })
        }
        ("DELETE", [lingua]) => {
            let (c, mut bibbia) = apri_libero(p)?;
            if audio::lingua(lingua).is_none() {
                return http(404, "Doppiaggio non trovato.");
            }
            via(&c.join(format!("film_{lingua}.mp4")));
            let sue = format!("voce_{lingua}_");
            nomi(&c).iter().filter(|x| x.starts_with(&sue) && x.ends_with(".mp3")).for_each(|x| via(&c.join(x)));
            if let Some(v) = bibbia.get_mut("doppiaggi") {
                togli_campo(v, lingua);
            }
            studio::salva(&mut bibbia, &c)?;
            dettaglio(p)
        }
        _ => http(405, "Method Not Allowed"),
    }
}

#[derive(Deserialize)]
struct FileCaricato<'a> {
    nome: String,
    #[serde(borrow)]
    dati: Testo<'a>,
}

impl FileCaricato<'_> {
    /// Decodificato mentre si scrive: una clip pesante non sta in memoria due volte.
    fn scrivi(&self, dove: &Path) -> R<()> {
        let dati = self.dati.split_once(',').map_or(&*self.dati, |x| x.1);
        let mut lettore = base64::read::DecoderReader::new(dati.as_bytes(), &BASE64_STANDARD);
        let arrivo = FileProvvisorio(con_nome(dove, &format!(".arrivo-{}", a_caso(8))));
        std::io::copy(&mut lettore, &mut File::create(&arrivo.0)?).or_else(|_| http(400, format!("Il file {} non è leggibile.", self.nome)))?;
        std::fs::rename(&arrivo.0, dove)?;
        Ok(())
    }
}

/// Un file fatto altrove: una tavola, una clip o una battuta recitata da te per un'inquadratura, oppure la musica del film (numero 0).
fn carica_file(p: &str, tipo: &str, numero: i64, corpo: FileCaricato) -> R<Value> {
    let (c, mut bibbia) = apri_libero(p)?;
    let numeri = numeri_di(&bibbia);
    let est = estensione(Path::new(&corpo.nome));
    let ammesse: &[&str] = match tipo {
        "tavola" | "fine" => &[".jpg", ".jpeg", ".png", ".webp"],
        "clip" => &[".mp4", ".mov", ".m4v", ".webm"],
        "voce" | "musica" => &[".mp3", ".wav", ".m4a", ".aac", ".ogg", ".flac", ".webm"],
        _ => &[],
    };
    if ammesse.is_empty() || tipo != "musica" && !numeri.contains(&numero) {
        return http(404, "Inquadratura non trovata.");
    }
    if !ammesse.contains(&est.as_str()) {
        return http(400, format!("Qui servono file {}.", ammesse.join(", ")));
    }
    match tipo {
        "voce" | "musica" => {
            let arrivato = FileProvvisorio(c.join(format!(".caricato{est}")));
            corpo.scrivi(&arrivato.0)?;
            audio::in_mp3(&arrivato.0, &if tipo == "voce" { studio::registrata(&c, numero) } else { c.join("musica.mp3") })?;
            if tipo == "musica" {
                let volume = volume_o_media(&bibbia);
                bibbia["musica"] = json!({"volume": volume, "caricata": corpo.nome});
                studio::salva(&mut bibbia, &c)?;
            }
            if c.join("film.mp4").exists() {
                studio::rimonta(&bibbia, &c)?;
            }
        }
        _ => {
            let che = pezzetto(tipo, numero)?;
            corpo.scrivi(&c.join(che.file()))?;
            studio::messo_a_mano(&c, che)?;
            rimonta_con_la_clip(&bibbia, &c, tipo)?;
        }
    }
    dettaglio(p)
}

fn pezzetto(tipo: &str, numero: i64) -> R<studio::Pezzetto> {
    Ok(match tipo {
        "tavola" => studio::Pezzetto::Inizio(numero),
        "fine" => studio::Pezzetto::Fine(numero),
        "clip" => studio::Pezzetto::Clip(numero),
        _ => return http(404, "Not Found"),
    })
}

/// Con tutte le clip pronte il film si rimonta da solo.
fn rimonta_con_la_clip(bibbia: &Value, c: &Path, tipo: &str) -> R<()> {
    if tipo == "clip" && studio::clip_girate(bibbia, c).len() == numeri_di(bibbia).len() && ha_ffmpeg() {
        studio::rimonta(bibbia, c)?;
    }
    Ok(())
}

fn scegli_tentativo(p: &str, tipo: &str, numero: i64, quale: i64) -> R<Value> {
    let (c, mut bibbia) = apri_libero(p)?;
    let che = pezzetto(tipo, numero)?;
    let mut rapporto = studio::leggi_rapporto(&c, che);
    studio::usa_tentativo(&mut bibbia, &c, &mut rapporto, che, quale)?;
    rimonta_con_la_clip(&bibbia, &c, tipo)?;
    dettaglio(p)
}

/// Il volume che la musica aveva già, se no «media».
fn volume_o_media(bibbia: &Value) -> String {
    let v = st(&bibbia["musica"], "volume");
    if v.is_empty() { "media".into() } else { v }
}

// --- Esportare e importare --------------------------------------------------------------------

fn tempo_srt(secondi: f64) -> String {
    let ms = (secondi * 1000.0).round_ties_even() as i64;
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// Una battuta per inquadratura, con i tempi presi dalle durate della regia.
fn sottotitoli(bibbia: &Value, lingua: &str) -> String {
    let tradotte = &bibbia["doppiaggi"][lingua]["battute"];
    let (mut blocchi, mut inizio) = (vec![], 0.0);
    for i in dentro(bibbia, "regia", "inquadrature") {
        let durata = decimale(&i["durata_secondi"]);
        if vero(&i["battuta"]) {
            let tradotta = &tradotte[parola(&i["numero"])]["testo"];
            let testo = parola(if vero(tradotta) { tradotta } else { &i["battuta"] });
            blocchi.push(format!("{}\n{} --> {}\n{testo}\n", blocchi.len() + 1, tempo_srt(inizio + 0.3), tempo_srt(inizio + durata - 0.2)));
        }
        inizio += durata;
    }
    blocchi.join("\n")
}

fn elenco_prompt(bibbia: &Value) -> String {
    let formato = bibbia["brief"].get("formato").map_or("16:9".into(), parola);
    let mut righe = vec![format!("{} — prompt per {} ({formato})", titolo_o(bibbia, ""), studio::motore().nome()), String::new()];
    for i in dentro(bibbia, "prompt", "inquadrature") {
        righe.extend([format!("#{} · {}s", parola(&i["numero"]), parola(&i["durata_secondi"])), parola(&i["prompt"]), String::new()]);
    }
    righe.join("\n")
}

/// Uno zip in output/.esportazioni. Video, immagini e suoni sono già compressi: si copiano e basta.
fn comprimi(c: &Path, file: &[String], nome: &str) -> R<PathBuf> {
    let uscita = output().join(".esportazioni").join(nome);
    std::fs::create_dir_all(output().join(".esportazioni"))?;
    let rotto = |e: zip::result::ZipError| Errore::Detto(format!("non riesco a preparare lo zip: {e}"));
    let parziale = FileProvvisorio(con_nome(&uscita, &format!(".{}.zip", a_caso(8))));
    let mut z = zip::ZipWriter::new(std::io::BufWriter::new(File::create(&parziale.0)?));
    for f in file {
        let comprimibile = [".json", ".md", ".txt", ".wav", ".pdf"].contains(&estensione(Path::new(f)).as_str());
        let come = if comprimibile { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored };
        let come = zip::write::SimpleFileOptions::default().compression_method(come).large_file(peso(&c.join(f)) >= u32::MAX as u64);
        z.start_file(f.as_str(), come).map_err(rotto)?;
        std::io::copy(&mut File::open(c.join(f))?, &mut z)?;
    }
    z.finish().map_err(rotto)?;
    std::fs::rename(&parziale.0, &uscita)?;
    Ok(uscita)
}

/// Tutti i file del film, con il loro posto; non le copie ridotte per gli agenti, che si rifanno.
fn tutti_i_file(c: &Path, dove: &str, elenco: &mut Vec<String>) {
    for x in nomi(&c.join(dove)) {
        let f = if dove.is_empty() { x.clone() } else { format!("{dove}/{x}") };
        if c.join(&f).is_file() {
            elenco.push(f);
        } else if x != ".ai" {
            tutti_i_file(c, &f, elenco);
        }
    }
}

fn esporta(p: &str, tipo: &str, lingua: &str) -> R<Esito> {
    let (c, bibbia) = apri(p)?;
    let mut base = studio::nome_cartella(&titolo_o(&bibbia, p));
    if !lingua.is_empty() {
        let Some(nome) = audio::lingua(lingua).filter(|_| bibbia["doppiaggi"].get(lingua).is_some()) else { return http(404, "In questa lingua il film non c'è ancora.") };
        base += &format!("-{nome}");
    }
    match tipo {
        "film" => {
            let film = c.join(if lingua.is_empty() { "film.mp4".into() } else { format!("film_{lingua}.mp4") });
            if !film.exists() {
                return http(404, "Il film non è ancora stato montato.");
            }
            Ok(Esito::file(film).da_salvare(format!("{base}.mp4")))
        }
        "script" => Ok(file_o_niente(c.join("script.md"))?.da_salvare(format!("{base}-script.md"))),
        "prompt" => Ok(Esito::dati("x.txt", elenco_prompt(&bibbia).into_bytes()).da_salvare(format!("{base}-prompt.txt"))),
        "srt" => Ok(Esito::dati("x.srt", sottotitoli(&bibbia, lingua).into_bytes()).da_salvare(format!("{base}.srt"))),
        "media" => {
            let ci_sono = nomi(&c);
            let quali = |inizio: &str, fine: &str| ci_sono.iter().filter(|x| x.starts_with(inizio) && x.ends_with(fine)).cloned().collect::<Vec<_>>();
            let file = [quali("clip_", ".mp4"), quali("storyboard_", ".jpg"), quali("fine_", ".jpg"), quali("film.mp4", "")].concat();
            if file.is_empty() {
                return http(404, "Non ci sono ancora clip o storyboard da esportare.");
            }
            let nome = format!("{base}-media.zip");
            Ok(Esito::file(comprimi(&c, &file, &nome)?).da_salvare(nome))
        }
        "pacchetto" => {
            let mut file = vec![];
            tutti_i_file(&c, "", &mut file);
            let nome = format!("{base}.troupe.zip");
            Ok(Esito::file(comprimi(&c, &file, &nome)?).da_salvare(nome))
        }
        _ => http(404, "Esportazione sconosciuta."),
    }
}

/// Riapre un pacchetto .troupe.zip esportato da Troupe (anche da un altro computer).
fn importa(corpo: FileCaricato) -> R<Value> {
    let provvisoria = Provvisoria::nuova(&output(), ".nuovo-")?; // se qualcosa va storto non resta un film a metà
    let arrivato = FileProvvisorio(provvisoria.0.join(".zip"));
    corpo.scrivi(&arrivato.0)?;
    let storto = |_| Errore::Http(400, "Il file non è uno zip valido.".into());
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(File::open(&arrivato.0)?)).map_err(storto)?;
    let bibbia = z.file_names().flatten().filter(|x| x.ends_with("bibbia.json")).min_by_key(|x| (x.len(), x.to_string())).map(String::from);
    let Some(inizio) = bibbia.as_deref().and_then(|x| x.strip_suffix("bibbia.json")) else { return http(400, "Questo zip non contiene un progetto di Troupe.") };
    let dentro_al_film = provvisoria.0.join("film");
    for n in 0..z.len() {
        let mut f = z.by_index(n).map_err(storto)?;
        let nome = f.name().map_err(storto)?.to_string();
        let Some(nome) = nome.strip_prefix(inizio).filter(|x| !x.is_empty() && !x.ends_with('/')) else { continue };
        let Ok(dove) = sotto(&dentro_al_film, nome.split('/')) else { continue }; // percorsi che escono dalla cartella: ignorati
        std::fs::create_dir_all(dove.parent().unwrap_or(&dentro_al_film))?;
        std::io::copy(&mut f, &mut File::create(dove)?).or_else(|_| http(400, "Il file non è uno zip valido."))?;
    }
    let titolo = titolo_o(&leggi_json(&dentro_al_film.join("bibbia.json"))?, &radice(Path::new(&corpo.nome)));
    let destinazione = cartella_libera(&titolo);
    std::fs::rename(&dentro_al_film, &destinazione)?;
    Ok(json!({"id": nome_file(&destinazione)}))
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn percorsi_che_restano_dentro() {
        let c = Path::new("/film");
        assert_eq!(sotto(c, "a/b.jpg".split('/')).unwrap(), Path::new("/film/a/b.jpg"));
        for storto in ["..", "../x", "a/../../x", "/etc", "", ".", "a//b", "c\\d"] {
            assert!(sotto(c, storto.split('/')).is_err(), "{storto}");
        }
        assert!(sotto(c, std::iter::once("a/b")).is_err());
    }

    #[test]
    fn i_sottotitoli() {
        let b = json!({"regia": {"inquadrature": [{"numero": 1, "durata_secondi": 5}, {"numero": 2, "durata_secondi": 4, "battuta": "Ciao"}]},
                       "doppiaggi": {"en": {"battute": {"2": {"testo": "Hi"}}}}});
        assert_eq!(sottotitoli(&b, ""), "1\n00:00:05,300 --> 00:00:08,800\nCiao\n");
        assert_eq!(sottotitoli(&b, "en"), "1\n00:00:05,300 --> 00:00:08,800\nHi\n");
    }

    #[test]
    fn i_file_delle_inquadrature_tolte_non_contano() {
        let b = json!({"prompt": {"inquadrature": [{"numero": 2}]}});
        let nomi = ["clip_01.mp4", "clip_02.mp4", "voce_en_01.mp3", "film.mp4"].map(String::from).to_vec();
        assert_eq!(solo_del_film(&b, nomi), ["clip_02.mp4", "film.mp4"]);
    }
}
