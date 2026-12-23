//! A che punto è un lavoro, detto in parole semplici, e quanto manca.
//!
//! Il tempo previsto si impara: ogni tavola, clip o agente finito lascia la sua durata, divisa per modello,
//! e la volta dopo si parte da lì. La prima volta si guarda a che passo è il modello che genera.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::base::*;

const RICORDATE: usize = 5; // le ultime durate di ogni cosa: il computer e i servizi cambiano
static SCRITTURA: Mutex<()> = Mutex::new(());

/// Nome e chiave con cui se ne ricorda la durata.
pub type Pezzo = (String, String);

fn ricorda(file: &Path, chiave: &str, secondi: f64) {
    let _solo = chiudi(&SCRITTURA);
    let mut tutte = leggi_json(file).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    if let Some(v) = assicura(&mut tutte, chiave, json!([])).as_array_mut() {
        v.push(json!(arrotonda(secondi, 1)));
        let troppe = v.len().saturating_sub(RICORDATE);
        v.drain(..troppe);
    }
    let _ = scrivi_sicuro(file, tutte.to_string().as_bytes());
}

fn mediana(v: &[Value]) -> Option<f64> {
    let mut d: Vec<f64> = v.iter().filter_map(Value::as_f64).collect();
    d.sort_by(f64::total_cmp);
    let m = d.len() / 2;
    match d.len() {
        0 => None,
        l if l % 2 == 1 => Some(d[m]),
        _ => Some((d[m - 1] + d[m]) / 2.0),
    }
}

struct Fetta {
    nome: String,
    chiave: String,
    stato: &'static str,
    secondi: Option<f64>,
}

/// Quanto dura comporre il risultato, finiti i passi.
const FINALE: &str = "|finale";

/// Un lavoro è fatto di pezzi: tavole, clip, agenti.
#[derive(Default)]
struct Dentro {
    cosa: String,
    pezzi: Vec<Fetta>,
    gruppo: Vec<Pezzo>,
    base: usize,
    qui: Option<usize>,
    inizio: f64,
    /// quando è stato detto, e quanto mancava allora
    passo: Option<(f64, f64)>,
    /// da quando i passi sono finiti e il modello compone il risultato
    finale: Option<f64>,
    solite: HashMap<String, f64>,
}

pub struct Andamento {
    file: PathBuf,
    dentro: Mutex<Dentro>,
}

impl Andamento {
    pub fn nuovo(file: PathBuf) -> Self {
        let mut solite = HashMap::new();
        if let Ok(Value::Object(m)) = leggi_json(&file) {
            solite.extend(m.iter().filter_map(|(c, d)| Some((c.clone(), mediana(d.as_array()?)?))));
        }
        Self { file, dentro: Mutex::new(Dentro { solite, ..Default::default() }) }
    }

    fn segna(&self, quale: usize, pezzi: &[Pezzo]) {
        self.chiudi();
        let mut d = chiudi(&self.dentro);
        if d.gruppo != pezzi || d.pezzi.is_empty() {
            // un altro giro di pezzi dentro lo stesso lavoro: dopo le clip, il loro audio
            d.gruppo = pezzi.to_vec();
            d.base = d.pezzi.len();
            d.pezzi.extend(pezzi.iter().map(|(n, c)| Fetta { nome: n.clone(), chiave: c.clone(), stato: "dopo", secondi: None }));
        }
        let qui = d.base + quale - 1;
        d.qui = Some(qui);
        d.inizio = ora();
        d.pezzi[qui].stato = "ora";
    }

    /// Il pezzo di adesso è finito. Uno non riuscito non insegna niente sui tempi.
    fn chiudi(&self) {
        let mut d = chiudi(&self.dentro);
        let Some(qui) = d.qui.take() else { return };
        d.passo = None;
        if ["ora", "bocciato"].contains(&d.pezzi[qui].stato) {
            let secondi = ora() - d.inizio;
            if d.pezzi[qui].stato == "ora" {
                d.pezzi[qui].stato = "fatto";
            }
            d.pezzi[qui].secondi = Some(secondi);
            let (chiave, finale) = (d.pezzi[qui].chiave.clone(), d.finale.take());
            drop(d);
            ricorda(&self.file, &chiave, secondi);
            self.composto(&chiave, finale);
        } else {
            d.finale = None;
        }
    }

    /// Il modello ha consegnato: ora si sa quanto ci mette dopo l'ultimo passo.
    fn composto(&self, chiave: &str, finale: Option<f64>) {
        if let Some(da) = finale {
            ricorda(&self.file, &format!("{chiave}{FINALE}"), ora() - da);
        }
    }

