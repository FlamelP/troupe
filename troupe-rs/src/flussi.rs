//! I flussi di ComfyUI: un file JSON esportato con «File → Export (API)» e messo nella cartella `flussi`.
//!
//! Un flusso è un modello già pronto per il computer di chi l'ha esportato: pesi, passi, misure e lunghezza sono i suoi.
//! Troupe cambia solo prompt, seme, formato, durata e immagini, e non va oltre i pixel e i fotogrammi del flusso:
//! se lì quel computer ce la fa, ce la fa anche qui.
//!
//! I punti da cambiare li trova seguendo i collegamenti. Se un flusso è troppo particolare si danno a mano, scrivendo nel
//! titolo del nodo: troupe:prompt, troupe:partenza (primo fotogramma), troupe:fine (ultimo fotogramma).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::base::*;
use crate::{rx, visivi};

pub const FORMATI: [&str; 7] = ["16:9", "9:16", "1:1", "4:5", "4:3", "3:4", "21:9"];
const CAMPI_TESTO: [&str; 7] = ["text", "prompt", "clip_l", "t5xxl", "clip_g", "string", "value"];
const NON_TESTO: [&str; 16] = ["negative", "clip", "vae", "model", "image", "pixels", "samples", "latent", "latent_image", "clip_vision_output",
    "start_image", "end_image", "seed", "noise", "sampler", "sigmas"];
const CAMPI_FOTOGRAMMI: [&str; 4] = ["length", "num_frames", "video_frames", "frames_number"];
const CAMPI_FPS: [&str; 2] = ["fps", "frame_rate"];
const CAMPI_FINE: [&str; 3] = ["end_image", "last_frame", "last_image"];

/// Nodo e campo.
type Punto = (String, String);

#[derive(Debug, Default)]
pub struct Punti {
    pub tipo: &'static str,
    prompt: Vec<Punto>,
    semi: Vec<Punto>,
    pub misure: Vec<(Punto, Punto)>,
    base: (i64, i64),
    fotogrammi: Vec<Punto>,
    massimo: i64,
    fps: f64,
    pub partenza: Option<String>,
    pub fine: Option<String>,
    pub riferimenti: Vec<String>,
}

/// Un ingresso collegato è la coppia [nodo, uscita]; tutto il resto è un valore scritto.
fn collegamento(v: &Value) -> Option<&str> {
    v.as_array().filter(|a| a.len() == 2)?[0].as_str()
}

/// Dove sta scritto davvero un numero: nel nodo, o in quello che glielo passa (PrimitiveInt e simili).
fn numero(flusso: &Value, nodo: &str, campo: &str) -> Option<Punto> {
    let (mut nodo, mut campo) = (nodo, campo);
    for _ in 0..5 {
        let v = &flusso[nodo]["inputs"][campo];
        if v.is_number() {
            return Some((nodo.into(), campo.into()));
        }
        nodo = collegamento(v)?;
        campo = "value";
    }
    None
}

fn scritti(flusso: &Value, nodo: &str) -> Vec<Punto> {
    CAMPI_TESTO.iter().filter(|c| flusso[nodo]["inputs"][**c].is_string()).map(|c| (nodo.into(), c.to_string())).collect()
}

/// Risale dal campionatore fino al nodo dove è scritto il prompt.
fn testo(flusso: &Value, nodo: &str, visti: &mut Vec<String>) -> Vec<Punto> {
    if visti.iter().any(|v| v == nodo) || flusso.get(nodo).is_none() {
        return vec![];
    }
    visti.push(nodo.into());
    let qui = scritti(flusso, nodo);
    if !qui.is_empty() {
        return qui;
    }
    let prima = |c: &str| ["positive", "conditioning"].iter().chain(&CAMPI_TESTO).position(|p| *p == c).unwrap_or(99);
    let mut campi: Vec<&String> = flusso[nodo]["inputs"].as_object().map(|o| o.keys().collect()).unwrap_or_default();
    campi.sort_by_key(|c| prima(c));
    for c in campi.into_iter().filter(|c| !NON_TESTO.contains(&c.as_str())) {
        if let Some(sopra) = collegamento(&flusso[nodo]["inputs"][c]) {
            let trovati = testo(flusso, sopra, visti);
            if !trovati.is_empty() {
                return trovati;
            }
        }
    }
    vec![]
}

