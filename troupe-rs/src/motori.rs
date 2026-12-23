//! Motori di generazione video e immagini.
//!
//! Troupe non parla direttamente con Higgsfield: parla con un "motore". Oggi ce ne sono cinque:
//! - Higgsfield, abbonamento: il programma ufficiale `higgsfield` collegato al tuo account, crediti del piano;
//! - Higgsfield, API: chiave API e credito prepagato in dollari;
//! - Troupe: modelli gratuiti scaricati dalla pagina Modelli, girano sul tuo computer senza altri programmi;
//! - ComfyUI: modelli gratuiti che girano sul tuo computer, uno per ogni flusso nella cartella flussi;
//! - A mano: Troupe ti dà i prompt, tu generi dove vuoi e ricarichi le clip.
//!
//! Per aggiungerne un altro (Runway, Luma, fal.ai...) basta un `impl Motore` qui sotto e una voce in MOTORI.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration};

use serde_json::{json, Value};

use crate::base::*;
use crate::registro::log;
use crate::{fermate, flussi, fornitori, modelli, rx, visivi};

const DURATA_CACHE: f64 = 24.0 * 3600.0; // il catalogo si rilegge una volta al giorno, o quando premi Aggiorna

fn file_cache(id: &str) -> PathBuf {
    casa().join("cache").join(format!("{id}.json"))
}

fn dalla_cache(id: &str, forza: bool) -> Option<Value> {
    let file = file_cache(id);
    if forza || ora() - quando(&file)? >= DURATA_CACHE {
        return None;
    }
    leggi_json(&file).ok()
}

fn in_cache(id: &str, catalogo: &Value) -> R<()> {
    std::fs::create_dir_all(casa().join("cache"))?;
    scrivi_sicuro(&file_cache(id), &json_bello(catalogo, 1))
}

/// Il formato ammesso più vicino a quello chiesto.
fn formato_vicino(formato: &str, ammessi: &[Value]) -> String {
    let rapporto = |f: &str| f.split_once(':').and_then(|(l, a)| Some(l.parse::<f64>().ok()? / a.parse::<f64>().ok()?));
    let Some(voluto) = rapporto(formato) else { return formato.into() };
    let distanza = |f: &str| rapporto(f).map_or(f64::INFINITY, |r| (r - voluto).abs());
    let scelto = ammessi.iter().filter_map(Value::as_str).min_by(|a, b| distanza(a).total_cmp(&distanza(b))).unwrap_or(formato);
    if scelto != formato {
        log(format!("   ℹ️  Il modello non fa il {formato}: uso il {scelto}"));
    }
    scelto.into()
}

fn durata_vicina(durata: i64, ammesse: &[i64]) -> i64 {
    ammesse.iter().copied().min_by_key(|d| (d - durata).abs()).unwrap_or(durata)
}

pub fn durate_di(info: &Value) -> Vec<i64> {
    lista(info, "durate").iter().map(intero).collect()
}

/// Le durate possibili: un elenco fisso (5, 10) oppure un intervallo (da 3 a 15 secondi).
fn durate_ammesse(campo: &Value) -> Vec<i64> {
    if !lista(campo, "enum").is_empty() {
        let mut v: Vec<i64> = lista(campo, "enum").iter().filter_map(|v| parola(v).parse::<f64>().ok()).filter(|x| *x >= 0.0).map(|x| x as i64).collect();
        v.sort();
        return v;
    }
    if campo["minimum"].is_number() && campo["maximum"].is_number() {
        return (n(campo, "minimum")..=n(campo, "maximum")).collect();
    }
    vec![]
}

/// Dalle regole del modello: quante foto di riferimento accetta e come convivono con la tavola di partenza.
/// "condivisi": la tavola conta nel massimo; "esclusivi": o la tavola o le foto.
fn limiti_riferimenti(regole: &[Value]) -> (Option<i64>, &'static str) {
    let (mut massimo, mut convivenza) = (None, "insieme");
    for r in regole {
        let cel = s(r, "cel");
        let prima = cel.split("<=").next().unwrap_or("");
        if let Some(t) = rx!(r"size\(params\.image_references\)[^<]*?<=\s*(\d+)").captures(cel).filter(|_| !prima.contains("video_references")) {
            massimo = t[1].parse().ok();
            if prima.contains("start_image") {
                convivenza = "condivisi";
            }
        }
        if cel.contains("start_image == null") && cel.contains("image_references") && rx!("cannot be (combined|mixed)").is_match(s(r, "message")) {
            convivenza = "esclusivi";
        }
    }
    (massimo, convivenza)
}

/// Per i modelli con più modalità (Kling 4.0, Seedance 2.5): quella adatta a cosa gli passiamo.
fn scegli_modo(modi: &[Value], partenza: bool, riferimenti: bool) -> Option<&'static str> {
    let preferenze: &[&str] = match (partenza, riferimenti) {
        (true, false) => &["image-to-video", "i2v"],
        (_, true) => &["reference-to-video", "omni_reference", "image-to-video"],
        _ => &["text-to-video", "t2v"],
    };
    preferenze.iter().copied().find(|m| modi.iter().any(|x| x == m))
}

/// Una clip da girare.
#[derive(Default)]
pub struct Ripresa<'a> {
    pub modello: &'a str,
    pub prompt: &'a str,
    pub formato: &'a str,
    pub durata: i64,
    /// La tavola come primo fotogramma.
    pub immagine: Option<PathBuf>,
    /// L'ultimo fotogramma: la tavola dopo.
    pub fine: Option<PathBuf>,
    /// Foto di personaggi e prodotto.
    pub riferimenti: Vec<PathBuf>,
    /// Senza audio: lo facciamo a parte.
    pub muto: bool,
    /// std, pro o 4k, per i modelli che la offrono.
    pub qualita: String,
    /// La battuta già registrata, per i modelli che muovono la bocca a tempo (labiale).
    pub voce: Option<PathBuf>,
}

/// Una tavola da disegnare.
pub struct Disegno<'a> {
    pub modello: &'a str,
    pub prompt: &'a str,
    pub formato: &'a str,
    pub riferimenti: Vec<PathBuf>,
}

/// Variabile, etichetta e aiuto.
pub type Campo = (&'static str, &'static str, &'static str);

pub trait Motore: Sync {
    fn id(&self) -> &'static str;
    fn nome(&self) -> &'static str;
    fn descrizione(&self) -> &'static str;
    fn chiavi(&self) -> &'static [Campo] {
        &[]
    }
    /// Come le chiavi, ma non segrete (un indirizzo).
    fn opzioni(&self) -> &'static [Campo] {
        &[]
    }
    /// Come ci si arriva: "locale", "abbonamento" o "api".
    fn accesso(&self) -> &'static str {
        "locale"
    }
    /// Le clip le genera l'utente e le ricarica in Troupe.
    fn manuale(&self) -> bool {
        false
    }
    /// Sa fare anche voci e suoni, per l'audio a parte.
    fn audio(&self) -> bool {
        false
    }
    /// Cosa mostrare nella pagina: collegato o no, con una frase e (se si sa) il saldo crediti.
    fn stato(&self) -> Value;
    fn configurato(&self) -> bool {
        self.stato()["collegato"] == true
    }
    /// Crediti di una clip, se il motore sa stimarli.
    fn stima_crediti(&self, _modello: &str, _formato: &str, _durata: i64) -> Option<f64> {
        None
    }
    /// {"video": [...], "immagini": [...]}; ogni voce: id, nome, durate, formati, da_immagine.
    fn catalogo(&self, forza: bool) -> R<Value>;
    fn modello(&self, id: &str) -> Option<Value> {
        let c = self.catalogo(false).ok()?;
        ["video", "immagini"].iter().flat_map(|t| lista(&c, t)).find(|m| m["id"] == id).cloned()
    }
    fn genera_video(&self, r: &Ripresa, file: &Path) -> R<bool>;
    fn genera_immagine(&self, d: &Disegno, file: &Path) -> R<bool>;
}

