//! I modelli scaricati da Troupe: si cercano su Hugging Face, si scaricano e si usano, senza altri programmi.
//!
//! Un modello è solo un file di pesi (formato GGUF). A farlo girare ci pensano dei programmi liberi, che Troupe scarica
//! insieme al primo modello che ne ha bisogno: llama.cpp per chi scrive (si accende quando serve e si spegne con Troupe),
//! stable-diffusion.cpp per immagini e video, audio.cpp per voci, suoni e musica (partono a ogni lavoro).
//!
//! Tutto sta nella cartella `modelli` (o in TROUPE_CARTELLA_MODELLI, per esempio su un disco esterno):
//!     <autore>__<nome>/<file>.gguf + <file>.json     un modello con la sua scheda
//!     .motore/<versione>/                            i programmi

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, TryLockError};
use std::time::{Duration, Instant};

use regex_lite::Regex;
use serde_json::{json, Value};

use crate::base::*;
use crate::{fermate, rx, sonori, tempi, visivi};

const HF: &str = "https://huggingface.co";
const GITHUB: &str = "https://api.github.com/repos/ggml-org/llama.cpp/releases";
const GITHUB_VISIVI: &str = "https://api.github.com/repos/leejet/stable-diffusion.cpp/releases";
/// Esce quasi ogni giorno e i comandi possono cambiare: si usa quella su cui è scritto visivi.rs.
const VERSIONE_VISIVI: &str = "master-1282-96eeca1";
const GITHUB_SONORI: &str = "https://api.github.com/repos/0xShug0/audio.cpp/releases";
const VERSIONE_SONORI: &str = "v0.9.9";
/// Un file grande arriva a pezzi, su più connessioni: Hugging Face limita la velocità di ognuna.
const PEZZO: u64 = 16 * 1024 * 1024;
const CONNESSIONI: usize = 4;
const MARGINE_DISCO: u64 = 2_000_000_000; // un disco pieno fa più danni di un modello in meno
const MARGINE_MEMORIA: f64 = 2.5e9; // oltre ai pesi: il film da tenere a mente

/// Oltre al pezzo più grande: pixel e onde in lavorazione.
fn margine(tipo: &str) -> Option<f64> {
    match tipo {
        "immagini" | "musica" => Some(3e9),
        "video" => Some(5e9),
        "voci" | "suoni" => Some(2e9),
        _ => None,
    }
}

struct Consigliato(&'static str, &'static str, &'static str, f64, &'static str);

/// Punti di partenza provati da molti; tutto il resto si trova con la ricerca.
static CONSIGLIATI: &[Consigliato] = &[
    Consigliato("unsloth/Qwen3.5-9B-GGUF", "Qwen3.5-9B-Q4_K_M.gguf", "Qwen 3.5 9B", 6.6, "Il più equilibrato. Guarda anche le immagini, quindi controlla tavole e clip."),
    Consigliato("unsloth/gemma-4-E4B-it-GGUF", "gemma-4-E4B-it-Q4_K_M.gguf", "Gemma 4 E4B", 6.0, "L'alternativa di Google. Guarda anche le immagini."),
    Consigliato("unsloth/Qwen3.5-4B-GGUF", "Qwen3.5-4B-Q4_K_M.gguf", "Qwen 3.5 4B", 3.4, "Per i computer con poca memoria. Guarda anche le immagini, scrive in modo più semplice."),
    Consigliato("Nanbeige/Nanbeige4.3-3B-GGUF", "Nanbeige4.3-3B-Q4_K_M.gguf", "Nanbeige 4.3 3B", 2.8, "Looped transformer nato per gli agenti. Dichiara solo inglese e cinese, e non guarda le immagini."),
    Consigliato("unsloth/Qwen3.6-35B-A3B-GGUF", "Qwen3.6-35B-A3B-UD-Q4_K_M.gguf", "Qwen 3.6 35B", 23.0, "Per i computer potenti. Guarda anche le immagini."),
];

pub fn cartella() -> PathBuf {
    let scelta = env("TROUPE_CARTELLA_MODELLI");
    if scelta.is_empty() {
        casa().join("modelli")
    } else if let Some(resto) = scelta.strip_prefix("~/") {
        cartella_utente().join(resto)
    } else {
        scelta.into()
    }
}

fn leggi(url: &str) -> R<Value> {
    let sito = sito(url);
    chiama("GET", url, &[], None, 20.0).and_then(json_di).map_err(|e| {
        Errore::Detto(match e {
            Rete::Stato(401 | 403, _) if sito.contains("huggingface") => {
                "questo modello si scarica solo dopo averne accettato le condizioni su Hugging Face: scegline un altro".into()
            }
            Rete::Stato(c, _) => format!("{sito} ha risposto {c}: riprova tra poco"),
            Rete::Giu(_) => format!("non riesco a collegarmi a {sito}: controlla la connessione"),
        })
    })
}

// --- Il computer: quanta memoria e quanto disco ------------------------------------

/// "si", "limite" o "no": una stima sulla memoria del computer, quella che c'è sempre.
fn ci_sta(byte: f64, margine: f64) -> &'static str {
    let totale = memoria() as f64;
    if totale == 0.0 {
        return "";
    }
    match (byte + margine) / totale {
        q if q <= 0.7 => "si",
        q if q <= 0.9 => "limite",
        _ => "no",
    }
}

pub fn libero() -> u64 {
    let c = std::path::absolute(cartella()).unwrap_or_default();
    c.ancestors().find(|p| p.exists()).map(spazio_libero).unwrap_or(0)
}

// --- Hugging Face: cercare un modello e scegliere la versione -----------------------

fn licenza(scheda: &Value) -> String {
    lista(scheda, "tags").iter().filter_map(Value::as_str).find_map(|t| t.strip_prefix("license:")).unwrap_or("").into()
}

static MARCHE: &[(&str, &str)] = &[
    ("Qwen", "qwen|qwq"), ("Gemma", "gemma"), ("DeepSeek", "deepseek"), ("Mistral", "mistral|mixtral|ministral|magistral|devstral"), ("Llama", "llama"),
    ("GPT-OSS", "gpt-?oss"), ("GLM", r"\bglm"), ("Kimi", "kimi"), ("MiniMax", "minimax"), ("Nemotron", "nemotron"), ("Muse", "muse"), ("Phi", r"\bphi-?\d"), ("Granite", "granite"),
];

fn nome_repo(repo: &str) -> &str {
    repo.rsplit('/').next().unwrap_or(repo)
}

/// La marca sotto cui si trova nella pagina Modelli.
fn gruppo(repo: &str, file: &str) -> &'static str {
    if let Some(f) = sonori::di_file(file) {
        return f.nome;
    }
    let nome = nome_repo(repo);
    if let Some(f) = visivi::riconosci(nome) {
        return f.nome;
    }
    MARCHE.iter().find(|(_, schema)| visivi::trova(&format!("(?i){schema}"), nome)).map(|m| m.0).unwrap_or("Altri")
}

/// Senza testo, i più scaricati.
pub fn cerca(testo: &str, tipo: &str) -> R<Vec<Value>> {
    if sonori::RUOLI.contains(&tipo) {
        return Ok(vec![]); // quelli che partono davvero sono già tutti fra i consigliati
    }
    let chiedi = |parole: &str| {
        let ricerca = if parole.is_empty() { String::new() } else { format!("search={}&", per_url(parole, "")) };
        leggi(&format!("{HF}/api/models?{ricerca}filter=gguf&sort=downloads&limit=100"))
    };
    let mut voci: Vec<Value> = Vec::new();
    if tipo == "scrittura" {
        // la ricerca trova anche modelli per immagini, voci e vettori: qui servono quelli che scrivono
        let trovati = chiedi(testo)?;
        voci.extend(trovati.as_array().into_iter().flatten().filter(|m| {
            matches!(m["pipeline_tag"].as_str(), None | Some("text-generation" | "image-text-to-text" | "any-to-any")) && visivi::riconosci(nome_repo(s(m, "id"))).is_none()
        }).cloned());
    } else {
        // solo quelli che poi partono davvero
        let parole: Vec<&str> = if testo.is_empty() { visivi::FAMIGLIE.iter().filter(|f| f.tipo == tipo).map(|f| f.cerca).collect() } else { vec![testo] };
        for elenco in insieme(4, &parole, |p| chiedi(p)) {
            for m in elenco?.as_array().into_iter().flatten() {
                if visivi::riconosci(nome_repo(s(m, "id"))).is_some_and(|f| f.tipo == tipo) && !voci.iter().any(|v| v["id"] == m["id"]) {
                    voci.push(m.clone());
                }
            }
        }
        voci.sort_by_key(|m| -n(m, "downloads"));
    }
    if testo.is_empty() {
        // questi si trovano solo cercandoli per nome
        voci.retain(|m| !rx!("(?i)uncensored|abliterat|heretic|nsfw|porn|unbound").is_match(s(m, "id")));
    }
    voci.truncate(30);
    Ok(voci
        .iter()
        .map(|m| {
            json!({"repo": m["id"], "gruppo": gruppo(s(m, "id"), ""), "scaricato": n(m, "downloads"), "licenza": licenza(m), "riservato": vero(&m["gated"]),
                   "vede": tipo == "scrittura" && matches!(s(m, "pipeline_tag"), "image-text-to-text" | "any-to-any")})
        })
        .collect())
}