fn carica_immagine(flusso: &Value, nodo: &str, visti: &mut Vec<String>) -> Option<String> {
    if visti.iter().any(|v| v == nodo) || flusso.get(nodo).is_none() {
        return None;
    }
    visti.push(nodo.into());
    if flusso[nodo]["class_type"] == "LoadImage" {
        return Some(nodo.into());
    }
    flusso[nodo]["inputs"].as_object()?.values().filter_map(collegamento).find_map(|sopra| carica_immagine(flusso, sopra, visti))
}

/// Dove mettere le mani: prompt, semi, misure, fotogrammi, immagini. L'errore dice perché non si può usare.
pub fn analizza(flusso: &Value) -> R<Punti> {
    if flusso.get("nodes").is_some() && flusso.get("links").is_some() {
        return detto("è il salvataggio normale di ComfyUI: serve quello per i programmi, da «File → Export (API)»");
    }
    let nodi = match flusso.as_object() {
        Some(o) if !o.is_empty() && o.values().all(|v| v["inputs"].is_object() && !s(v, "class_type").is_empty()) => o,
        _ => return detto("non è un flusso di ComfyUI in formato API"),
    };
    let classe = |v: &Value| st(v, "class_type");
    let video = nodi.values().any(|v| rx!("(?i)(save|combine).*(video|webm|webp|animated)|video.*(save|combine)").is_match(&classe(v)));
    if !video && !nodi.values().any(|v| rx!("SaveImage|PreviewImage").is_match(&classe(v))) {
        return detto("manca un nodo che salva il risultato (Save Image o Save Video)");
    }
    let con_titolo = |nome: &str| nodi.iter().find(|(_, v)| s(&v["_meta"], "title").trim().to_lowercase() == format!("troupe:{nome}")).map(|(n, _)| n.clone());

    let mut prompt = vec![];
    if let Some(nodo) = con_titolo("prompt") {
        prompt = scritti(flusso, &nodo);
    } else {
        for campo in ["positive", "conditioning"] {
            // KSampler e CFGGuider; BasicGuider
            for v in nodi.values() {
                if prompt.is_empty() && rx!("(?i)sampler|guider").is_match(&classe(v)) {
                    if let Some(sopra) = collegamento(&v["inputs"][campo]) {
                        prompt = testo(flusso, sopra, &mut vec![]);
                    }
                }
            }
        }
    }
    if prompt.is_empty() {
        return detto("non trovo il nodo del prompt: in ComfyUI dai a quel nodo il titolo «troupe:prompt» ed esporta di nuovo");
    }

    let mut semi: Vec<Punto> = nodi.keys().flat_map(|n| ["seed", "noise_seed"].iter().filter_map(|c| numero(flusso, n, c))).collect();
    semi.sort();
    semi.dedup();

    // Le misure sono quelle dell'immagine vuota da cui si parte; i nodi che ripetono gli stessi numeri vanno cambiati insieme.
    let valore = |p: &Punto| intero(&flusso[&p.0]["inputs"][&p.1]);
    let (mut misure, mut base) = (vec![], None);
    for (nome, v) in nodi {
        if let (Some(l), Some(a)) = (numero(flusso, nome, "width"), numero(flusso, nome, "height")) {
            let valori = (valore(&l), valore(&a));
            let vuota = classe(v).to_lowercase().contains("latent") || v["inputs"].get("batch_size").is_some() || CAMPI_FOTOGRAMMI.iter().any(|c| v["inputs"].get(c).is_some());
            if base.is_none() && vuota {
                base = Some(valori);
            }
            misure.push((l, a, valori));
        }
    }
    let misure = misure.into_iter().filter(|m| Some(m.2) == base).map(|m| (m.0, m.1)).collect();

    let lunghezze: Vec<(Punto, i64)> = if video {
        nodi.keys().flat_map(|n| CAMPI_FOTOGRAMMI.iter().filter_map(|c| numero(flusso, n, c))).map(|p| { let v = valore(&p); (p, v) }).collect()
    } else {
        vec![]
    };
    let massimo = lunghezze.iter().map(|l| l.1).max().unwrap_or(0);
    let mut per_fps: Vec<(&String, bool)> = nodi.iter().map(|(n, v)| (n, !classe(v).to_lowercase().contains("video"))).collect();
    per_fps.sort_by_key(|x| x.1);
    let fps = per_fps.iter().flat_map(|(n, _)| CAMPI_FPS.iter().filter_map(|c| numero(flusso, n, c))).map(|p| decimale(&flusso[&p.0]["inputs"][&p.1])).next().filter(|f| *f > 0.0).unwrap_or(24.0);

    let fine = con_titolo("fine").or_else(|| {
        nodi.values().flat_map(|v| CAMPI_FINE.iter().filter_map(|c| collegamento(&v["inputs"][*c]))).find_map(|sopra| carica_immagine(flusso, sopra, &mut vec![]))
    });
    let altre: Vec<String> = nodi.iter().filter(|(n, v)| v["class_type"] == "LoadImage" && Some(*n) != fine.as_ref()).map(|(n, _)| n.clone()).collect();
    let partenza = con_titolo("partenza").or_else(|| if video { altre.first().cloned() } else { None });
    Ok(Punti {
        tipo: if video { "video" } else { "immagini" },
        prompt, semi, misure, base: base.unwrap_or_default(),
        fotogrammi: lunghezze.into_iter().filter(|l| l.1 == massimo).map(|l| l.0).collect(),
        massimo, fps,
        riferimenti: altre.into_iter().filter(|n| Some(n) != partenza.as_ref()).collect(),
        partenza,
        fine: fine.filter(|_| video),
    })
}

