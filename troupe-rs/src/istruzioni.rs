//! Le istruzioni degli agenti: quelle di Troupe e quelle riscritte da chi la usa.
//!
//! Si cambia solo il testo che dice come lavorare. Il formato della risposta lo aggiunge sempre Troupe:
//! è quello che le permette di leggere il lavoro di ognuno e passarlo a chi viene dopo.

use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use crate::agenti::ISTRUZIONI;
use crate::base::*;

pub struct Voce {
    pub chiave: &'static str,
    pub gruppo: &'static str,
    pub nome: &'static str,
    pub originale: &'static str,
    pub fisso: &'static str,
}

const LUNGHEZZA_MASSIMA: usize = 20_000;
static SCRITTURA: Mutex<()> = Mutex::new(());

fn file() -> PathBuf {
    casa().join("istruzioni.json")
}

fn mie() -> Map<String, Value> {
    match leggi_json(&file()) {
        Ok(Value::Object(m)) => m.into_iter().filter(|(_, v)| v.as_str().is_some_and(|t| !t.trim().is_empty())).collect(),
        _ => Map::new(),
    }
}

fn voce(chiave: &str) -> &'static Voce {
    ISTRUZIONI.iter().find(|v| v.chiave == chiave).expect("istruzioni sconosciute")
}

/// Solo come lavorare, senza il formato.
pub fn testo(chiave: &str) -> String {
    match mie().shift_remove(chiave) {
        Some(Value::String(t)) => t,
        _ => voce(chiave).originale.into(),
    }
}

pub fn fisso(chiave: &str) -> &'static str {
    voce(chiave).fisso
}

/// Quello che riceve il modello.
pub fn completa(chiave: &str) -> String {
    let (t, f) = (testo(chiave), fisso(chiave));
    if f.is_empty() { t } else { format!("{t}\n{f}") }
}

pub fn elenco() -> Vec<Value> {
    let mie = mie();
    ISTRUZIONI
        .iter()
        .map(|v| {
            let mia = mie.get(v.chiave).and_then(Value::as_str);
            json!({"chiave": v.chiave, "gruppo": v.gruppo, "nome": v.nome, "originale": v.originale, "fisso": v.fisso,
                   "testo": mia.unwrap_or(v.originale), "cambiata": mia.is_some()})
        })
        .collect()
}

/// Un testo vuoto, o uguale all'originale, rimette le istruzioni di Troupe.
pub fn salva(chiave: &str, nuovo: &str) -> R<Value> {
    let Some(v) = ISTRUZIONI.iter().find(|v| v.chiave == chiave) else { return http(404, "Questo agente non c'è.") };
    let nuovo = nuovo.replace("\r\n", "\n");
    let nuovo = nuovo.trim();
    if nuovo.chars().count() > LUNGHEZZA_MASSIMA {
        return http(400, format!("Le istruzioni sono troppo lunghe: al massimo {LUNGHEZZA_MASSIMA} caratteri."));
    }
    {
        let _solo = chiudi(&SCRITTURA);
        let mut mie = mie();
        mie.shift_remove(chiave);
        if !nuovo.is_empty() && nuovo != v.originale {
            mie.insert(chiave.into(), nuovo.into());
        }
        scrivi_sicuro(&file(), &json_bello(&Value::Object(mie), 2))?;
    }
    Ok(elenco().into_iter().find(|x| x["chiave"] == chiave).unwrap_or_default())
}