fn stato(collegato: bool, testo: impl Into<String>) -> Value {
    json!({"collegato": collegato, "saldo": null, "testo": testo.into()})
}

fn salva_risposta(file: &Path, risposta: &Value) -> String {
    let nome = format!("risposta_{}.json", radice(file));
    let _ = std::fs::write(con_nome(file, &nome), json_bello(risposta, 2));
    nome
}

// --- Higgsfield con la chiave API ---------------------------------------------------------

pub struct Higgsfield;

const HF_DOCS: &str = "https://docs.higgsfield.ai/docs/models/";
const HF_API: &str = "https://api.higgsfield.ai";

struct Flusso {
    tipo: &'static str,
    famiglia: String,
    nome: String,
    url: String,
    id: String,
}

impl Higgsfield {
    fn chiave() -> String {
        let intera = env("HF_KEY");
        let (chiave, segreto) = (env("HF_API_KEY"), env("HF_API_SECRET"));
        if intera.is_empty() && !chiave.is_empty() && !segreto.is_empty() { format!("{chiave}:{segreto}") } else { intera }
    }

    // Higgsfield non ha una chiamata "elenca modelli", ma la sua documentazione ufficiale è pubblicata anche in un formato
    // leggibile dai programmi: ogni modello ha una pagina con l'identificativo e lo schema JSON dei parametri.
    fn leggi(url: &str) -> R<String> {
        let r = chiama("GET", url, &[], None, 20.0).and_then(corpo_di).map_err(|_| Errore::Detto("la documentazione di Higgsfield non risponde: controlla la connessione".into()))?;
        Ok(String::from_utf8_lossy(&r).into_owned())
    }

    fn famiglie(indice: &str) -> R<Vec<String>> {
        let testo = Self::leggi(&format!("{HF_DOCS}{indice}"))?;
        let mut v: Vec<String> = rx!(r"\((https://docs\.higgsfield\.ai/docs/models/[a-z0-9.-]+\.md)\)").captures_iter(&testo).map(|c| c[1].to_string()).collect();
        v.sort();
        v.dedup();
        Ok(v)
    }

    fn flussi(tipo: &'static str, url: &str) -> R<Vec<Flusso>> {
        let testo = Self::leggi(url)?;
        let famiglia = rx!(r"(?m)^# (.+?) API\s*$").captures(&testo).map(|c| c[1].to_string()).unwrap_or_else(|| radice(Path::new(url)));
        let righe = rx!(r"\| \[([^\]]+)\]\((https://[^)]+\.md)\) \| `POST /([^`]+)` \|").captures_iter(&testo);
        Ok(righe.map(|c| Flusso { tipo, famiglia: famiglia.clone(), nome: c[1].into(), url: c[2].into(), id: c[3].into() }).collect())
    }

    fn schema(url: &str) -> R<Value> {
        let testo = Self::leggi(url)?;
        let Some(blocco) = rx!(r"(?s)> ```json[^\n]*\n(.*?)\n> ```").captures(&testo) else { return Ok(json!({})) };
        let righe: Vec<&str> = blocco[1].lines().map(|r| r.strip_prefix("> ").unwrap_or_else(|| r.trim_start_matches('>'))).collect();
        Ok(serde_json::from_str(&righe.join("\n"))?)
    }

    fn costruisci() -> R<Value> {
        let mut famiglie = Vec::new();
        for (tipo, indice) in [("video", "video-generation.md"), ("immagini", "image-generation.md")] {
            famiglie.extend(Self::famiglie(indice)?.into_iter().map(|u| (tipo, u)));
        }
        let mut trovati = Vec::new();
        for elenco in insieme(8, &famiglie, |(tipo, u)| Self::flussi(tipo, u)) {
            trovati.extend(elenco?);
        }
        let mut tutti: Vec<(&Flusso, bool, Option<String>, Value)> = Vec::new();
        for (f, schema) in trovati.iter().zip(insieme(8, &trovati, |f| Self::schema(&f.url))) {
            let schema = schema?;
            let mut richiesti: Vec<&str> = lista(&schema, "required").iter().filter_map(Value::as_str).collect();
            richiesti.sort();
            let campo = richiesti.iter().find(|c| c.contains("image") && !c.contains("video")).map(|c| c.to_string());
            let p = &schema["properties"];
            let misure = json!({"durate": durate_ammesse(&p["duration"]), "formati": lista(&p["aspect_ratio"], "enum")});
            tutti.push((f, richiesti.iter().all(|r| *r == "prompt"), campo, misure));
        }
        // In Troupe si parte sempre da un prompt: teniamo i modelli che funzionano col solo testo.
        let scelti = |tipo: &str| {
            let mut v: Vec<Value> = tutti
                .iter()
                .filter(|t| t.0.tipo == tipo && t.1)
                .map(|(f, _, _, misure)| {
                    // Il gemello "da immagine" dello stesso modello: serve per partire dallo storyboard.
                    let altro = f.id.replace("text-to-video", "image-to-video");
                    let gemello = tutti.iter().find(|g| altro != f.id && g.0.id == altro && g.2.is_some());
                    json!({"id": f.id, "nome": format!("{} · {}", f.famiglia, f.nome), "durate": misure["durate"], "formati": misure["formati"],
                           "da_immagine": gemello.map(|g| &g.0.id), "campo_immagine": gemello.and_then(|g| g.2.as_ref())})
                })
                .collect();
            v.sort_by(|a, b| s(a, "nome").cmp(s(b, "nome")));
            v
        };
        Ok(json!({"video": scelti("video"), "immagini": scelti("immagini"), "aggiornato": ora()}))
    }

    /// Una chiamata all'API; un attimo di traffico si supera da solo.
    fn chiedi(metodo: &str, url: &str, corpo: Option<&Value>) -> R<Value> {
        let autorizza = format!("Key {}", Self::chiave());
        let corpo = corpo.map(|c| c.to_string());
        let mut volte = 0;
        loop {
            let esito = chiama(metodo, url, &[("Authorization", &autorizza), ("Content-Type", "application/json")], corpo.as_deref().map(str::as_bytes), 90.0);
            match esito.and_then(json_di) {
                Ok(v) => return Ok(v),
                Err(Rete::Stato(408 | 429 | 500 | 502..=504, _)) if volte < 3 => {
                    std::thread::sleep(Duration::from_millis(200 << volte));
                    volte += 1;
                }
                Err(Rete::Stato(c @ (401 | 402), t)) => return detto(format!("Higgsfield: {}", fornitori::errore_chiaro(Some(c), &t))),
                Err(e) => {
                    let v: Value = serde_json::from_str(e.testo()).unwrap_or_default();
                    let motivo = ["detail", "details", "message", "error"].iter().map(|k| &v[*k]).find(|x| vero(x)).map(parola);
                    return detto(format!("Higgsfield non ha accettato la richiesta: {}", taglia(&motivo.unwrap_or_else(|| e.testo().into()), 300)));
                }
            }
        }
    }