pub fn durate(p: &Punti) -> Vec<i64> {
    let massima = if p.massimo > 0 { ((p.massimo - 1) as f64 / p.fps).round_ties_even() as i64 } else { 0 };
    if massima > 0 { (massima.min(2)..=massima).collect() } else { vec![] }
}

/// Lo stesso numero di pixel del flusso, nel formato del film. I modelli vogliono multipli di 32.
fn misure_per(base: (i64, i64), formato: &str) -> (i64, i64) {
    let (l, a) = visivi::lati(formato);
    let lato = ((base.0 * base.1) as f64 / (l * a)).sqrt();
    let m = |x: f64| 64.max((lato * x / 32.0 + 0.5) as i64 * 32);
    (m(l), m(a))
}

pub struct Immagini {
    pub partenza: Option<String>,
    pub fine: Option<String>,
    pub riferimenti: Vec<String>,
}

/// Il flusso pronto da mandare. Le immagini sono i nomi dei file già caricati su ComfyUI.
pub fn prepara(mut f: Value, p: &Punti, prompt: &str, formato: &str, durata: Option<i64>, foto: &Immagini) -> Value {
    let mut scrivi = |x: &Punto, v: Value| f[&x.0]["inputs"][&x.1] = v;
    for x in &p.prompt {
        scrivi(x, prompt.into());
    }
    for x in &p.semi {
        scrivi(x, (numero_a_caso() as u32).into());
    }
    let (larghezza, altezza) = misure_per(p.base, formato);
    for (l, a) in &p.misure {
        scrivi(l, larghezza.into());
        scrivi(a, altezza.into());
    }
    if let Some(d) = durata.filter(|d| *d > 0) {
        // Wan vuole 4n+1 fotogrammi, LTX 8n+1: 8n+1 va bene a tutti e due
        let quanti = (d as f64 * p.fps / 8.0).round_ties_even() as i64 * 8 + 1;
        for x in &p.fotogrammi {
            scrivi(x, quanti.min(p.massimo).into());
        }
    }
    let immagine = |n: &str| (n.to_string(), "image".to_string());
    if let (Some(nodo), Some(file)) = (&p.partenza, &foto.partenza) {
        scrivi(&immagine(nodo), file.as_str().into());
    }
    for (i, nodo) in p.riferimenti.iter().enumerate() {
        if let Some(file) = foto.riferimenti.get(i).or(foto.riferimenti.last()) {
            scrivi(&immagine(nodo), file.as_str().into());
        }
    }
    if let Some(nodo) = &p.fine {
        if let Some(file) = &foto.fine {
            scrivi(&immagine(nodo), file.as_str().into());
        } else {
            // nessuna tavola dopo: si stacca l'ultimo fotogramma, che è facoltativo
            for v in f.as_object_mut().into_iter().flat_map(|o| o.values_mut()) {
                for c in CAMPI_FINE {
                    if collegamento(&v["inputs"][c]).is_some() {
                        togli_campo(&mut v["inputs"], c);
                    }
                }
            }
        }
    }
    f
}