fn controlla_repo(repo: &str) -> R<()> {
    let buono = rx!(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$").is_match(repo) && !repo.contains("..");
    if buono { Ok(()) } else { detto("nome del modello non valido") }
}

fn di_versione(percorso: &str) -> Option<String> {
    let nome = radice(Path::new(percorso));
    let trovate = rx!(r"(?i)(?:UD-)?(?:IQ\d\w*|Q\d\w*|BF16|F16|F32)").find_iter(&nome);
    trovate.filter(|m| matches!(nome[m.end()..].chars().next(), None | Some('.' | '-'))).last().map(|m| m.as_str().to_string())
}

fn pezzi_di() -> &'static Regex {
    rx!(r"(?i)-(\d{5})-of-(\d{5})\.gguf$")
}

fn albero(repo: &str) -> R<Vec<Value>> {
    let tutti = leggi(&format!("{HF}/api/models/{repo}/tree/main?recursive=true"))?;
    Ok(tutti
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| matches!(f["type"].as_str(), None | Some("file")))
        .map(|f| json!({"repo": repo, "percorso": f["path"], "byte": f["size"], "sha256": st(&f["lfs"], "oid")}))
        .collect())
}

fn somma(parti: &[Value]) -> i64 {
    parti.iter().map(|p| n(p, "byte")).sum()
}

/// Le versioni di un modello, dalla più leggera. Quelle divise in più file contano come una.
pub fn versioni(repo: &str) -> R<Value> {
    controlla_repo(repo)?;
    if repo == sonori::REPO {
        return versioni_sonore();
    }
    if let Some(fam) = visivi::riconosci(nome_repo(repo)) {
        return versioni_visive(repo, fam);
    }
    let mut file: Vec<Value> = albero(repo)?.into_iter().filter(|f| s(f, "percorso").to_lowercase().ends_with(".gguf")).collect();
    for f in &mut file {
        togli_campo(f, "repo");
    }
    let e_occhio = |f: &Value| s(f, "percorso").to_lowercase().contains("mmproj");
    // mmproj sono gli occhi del modello: un file a parte, uguale per tutte le versioni. BF16 pesa la metà di F32 e vede uguale.
    let f16 = |p: &str| p.match_indices("F16").any(|(i, _)| !p[..i].ends_with('B'));
    let occhi = file.iter().filter(|f| e_occhio(f)).min_by_key(|f| (!f16(s(f, "percorso")), n(f, "byte"))).cloned();
    let mut gruppi: Vec<(String, Vec<Value>)> = Vec::new();
    for f in file {
        if e_occhio(&f) || rx!("(?i)imatrix|dflash|mtp|draft").is_match(s(&f, "percorso")) {
            continue;
        }
        let nome = pezzi_di().replace(s(&f, "percorso"), ".gguf").into_owned();
        match gruppi.iter_mut().find(|g| g.0 == nome) {
            Some(g) => g.1.push(f),
            None => gruppi.push((nome, vec![f])),
        }
    }
    let mut elenco = Vec::new();
    for (nome, mut parti) in gruppi {
        parti.sort_by(|a, b| s(a, "percorso").cmp(s(b, "percorso")));
        let primo = s(&parti[0], "percorso").to_string();
        if pezzi_di().captures(&primo).is_some_and(|c| c[2].parse::<usize>().unwrap_or(0) != parti.len()) {
            continue; // ne manca un pezzo
        }
        parti.extend(occhi.clone());
        let (byte, sigla) = (somma(&parti), di_versione(&nome));
        let consigliata = sigla.as_ref().is_some_and(|x| x.to_uppercase().trim_start_matches("UD-") == "Q4_K_M");
        elenco.push(json!({"file": primo, "nome": sigla.unwrap_or_else(|| radice(Path::new(&nome))), "byte": byte, "ci_sta": ci_sta(byte as f64, MARGINE_MEMORIA),
                           "consigliata": consigliata, "parti": parti, "vede": occhi.is_some()}));
    }
    if elenco.is_empty() {
        return detto("qui non ci sono file che Troupe sa usare (serve il formato GGUF)");
    }
    elenco.sort_by_key(|v| n(v, "byte"));
    Ok(json!({"repo": repo, "licenza": licenza(&leggi(&format!("{HF}/api/models/{repo}"))?), "pagina": format!("{HF}/{repo}"), "versioni": elenco}))
}

/// Come `versioni`, ma ogni versione porta con sé tutti i pezzi che le servono, anche da altri modelli.
fn versioni_visive(repo: &str, fam: &visivi::Famiglia) -> R<Value> {
    let mut repos = vec![repo];
    repos.extend(fam.pezzi.iter().map(|p| p.repo).filter(|r| *r != repo));
    repos.sort();
    repos.dedup();
    let alberi: HashMap<&str, Vec<Value>> = repos.iter().map(|r| Ok((*r, albero(r)?))).collect::<R<_>>()?;
    let cerca = |r: &str, percorso: &str| alberi[r].iter().find(|f| f["percorso"] == percorso).cloned();
    let con_opzione = |mut f: Value, opzione: &str| {
        f["opzione"] = opzione.into();
        f
    };
    let mut comuni = Vec::new();
    for p in fam.pezzi {
        match cerca(p.repo, p.percorso) {
            Some(f) => comuni.push(con_opzione(f, p.opzione)),
            None => return detto(format!("su Hugging Face non c'è più un pezzo che serve a questo modello ({})", p.percorso)),
        }
    }
    let mut elenco = Vec::new();
    for pesi in &alberi[repo] {
        let percorso = s(pesi, "percorso");
        if !percorso.to_lowercase().ends_with(".gguf") || pezzi_di().is_match(percorso) || rx!("(?i)mmproj|lora|vae|encoder").is_match(percorso) || visivi::trova(fam.escludi, percorso) {
            continue;
        }
        let mut parti = vec![con_opzione(pesi.clone(), "--diffusion-model")];
        if let Some((opzione, questo, altro)) = fam.gemello {
            match cerca(repo, &percorso.replace(questo, altro)) {
                Some(c) if percorso.contains(questo) => parti.push(con_opzione(c, opzione)),
                _ => continue,
            }
        }
        parti.extend(comuni.iter().cloned());
        let manca: i64 = parti.iter().filter(|p| !percorso_di(repo, p).exists()).map(|p| n(p, "byte")).sum();
        let grande = parti.iter().map(|p| n(p, "byte")).max().unwrap_or(0);
        let nome = di_versione(percorso).map(|x| x.to_uppercase()).unwrap_or_else(|| radice(Path::new(percorso)));
        elenco.push(json!({"file": percorso, "nome": nome, "byte": somma(&parti), "manca": manca, "parti": parti, "vede": false,
                           "ci_sta": ci_sta(grande as f64, margine(fam.tipo).unwrap_or(0.0)), "tipo": fam.tipo, "famiglia": fam.id}));
    }
    if elenco.is_empty() {
        return detto("qui non ci sono file che Troupe sa usare (serve il formato GGUF)");
    }
    elenco.sort_by_key(|v| n(v, "byte"));
    let scelto = |v: &Value| visivi::CONSIGLIATI.iter().any(|c| c.repo == repo && v["file"] == c.file);
    let migliore = elenco.iter().position(scelto).or_else(|| elenco.iter().position(|v| s(v, "nome").starts_with("Q4"))).unwrap_or(0);
    for (i, v) in elenco.iter_mut().enumerate() {
        v["consigliata"] = (i == migliore).into();
    }
    Ok(json!({"repo": repo, "tipo": fam.tipo, "licenza": licenza(&leggi(&format!("{HF}/api/models/{repo}"))?), "pagina": format!("{HF}/{repo}"), "versioni": elenco}))
}

