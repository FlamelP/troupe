//! Quanto spendono gli agenti: i token di ogni chiamata, il modello, il film, e la spesa stimata col listino.
//!
//! Le API si pagano a consumo e non dicono "quanto resta": il conto lo teniamo noi, riga per riga,
//! in output/.consumi.jsonl. La spesa è una stima fatta con prezzi.json (quello accanto ai film, se c'è, o quello incluso).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::base::*;

static SCRITTURA: Mutex<()> = Mutex::new(());

fn listino() -> Value {
    leggi_json(&casa().join("prezzi.json")).unwrap_or_else(|_| serde_json::from_str(include_str!("../../troupe/prezzi.json")).unwrap_or_default())
}

/// Dollari per milione di token (ingresso, uscita). Accetta anche le versioni datate (gpt-5-2025-08-07).
pub fn prezzo(modello: &str) -> Option<[f64; 2]> {
    let listino = listino();
    let prezzi = listino["dollari_per_milione"].as_object()?;
    let p = prezzi.get(modello).or_else(|| {
        prezzi.iter().filter(|(n, _)| modello.strip_prefix(n.as_str()).is_some_and(|r| r.starts_with('-'))).max_by_key(|(n, _)| n.len()).map(|(_, p)| p)
    })?;
    Some([p[0].as_f64()?, p[1].as_f64()?])
}

pub fn registra(fornitore: &str, modello: &str, entrata: i64, uscita: i64, progetto: Option<&str>) {
    // sul tuo computer e con un abbonamento non si paga a token
    let p = if matches!(fornitore, "locale" | "claude-code" | "codex") { Some([0.0, 0.0]) } else { prezzo(modello) };
    let riga = json!({"quando": ora(), "mese": mese(), "fornitore": fornitore, "modello": modello, "entrata": entrata, "uscita": uscita, "progetto": progetto,
                      "dollari": p.map(|p| arrotonda((entrata as f64 * p[0] + uscita as f64 * p[1]) / 1e6, 6))});
    let _solo = chiudi(&SCRITTURA);
    let _ = std::fs::create_dir_all(output());
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(output().join(".consumi.jsonl")) {
        let _ = f.write_all(format!("{riga}\n").as_bytes());
    }
}

pub fn riepilogo(budget: Option<f64>) -> Value {
    let mese = mese();
    let (mut spesa, mut entrata, mut uscita, mut chiamate) = (0.0, 0, 0, 0);
    let mut per_mese: BTreeMap<String, f64> = BTreeMap::new();
    let mut per_film: Vec<(String, f64, i64)> = Vec::new();
    let mut senza_prezzo = BTreeSet::new();
    // una riga alla volta: il registro cresce per anni
    if let Ok(f) = std::fs::File::open(output().join(".consumi.jsonl")) {
        for riga in BufReader::new(f).lines().map_while(Result::ok) {
            let Ok(r) = serde_json::from_str::<Value>(&riga) else { continue };
            let dollari = r["dollari"].as_f64();
            *per_mese.entry(st(&r, "mese")).or_default() += dollari.unwrap_or(0.0);
            if r["mese"] != mese.as_str() {
                continue;
            }
            spesa += dollari.unwrap_or(0.0);
            entrata += n(&r, "entrata");
            uscita += n(&r, "uscita");
            chiamate += 1;
            if dollari.is_none() {
                senza_prezzo.insert(st(&r, "modello")); // la stima è per difetto: lo diciamo
            }
            let film = st(&r, "progetto");
            let i = per_film.iter().position(|v| v.0 == film).unwrap_or_else(|| {
                per_film.push((film, 0.0, 0));
                per_film.len() - 1
            });
            per_film[i].1 += dollari.unwrap_or(0.0);
            per_film[i].2 += n(&r, "entrata") + n(&r, "uscita");
        }
    }
    per_film.sort_by(|a, b| b.1.total_cmp(&a.1));
    let listino = listino();
    let ultimi = per_mese.len().saturating_sub(6);
    json!({
        "mese": mese, "dollari": arrotonda(spesa, 4), "budget": budget, "percentuale": budget.map(|b| arrotonda(spesa / b * 100.0, 1)),
        "token_entrata": entrata, "token_uscita": uscita, "chiamate": chiamate, "senza_prezzo": senza_prezzo,
        "per_film": per_film.iter().map(|(p, d, t)| json!({"progetto": p, "dollari": d, "token": t})).collect::<Vec<_>>(),
        "per_mese": per_mese.iter().skip(ultimi).map(|(m, d)| json!({"mese": m, "dollari": arrotonda(*d, 4)})).collect::<Vec<_>>(),
        "listino": {"aggiornato": listino["aggiornati"], "fonti": listino["fonti"]},
    })
}

#[cfg(test)]
mod prove {
    #[test]
    fn versioni_datate() {
        assert_eq!(super::prezzo("gpt-5-2025-08-07"), super::prezzo("gpt-5"));
        assert_eq!(super::prezzo("gpt-5-mini-2025"), super::prezzo("gpt-5-mini"));
        assert!(super::prezzo("mai-visto").is_none());
    }
}