fn cartella() -> PathBuf {
    casa().join("flussi")
}

pub fn percorso(nome: &str) -> PathBuf {
    cartella().join(format!("{}.json", solo_nome(nome)))
}

/// Tutti i flussi della cartella: quelli che non si possono usare hanno il motivo.
pub fn elenco() -> Vec<(String, R<Punti>)> {
    let file = nomi(&cartella()).into_iter().filter_map(|f| f.strip_suffix(".json").map(String::from));
    file.map(|n| {
        let punti = leggi_json(&percorso(&n)).map_err(|_| Errore::Detto("non è un file JSON valido".into())).and_then(|f| analizza(&f));
        (n, punti)
    })
    .collect()
}

/// Salva un flusso, se si può usare. Con lo stesso nome sostituisce il vecchio.
pub fn aggiungi(nome: &str, contenuto: &str) -> R<Value> {
    let Ok(flusso) = serde_json::from_str::<Value>(contenuto) else { return detto("non è un file JSON valido") };
    let punti = analizza(&flusso)?;
    let mut pulito = String::new();
    for c in radice(Path::new(nome)).chars() {
        if di_parola(c) || " .()+-".contains(c) {
            pulito.push(c);
        } else if !pulito.ends_with('-') {
            pulito.push('-');
        }
    }
    let pulito = pulito.trim_matches([' ', '.', '-']);
    let pulito = if pulito.is_empty() { "flusso" } else { pulito };
    std::fs::create_dir_all(cartella())?;
    scrivi_sicuro(&percorso(pulito), &json_bello(&flusso, 1))?;
    Ok(json!({"nome": pulito, "tipo": punti.tipo}))
}

pub fn togli(nome: &str) {
    via(&percorso(nome));
}

#[cfg(test)]
mod prove {
    use super::*;

    fn wan() -> Value {
        json!({
            "1": {"class_type": "CLIPTextEncode", "inputs": {"text": "vecchio", "clip": ["9", 0]}},
            "2": {"class_type": "CLIPTextEncode", "inputs": {"text": "brutto", "clip": ["9", 0]}},
            "3": {"class_type": "LoadImage", "inputs": {"image": "a.png"}},
            "4": {"class_type": "LoadImage", "inputs": {"image": "b.png"}},
            "5": {"class_type": "WanFirstLast", "inputs": {"positive": ["1", 0], "negative": ["2", 0], "width": 832, "height": 480, "length": 81, "start_image": ["3", 0], "end_image": ["4", 0]}},
            "6": {"class_type": "KSampler", "inputs": {"seed": 1, "positive": ["5", 0], "negative": ["5", 1], "latent_image": ["5", 2]}},
            "7": {"class_type": "SaveVideo", "inputs": {"video": ["8", 0]}},
            "8": {"class_type": "CreateVideo", "inputs": {"fps": 16, "images": ["6", 0]}}
        })
    }

    #[test]
    fn trova_e_cambia() {
        let p = analizza(&wan()).unwrap();
        assert_eq!((p.tipo, p.massimo, p.fps, durate(&p)), ("video", 81, 16.0, vec![2, 3, 4, 5]));
        assert_eq!((p.partenza.as_deref(), p.fine.as_deref()), (Some("3"), Some("4")));
        let foto = Immagini { partenza: Some("x.png".into()), fine: None, riferimenti: vec![] };
        let f = prepara(wan(), &p, "nuovo", "9:16", Some(3), &foto);
        assert_eq!((&f["1"]["inputs"]["text"], &f["2"]["inputs"]["text"]), (&json!("nuovo"), &json!("brutto")));
        assert_eq!((n(&f["5"]["inputs"], "width"), n(&f["5"]["inputs"], "height"), n(&f["5"]["inputs"], "length")), (480, 832, 49));
        assert_eq!(f["3"]["inputs"]["image"], "x.png");
        assert!(f["5"]["inputs"].get("end_image").is_none());
    }

    #[test]
    fn dice_perche_no() {
        assert!(analizza(&json!({"nodes": [], "links": []})).unwrap_err().to_string().contains("Export"));
        assert!(analizza(&json!({"1": {}})).is_err());
        assert!(analizza(&json!({"1": {"class_type": "KSampler", "inputs": {}}})).unwrap_err().to_string().contains("salva"));
    }
}