    fn carica(file: &Path) -> R<String> {
        let tipo = crate::studio::tipo_immagine(file).unwrap_or("image/jpeg");
        let r = Self::chiedi("POST", &format!("{HF_API}/files/generate-upload-url"), Some(&json!({"content_type": tipo})))?;
        let mut testa: Vec<(&str, &str)> = r["upload_headers"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.as_str(), v.as_str()?))).collect();
        if !testa.iter().any(|t| t.0.eq_ignore_ascii_case("content-type")) {
            testa.push(("Content-Type", tipo));
        }
        chiama("PUT", s(&r, "upload_url"), &testa, Some(&std::fs::read(file)?), 90.0).map_err(|e| Errore::Detto(format!("Higgsfield non ha accettato l'immagine: {}", taglia(e.testo(), 200))))?;
        Ok(st(&r, "public_url"))
    }

    /// La forma della risposta cambia tra modelli: cerchiamo il primo indirizzo del tipo giusto.
    fn trova_url(v: &Value, estensioni: &[&str], chiavi: &[&str]) -> Option<String> {
        match v {
            Value::String(u) => estensioni.contains(&estensione(Path::new(u.split('?').next()?)).trim_start_matches('.')).then(|| u.clone()),
            Value::Array(a) => a.iter().find_map(|x| Self::trova_url(x, estensioni, chiavi)),
            Value::Object(o) => chiavi
                .iter()
                .filter_map(|k| o.get(*k))
                .chain(o.values())
                .find_map(|x| Self::trova_url(x, estensioni, chiavi))
                .or_else(|| o.get("url")?.as_str().map(String::from)),
            _ => None,
        }
    }

    fn genera(&self, endpoint: &str, argomenti: &Value, file: &Path, estensioni: &[&str], chiavi: &[&str]) -> R<bool> {
        let lavoro = Self::chiedi("POST", &format!("{HF_API}/{}", endpoint.trim_start_matches('/')), Some(argomenti))?;
        let url = lavoro["status_url"].as_str().map(String::from).unwrap_or_else(|| format!("{HF_API}/requests/{}/status", s(&lavoro, "request_id")));
        let mut prima = String::new();
        let risultato = loop {
            let r = Self::chiedi("GET", &url, None)?;
            let ora = st(&r, "status").to_lowercase();
            if ora != prima {
                log(match ora.as_str() {
                    "queued" => "   … in coda su Higgsfield",
                    "in_progress" => "   … in lavorazione su Higgsfield",
                    "nsfw" => "   ⚠️  Higgsfield l'ha bloccata come contenuto non adatto. Riformula il prompt.",
                    "failed" => "   ⚠️  Higgsfield non è riuscita a generarla",
                    "canceled" | "cancelled" => "   ⚠️  Il lavoro è stato annullato su Higgsfield",
                    _ => "   … fatta, la scarico",
                });
                prima = ora.clone();
            }
            if matches!(ora.as_str(), "completed" | "nsfw" | "canceled" | "cancelled" | "failed") {
                break r;
            }
            std::thread::sleep(Duration::from_millis(500));
        };
        let Some(url) = Self::trova_url(&risultato, estensioni, chiavi).filter(|_| prima == "completed") else {
            if prima == "completed" {
                log(format!("   ⚠️  Non trovo l'URL nella risposta: salvata in {}", salva_risposta(file, &risultato)));
            }
            return Ok(false);
        };
        scarica_file(&url, file)?;
        Ok(true)
    }

    /// Porta formato e durata ai valori che il modello accetta davvero.
    fn adatta(info: &Option<Value>, argomenti: &mut Value, formato: &str, durata: Option<i64>) {
        let Some(info) = info else {
            argomenti["aspect_ratio"] = formato.into();
            if let Some(d) = durata {
                argomenti["duration"] = d.into();
            }
            return;
        };
        if !lista(info, "formati").is_empty() {
            argomenti["aspect_ratio"] = formato_vicino(formato, lista(info, "formati")).into();
        }
        if let Some(d) = durata.filter(|_| !lista(info, "durate").is_empty()) {
            argomenti["duration"] = durata_vicina(d, &durate_di(info)).into();
        }
    }
}

impl Motore for Higgsfield {
    fn id(&self) -> &'static str { "higgsfield" }
    fn nome(&self) -> &'static str { "Higgsfield, API" }
    fn descrizione(&self) -> &'static str { "Con la chiave API e il credito prepagato in dollari della console di Higgsfield." }
    fn accesso(&self) -> &'static str { "api" }
    fn chiavi(&self) -> &'static [Campo] {
        &[("HF_KEY", "Chiave Higgsfield", "Nel formato chiave:segreto, dalla sezione API di console.higgsfield.ai.")]
    }
    fn stato(&self) -> Value {
        let pronto = !Self::chiave().is_empty();
        stato(pronto, if pronto { "Chiave presente" } else { "Manca la chiave" })
    }
    fn catalogo(&self, forza: bool) -> R<Value> {
        if let Some(c) = dalla_cache(self.id(), forza) {
            return Ok(c);
        }
        let c = Self::costruisci()?;
        if lista(&c, "video").is_empty() {
            return detto("la documentazione di Higgsfield non ha restituito modelli");
        }
        in_cache(self.id(), &c)?;
        Ok(c)
    }
    fn genera_video(&self, r: &Ripresa, file: &Path) -> R<bool> {
        let info = self.modello(r.modello);
        let (mut endpoint, mut argomenti) = (r.modello.to_string(), json!({"prompt": r.prompt}));
        if let (Some(tavola), Some(i)) = (&r.immagine, info.as_ref().filter(|i| vero(&i["da_immagine"]))) {
            log("   🖼️  Parto dallo storyboard come primo fotogramma");
            endpoint = st(i, "da_immagine");
            argomenti[s(i, "campo_immagine")] = Self::carica(tavola)?.into();
        }
        Self::adatta(&info, &mut argomenti, r.formato, Some(r.durata));
        self.genera(&endpoint, &argomenti, file, &["mp4", "mov", "webm"], &["video", "videos"])
    }
    fn genera_immagine(&self, d: &Disegno, file: &Path) -> R<bool> {
        let mut argomenti = json!({"prompt": d.prompt});
        Self::adatta(&self.modello(d.modello), &mut argomenti, d.formato, None);
        self.genera(d.modello, &argomenti, file, &["jpg", "jpeg", "png", "webp"], &["images", "image"])
    }
}

// --- Higgsfield con l'abbonamento: il programma ufficiale `higgsfield` (npm i -g @higgsfield/cli) ---

#[derive(Default)]
struct Ricordi {
    stato: Option<(f64, Value)>,
    costi: Vec<((String, String, i64), Option<f64>)>,
    voci: Option<Vec<Value>>,
    qualita_negate: Vec<String>,
}

#[derive(Default)]
pub struct HiggsfieldAbbonamento {
    ricordi: Mutex<Ricordi>,
}

/// Stati finali senza risultato, con la spiegazione per l'utente.
const SPIEGAZIONI: [(&str, &str); 2] = [
    ("ip_detected", "Higgsfield l'ha bloccata per possibile violazione di diritti d'autore (personaggi, marchi o volti famosi nel prompt o nelle foto di riferimento). Togli quei riferimenti e riprova."),
    ("nsfw", "Higgsfield l'ha bloccata come contenuto non adatto. Riformula il prompt."),
];

/// Tutti i valori di `chiave` in una risposta annidata (lavori singoli o gruppi di lavori).
fn cerca_tutti<'a>(v: &'a Value, chiave: &str, trovati: &mut Vec<&'a Value>) {
    match v {
        Value::Object(o) => {
            trovati.extend(o.get(chiave).filter(|x| vero(x)));
            o.values().for_each(|x| cerca_tutti(x, chiave, trovati));
        }
        Value::Array(a) => a.iter().for_each(|x| cerca_tutti(x, chiave, trovati)),
        _ => {}
    }
}

impl HiggsfieldAbbonamento {
    fn programma() -> Option<PathBuf> {
        trova_programma("higgsfield")
    }

    /// Lancia `higgsfield ... --json`; in caso di errore, il messaggio del programma.
    fn esegui(&self, argomenti: &[&str], attesa: u64) -> Result<Value, Intoppo> {
        let mut c = comando(Self::programma().unwrap_or("higgsfield".into()));
        c.args(argomenti).arg("--json");
        let u = esegui(c, None, Some(Duration::from_secs(attesa)))?;
        if u.codice != 0 || u.testo.trim().is_empty() {
            let messaggio = if u.errori.is_empty() { &u.testo } else { &u.errori };
            let errore = messaggio.trim().lines().find(|r| r.starts_with("Error")).map(|r| r.trim_start_matches("Error: ").to_string());
            return Err(Intoppo::Errore(Errore::Detto(errore.unwrap_or_else(|| taglia(&messaggio.trim().replace('\n', " "), 300).into()))));
        }
        serde_json::from_str(&u.testo).map_err(|e| Intoppo::Errore(e.into()))
    }