fn versioni_sonore() -> R<Value> {
    let albero = albero(sonori::REPO)?;
    let elenco: Vec<Value> = sonori::FAMIGLIE
        .iter()
        .filter_map(|f| {
            let pesi = albero.iter().find(|p| p["percorso"] == f.file)?;
            Some(json!({"file": f.file, "nome": f.titolo, "byte": pesi["byte"], "ci_sta": ci_sta(n(pesi, "byte") as f64, margine(f.tipo)?), "consigliata": true,
                        "parti": [pesi], "vede": false, "tipo": f.tipo, "famiglia": f.id, "licenza": f.licenza}))
        })
        .collect();
    Ok(json!({"repo": sonori::REPO, "licenza": "", "pagina": format!("{HF}/{}", sonori::REPO), "versioni": elenco}))
}

/// Per ogni mestiere i punti di partenza, col peso che resta da scaricare.
pub fn consigliati() -> Vec<Value> {
    let mut voci: Vec<Value> = CONSIGLIATI
        .iter()
        .map(|c| {
            json!({"repo": c.0, "file": c.1, "nome": c.2, "gb": c.3, "nota": c.4, "tipo": "scrittura", "byte": c.3 * 1e9, "manca": c.3 * 1e9,
                   "ci_sta": ci_sta(c.3 * 1e9, MARGINE_MEMORIA)})
        })
        .collect();
    for c in visivi::CONSIGLIATI {
        let Some(fam) = visivi::riconosci(nome_repo(c.repo)) else { continue };
        let pesi = if fam.gemello.is_some() { c.pesi / 2.0 } else { c.pesi };
        let (mut tutto, mut manca, mut grande) = (c.pesi, c.pesi, pesi);
        for p in fam.pezzi {
            tutto += p.gb;
            grande = grande.max(p.gb);
            if !casa_di(p.repo).join(solo_nome(p.percorso)).exists() {
                manca += p.gb;
            }
        }
        voci.push(json!({"repo": c.repo, "file": c.file, "nome": c.nome, "pesi": c.pesi, "nota": c.nota, "tipo": fam.tipo, "byte": tutto * 1e9, "manca": manca * 1e9,
                         "ci_sta": ci_sta(grande * 1e9, margine(fam.tipo).unwrap_or(0.0))}));
    }
    for f in sonori::FAMIGLIE {
        voci.push(json!({"repo": sonori::REPO, "file": f.file, "nome": f.titolo, "nota": f.nota, "licenza": f.licenza, "tipo": f.tipo, "byte": f.gb * 1e9,
                         "manca": f.gb * 1e9, "ci_sta": ci_sta(f.gb * 1e9, margine(f.tipo).unwrap_or(0.0))}));
    }
    for v in &mut voci {
        v["gruppo"] = gruppo(s(v, "repo"), s(v, "file")).into();
    }
    voci
}

// --- I modelli sul disco -------------------------------------------------------------

fn casa_di(repo: &str) -> PathBuf {
    cartella().join(repo.replace(['/', '\\'], "__"))
}

/// Dove sta un pezzo: quelli in comune con altri modelli stanno nella cartella del loro repo.
fn percorso_di(repo: &str, parte: &Value) -> PathBuf {
    casa_di(parte["repo"].as_str().filter(|r| !r.is_empty()).unwrap_or(repo)).join(solo_nome(s(parte, "percorso")))
}

/// I file con quella fine nelle cartelle dei modelli.
fn schede(fine: &str) -> Vec<PathBuf> {
    let c = cartella();
    let case = nomi(&c).into_iter().filter(|x| x.contains("__")).map(|x| c.join(x));
    case.flat_map(|x| nomi(&x).into_iter().filter(|f| f.ends_with(fine)).map(move |f| x.join(f)).collect::<Vec<_>>()).collect()
}

pub fn scaricati(tipo: &str) -> Vec<Value> {
    let mut voci = Vec::new();
    for scheda in schede(".json") {
        let Ok(mut v) = leggi_json(&scheda) else { continue };
        let repo = st(&v, "repo");
        if repo.is_empty() || lista(&v, "parti").iter().any(|p| !percorso_di(&repo, p).exists()) {
            continue;
        }
        let suo = assicura(&mut v, "tipo", "scrittura".into()).as_str().unwrap_or("").to_string();
        if !tipo.is_empty() && tipo != suo {
            continue;
        }
        v["gruppo"] = gruppo(&repo, s(&v, "file")).into();
        v["ci_sta"] = match margine(&suo) {
            Some(m) => ci_sta(lista(&v, "parti").iter().map(|p| n(p, "byte")).max().unwrap_or(0) as f64, m),
            None => ci_sta(n(&v, "byte") as f64, MARGINE_MEMORIA),
        }
        .into();
        voci.push(v);
    }
    voci
}

pub fn trova(id: &str) -> Option<Value> {
    if id.is_empty() {
        return None;
    }
    scaricati("").into_iter().find(|m| m["id"] == id)
}

pub fn elimina(id: &str) {
    let Some(voce) = trova(id) else { return };
    if chiudi(&ACCESO).as_ref().is_some_and(|a| a.id == id) {
        spegni();
    }
    cancella_file(&voce);
}

// --- Scaricare: uno alla volta, così il primo è pronto presto. Si può fermare e riprendere da dove era arrivato ---

struct Scaricamento {
    id: String,
    dati: Mutex<Value>,
    fatti: AtomicU64,
    ferma: AtomicBool,
    cede: AtomicBool,
    /// La versione e la licenza da scrivere alla fine; vuoto per quelli lasciati a metà prima di un riavvio.
    lavoro: Mutex<Option<(Value, String)>>,
}

impl Scaricamento {
    fn stato(&self) -> String {
        st(&chiudi(&self.dati), "stato")
    }

    fn turno(&self) -> i64 {
        n(&chiudi(&self.dati), "turno")
    }

    fn aggiorna(&self, campi: &[(&str, Value)]) {
        let mut d = chiudi(&self.dati);
        for (k, v) in campi {
            d[*k] = v.clone();
        }
    }

    fn json(&self) -> Value {
        let mut d = chiudi(&self.dati).clone();
        d["fatti"] = self.fatti.load(SeqCst).into();
        d["ferma"] = self.ferma.load(SeqCst).into();
        d["cede"] = self.cede.load(SeqCst).into();
        d
    }
}

static LISTA: Mutex<Vec<Arc<Scaricamento>>> = Mutex::new(Vec::new());

/// Quello in corso, la coda e quelli lasciati a metà, anche prima di un riavvio.
pub fn elenco_scaricamenti() -> Vec<Value> {
    for appunto in schede(".sospeso") {
        let Ok(dati) = leggi_json(&appunto) else { continue };
        let id = st(&dati, "id");
        let mut lista = chiudi(&LISTA);
        if id.is_empty() || lista.iter().any(|x| x.id == id) {
            continue;
        }
        let fatti = file_di(&dati).iter().map(|f| arrivati(f)).sum();
        lista.push(Arc::new(Scaricamento { id, dati: Mutex::new(dati), fatti: AtomicU64::new(fatti), ferma: false.into(), cede: false.into(), lavoro: Mutex::new(None) }));
    }
    let mut voci: Vec<Value> = chiudi(&LISTA).iter().map(|x| x.json()).collect();
    voci.sort_by_key(|v| (match s(v, "stato") { "in_corso" => 0, "in_coda" => 1, _ => 2 }, n(v, "turno")));
    voci
}

fn accanto(file: &Path, fine: &str) -> PathBuf {
    con_nome(file, &(nome_file(file) + fine))
}

