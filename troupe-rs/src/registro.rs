//! Dove vanno i messaggi di chi lavora: sul terminale, oppure alla pagina. Ogni lavoro gira nel suo thread e sceglie.

use std::cell::RefCell;
use std::sync::Arc;

type Scrive = Arc<dyn Fn(&str)>;

thread_local! {
    static LOG: RefCell<Option<Scrive>> = const { RefCell::new(None) };
    static PROGETTO: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn usa_log(f: Option<Scrive>) {
    LOG.with(|l| *l.borrow_mut() = f);
}

/// Il film a cui attribuire i token spesi da questo thread.
pub fn usa_progetto(nome: Option<String>) {
    PROGETTO.with(|p| *p.borrow_mut() = nome);
}

pub fn progetto() -> Option<String> {
    PROGETTO.with(|p| p.borrow().clone())
}

pub fn log(messaggio: impl AsRef<str>) {
    match LOG.with(|l| l.borrow().clone()) {
        Some(f) => f(messaggio.as_ref()),
        None => println!("{}", messaggio.as_ref()),
    }
}

/// Fa il lavoro mandando i messaggi altrove.
pub fn con_log<T>(f: impl Fn(&str) + 'static, lavoro: impl FnOnce() -> T) -> T {
    let prima = LOG.with(|l| l.borrow_mut().replace(Arc::new(f)));
    let esito = lavoro();
    usa_log(prima);
    esito
}