    fn chiedi(&self, argomenti: &[&str], attesa: u64) -> R<Value> {
        self.esegui(argomenti, attesa).map_err(|e| match e {
            Intoppo::Errore(e) => e,
            Intoppo::Tempo => Errore::Detto("Higgsfield non ha risposto in tempo: riprova".into()),
        })
    }

    pub fn accedi(&self) -> R<()> {
        let mut c = comando(Self::programma().unwrap_or("higgsfield".into()));
        c.args(["auth", "login"]);
        chiudi(&self.ricordi).stato = None;
        fornitori::lancia(c)
    }

    fn costruisci(&self) -> R<Value> {
        let mut catalogo = json!({"aggiornato": ora()});
        for (tipo, chiave) in [("video", "video"), ("image", "immagini")] {
            let elenco = self.chiedi(&["model", "list", &format!("--{tipo}")], 120)?;
            let lavori: Vec<&str> = elenco.as_array().into_iter().flatten().map(|m| s(m, "job_type")).collect();
            let mut voci: Vec<Value> = insieme(8, &lavori, |job| self.chiedi(&["model", "get", job], 60).ok()).into_iter().flatten().filter_map(|m| voce_catalogo(&m, tipo)).collect();
            voci.sort_by(|a, b| s(a, "nome").cmp(s(b, "nome")));
            catalogo[chiave] = voci.into();
        }
        Ok(catalogo)
    }

    fn parametri(info: &Option<Value>, formato: &str, durata: Option<i64>) -> Vec<String> {
        let mut a: Vec<String> = vec![];
        let info = info.as_ref().unwrap_or(&NIENTE);
        if !lista(info, "formati").is_empty() {
            a.extend(["--aspect_ratio".into(), formato_vicino(formato, lista(info, "formati"))]);
        }
        if let Some(d) = durata {
            a.extend(["--duration".into(), durata_vicina(d, &durate_di(info)).to_string()]);
        } else if lista(info, "qualita").iter().any(|q| q == "high") {
            // le tavole di GPT Image partono in qualità bassa: in alta seguono la composizione e restano economiche
            a.extend(["--quality".into(), "high".into()]);
        }
        a
    }

    /// Se non riesce restituisce il messaggio di Higgsfield (vuoto se non c'è): il motivo è già nel registro.
    fn genera(&self, modello: &str, argomenti: &[String], file: &Path, attesa: u64) -> Result<(), String> {
        // --wait: è il programma di Higgsfield ad aspettare la fine del lavoro e a darci l'indirizzo del risultato.
        log("   … in lavorazione su Higgsfield");
        let minuti = format!("{}m", attesa / 60);
        let mut tutti = vec!["generate", "create", modello];
        tutti.extend(argomenti.iter().map(String::as_str));
        tutti.extend(["--wait", "--wait-timeout", &minuti, "--wait-interval", "5s"]);
        let esito = self.esegui(&tutti, attesa + 60);
        chiudi(&self.ricordi).stato = None; // i crediti sono cambiati
        let risposta = match esito {
            Ok(r) => r,
            Err(Intoppo::Tempo) => {
                log("   ⚠️  Troppo tempo d'attesa: il lavoro continua su Higgsfield, lo trovi tra le tue generazioni");
                return Err(String::new());
            }
            Err(Intoppo::Errore(e)) => {
                // con --wait un lavoro bloccato dai filtri finisce qui: il motivo è nel messaggio
                let e = e.to_string();
                let spiegazione = SPIEGAZIONI.iter().find(|x| e.to_lowercase().contains(x.0)).map_or("", |x| x.1);
                log(format!("   ⚠️  Higgsfield ha rifiutato la richiesta: {e}. {spiegazione}").trim_end());
                return Err(e);
            }
        };
        let mut trovati = vec![];
        cerca_tutti(&risposta, "result_url", &mut trovati);
        if let Some(url) = trovati.iter().find_map(|v| v.as_str()) {
            return scarica_file(url, file).map_err(|e| {
                log(format!("   ⚠️  Generata, ma {e}. La trovi tra le tue generazioni su Higgsfield"));
                String::new()
            });
        }
        trovati.clear();
        cerca_tutti(&risposta, "status", &mut trovati);
        let stato = trovati.first().map_or("sconosciuto".into(), |v| parola(v).to_lowercase());
        let spiegazione = SPIEGAZIONI.iter().find(|x| x.0 == stato).map_or("", |x| x.1);
        log(format!("   ⚠️  Nessun risultato (stato «{stato}»). {spiegazione}").trim_end());
        salva_risposta(file, &risposta);
        Err(String::new())
    }

    /// Quante foto dei personaggi il modello accetta davvero, secondo le sue regole.
    fn foto_ammesse<'a>(info: &Option<Value>, foto: &'a [PathBuf], con_partenza: bool) -> &'a [PathBuf] {
        let Some(info) = info.as_ref().filter(|i| vero(&i["riferimenti"])) else { return &[] };
        let convivenza = s(info, "con_partenza");
        if con_partenza && convivenza == "esclusivi" {
            return &[]; // o la tavola o le foto: vince la tavola, che hai approvato
        }
        match info["max_riferimenti"].as_i64() {
            Some(m) => &foto[..foto.len().min((m - (con_partenza && convivenza == "condivisi") as i64).max(0) as usize)],
            None => foto,
        }
    }

    // --- Audio a parte: voci di ElevenLabs e suoni d'ambiente di Mirelo, dentro l'abbonamento ---

    pub fn voci(&self) -> R<Vec<Value>> {
        if let Some(v) = &chiudi(&self.ricordi).voci {
            return Ok(v.clone());
        }
        let r = self.chiedi(&["voices", "list"], 60)?;
        let elenco = r.as_array().or_else(|| r.as_object()?.values().find_map(Value::as_array)).cloned().unwrap_or_default();
        let voci: Vec<Value> = elenco
            .iter()
            .filter(|v| v["status"].is_null() || v["status"] == "completed")
            .map(|v| json!({"id": v["id"], "nome": v["name"], "tipo": v["voice_type"].as_str().unwrap_or("preset")}))
            .collect();
        chiudi(&self.ricordi).voci = Some(voci.clone());
        Ok(voci)
    }

    pub fn genera_voce(&self, testo: &str, voce: &str, file: &Path) -> R<bool> {
        let voci = self.voci()?;
        let tipo = voci.iter().find(|v| v["id"] == voce).map_or("preset", |v| s(v, "tipo"));
        let dialogo = json!([{"text": testo, "voice_type": tipo, "voice_id": voce}]).to_string();
        Ok(self.genera("elevenlabs_v4", &["--dialogue".into(), dialogo], file, 180).is_ok())
    }

    pub fn genera_suono(&self, prompt: &str, durata: f64, file: &Path) -> bool {
        self.genera("mirelo_text_to_audio", &["--prompt".into(), prompt.into(), "--duration".into(), format!("{durata:.1}")], file, 180).is_ok()
    }
}