    pub fn adesso(&self) -> Value {
        let d = chiudi(&self.dentro);
        let fatti: Vec<f64> = d.pezzi.iter().filter(|p| ["fatto", "bocciato"].contains(&p.stato)).filter_map(|p| p.secondi).collect();
        let media = (!fatti.is_empty()).then(|| fatti.iter().sum::<f64>() / fatti.len() as f64);
        let solita = |p: &Fetta| d.solite.get(&p.chiave).copied().filter(|s| *s > 0.0).or(media);
        let mut pezzi: Vec<Value> = d
            .pezzi
            .iter()
            .map(|p| {
                let previsti = if p.stato == "dopo" { solita(p) } else { None };
                json!({"nome": p.nome, "stato": p.stato, "secondi": p.secondi, "previsti": previsti, "quota": null})
            })
            .collect();
        let Some(qui) = d.qui else {
            return json!({"cosa": d.cosa, "passo": null, "pezzi": pezzi, "mancano": null, "almeno": false, "quota": null, "finale": false});
        };
        let adesso = ora();
        let (sua, passato) = (solita(&d.pezzi[qui]), adesso - d.inizio);
        let a_pezzi = d.finale.zip(d.passo).is_some_and(|(finiti, (detto, _))| detto > finiti);
        let finale = if a_pezzi { 0.0 } else { d.solite.get(&format!("{}{FINALE}", d.pezzi[qui].chiave)).copied().unwrap_or(0.0) };
        let dai_passi = d.passo.map(|(quando, restava)| (restava + finale - (adesso - quando)).max(0.0));
        let resta = match sua {
            Some(s) => Some((s - passato).max(dai_passi.unwrap_or(0.0))),
            None => dai_passi,
        };
        let c_e = resta.is_some_and(|r| r != 0.0);
        // finiti i passi non si sa ancora quanto ci mette a comporre: la barra non dice di essere arrivata
        let massimo = if d.finale.is_some() { 0.95 } else { 0.99 };
        let questa = resta.map(|r| (passato / (passato + r).max(1.0)).min(massimo)).unwrap_or(0.0);
        pezzi[qui]["quota"] = json!(arrotonda(questa, 3));
        pezzi[qui]["previsti"] = json!(resta.filter(|r| *r != 0.0));
        let r = resta.unwrap_or(0.0);
        let dopo: Vec<f64> = d.pezzi[qui + 1..].iter().map(|p| solita(p).filter(|s| *s > 0.0).unwrap_or(passato + r)).collect();
        // non si sa ancora, o ci mette più del solito: niente numeri inventati sul tempo
        let (mancano, quota) = if !c_e && (sua.is_none() || dopo.is_empty()) {
            (Value::Null, arrotonda((qui as f64 + questa) / d.pezzi.len() as f64, 3))
        } else {
            let prima: f64 = d.pezzi[..qui].iter().filter_map(|p| p.secondi).sum();
            let resto = r + dopo.iter().sum::<f64>();
            (json!((resto).round() as i64), arrotonda(((prima + passato) / (prima + passato + resto).max(1.0)).min(0.99), 3))
        };
        // la prima volta non si sa quanto durano controllo, ritocchi e nuovi tentativi: è il minimo
        json!({"cosa": d.cosa, "passo": [qui - d.base + 1, d.gruppo.len()], "pezzi": pezzi, "mancano": mancano,
               "almeno": sua.is_none() && c_e, "quota": quota, "finale": d.finale.is_some()})
    }
}

thread_local!(static ANDAMENTO: RefCell<Option<Arc<Andamento>>> = const { RefCell::new(None) });

pub fn usa(a: Option<Arc<Andamento>>) {
    ANDAMENTO.with(|x| *x.borrow_mut() = a);
}

fn con(f: impl FnOnce(&Andamento)) {
    if let Some(a) = ANDAMENTO.with(|x| x.borrow().clone()) {
        f(&a);
    }
}

pub fn segna(quale: usize, pezzi: &[Pezzo]) {
    con(|a| a.segna(quale, pezzi));
}

pub fn fa(cosa: impl Into<String>) {
    con(|a| {
        let mut d = chiudi(&a.dentro);
        d.cosa = cosa.into();
        d.passo = None;
        let (chiave, finale) = (d.qui.map(|q| d.pezzi[q].chiave.clone()), d.finale.take());
        drop(d);
        a.composto(&chiave.unwrap_or_default(), finale);
    });
}

pub fn passi(fatti: i64, tutti: i64, secondi_l_uno: f64) {
    con(|a| {
        let mut d = chiudi(&a.dentro);
        d.passo = Some((ora(), (tutti - fatti) as f64 * secondi_l_uno));
        d.finale = (fatti >= tutti && d.qui.is_some()).then(ora);
    });
}