/// I file di una versione già sul disco, interi o a metà.
fn file_di(voce: &Value) -> Vec<PathBuf> {
    let interi = lista(voce, "parti").iter().map(|p| percorso_di(s(voce, "repo"), p));
    interi.flat_map(|f| [accanto(&f, ".parte"), f]).filter(|f| f.exists()).collect()
}

fn cancella_file(voce: &Value) {
    let casa = casa_di(s(voce, "repo"));
    let mut altri = scaricati("");
    altri.extend(elenco_scaricamenti());
    // un pezzo può servire a un altro modello
    let servono: HashSet<PathBuf> =
        altri.iter().filter(|m| m["id"] != voce["id"]).flat_map(|m| lista(m, "parti").iter().map(|p| percorso_di(s(m, "repo"), p))).collect();
    let mut toccate = HashSet::from([casa.clone()]);
    for f in file_di(voce) {
        toccate.extend(f.parent().map(Path::to_path_buf));
        let nome = nome_file(&f);
        if !servono.contains(&con_nome(&f, nome.strip_suffix(".parte").unwrap_or(&nome))) {
            via(&f);
            via(&accanto(&f, ".fin_qui"));
        }
    }
    let base = radice(Path::new(s(voce, "file")));
    for fine in [".json", ".sospeso"] {
        via(&casa.join(format!("{base}{fine}")));
    }
    for c in toccate {
        let _ = std::fs::remove_dir(c); // solo se è vuota
    }
}

/// Quanti byte di un file a metà sono buoni. Le connessioni scrivono ognuna al suo posto: fin dove non ci sono buchi
/// lo dice l'appunto accanto.
fn arrivati(file: &Path) -> u64 {
    let pesa = peso(file);
    match std::fs::read_to_string(accanto(file, ".fin_qui")) {
        Ok(t) => t.trim().parse().unwrap_or(0).min(pesa),
        Err(_) => pesa,
    }
}

#[cfg(unix)]
fn scrivi_a(f: &File, dati: &[u8], dove: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(f, dati, dove)
}

#[cfg(windows)]
fn scrivi_a(f: &File, mut dati: &[u8], mut dove: u64) -> std::io::Result<()> {
    while !dati.is_empty() {
        let n = std::os::windows::fs::FileExt::seek_write(f, dati, dove)?;
        dati = &dati[n..];
        dove += n as u64;
    }
    Ok(())
}

enum Guasto {
    Fermato,
    /// Il server manda solo file interi.
    SenzaPezzi,
    Rete(Rete),
    Disco(String),
}

/// Più connessioni insieme, ognuna scrive nel suo tratto del file: in memoria passa solo quello che è in viaggio.
fn a_pezzi(url: &str, parte: &Path, byte: u64, stato: &Scaricamento, base: u64, attesa: f64) -> Result<(), Guasto> {
    let disco = |e: std::io::Error| Guasto::Disco(e.to_string());
    let (appunto, inizio) = (accanto(parte, ".fin_qui"), arrivati(parte));
    std::fs::write(&appunto, inizio.to_string()).map_err(disco)?;
    let f = File::options().create(true).truncate(false).write(true).open(parte).map_err(disco)?;
    let basta = AtomicBool::new(false);
    let guasto: Mutex<Option<Guasto>> = Mutex::new(None);
    let prossimo = AtomicU64::new(inizio);
    // fin dove il file non ha buchi, e i tratti finiti più avanti
    let fin_qui: Mutex<(u64, Vec<u64>)> = Mutex::new((inizio, Vec::new()));
    let tratto = |da: u64| -> Result<(), Guasto> {
        let a = (da + PEZZO).min(byte);
        let r = chiama("GET", url, &[("Range", &format!("bytes={da}-{}", a - 1))], None, attesa).map_err(Guasto::Rete)?;
        if r.status().as_u16() != 206 {
            return Err(Guasto::SenzaPezzi);
        }
        let (mut lettore, mut dove, mut b) = (r.into_body().into_reader(), da, [0u8; 32 * 1024]);
        loop {
            if stato.ferma.load(SeqCst) || basta.load(SeqCst) {
                return Err(Guasto::Fermato);
            }
            let quanti = lettore.read(&mut b).map_err(|e| Guasto::Rete(Rete::Giu(e.to_string())))?;
            if quanti == 0 {
                break;
            }
            if dove + quanti as u64 > a {
                return Err(Guasto::SenzaPezzi);
            }
            scrivi_a(&f, &b[..quanti], dove).map_err(|e| Guasto::Disco(e.to_string()))?;
            dove += quanti as u64;
            stato.fatti.fetch_add(quanti as u64, SeqCst);
        }
        if dove != a {
            return Err(Guasto::Rete(Rete::Giu("la connessione si è interrotta".into())));
        }
        let mut x = chiudi(&fin_qui);
        x.1.push(da);
        while let Some(i) = x.1.iter().position(|d| *d == x.0) {
            x.1.swap_remove(i);
            x.0 = (x.0 + PEZZO).min(byte);
        }
        std::fs::write(&appunto, x.0.to_string()).map_err(|e| Guasto::Disco(e.to_string()))
    };
    std::thread::scope(|s| {
        for _ in 0..CONNESSIONI {
            s.spawn(|| loop {
                let da = prossimo.fetch_add(PEZZO, SeqCst);
                if da >= byte || basta.load(SeqCst) {
                    break;
                }
                if let Err(g) = tratto(da) {
                    basta.store(true, SeqCst);
                    chiudi(&guasto).get_or_insert(g);
                    break;
                }
            });
        }
    });
    let fino = chiudi(&fin_qui).0;
    f.set_len(fino).map_err(disco)?; // via quello che è arrivato oltre un buco
    via(&appunto);
    stato.fatti.store(base + fino, SeqCst);
    let esito = chiudi(&guasto).take().map_or(Ok(()), Err);
    esito
}

fn tutto_intero(url: &str, parte: &Path, avuti: u64, byte: u64, stato: &Scaricamento, base: u64) -> Result<(), Guasto> {
    let da = format!("bytes={avuti}-");
    let testa = [("Range", da.as_str())];
    let r = chiama("GET", url, if avuti > 0 { &testa } else { &[] }, None, 6.0 * 3600.0).map_err(Guasto::Rete)?;
    // chi ignora la ripresa rimanda il file dall'inizio
    let continua = avuti > 0 && r.status().as_u16() == 206;
    let mut f = File::options().create(true).write(true).append(continua).truncate(!continua).open(parte).map_err(|e| Guasto::Disco(e.to_string()))?;
    stato.fatti.store(base + if continua { avuti } else { 0 }, SeqCst);
    let (mut lettore, mut b) = (r.into_body().into_reader(), [0u8; 32 * 1024]);
    loop {
        if stato.ferma.load(SeqCst) {
            return Err(Guasto::Fermato);
        }
        match lettore.read(&mut b).map_err(|e| Guasto::Rete(Rete::Giu(e.to_string())))? {
            0 => break,
            quanti => {
                f.write_all(&b[..quanti]).map_err(|e| Guasto::Disco(e.to_string()))?;
                stato.fatti.fetch_add(quanti as u64, SeqCst);
            }
        }
    }
    if peso(parte) < byte { Err(Guasto::Rete(Rete::Giu("la connessione si è interrotta".into()))) } else { Ok(()) }
}

fn impronta(file: &Path) -> R<String> {
    let (mut c, mut f, mut b) = (ring::digest::Context::new(&ring::digest::SHA256), File::open(file)?, vec![0u8; 256 * 1024]);
    loop {
        match f.read(&mut b)? {
            0 => break,
            quanti => c.update(&b[..quanti]),
        }
    }
    Ok(c.finish().as_ref().iter().map(|x| format!("{x:02x}")).collect())
}

