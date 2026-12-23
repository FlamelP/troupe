//! I lavori in sottofondo: gli agenti e i motori impiegano minuti, la pagina chiede a che punto sono.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::base::*;
use crate::tempi::Andamento;
use crate::{fermate, registro, tempi};

const FINITI_DA_RICORDARE: usize = 40;

pub struct Lavoro {
    pub id: String,
    dati: Mutex<Value>,
    freno: Arc<fermate::Freno>,
    andamento: Arc<Andamento>,
}

static LAVORI: Mutex<Vec<Arc<Lavoro>>> = Mutex::new(Vec::new());
/// Film -> lavoro in corso.
static OCCUPATI: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

impl Lavoro {
    pub fn segna(&self, campo: &str, valore: impl Into<Value>) {
        chiudi(&self.dati)[campo] = valore.into();
    }

    /// Quante cose ci si aspettava, e quante sono arrivate.
    pub fn conta(&self, richiesti: usize, fatti: usize) {
        self.segna("richiesti", richiesti);
        self.segna("fatti", fatti);
    }

    /// Il film nasce a lavoro iniziato: da qui in poi è occupato lui.
    pub fn e_di(&self, progetto: &str) {
        self.segna("progetto", progetto);
        chiudi(&OCCUPATI).get_or_insert_default().insert(progetto.into(), self.id.clone());
        registro::usa_progetto(Some(progetto.into()));
    }

    fn in_corso(&self) -> bool {
        chiudi(&self.dati)["stato"] == "in_corso"
    }

    fn json(&self) -> Value {
        let mut d = chiudi(&self.dati).clone();
        d["adesso"] = self.andamento.adesso();
        d
    }
}

pub fn occupato(progetto: &str) -> Option<String> {
    chiudi(&OCCUPATI).as_ref()?.get(progetto).cloned()
}

pub fn libero(progetto: &str) -> R<()> {
    if occupato(progetto).is_some() { http(409, "La troupe sta lavorando su questo progetto: riprova quando ha finito.") } else { Ok(()) }
}

pub fn avvia(tipo: &str, progetto: Option<&str>, funzione: impl FnOnce(&Lavoro) -> R<()> + Send + 'static) -> R<Value> {
    let id = a_caso(8);
    let dati = json!({"id": id, "tipo": tipo, "progetto": progetto, "stato": "in_corso", "log": [], "agente": null, "ferma": false, "errore": null});
    if let Some(p) = progetto {
        let mut o = chiudi(&OCCUPATI);
        let o = o.get_or_insert_default();
        if o.contains_key(p) {
            return http(409, "La troupe sta già lavorando su questo progetto.");
        }
        o.insert(p.into(), id.clone());
    }
    let andamento = Arc::new(Andamento::nuovo(output().join(".tempi.json")));
    let lavoro = Arc::new(Lavoro { id, dati: Mutex::new(dati), freno: Arc::default(), andamento });
    {
        let mut tutti = chiudi(&LAVORI);
        let mut di_troppo = tutti.iter().filter(|l| !l.in_corso()).count().saturating_sub(FINITI_DA_RICORDARE);
        tutti.retain(|l| {
            let via = di_troppo > 0 && !l.in_corso();
            di_troppo -= via as usize;
            !via
        });
        tutti.push(lavoro.clone());
    }
    let risposta = chiudi(&lavoro.dati).clone();
    let suo = lavoro.clone();
    if let Err(e) = std::thread::Builder::new().stack_size(2 << 20).spawn(move || lavora(suo, funzione)) {
        finito(&lavoro, Err(e.into()));
    }
    Ok(risposta)
}

fn lavora(lavoro: Arc<Lavoro>, funzione: impl FnOnce(&Lavoro) -> R<()>) {
    let scrive = lavoro.clone();
    registro::usa_log(Some(Arc::new(move |t: &str| {
        if let Some(log) = chiudi(&scrive.dati)["log"].as_array_mut() {
            log.push(t.into());
        }
    })));
    registro::usa_progetto(chiudi(&lavoro.dati)["progetto"].as_str().map(String::from));
    tempi::usa(Some(lavoro.andamento.clone()));
    fermate::usa(Some(lavoro.freno.clone()));
    let esito = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        funzione(&lavoro)?;
        tempi::finisci();
        Ok(())
    }));
    finito(&lavoro, esito.unwrap_or_else(|_| detto("qualcosa si è rotto dentro Troupe: i dettagli sono nel terminale")));
}

fn finito(lavoro: &Lavoro, esito: R<()>) {
    let progetto = st(&chiudi(&lavoro.dati), "progetto");
    // prima si libera il film, poi si dice che è finito: la pagina che lo legge può ripartire subito
    if let Some(o) = chiudi(&OCCUPATI).as_mut() {
        o.remove(&progetto);
    }
    match esito {
        Ok(()) => lavoro.segna("stato", "finito"),
        Err(Errore::Fermato) => lavoro.segna("stato", "fermato"),
        Err(e) => {
            eprintln!("Lavoro {}: {e}", lavoro.id);
            lavoro.segna("errore", e.to_string());
            lavoro.segna("stato", "errore");
        }
    }
}

pub fn in_corso(titolo: impl Fn(&str) -> String) -> Vec<Value> {
    let vivi: Vec<Arc<Lavoro>> = chiudi(&LAVORI).iter().filter(|l| l.in_corso()).cloned().collect();
    let voce = |l: &Arc<Lavoro>| {
        let d = chiudi(&l.dati).clone();
        json!({"id": d["id"], "tipo": d["tipo"], "progetto": d["progetto"], "ferma": d["ferma"], "titolo": titolo(s(&d, "progetto")), "adesso": l.andamento.adesso()})
    };
    vivi.iter().map(voce).collect()
}

fn trova(id: &str) -> Option<Arc<Lavoro>> {
    chiudi(&LAVORI).iter().find(|l| l.id == id).cloned()
}

pub fn stato(id: &str) -> R<Value> {
    trova(id).map_or_else(|| http(404, "Lavoro non trovato."), |l| Ok(l.json()))
}

/// Quello che è già pronto resta; il montaggio dura pochi secondi e si lascia finire.
pub fn ferma(id: &str) {
    if let Some(l) = trova(id).filter(|l| l.in_corso()) {
        l.segna("ferma", true);
        l.freno.tira();
    }
}

/// Troupe si chiude: si spegne quello che gira sul computer.
pub fn ferma_tutto() {
    let vivi: Vec<Arc<Lavoro>> = chiudi(&LAVORI).iter().filter(|l| l.in_corso()).cloned().collect();
    vivi.iter().for_each(|l| l.freno.tira());
}