/// Una voce del catalogo, o niente se il modello non parte da un prompt.
fn voce_catalogo(m: &Value, tipo: &str) -> Option<Value> {
    let p = |nome: &str| lista(m, "params").iter().find(|p| p["name"] == nome);
    // niente upscaler, editor o modelli che vogliono per forza un file
    if p("prompt").is_none() || lista(m, "params").iter().any(|x| vero(&x["required"]) && x["name"] != "prompt") {
        return None;
    }
    // chi non ha né formato né durata è uno strumento di modifica (Genjutsu, rimuovi sfondo...)
    if p("aspect_ratio").is_none() && (tipo == "image" || p("duration").is_none()) {
        return None;
    }
    let scelte = |nome: &str| p(nome).map(|x| lista(x, "enum").to_vec()).unwrap_or_default();
    let formati: Vec<Value> = scelte("aspect_ratio").into_iter().filter(|f| rx!(r"^\d+:\d+$").is_match(f.as_str().unwrap_or(""))).collect();
    let (job, da_immagine) = (&m["job_type"], p("start_image").is_some());
    let (massimo, convivenza) = limiti_riferimenti(lista(m, "rules"));
    Some(json!({
        "id": job, "nome": if vero(&m["display_name"]) { &m["display_name"] } else { job },
        "durate": p("duration").map(durate_ammesse).unwrap_or_default(), "formati": formati,
        "da_immagine": if da_immagine { job } else { &NIENTE }, "campo_immagine": da_immagine.then_some("start_image"),
        "fine": p("end_image").is_some(), // sa anche finire su un'immagine data
        "suono": (["sound", "generate_audio"].iter().find(|x| p(x).is_some())), // come si spegne il suono del modello, quando l'audio lo facciamo a parte
        "riferimenti": p("image_references").is_some(),
        "voce": p("audio_references").is_some(), // sa muovere la bocca su un audio dato
        "modi": scelte("mode"), "qualita": scelte("quality"),
        "max_riferimenti": massimo, "con_partenza": convivenza,
    }))
}

impl Motore for HiggsfieldAbbonamento {
    fn id(&self) -> &'static str { "higgsfield-abbonamento" }
    fn nome(&self) -> &'static str { "Higgsfield, abbonamento" }
    fn descrizione(&self) -> &'static str { "Con il tuo account e i crediti del piano, tramite il programma ufficiale di Higgsfield." }
    fn accesso(&self) -> &'static str { "abbonamento" }
    fn audio(&self) -> bool { true }

    fn stato(&self) -> Value {
        if Self::programma().is_none() {
            return stato(false, "Il programma di Higgsfield non è installato: npm install -g @higgsfield/cli");
        }
        if let Some((_, v)) = chiudi(&self.ricordi).stato.as_ref().filter(|x| ora() - x.0 < 60.0) {
            return v.clone();
        }
        let v = match self.chiedi(&["account", "status"], 30) {
            Ok(c) => json!({"collegato": true, "saldo": c["credits"], "testo": format!("Collegato, piano {}", c["subscription_plan_type"].as_str().filter(|x| !x.is_empty()).unwrap_or("?"))}),
            Err(e) => stato(false, format!("Non collegato: {e}")),
        };
        chiudi(&self.ricordi).stato = Some((ora(), v.clone()));
        v
    }

    fn catalogo(&self, forza: bool) -> R<Value> {
        if let Some(c) = dalla_cache(self.id(), forza) {
            return Ok(c);
        }
        if Self::programma().is_none() {
            return detto("il programma di Higgsfield non è installato");
        }
        let c = self.costruisci()?;
        in_cache(self.id(), &c)?;
        Ok(c)
    }

    fn stima_crediti(&self, modello: &str, formato: &str, durata: i64) -> Option<f64> {
        let chiave = (modello.to_string(), formato.to_string(), durata);
        if let Some(c) = chiudi(&self.ricordi).costi.iter().find(|c| c.0 == chiave) {
            return c.1;
        }
        let parametri = crate::registro::con_log(|_| {}, || Self::parametri(&self.modello(modello), formato, Some(durata)));
        let mut a = vec!["generate", "cost", modello, "--prompt", "stima"];
        a.extend(parametri.iter().map(String::as_str));
        let costo = self.chiedi(&a, 30).ok()?["credits"].as_f64();
        chiudi(&self.ricordi).costi.push((chiave, costo));
        costo
    }

    fn genera_video(&self, r: &Ripresa, file: &Path) -> R<bool> {
        let info = self.modello(r.modello);
        let sa = info.as_ref().unwrap_or(&NIENTE);
        let mut a: Vec<String> = vec!["--prompt".into(), r.prompt.into()];
        a.extend(Self::parametri(&info, r.formato, Some(r.durata)));
        let mut metti = |k: &str, v: &str| a.extend([k.to_string(), v.to_string()]);
        let partenza = r.immagine.as_ref().filter(|_| info.is_none() || vero(&sa["da_immagine"]));
        let foto = Self::foto_ammesse(&info, &r.riferimenti, partenza.is_some());
        if let Some(p) = partenza {
            log("   🖼️  Parto dallo storyboard come primo fotogramma");
            metti("--start-image", &p.to_string_lossy());
            if let Some(f) = r.fine.as_ref().filter(|_| vero(&sa["fine"])) {
                log("   🔗 Finisco sulla tavola dell'inquadratura dopo, così le clip si legano");
                metti("--end-image", &f.to_string_lossy());
            }
        }
        if !foto.is_empty() {
            log(format!("   🧑 Passo {} foto di riferimento dei personaggi", foto.len()));
            for f in foto {
                metti("--image-references", &f.to_string_lossy());
            }
        }
        let modi = lista(sa, "modi");
        if let Some(m) = scegli_modo(modi, partenza.is_some(), !foto.is_empty()) {
            metti("--mode", m);
        } else if modi.iter().any(|m| m == r.qualita.as_str()) && !chiudi(&self.ricordi).qualita_negate.contains(&r.qualita) {
            metti("--mode", &r.qualita); // Kling: std, pro, 4k
        }
        if let Some(v) = r.voce.as_ref().filter(|_| vero(&sa["voce"])) {
            log("   👄 Passo la voce al modello, così la bocca si muove a tempo");
            metti("--audio-references", &v.to_string_lossy());
        }
        if r.muto && vero(&sa["suono"]) {
            metti(&format!("--{}", s(sa, "suono")), if sa["suono"] == "sound" { "off" } else { "false" });
        }
        let Err(mut errore) = self.genera(r.modello, &a, file, 20 * 60) else { return Ok(true) };
        // pro e 4k sono solo nei piani più alti: ripieghiamo sulla qualità base e non ci riproviamo
        let negato = |e: &str| e.to_lowercase().contains("plan required");
        if let Some(i) = a.iter().position(|x| x == "--mode").filter(|_| negato(&errore)) {
            log(format!("   ↩️  Riprovo senza scegliere la qualità: forse {} non è nel tuo piano Higgsfield", r.qualita));
            a.drain(i..i + 2);
            match self.genera(r.modello, &a, file, 20 * 60) {
                Ok(()) => {
                    chiudi(&self.ricordi).qualita_negate.push(r.qualita.clone());
                    return Ok(true);
                }
                Err(e) => errore = e,
            }
        }
        if negato(&errore) {
            log(format!("   ℹ️  Il modello {} non è nel tuo piano Higgsfield: scegline un altro nelle impostazioni", sa["nome"].as_str().unwrap_or(r.modello)));
        }
        Ok(false)
    }

    fn genera_immagine(&self, d: &Disegno, file: &Path) -> R<bool> {
        let info = self.modello(d.modello);
        let mut a: Vec<String> = vec!["--prompt".into(), d.prompt.into()];
        a.extend(Self::parametri(&info, d.formato, None));
        for f in Self::foto_ammesse(&info, &d.riferimenti, false) {
            a.extend(["--image-references".into(), f.to_string_lossy().into_owned()]);
        }
        Ok(self.genera(d.modello, &a, file, 5 * 60).is_ok())
    }
}

// --- I modelli scaricati da Troupe: nessun altro programma da installare ---------------------

pub struct SulComputer;

impl SulComputer {
    /// I pixel di una clip.
    fn area() -> i64 {
        let scelta = env_o("TROUPE_LOCALE_RISOLUZIONE", if memoria() > 40_000_000_000 { "piena" } else { "svelta" });
        if scelta == "piena" { 1280 * 704 } else { 832 * 480 }
    }

    fn genera(modello: &str, uscita: &Path, r: visivi::Richiesta) -> R<bool> {
        log("   … in lavorazione sul tuo computer");
        riuscito(modelli::genera(modello, uscita, &modelli::Richiesta::Visiva(r)))
    }
}