fn scarica_pesi(url: &str, file: &Path, byte: u64, sha256: &str, stato: &Scaricamento) -> R<()> {
    if file.exists() && peso(file) == byte {
        stato.fatti.fetch_add(byte, SeqCst);
        return Ok(());
    }
    let parte = accanto(file, ".parte");
    let (base, mut errori, mut pezzi) = (stato.fatti.load(SeqCst), 0u64, byte > 2 * PEZZO);
    loop {
        let avuti = arrivati(&parte);
        if avuti >= byte && parte.exists() {
            break;
        }
        stato.fatti.store(base + avuti, SeqCst);
        // una connessione muta non deve tenere tutto fermo; se è solo lenta, la volta dopo ha più tempo
        let attesa = 120.0 * 2f64.powi(errori as i32);
        let esito = if pezzi { a_pezzi(url, &parte, byte, stato, base, attesa) } else { tutto_intero(url, &parte, avuti, byte, stato, base) };
        match esito {
            Ok(()) => errori = 0,
            Err(Guasto::Fermato) => return Err(Errore::Fermato),
            Err(Guasto::SenzaPezzi) => pezzi = false,
            Err(Guasto::Rete(Rete::Stato(c @ (401 | 403 | 404), _))) => return detto(format!("il file non si può scaricare ({c})")),
            Err(g) => {
                if spazio_libero(file.parent().unwrap_or(file)) < 10 * 1024 * 1024 {
                    return detto("il disco è pieno");
                }
                if let Guasto::Disco(e) = g {
                    return detto(format!("non riesco a scrivere sul disco: {e}"));
                }
                errori = if arrivati(&parte) > avuti { 1 } else { errori + 1 }; // se qualcosa è arrivato la connessione è viva
                if errori > 5 {
                    return detto("la connessione cade di continuo: premi Riprendi quando torna stabile");
                }
                for _ in 0..errori * 20 {
                    if stato.ferma.load(SeqCst) {
                        return Err(Errore::Fermato);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
    if !sha256.is_empty() {
        stato.aggiorna(&[("fase", "controllo".into())]);
        if impronta(&parte)? != sha256 {
            via(&parte);
            return detto("il file è arrivato rovinato e l'ho cancellato: scaricalo di nuovo");
        }
        stato.aggiorna(&[("fase", "scarico".into())]);
    }
    Ok(std::fs::rename(&parte, file)?)
}

/// Si mette in coda e parte in sottofondo quando è il suo turno.
pub fn scarica(repo: &str, file: &str) -> R<Value> {
    controlla_repo(repo)?;
    let id = format!("{repo}/{file}");
    if trova(&id).is_some() {
        return detto("questo modello c'è già");
    }
    let dettagli = versioni(repo)?;
    let Some(versione) = lista(&dettagli, "versioni").iter().find(|v| v["file"] == file).cloned() else { return detto("questa versione non c'è più su Hugging Face") };
    let mio = json!({"repo": repo, "parti": versione["parti"]});
    let gia: u64 = file_di(&mio).iter().map(|f| arrivati(f)).sum();
    elenco_scaricamenti();
    let mut elenco = chiudi(&LISTA);
    let mut attesi: Vec<Value> = elenco.iter().map(|x| x.json()).filter(|x| matches!(s(x, "stato"), "in_corso" | "in_coda")).collect();
    if attesi.iter().any(|x| x["id"] == id.as_str()) {
        return detto("questo modello sta già arrivando");
    }
    // lo spazio deve bastare anche per chi è in coda; un pezzo in comune si conta una volta sola
    let coda_piena = !attesi.is_empty();
    attesi.push(mio);
    let pezzi: HashMap<PathBuf, u64> = attesi.iter().flat_map(|x| lista(x, "parti").iter().map(|p| (percorso_di(s(x, "repo"), p), n(p, "byte") as u64))).collect();
    let presi: u64 = attesi.iter().flat_map(file_di).collect::<HashSet<_>>().iter().map(|f| arrivati(f)).sum();
    let servono = pezzi.values().sum::<u64>().saturating_sub(presi) + MARGINE_DISCO;
    if libero() < servono {
        return detto(format!("non c'è abbastanza spazio: servono {:.0} GB liberi{}, ne hai {:.0}", servono as f64 / 1e9, if coda_piena { ", contando la coda" } else { "" }, libero() as f64 / 1e9));
    }
    let nome = if repo == sonori::REPO { st(&versione, "nome") } else { format!("{} {}", nome_repo(repo).trim_end_matches("-GGUF"), s(&versione, "nome")) };
    let turno = elenco.iter().map(|x| x.turno()).max().unwrap_or(0).max(0) + 1;
    let dati = json!({"id": id, "repo": repo, "file": file, "nome": nome, "byte": versione["byte"], "parti": versione["parti"], "fatti": gia, "stato": "in_coda", "fase": "motore",
                      "errore": "", "ferma": false, "cede": false, "turno": turno, "tipo": versione["tipo"].as_str().unwrap_or("scrittura")});
    let casa = casa_di(repo);
    std::fs::create_dir_all(&casa)?;
    let mut fermo = dati.clone();
    fermo["stato"] = "fermo".into();
    std::fs::write(casa.join(format!("{}.sospeso", radice(Path::new(file)))), fermo.to_string())?;
    let licenza = versione["licenza"].as_str().filter(|l| !l.is_empty()).unwrap_or(s(&dettagli, "licenza")).to_string();
    let nuovo = Arc::new(Scaricamento { id: id.clone(), dati: Mutex::new(dati), fatti: AtomicU64::new(gia), ferma: false.into(), cede: false.into(), lavoro: Mutex::new(Some((versione, licenza))) });
    elenco.retain(|x| x.id != id);
    elenco.push(nuovo.clone());
    drop(elenco);
    prossimo();
    Ok(nuovo.json())
}

fn arriva(stato: &Scaricamento, versione: &Value, licenza: &str) -> R<()> {
    let d = chiudi(&stato.dati).clone();
    let (repo, file) = (s(&d, "repo"), s(&d, "file"));
    installa_motore(motore_di(s(&d, "tipo")))?;
    stato.aggiorna(&[("fase", "scarico".into())]);
    stato.fatti.store(0, SeqCst);
    for parte in lista(versione, "parti") {
        let dove = percorso_di(repo, parte);
        std::fs::create_dir_all(dove.parent().unwrap_or(&dove))?;
        let da = parte["repo"].as_str().unwrap_or(repo);
        let url = format!("{HF}/{da}/resolve/main/{}", per_url(s(parte, "percorso"), "/"));
        scarica_pesi(&url, &dove, n(parte, "byte") as u64, s(parte, "sha256"), stato)?;
    }
    let casa = casa_di(repo);
    let base = radice(Path::new(file));
    let scheda = json!({"id": d["id"], "nome": d["nome"], "repo": repo, "file": file, "byte": versione["byte"], "vede": versione["vede"], "licenza": licenza,
                        "parti": versione["parti"], "tipo": d["tipo"], "famiglia": st(versione, "famiglia")});
    scrivi_sicuro(&casa.join(format!("{base}.json")), &json_bello(&scheda, 1))?;
    via(&casa.join(format!("{base}.sospeso")));
    Ok(())
}

/// Se non sta arrivando niente, tocca al primo della coda.
fn prossimo() {
    let lista = chiudi(&LISTA);
    if lista.iter().any(|x| x.stato() == "in_corso") {
        return;
    }
    let Some(primo) = lista.iter().filter(|x| x.stato() == "in_coda" && chiudi(&x.lavoro).is_some()).min_by_key(|x| x.turno()).cloned() else { return };
    primo.aggiorna(&[("stato", "in_corso".into())]);
    std::thread::spawn(move || {
        let (versione, licenza) = chiudi(&primo.lavoro).clone().unwrap_or_default();
        match arriva(&primo, &versione, &licenza) {
            Ok(()) => chiudi(&LISTA).retain(|x| !Arc::ptr_eq(x, &primo)),
            Err(Errore::Fermato) => {
                let stato = if primo.cede.load(SeqCst) { "in_coda" } else { "fermo" };
                primo.ferma.store(false, SeqCst);
                primo.cede.store(false, SeqCst);
                primo.aggiorna(&[("stato", stato.into()), ("fase", "motore".into())]);
            }
            Err(e) => primo.aggiorna(&[("stato", "errore".into()), ("errore", e.to_string().into())]),
        }
        prossimo();
    });
}

pub fn ferma(id: &str) {
    if let Some(x) = chiudi(&LISTA).iter().find(|x| x.id == id) {
        match x.stato().as_str() {
            "in_coda" => x.aggiorna(&[("stato", "fermo".into())]),
            "in_corso" => {
                x.cede.store(false, SeqCst);
                x.ferma.store(true, SeqCst);
            }
            _ => {}
        }
    }
}

/// Passa davanti: quello che sta arrivando gli cede il posto e riprende subito dopo, da dove era.
pub fn anticipa(id: &str) {
    let lista = chiudi(&LISTA);
    let Some(x) = lista.iter().find(|x| x.id == id && x.stato() == "in_coda") else { return };
    let primo = lista.iter().map(|x| x.turno()).min().unwrap_or(0);
    x.aggiorna(&[("turno", (primo - 2).into())]);
    for altro in lista.iter().filter(|x| x.stato() == "in_corso") {
        altro.aggiorna(&[("turno", (primo - 1).into())]);
        altro.cede.store(true, SeqCst);
        altro.ferma.store(true, SeqCst);
    }
}

/// Rinuncia a uno scaricamento a metà e libera lo spazio.
pub fn butta(id: &str) {
    let trovato = chiudi(&LISTA).iter().find(|x| x.id == id).cloned();
    let Some(x) = trovato.filter(|x| !matches!(x.stato().as_str(), "in_corso" | "in_coda")) else { return };
    cancella_file(&x.json());
    chiudi(&LISTA).retain(|y| y.id != id);
}

// --- I motori: llama.cpp per scrivere, stable-diffusion.cpp per immagini e video, audio.cpp per voci, suoni e musica ---

static INSTALLAZIONE: Mutex<()> = Mutex::new(());

pub fn motore_di(tipo: &str) -> &'static str {
    match tipo {
        "scrittura" => "scrittura",
        t if sonori::RUOLI.contains(&t) => "sonori",
        _ => "visivi",
    }
}

fn motore(quale: &str) -> Option<PathBuf> {
    let nome = match quale { "scrittura" => "llama-server", "visivi" => "sd-cli", _ => "audiocpp_cli" };
    let nome = format!("{nome}{}", std::env::consts::EXE_SUFFIX);
    fn guarda(c: &Path, nome: &str, trovati: &mut Vec<PathBuf>) {
        for f in std::fs::read_dir(c).into_iter().flatten().flatten() {
            let (p, tipo) = (f.path(), f.file_type());
            if tipo.is_ok_and(|t| t.is_dir()) {
                if !nome_file(&p).ends_with(".parte") {
                    guarda(&p, nome, trovati);
                }
            } else if nome_file(&p) == nome {
                trovati.push(p);
            }
        }
    }
    let mut trovati = Vec::new();
    guarda(&cartella().join(".motore"), &nome, &mut trovati);
    trovati.into_iter().max_by(|a, b| quando(a).unwrap_or(0.0).total_cmp(&quando(b).unwrap_or(0.0)))
}

/// Il pacchetto giusto per questo computer, dal preferito. Vulkan usa le schede NVIDIA, AMD e Intel.
fn pacchetti(quale: &str, sistema: &str, arm: bool) -> &'static [&'static str] {
    match (quale, sistema, arm) {
        ("scrittura", "macos", true) => &["macos-arm64"],
        ("scrittura", "macos", false) => &["macos-x64"],
        ("scrittura", "windows", true) => &["win-cpu-arm64"],
        ("scrittura", "windows", false) => &["win-vulkan-x64", "win-cpu-x64"],
        ("scrittura", _, true) => &["ubuntu-vulkan-arm64", "ubuntu-arm64"],
        ("scrittura", _, false) => &["ubuntu-vulkan-x64", "ubuntu-x64"],
        ("visivi", "macos", true) => &[r"Darwin-macOS-[\d.]+-arm64"],
        ("visivi", "windows", false) => &["win-vulkan-x64", "win-cpu-x64"],
        ("visivi", "linux", false) => &[r"Linux-Ubuntu-[\d.]+-x86_64-vulkan", r"Linux-Ubuntu-[\d.]+-x86_64"],
        ("sonori", "macos", true) => &["macos-arm64-metal"],
        ("sonori", "macos", false) => &["macos-x64-cpu"],
        ("sonori", "windows", false) => &["windows-x64-vulkan-portable", "windows-x64-cpu-portable"],
        ("sonori", "linux", false) => &["ubuntu-x64-vulkan-portable", "ubuntu-x64-cpu-portable"],
        _ => &[],
    }
}

fn rilasci(quale: &str) -> R<Value> {
    let (dove, versione) = match quale {
        "scrittura" => return leggi(&format!("{GITHUB}?per_page=5")),
        "visivi" => (GITHUB_VISIVI, VERSIONE_VISIVI),
        _ => (GITHUB_SONORI, VERSIONE_SONORI),
    };
    match leggi(&format!("{dove}/tags/{versione}")) {
        Ok(r) => Ok(json!([r])),
        Err(_) => leggi(&format!("{dove}?per_page=5")), // quella provata non c'è più: meglio una recente che niente
    }
}

fn installa_motore(quale: &'static str) -> R<PathBuf> {
    let _solo = chiudi(&INSTALLAZIONE);
    if let Some(p) = motore(quale) {
        return Ok(p);
    }
    let (sistema, processore) = (std::env::consts::OS, std::env::consts::ARCH);
    let adatti = pacchetti(quale, sistema, processore == "aarch64");
    if !adatti.is_empty() {
        let rilasci = rilasci(quale)?;
        for adatto in adatti {
            let schema = Regex::new(&format!(r"bin-{adatto}\.(zip|tar\.gz)$")).unwrap();
            for r in rilasci.as_array().into_iter().flatten() {
                if let Some(pacco) = lista(r, "assets").iter().find(|a| schema.is_match(s(a, "name"))) {
                    return estrai_motore(s(r, "tag_name"), pacco, quale);
                }
            }
        }
    }
    let (nome, altrimenti) = match quale { "scrittura" => ("llama.cpp", "usa Ollama"), "visivi" => ("stable-diffusion.cpp", "usa ComfyUI"), _ => ("audio.cpp", "usa una API") };
    detto(format!("{nome} non ha una versione pronta per questo computer ({sistema} {processore}): {altrimenti}"))
}

/// Tiene i permessi e i collegamenti: senza, su Mac e Linux il programma non parte.
fn apri_zip(archivio: &Path, dove: &Path) -> R<()> {
    let storto = || Errore::Detto("il pacchetto del motore non è come me lo aspettavo: riprova più tardi".into());
    let mut z = zip::ZipArchive::new(File::open(archivio)?).map_err(|_| storto())?;
    for i in 0..z.len() {
        let mut voce = z.by_index(i).map_err(|_| storto())?;
        let file = dove.join(voce.enclosed_name().ok_or_else(storto)?);
        if voce.is_dir() {
            std::fs::create_dir_all(&file)?;
            continue;
        }
        std::fs::create_dir_all(file.parent().unwrap_or(dove))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let modo = voce.unix_mode().unwrap_or(0);
            if modo & 0o170000 == 0o120000 {
                let mut verso = String::new();
                voce.read_to_string(&mut verso)?;
                // un collegamento può puntare solo a un file accanto o più sotto
                if Path::new(&verso).components().any(|c| !matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
                    return Err(storto());
                }
                std::os::unix::fs::symlink(verso, &file)?;
                continue;
            }
            std::io::copy(&mut voce, &mut File::create(&file)?)?;
            if modo & 0o111 != 0 {
                std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
            }
        }
        #[cfg(not(unix))]
        std::io::copy(&mut voce, &mut File::create(&file)?)?;
    }
    Ok(())
}

fn estrai_motore(versione: &str, pacco: &Value, quale: &'static str) -> R<PathBuf> {
    let casa = cartella().join(".motore");
    std::fs::create_dir_all(&casa)?;
    let archivio = FileProvvisorio(casa.join(solo_nome(s(pacco, "name"))));
    let provvisoria = casa.join(format!("{}.parte", solo_nome(versione)));
    let stato = Scaricamento { id: String::new(), dati: Mutex::new(json!({})), fatti: 0.into(), ferma: false.into(), cede: false.into(), lavoro: Mutex::new(None) };
    let sha = st(pacco, "digest");
    scarica_pesi(s(pacco, "browser_download_url"), &archivio.0, n(pacco, "size") as u64, sha.trim_start_matches("sha256:"), &stato)?;
    let _ = std::fs::remove_dir_all(&provvisoria);
    if estensione(&archivio.0) == ".zip" {
        apri_zip(&archivio.0, &provvisoria)?;
    } else {
        std::fs::create_dir_all(&provvisoria)?;
        tar::Archive::new(flate2::read::GzDecoder::new(File::open(&archivio.0)?)).unpack(&provvisoria)?;
    }
    std::fs::rename(&provvisoria, casa.join(solo_nome(versione)))?;
    let Some(programma) = motore(quale) else { return detto("nel pacchetto del motore non trovo il programma: riprova più tardi") };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&programma, std::fs::Permissions::from_mode(0o755));
    }
    Ok(programma)
}