/// Finiti i passi, il modello compone il risultato a pezzi: da qui il tempo che manca si sa.
pub fn compone(fatti: i64, tutti: i64, secondi_l_uno: f64) {
    con(|a| {
        let mut d = chiudi(&a.dentro);
        if d.finale.is_some() {
            d.passo = Some((ora(), (tutti - fatti) as f64 * secondi_l_uno));
        }
    });
}

pub fn fallito() {
    con(|a| {
        let mut d = chiudi(&a.dentro);
        if let Some(q) = d.qui {
            d.pezzi[q].stato = "fallito";
            d.finale = None;
        }
    });
}

/// Il pezzo c'è, ma il controllo non l'ha approvato: non basta dire che è fatto.
pub fn bocciato() {
    con(|a| {
        let mut d = chiudi(&a.dentro);
        if let Some(q) = d.qui {
            d.pezzi[q].stato = "bocciato";
        }
    });
}

pub fn finisci() {
    con(|a| a.chiudi());
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn impara_e_prevede() {
        let c = Provvisoria::nuova(&std::env::temp_dir(), "tempi-").unwrap();
        let file = c.0.join("t.json");
        std::fs::write(&file, r#"{"clip|a": [100.0, 120.0, 110.0]}"#).unwrap();
        let a = Andamento::nuovo(file.clone());
        let pezzi = vec![("Clip 1".to_string(), "clip|a".to_string()), ("Clip 2".into(), "clip|a".into())];
        a.segna(1, &pezzi);
        chiudi(&a.dentro).inizio -= 55.0;
        let x = a.adesso();
        assert_eq!((x["mancano"].as_i64(), x["passo"].clone()), (Some(165), json!([1, 2])));
        assert_eq!((x["quota"].as_f64(), x["pezzi"][0]["quota"].as_f64()), (Some(0.25), Some(0.5)));
        assert_eq!(x["almeno"], false);
        a.segna(2, &pezzi);
        let x = a.adesso();
        assert_eq!((x["pezzi"][0]["stato"].as_str(), x["passo"].clone()), (Some("fatto"), json!([2, 2])));
        assert_eq!(leggi_json(&file).unwrap()["clip|a"].as_array().unwrap().len(), 4);
        // un altro giro nello stesso lavoro si aggiunge in fondo
        a.segna(1, &[("Audio 1".to_string(), "audio".to_string())]);
        assert_eq!(a.adesso()["pezzi"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn la_prima_volta_guarda_i_passi() {
        let a = Arc::new(Andamento::nuovo("/non/esiste/t.json".into()));
        usa(Some(a.clone()));
        segna(1, &[("Clip 1".into(), "nuova".into())]);
        assert!(a.adesso()["mancano"].is_null());
        passi(5, 20, 10.0);
        let x = a.adesso();
        assert_eq!((x["mancano"].as_i64(), x["almeno"].as_bool()), (Some(150), Some(true)));
        fallito();
        finisci();
        assert_eq!(a.adesso()["pezzi"][0]["stato"], "fallito");
        usa(None);
    }

    #[test]
    fn bocciata_non_vuol_dire_fatta() {
        let a = Arc::new(Andamento::nuovo("/non/esiste/t.json".into()));
        usa(Some(a.clone()));
        segna(1, &[("Tavola 1".into(), "t".into()), ("Tavola 2".into(), "t".into())]);
        bocciato();
        segna(2, &[("Tavola 1".into(), "t".into()), ("Tavola 2".into(), "t".into())]);
        let x = a.adesso();
        assert_eq!((x["pezzi"][0]["stato"].as_str(), x["pezzi"][1]["stato"].as_str()), (Some("bocciato"), Some("ora")));
        assert!(x["pezzi"][0]["secondi"].is_number());
        usa(None);
    }

    #[test]
    fn dopo_l_ultimo_passo() {
        let file = std::env::temp_dir().join(format!("troupe-{}.json", a_caso(8)));
        let _via = FileProvvisorio(file.clone());
        let a = Arc::new(Andamento::nuovo(file.clone()));
        usa(Some(a.clone()));
        segna(1, &[("Clip 1".into(), "c".into())]);
        passi(20, 20, 5.0);
        let x = a.adesso();
        assert_eq!((&x["finale"], &x["mancano"]), (&json!(true), &Value::Null));
        assert!(x["quota"].as_f64().unwrap() <= 0.95);
        std::thread::sleep(std::time::Duration::from_millis(5));
        compone(3, 10, 60.0);
        assert_eq!(a.adesso()["mancano"], 420);
        fa("Controllo la clip 1");
        assert_eq!(a.adesso()["finale"], false);
        assert!(leggi_json(&file).unwrap()["c|finale"].is_array());
        usa(None);
    }
}