/// Un motivo finisce nel registro e si va avanti; un «Ferma» no.
pub fn riuscito(esito: R<()>) -> R<bool> {
    match esito {
        Ok(()) => Ok(true),
        Err(Errore::Fermato) => Err(Errore::Fermato),
        Err(e) => {
            let e = e.to_string();
            if !e.is_empty() {
                log(format!("   ⚠️  {}", maiuscola(&e)));
            }
            Ok(false)
        }
    }
}

fn testo_di(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

impl Motore for SulComputer {
    fn id(&self) -> &'static str { "troupe" }
    fn nome(&self) -> &'static str { "Il tuo computer" }
    fn descrizione(&self) -> &'static str { "I modelli gratuiti che scarichi dalla pagina Modelli. Niente crediti: il tempo dipende dal tuo computer." }
    fn opzioni(&self) -> &'static [Campo] {
        &[("TROUPE_LOCALE_RISOLUZIONE", "Risoluzione delle clip sul tuo computer",
           "Svelta gira a circa 480p, piena a 720p: più del doppio dei pixel, quindi molto più lenta. Senza una scelta decide Troupe in base alla memoria.")]
    }
    fn stato(&self) -> Value {
        let quanti = [("le immagini", "immagini"), ("i video", "video")].map(|(nome, t)| (nome, modelli::scaricati(t).len()));
        let frase: Vec<String> = quanti.iter().filter(|q| q.1 > 0).map(|(nome, q)| format!("{q} per {nome}")).collect();
        if frase.is_empty() { stato(false, "Ancora nessun modello per immagini o video") } else { stato(true, format!("Modelli scaricati: {}", frase.join(" e "))) }
    }
    fn catalogo(&self, _: bool) -> R<Value> {
        let mut c = json!({"video": [], "immagini": [], "aggiornato": ora()});
        for m in modelli::scaricati("") {
            let Some(fam) = visivi::famiglia(s(&m, "famiglia")).filter(|f| m["tipo"] == f.tipo) else { continue };
            let partenza = !fam.partenza.is_empty();
            c[fam.tipo].as_array_mut().unwrap().push(json!({
                "id": m["id"], "nome": m["nome"], "durate": fam.durate, "formati": flussi::FORMATI,
                "da_immagine": if partenza { &m["id"] } else { &NIENTE }, "campo_immagine": partenza.then_some(fam.partenza), "fine": fam.fine,
                "riferimenti": fam.riferimenti > 0, "max_riferimenti": fam.riferimenti, "con_partenza": "insieme"}));
        }
        Ok(c)
    }
    fn genera_immagine(&self, d: &Disegno, file: &Path) -> R<bool> {
        // quella di prima resta finché la nuova non è pronta
        let provvisorio = FileProvvisorio(con_nome(file, &format!("{}_grezza{}", radice(file), estensione(file))));
        let r = visivi::Richiesta { prompt: d.prompt, dimensioni: visivi::misure(d.formato, 1024 * 1024, 16), riferimenti: d.riferimenti.iter().map(|p| testo_di(p)).collect(), ..Default::default() };
        let fatta = Self::genera(d.modello, &provvisorio.0, r)?;
        if fatta {
            std::fs::rename(&provvisorio.0, file)?;
        }
        Ok(fatta)
    }
    fn genera_video(&self, r: &Ripresa, file: &Path) -> R<bool> {
        if !ha_ffmpeg() {
            log("   ⚠️  Per girare sul tuo computer serve ffmpeg: installalo e riprova");
            return Ok(false);
        }
        let Some(fam) = modelli::trova(r.modello).and_then(|m| visivi::famiglia(s(&m, "famiglia"))) else {
            log("   ⚠️  Il modello scelto non è più sul computer: scaricane uno dalla pagina Modelli");
            return Ok(false);
        };
        if fam.partenza == "serve" && r.immagine.is_none() {
            log("   ⚠️  Questo modello parte sempre da un'immagine: fai prima la tavola e tieni acceso «Parti dallo storyboard»");
            return Ok(false);
        }
        if r.immagine.is_some() {
            log("   🖼️  Parto dallo storyboard come primo fotogramma");
        }
        let secondi = durata_vicina(r.durata, fam.durate);
        if secondi != r.durata {
            log(format!("   ⏱️  Questo modello arriva a {} secondi: la clip ne dura {secondi} invece di {}", fam.durate.last().unwrap_or(&secondi), r.durata));
        }
        let grezzo = FileProvvisorio(con_nome(file, &format!("{}_grezzo.avi", radice(file))));
        let pronto = FileProvvisorio(con_nome(file, &format!("{}_grezzo.mp4", radice(file))));
        let foto = |p: &Option<PathBuf>| p.as_deref().map(testo_di).unwrap_or_default();
        let richiesta = visivi::Richiesta { prompt: r.prompt, dimensioni: visivi::misure(r.formato, Self::area(), fam.multiplo), secondi, partenza: foto(&r.immagine), fine: foto(&r.fine), ..Default::default() };
        if !Self::genera(r.modello, &grezzo.0, richiesta)? {
            return Ok(false);
        }
        let audio: &[&str] = if fam.audio && !r.muto { &["-c:a", "aac"] } else { &["-an"] };
        let mut a = vec!["-i".to_string(), testo_di(&grezzo.0)];
        a.extend(audio.iter().chain(&["-c:v", "libx264", "-crf", "16", "-pix_fmt", "yuv420p"]).map(|x| x.to_string()));
        a.push(testo_di(&pronto.0));
        if let Err(e) = ffmpeg(a) {
            log(format!("   ⚠️  Non riesco a salvare il video: {e}"));
            return Ok(false);
        }
        std::fs::rename(&pronto.0, file)?;
        Ok(true)
    }
}

// --- ComfyUI: i modelli gratuiti sul computer dell'utente o su uno della sua rete ---------------

#[derive(Default)]
pub struct ComfyUI {
    stato: Mutex<Option<(f64, String, Value)>>,
}

const COMFY_PAUSA: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 2000 });

impl ComfyUI {
    fn indirizzo() -> String {
        env_o("TROUPE_COMFYUI_URL", "http://127.0.0.1:8188").trim().trim_end_matches('/').into()
    }

    fn chiama(percorso: &str, dati: Option<&[u8]>, tipo: &str, attesa: f64) -> Result<Vec<u8>, Rete> {
        let testa = [("Content-Type", tipo)];
        let metodo = if dati.is_some() { "POST" } else { "GET" };
        chiama(metodo, &format!("{}{percorso}", Self::indirizzo()), if dati.is_some() { &testa } else { &[] }, dati, attesa).and_then(corpo_di)
    }

    fn json(percorso: &str, dati: Option<&Value>, attesa: f64) -> Result<Value, Rete> {
        let r = Self::chiama(percorso, dati.map(|d| d.to_string()).as_deref().map(str::as_bytes), "application/json", attesa)?;
        serde_json::from_slice(&r).map_err(|e| Rete::Giu(e.to_string()))
    }