// --- Accenderlo e spegnerlo ----------------------------------------------------------

struct Acceso {
    id: String,
    contesto: i64,
    url: String,
    processo: Arc<Mutex<Child>>,
}

static ACCESO: Mutex<Option<Acceso>> = Mutex::new(None);
static ACCENSIONE: Mutex<()> = Mutex::new(());

fn porta_libera() -> R<u16> {
    Ok(std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port())
}

/// L'indirizzo del motore col modello pronto. Se è già acceso con lo stesso modello risponde subito.
pub fn accendi(id: &str, contesto: i64) -> R<String> {
    let _solo = chiudi(&ACCENSIONE);
    if let Some(a) = &*chiudi(&ACCESO) {
        if a.id == id && a.contesto == contesto && matches!(chiudi(&a.processo).try_wait(), Ok(None)) {
            return Ok(a.url.clone());
        }
    }
    spegni();
    let Some(voce) = trova(id) else { return detto("il modello scelto non è più sul computer: scaricane uno dalla pagina Modelli") };
    let (programma, casa, porta) = (installa_motore("scrittura")?, casa_di(s(&voce, "repo")), porta_libera()?);
    let registro = cartella().join(".motore/registro.txt");
    let uscita = File::create(&registro)?;
    let mut c = comando(programma);
    c.arg("-m").arg(casa.join(solo_nome(s(&voce, "file"))));
    c.args(["--host", "127.0.0.1", "--port", &porta.to_string(), "-c", &contesto.to_string(), "--parallel", "1", "--reasoning", "off", "--no-ui"]);
    c.args(["--sleep-idle-seconds", "600"]); // dopo dieci minuti fermo libera la memoria
    if let Some(p) = lista(&voce, "parti").iter().find(|p| s(p, "percorso").to_lowercase().contains("mmproj")) {
        c.arg("--mmproj").arg(casa.join(solo_nome(s(p, "percorso"))));
    }
    let figlio = c.stdin(Stdio::null()).stdout(uscita.try_clone()?).stderr(uscita).spawn()?;
    let processo = Arc::new(Mutex::new(figlio));
    let url = format!("http://127.0.0.1:{porta}");
    *chiudi(&ACCESO) = Some(Acceso { id: id.into(), contesto, url: url.clone(), processo: processo.clone() });
    let scadenza = Instant::now() + Duration::from_secs(15 * 60); // da un disco lento un modello grande ci mette minuti
    while Instant::now() < scadenza {
        if !matches!(chiudi(&processo).try_wait(), Ok(None)) {
            *chiudi(&ACCESO) = None;
            let testo = String::from_utf8_lossy(&std::fs::read(&registro).unwrap_or_default()).into_owned();
            let righe: Vec<&str> = testo.lines().collect();
            let ultime = righe[righe.len().saturating_sub(3)..].join(" ");
            return detto(format!("il modello non si è acceso, forse la memoria non basta: prova una versione più leggera ({})", coda(&ultime, 300)));
        }
        if chiama("GET", &format!("{url}/health"), &[], None, 5.0).is_ok() {
            return Ok(url);
        }
        std::thread::sleep(Duration::from_millis(500)); // 503 finché carica
    }
    spegni();
    detto("il modello ci mette troppo ad accendersi: prova una versione più leggera")
}

