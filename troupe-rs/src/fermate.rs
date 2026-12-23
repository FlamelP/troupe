//! Fermare un lavoro a metà. Chi lavora chiama `controlla` nei punti in cui può smettere senza lasciare niente di rotto;
//! quello che gira sul computer si spegne subito, quello già chiesto a un servizio si aspetta: è già pagato.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::base::{chiudi, Errore, R};

type Spegni = Box<dyn Fn() + Send>;

#[derive(Default)]
pub struct Freno {
    tirato: AtomicBool,
    spegni: Mutex<Option<Spegni>>,
}

impl Freno {
    pub fn tira(&self) {
        let spegni = chiudi(&self.spegni);
        self.tirato.store(true, Ordering::SeqCst);
        if let Some(f) = &*spegni {
            f();
        }
    }
}

thread_local!(static FRENO: RefCell<Option<Arc<Freno>>> = const { RefCell::new(None) });

/// Il freno di questo thread.
pub fn usa(freno: Option<Arc<Freno>>) {
    FRENO.with(|f| *f.borrow_mut() = freno);
}

fn mio() -> Option<Arc<Freno>> {
    FRENO.with(|f| f.borrow().clone())
}

pub fn richiesta() -> bool {
    mio().is_some_and(|f| f.tirato.load(Ordering::SeqCst))
}

pub fn controlla() -> R<()> {
    if richiesta() { Err(Errore::Fermato) } else { Ok(()) }
}

/// Mentre `lavoro` gira, fermare vuol dire chiamare `spegni`: l'errore che ne segue non è un errore.
pub fn spegnendo<T>(spegni: impl Fn() + Send + 'static, lavoro: impl FnOnce() -> R<T>) -> R<T> {
    let Some(freno) = mio() else { return lavoro() };
    {
        let mut posto = chiudi(&freno.spegni);
        controlla()?;
        *posto = Some(Box::new(spegni));
    }
    let esito = lavoro();
    *chiudi(&freno.spegni) = None;
    if esito.is_err() {
        controlla()?;
    }
    esito
}