    /// Manda un'immagine a ComfyUI e restituisce il nome con cui il flusso la ritrova.
    fn carica(immagine: &Path) -> Result<String, Rete> {
        let confine = a_caso(32);
        // un nome nuovo ogni volta: storyboard_01.jpg di due film diversi non devono confondersi
        let nome = format!("troupe-{}{}", &confine[..12], estensione(immagine));
        let mut corpo = format!("--{confine}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{nome}\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes();
        corpo.extend(std::fs::read(immagine).map_err(|e| Rete::Giu(e.to_string()))?);
        corpo.extend(format!("\r\n--{confine}--\r\n").bytes());
        let r = Self::chiama("/upload/image", Some(&corpo), &format!("multipart/form-data; boundary={confine}"), 60.0)?;
        let r: Value = serde_json::from_slice(&r).map_err(|e| Rete::Giu(e.to_string()))?;
        Ok([s(&r, "subfolder"), s(&r, "name")].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/"))
    }

    /// ComfyUI dice nodo per nodo cosa non va: di solito manca il file di un modello o un nodo aggiuntivo.
    fn spiega(testo: &str) -> String {
        let r: Value = serde_json::from_str(testo).unwrap_or_default();
        let nodi = r["node_errors"].as_object().into_iter().flat_map(|o| o.values());
        let motivi: Vec<String> = nodi.flat_map(|n| lista(n, "errors").iter().map(move |e| format!("{}: {} {}", s(n, "class_type"), s(e, "message"), s(e, "details")).trim().to_string())).collect();
        let generale = r["error"].as_str().unwrap_or(s(&r["error"], "message"));
        if !motivi.is_empty() { motivi.join("; ") } else if !generale.is_empty() { generale.into() } else { taglia(testo, 300).into() }
    }

    fn in_elenco(coda: &Value, lavoro: &str) -> bool {
        coda.as_array().is_some_and(|c| c.iter().any(|v| v[1] == lavoro))
    }

    fn genera(flusso: &Value, file: &Path) -> Result<R<bool>, Rete> {
        let r = Self::json("/prompt", Some(&json!({"prompt": flusso, "client_id": a_caso(32)})), 30.0)?;
        let lavoro = s(&r, "prompt_id");
        log("   … in lavorazione su ComfyUI, sul tuo computer");
        let mut assente = 0;
        // nessun limite di tempo: dura quanto serve, e «Ferma» lo interrompe
        loop {
            std::thread::sleep(COMFY_PAUSA);
            if fermate::richiesta() {
                Self::ritira(lavoro);
                return Ok(Err(Errore::Fermato));
            }
            let risposta = Self::json(&format!("/history/{lavoro}"), None, 30.0).and_then(|mut h| match h[lavoro].take() {
                Value::Null => Self::json("/queue", None, 30.0).map(|c| (Value::Null, c)),
                e => Ok((e, Value::Null)),
            });
            let Ok((esito, coda)) = risposta else {
                assente += 1; // sotto sforzo può non rispondere per un po'
                if assente >= 30 {
                    log("   ⚠️  ComfyUI non risponde più: forse si è chiuso perché la memoria non bastava");
                    return Ok(Ok(false));
                }
                continue;
            };
            if esito.is_null() {
                let in_coda = coda.as_object().is_some_and(|o| o.values().any(|e| Self::in_elenco(e, lavoro)));
                assente = if in_coda { 0 } else { assente + 1 };
                if assente >= 5 {
                    log("   ⚠️  ComfyUI ha perso il lavoro: è stato annullato o riavviato");
                    return Ok(Ok(false));
                }
                continue;
            }
            if esito["status"]["status_str"] == "error" {
                let motivo = lista(&esito["status"], "messages").iter().find(|m| m[0] == "execution_error").map(|m| st(&m[1], "exception_message")).unwrap_or_default();
                log(format!("   ⚠️  ComfyUI si è fermato: {}", if motivo.trim().is_empty() { "lavoro interrotto" } else { motivo.trim() }));
                return Ok(Ok(false));
            }
            return Self::scarica(&esito["outputs"], file);
        }
    }

    /// Toglie il lavoro dalla coda; se è già partito lo ferma, senza toccare quelli degli altri.
    fn ritira(lavoro: &str) {
        let Ok(coda) = Self::json("/queue", None, 30.0) else { return };
        let (dove, corpo) = if Self::in_elenco(&coda["queue_running"], lavoro) { ("/interrupt", json!({"prompt_id": lavoro})) } else { ("/queue", json!({"delete": [lavoro]})) };
        let _ = Self::chiama(dove, Some(corpo.to_string().as_bytes()), "application/json", 30.0);
    }

    fn scarica(uscite: &Value, file: &Path) -> Result<R<bool>, Rete> {
        let video = estensione(file) == ".mp4";
        let filmato = |f: &Value| matches!(estensione(Path::new(s(f, "filename"))).as_str(), ".mp4" | ".webm" | ".mov" | ".mkv" | ".webp" | ".gif");
        let nodi = uscite.as_object().into_iter().flat_map(|o| o.values());
        let adatti: Vec<&Value> = nodi.filter_map(Value::as_object).flat_map(|n| n.values()).filter_map(Value::as_array).flatten().filter(|f| !s(f, "filename").is_empty() && filmato(f) == video).collect();
        // prima i salvati, poi le anteprime
        let Some(scelto) = adatti.iter().find(|f| f["type"] == "output").or(adatti.first()) else {
            log(format!("   ⚠️  Il flusso ha finito senza salvare {}", if video { "un video" } else { "un'immagine" }));
            return Ok(Ok(false));
        };
        let parti: Vec<String> = ["filename", "subfolder", "type"].iter().map(|k| format!("{k}={}", per_url(s(scelto, k), ""))).collect();
        let dati = Self::chiama(&format!("/view?{}", parti.join("&")), None, "", 300.0)?;
        let est = estensione(Path::new(s(scelto, "filename")));
        if !video || est == ".mp4" {
            return Ok(std::fs::write(file, dati).map(|_| true).map_err(Into::into));
        }
        let grezzo = FileProvvisorio(con_nome(file, &format!("{}_grezzo{est}", radice(file))));
        if let Err(e) = std::fs::write(&grezzo.0, dati) {
            return Ok(Err(e.into()));
        }
        if ffmpeg(["-i", &testo_di(&grezzo.0), "-c:v", "libx264", "-pix_fmt", "yuv420p", &testo_di(file)]).is_err() {
            log(format!("   ⚠️  Non riesco a convertire il video {est} in mp4: nel flusso usa un nodo che salva mp4, e controlla ffmpeg"));
            return Ok(Ok(false));
        }
        Ok(Ok(true))
    }

    #[allow(clippy::too_many_arguments)]
    fn gira(modello: &str, prompt: &str, formato: &str, durata: Option<i64>, partenza: Option<&PathBuf>, fine: Option<&PathBuf>, riferimenti: &[PathBuf], file: &Path) -> R<bool> {
        let dove = flussi::percorso(modello);
        if !dove.exists() {
            log(format!("   ⚠️  Il flusso «{modello}» non c'è più: scegline un altro in Modelli"));
            return Ok(false);
        }
        let (flusso, punti) = match leggi_json(&dove).and_then(|f| flussi::analizza(&f).map(|p| (f, p))) {
            Ok(x) => x,
            Err(e) => {
                log(format!("   ⚠️  Flusso «{modello}»: {e}"));
                return Ok(false);
            }
        };
        if punti.partenza.is_some() && partenza.is_none() {
            log("   ⚠️  Questo flusso parte da un'immagine: fai prima la tavola e tieni acceso «Parti dallo storyboard»");
            return Ok(false);
        }
        if !punti.riferimenti.is_empty() && riferimenti.is_empty() {
            log("   ⚠️  Questo flusso vuole un'immagine di riferimento e qui non ce n'è: per la prima tavola usane uno che parte solo dal testo");
            return Ok(false);
        }
        let esito = (|| {
            let carica = |f: Option<&PathBuf>, serve: bool| f.filter(|_| serve).map(|f| Self::carica(f)).transpose();
            let foto = flussi::Immagini {
                partenza: carica(partenza, punti.partenza.is_some())?,
                fine: carica(fine, punti.fine.is_some())?,
                riferimenti: riferimenti.iter().take(punti.riferimenti.len()).map(|f| Self::carica(f)).collect::<Result<_, _>>()?,
            };
            Self::genera(&flussi::prepara(flusso, &punti, prompt, formato, durata, &foto), file)
        })();
        esito.unwrap_or_else(|e| {
            log(match e {
                Rete::Stato(_, t) => format!("   ⚠️  ComfyUI ha rifiutato il flusso: {}", Self::spiega(&t)),
                Rete::Giu(t) => format!("   ⚠️  ComfyUI non risponde su {}: {t}", Self::indirizzo()),
            });
            Ok(false)
        })
    }
}

impl Motore for ComfyUI {
    fn id(&self) -> &'static str { "comfyui" }
    fn nome(&self) -> &'static str { "ComfyUI sul tuo computer" }
    fn descrizione(&self) -> &'static str {
        "Modelli gratuiti che girano sul tuo computer, senza crediti. Ogni modello è un flusso di ComfyUI: provalo lì, esportalo con «File → Export (API)» e aggiungilo qui sotto."
    }
    fn opzioni(&self) -> &'static [Campo] {
        &[("TROUPE_COMFYUI_URL", "Indirizzo di ComfyUI", "Vuoto = http://127.0.0.1:8188. L'app desktop di ComfyUI usa di solito la porta 8000.")]
    }
    fn stato(&self) -> Value {
        let dove = Self::indirizzo();
        // la pagina lo chiede spesso: teniamo la risposta qualche secondo
        if let Some(x) = chiudi(&self.stato).as_ref().filter(|x| ora() - x.0 < 5.0 && x.1 == dove) {
            return x.2.clone();
        }
        let v = match Self::json("/system_stats", None, 2.0) {
            Ok(r) => {
                let scheda = lista(&r, "devices").first().map(|d| st(d, "name")).unwrap_or_default();
                stato(true, if scheda.is_empty() { "ComfyUI è aperto".into() } else { format!("ComfyUI è aperto ({scheda})") })
            }
            Err(_) => stato(false, format!("ComfyUI non risponde su {dove}: aprilo e riprova")),
        };
        *chiudi(&self.stato) = Some((ora(), dove, v.clone()));
        v
    }
    fn catalogo(&self, _: bool) -> R<Value> {
        let mut c = json!({"video": [], "immagini": [], "aggiornato": ora(), "scartati": []});
        for (nome, punti) in flussi::elenco() {
            let (dove, voce) = match punti {
                Err(e) => ("scartati", json!({"nome": nome, "errore": e.to_string()})),
                Ok(p) => (p.tipo, json!({
                    "id": nome, "nome": nome, "durate": flussi::durate(&p), "formati": if p.misure.is_empty() { &[][..] } else { &flussi::FORMATI[..] },
                    "da_immagine": p.partenza.as_ref().map(|_| &nome), "campo_immagine": p.partenza, "fine": p.fine.is_some(),
                    "riferimenti": !p.riferimenti.is_empty(), "max_riferimenti": p.riferimenti.len(), "con_partenza": "insieme"})),
            };
            c[dove].as_array_mut().unwrap().push(voce);
        }
        Ok(c)
    }
    fn genera_video(&self, r: &Ripresa, file: &Path) -> R<bool> {
        if r.immagine.is_some() && self.modello(r.modello).is_some_and(|m| vero(&m["da_immagine"])) {
            log("   🖼️  Parto dallo storyboard come primo fotogramma");
        }
        Self::gira(r.modello, r.prompt, r.formato, Some(r.durata), r.immagine.as_ref(), r.fine.as_ref(), &r.riferimenti, file)
    }
    fn genera_immagine(&self, d: &Disegno, file: &Path) -> R<bool> {
        Self::gira(d.modello, d.prompt, d.formato, None, None, None, &d.riferimenti, file)
    }
}