fn chiedi_di_uscire(processo: &Mutex<Child>) {
    #[cfg(unix)]
    {
        let mut p = chiudi(processo);
        if matches!(p.try_wait(), Ok(None)) {
            unsafe { libc::kill(p.id() as i32, libc::SIGTERM) };
        }
    }
    #[cfg(not(unix))]
    let _ = chiudi(processo).kill();
}

pub fn spegni() {
    let Some(a) = chiudi(&ACCESO).take() else { return };
    chiedi_di_uscire(&a.processo);
    if aspetta(&a.processo, Some(Instant::now() + Duration::from_secs(10))).is_none() {
        let _ = chiudi(&a.processo).kill();
        let _ = chiudi(&a.processo).wait();
    }
}

pub fn spegni_tutto() {
    if let Some(p) = chiudi(&LAVORO).take() {
        chiedi_di_uscire(&p);
    }
    spegni();
}

// --- Immagini, video e audio: un lavoro alla volta -------------------------------------

static SCRITTURE: Mutex<usize> = Mutex::new(0);
static SCRITTO: Condvar = Condvar::new();
static TURNO: Mutex<()> = Mutex::new(());
static LAVORO: Mutex<Option<Arc<Mutex<Child>>>> = Mutex::new(None);

/// Finché esiste, un agente sta scrivendo e il suo modello non si può spegnere per far posto a tavole e clip.
pub struct InScrittura;

impl InScrittura {
    pub fn nuova() -> Self {
        *chiudi(&SCRITTURE) += 1;
        Self
    }
}

impl Drop for InScrittura {
    fn drop(&mut self) {
        *chiudi(&SCRITTURE) -= 1;
        SCRITTO.notify_all();
    }
}

/// Spegne il modello che scrive, se non sta scrivendo anche per un altro film.
pub fn smetti_di_scrivere() {
    let quanti = *chiudi(&SCRITTURE);
    if quanti <= 1 {
        spegni();
    }
}

pub enum Richiesta<'a> {
    Visiva(visivi::Richiesta<'a>),
    Sonora(sonori::Richiesta<'a>),
}

/// Una tavola, una clip, una voce, un suono o un brano. L'errore è una frase da mostrare all'utente.
pub fn genera(id: &str, uscita: &Path, richiesta: &Richiesta) -> R<()> {
    let Some(voce) = trova(id).filter(|v| v["tipo"] != "scrittura") else { return detto("il modello scelto non è più sul computer: scaricane uno dalla pagina Modelli") };
    let quale = motore_di(s(&voce, "tipo"));
    let programma = installa_motore(quale)?;
    let sconosciuta = || Errore::Detto("questo modello è di una famiglia che non conosco: scaricalo di nuovo".into());
    let (repo, dove) = (s(&voce, "repo"), uscita.to_string_lossy());
    let (argomenti, passi) = match richiesta {
        Richiesta::Sonora(r) => {
            let fam = sonori::famiglia(s(&voce, "famiglia")).ok_or_else(sconosciuta)?;
            let pesi = lista(&voce, "parti").first().map(|p| percorso_di(repo, p)).unwrap_or_default();
            (sonori::argomenti(fam, &pesi.to_string_lossy(), &dove, r), 0)
        }
        Richiesta::Visiva(r) => {
            let fam = visivi::famiglia(s(&voce, "famiglia")).ok_or_else(sconosciuta)?;
            let pezzi: Vec<_> = lista(&voce, "parti").iter().map(|p| (st(p, "opzione"), percorso_di(repo, p).to_string_lossy().into_owned())).collect();
            (visivi::argomenti(fam, &pezzi, r, &dove, numero_a_caso() % (1 << 31)), fam.passi)
        }
    };
    let _turno = loop {
        match TURNO.try_lock() {
            Ok(t) => break t,
            Err(TryLockError::Poisoned(t)) => break t.into_inner(),
            Err(TryLockError::WouldBlock) => {
                fermate::controlla()?;
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    };
    {
        let mut quanti = chiudi(&SCRITTURE);
        while *quanti > 0 {
            quanti = SCRITTO.wait_timeout(quanti, Duration::from_millis(500)).unwrap_or_else(|e| e.into_inner()).0;
            fermate::controlla()?;
        }
        spegni(); // in memoria non ci stanno tutti e due
    }
    fermate::controlla()?;
    via(uscita);
    let (righe, codice) = lavora(programma, argomenti, passi, quale)?;
    if codice != 0 && fermate::richiesta() {
        via(uscita);
        return Err(Errore::Fermato);
    }
    if codice == 0 && peso(uscita) > 0 {
        return Ok(());
    }
    let errori: Vec<&str> = righe.iter().map(String::as_str).filter(|r| rx!("(?i)error|failed").is_match(r)).collect();
    let errori = if errori.is_empty() { righe.iter().map(String::as_str).collect() } else { errori };
    if codice < 0 || rx!("(?i)alloc|out of memory|insufficient memory").is_match(&errori.join(" ")) {
        return detto("il lavoro si è interrotto, probabilmente la memoria non basta: chiudi altri programmi o scegli un modello più leggero");
    }
    let ultimi = errori[errori.len().saturating_sub(2)..].join(" ");
    detto(format!("il modello non ce l'ha fatta: {}", if ultimi.is_empty() { "nessun messaggio" } else { coda(&ultimi, 300) }))
}

/// Fa girare il motore e ne segue i passi. Restituisce le ultime righe che ha scritto e com'è finita.
fn lavora(programma: PathBuf, argomenti: Vec<String>, passi: i64, quale: &str) -> R<(Vec<String>, i32)> {
    let (mut lettura, scrittura) = std::io::pipe()?;
    let a_due = argomenti.iter().any(|a| a == "--high-noise-diffusion-model"); // due modelli, che si dividono i passi
    let mut c = comando(programma);
    c.args(argomenti).stdin(Stdio::null()).stdout(scrittura.try_clone()?).stderr(scrittura);
    let processo = Arc::new(Mutex::new(c.spawn()?));
    drop(c); // chiude la nostra copia del tubo: la lettura finisce con il programma
    *chiudi(&LAVORO) = Some(processo.clone());
    let guardia = {
        let p = processo.clone();
        // nessun limite di tempo: dura quanto serve, e «Ferma» lo interrompe
        std::thread::spawn(move || aspetta(&p, None).unwrap_or(-1))
    };
    let ferma = processo.clone();
    let mut righe: Vec<String> = Vec::new();
    let esito = fermate::spegnendo(move || drop(chiudi(&ferma).kill()), || {
        let (mut b, mut resto) = ([0u8; 4096], Vec::new());
        loop {
            let quanti = lettura.read(&mut b)?;
            resto.extend_from_slice(&b[..quanti]);
            while let Some(i) = resto.iter().position(|x| matches!(x, b'\r' | b'\n')).or((quanti == 0 && !resto.is_empty()).then(|| resto.len() - 1)) {
                let riga = String::from_utf8_lossy(&resto.drain(..=i).collect::<Vec<_>>()).trim_end().to_string();
                if riga.trim().is_empty() {
                    continue;
                }
                if let Some(p) = rx!(r"(\d+)/(\d+) - ([\d.]+)(s/it|it/s)").captures(&riga) {
                    let (fatti, tutti, ritmo) = (p[1].parse().unwrap_or(0), p[2].parse().unwrap_or(0), p[3].parse::<f64>().unwrap_or(0.0));
                    // gli altri conteggi sono i pezzi del risultato, quando i passi sono finiti
                    let dice = if tutti == passi || a_due && tutti < passi { tempi::passi } else { tempi::compone };
                    dice(fatti, tutti, if &p[4] == "s/it" { ritmo } else { 1.0 / ritmo.max(0.001) });
                }
                if righe.len() == 40 {
                    righe.remove(0);
                }
                righe.push(riga);
            }
            if quanti == 0 {
                return Ok(());
            }
        }
    });
    if esito.is_err() {
        let _ = chiudi(&processo).kill();
    }
    let codice = guardia.join().unwrap_or(-1);
    *chiudi(&LAVORO) = None;
    esito?;
    let _ = std::fs::write(cartella().join(format!(".motore/registro-{quale}.txt")), righe.join("\n"));
    Ok((righe, codice))
}

#[cfg(test)]
mod prove {
    use super::*;
    use std::io::{BufRead, BufReader};

    /// Un Hugging Face finto: rispetta gli intervalli, e la prima volta fa cadere una connessione.
    fn servi(dati: Arc<Vec<u8>>, con_pezzi: bool) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", l.local_addr().unwrap());
        let caduta = Arc::new(AtomicBool::new(false));
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let (dati, caduta) = (dati.clone(), caduta.clone());
                std::thread::spawn(move || {
                    let mut c = c;
                    let mut righe = BufReader::new(c.try_clone().unwrap()).lines();
                    let mut tratto = None;
                    while let Some(Ok(r)) = righe.next() {
                        if r.is_empty() { break }
                        if let Some(t) = r.to_lowercase().strip_prefix("range: bytes=") {
                            let (a, b) = t.split_once('-').unwrap();
                            tratto = Some((a.parse::<usize>().unwrap(), b.parse::<usize>().map(|x| x + 1).unwrap_or(dati.len())));
                        }
                    }
                    let (da, a) = tratto.filter(|_| con_pezzi).unwrap_or((0, dati.len()));
                    let stato = if tratto.is_some() && con_pezzi { "206 Partial Content" } else { "200 OK" };
                    let _ = write!(c, "HTTP/1.1 {stato}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", a - da);
                    let fino = if da > 0 && !caduta.swap(true, SeqCst) { da + (a - da) / 2 } else { a };
                    let _ = c.write_all(&dati[da..fino]);
                });
            }
        });
        url
    }

    fn vuoto() -> Scaricamento {
        Scaricamento { id: "x".into(), dati: Mutex::new(json!({})), fatti: 0.into(), ferma: false.into(), cede: false.into(), lavoro: Mutex::new(None) }
    }

    #[test]
    fn arriva_intero_anche_se_cade() {
        let dati: Arc<Vec<u8>> = Arc::new((0..(PEZZO as usize * 3 + 12345)).map(|i| (i * 7 % 251) as u8).collect());
        for con_pezzi in [true, false] {
            let c = Provvisoria::nuova(&std::env::temp_dir(), "scarica-").unwrap();
            let file = c.0.join("m.gguf");
            std::fs::write(&file, &**dati).unwrap();
            let sha = impronta(&file).unwrap();
            via(&file);
            let stato = vuoto();
            scarica_pesi(&servi(dati.clone(), con_pezzi), &file, dati.len() as u64, &sha, &stato).unwrap();
            assert!(std::fs::read(&file).unwrap() == **dati);
            assert_eq!(stato.fatti.load(SeqCst), dati.len() as u64);
            assert_eq!(nomi(&c.0), ["m.gguf"]);
        }
    }

    #[test]
    fn rovinato_si_butta() {
        let c = Provvisoria::nuova(&std::env::temp_dir(), "scarica-").unwrap();
        let file = c.0.join("m.gguf");
        let e = scarica_pesi(&servi(Arc::new(vec![1; 100]), true), &file, 100, "sbagliata", &vuoto()).unwrap_err();
        assert!(e.to_string().contains("rovinato"));
        assert!(nomi(&c.0).is_empty());
    }

    #[test]
    fn i_buchi_non_contano() {
        let c = Provvisoria::nuova(&std::env::temp_dir(), "scarica-").unwrap();
        let f = c.0.join("m.parte");
        std::fs::write(&f, vec![0; 500]).unwrap();
        assert_eq!(arrivati(&f), 500);
        std::fs::write(c.0.join("m.parte.fin_qui"), "120").unwrap();
        assert_eq!(arrivati(&f), 120);
    }

    #[test]
    fn sigle() {
        assert_eq!(di_versione("a/Qwen3.6-35B-UD-Q4_K_M.gguf").as_deref(), Some("UD-Q4_K_M"));
        assert_eq!(di_versione("model-BF16.gguf").as_deref(), Some("BF16"));
        assert_eq!(di_versione("model.gguf"), None);
        assert_eq!(gruppo("unsloth/Qwen3.5-9B-GGUF", ""), "Qwen");
        assert_eq!(gruppo("x/mistero", ""), "Altri");
    }
}