// --- A mano: per generare sul sito (dove valgono anche le generazioni illimitate del piano) o in ChatGPT ---

pub struct Manuale;

impl Motore for Manuale {
    fn id(&self) -> &'static str { "manuale" }
    fn nome(&self) -> &'static str { "A mano" }
    fn descrizione(&self) -> &'static str { "Troupe ti dà il prompt di ogni inquadratura; tu generi dove vuoi e ricarichi tavole e clip." }
    fn manuale(&self) -> bool { true }
    fn stato(&self) -> Value {
        stato(true, "Copi i prompt e ricarichi tu tavole e clip")
    }
    fn catalogo(&self, _: bool) -> R<Value> {
        let voce = json!({"id": "a-mano", "nome": "Lo scelgo io dove genero", "durate": [], "formati": [], "da_immagine": null, "campo_immagine": null, "riferimenti": false});
        Ok(json!({"video": [voce], "immagini": [voce], "aggiornato": ora()}))
    }
    fn genera_video(&self, _: &Ripresa, _: &Path) -> R<bool> {
        log("   ✋ Modalità a mano: copia il prompt, genera la clip e ricaricala nell'inquadratura");
        Ok(false)
    }
    fn genera_immagine(&self, _: &Disegno, _: &Path) -> R<bool> {
        log("   ✋ Modalità a mano: copia il prompt, genera la tavola e ricaricala nell'inquadratura");
        Ok(false)
    }
}

pub static ABBONAMENTO: HiggsfieldAbbonamento = HiggsfieldAbbonamento {
    ricordi: Mutex::new(Ricordi { stato: None, costi: Vec::new(), voci: None, qualita_negate: Vec::new() }),
};
static COMFY: ComfyUI = ComfyUI { stato: Mutex::new(None) };
pub static MOTORI: [&dyn Motore; 5] = [&ABBONAMENTO, &Higgsfield, &SulComputer, &COMFY, &Manuale];

pub fn motore(id: &str) -> Option<&'static dyn Motore> {
    MOTORI.iter().copied().find(|m| m.id() == id)
}

/// Senza una scelta: la chiave API se c'è, poi l'abbonamento, altrimenti a mano.
pub fn predefinito() -> &'static str {
    if !Higgsfield::chiave().is_empty() {
        "higgsfield"
    } else if HiggsfieldAbbonamento::programma().is_some() {
        "higgsfield-abbonamento"
    } else {
        "manuale"
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn regole_e_durate() {
        assert_eq!(durate_ammesse(&json!({"enum": ["10", 5, "auto"]})), [5, 10]);
        assert_eq!(durate_ammesse(&json!({"minimum": 3, "maximum": 5})), [3, 4, 5]);
        assert_eq!(limiti_riferimenti(&[json!({"cel": "size(params.image_references) + (params.start_image != null ? 1 : 0) <= 4"})]), (Some(4), "condivisi"));
        assert_eq!(limiti_riferimenti(&[json!({"cel": "params.start_image == null || size(params.image_references) == 0", "message": "cannot be combined"})]), (None, "esclusivi"));
        assert_eq!(formato_vicino("4:5", &[json!("auto"), json!("3:4"), json!("16:9")]), "3:4");
        assert_eq!((durata_vicina(7, &[5, 10]), durata_vicina(7, &[])), (5, 7));
    }

    #[test]
    fn trova_il_risultato() {
        let r = json!({"thumb": "https://x/a.jpg", "video": {"meta": 1, "url": "https://x/b.mp4?t=1"}});
        assert_eq!(Higgsfield::trova_url(&r, &["mp4"], &["video"]).as_deref(), Some("https://x/b.mp4?t=1"));
        assert_eq!(Higgsfield::trova_url(&json!({"video": {"url": "https://x/senza"}}), &["mp4"], &["video"]).as_deref(), Some("https://x/senza"));
    }

    #[test]
    fn foto_quante_ne_accetta() {
        let foto: Vec<PathBuf> = (0..5).map(|i| format!("{i}.jpg").into()).collect();
        let quante = |info: Value, p| HiggsfieldAbbonamento::foto_ammesse(&Some(info), &foto, p).len();
        assert_eq!(quante(json!({"riferimenti": true, "max_riferimenti": 4, "con_partenza": "condivisi"}), true), 3);
        assert_eq!(quante(json!({"riferimenti": true, "max_riferimenti": null, "con_partenza": "esclusivi"}), true), 0);
        assert_eq!(quante(json!({"riferimenti": true, "max_riferimenti": null}), false), 5);
        assert_eq!(quante(json!({"riferimenti": false}), false), 0);
    }
}
