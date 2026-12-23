//! Quello che la pagina sa: la configurazione, il film aperto, il lavoro che si sta seguendo.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::base::*;

pub type Dati = Rc<Value>;

thread_local! {
    pub static CONF: RefCell<Dati> = RefCell::default();
    pub static PROGETTI: RefCell<Dati> = RefCell::default();
    /// Il dettaglio del film aperto.
    pub static FILM: RefCell<Dati> = RefCell::default();
    /// La parte del film che si sta guardando.
    pub static FASE: RefCell<String> = RefCell::default();
    /// Il lavoro seguito, se ce n'è uno. `GIRO` cambia ogni volta: chi seguiva quello di prima smette.
    pub static LAVORO: RefCell<String> = RefCell::default();
    pub static GIRO: Cell<u32> = const { Cell::new(0) };
    /// L'ultima risposta sul lavoro: cambiando scheda il riquadro si ridisegna subito com'era.
    pub static LAVORO_VISTO: RefCell<Dati> = RefCell::default();
    pub static DA_GIRARE: RefCell<Vec<i64>> = RefCell::default();
    pub static DA_APPLICARE: Cell<bool> = const { Cell::new(false) };
    /// È appena finito un lavoro: il prossimo passo si fa notare.
    pub static APPENA_FINITO: Cell<bool> = const { Cell::new(false) };
    /// Cambia solo quando i file possono essere cambiati: così i video non si ricaricano a ogni ridisegno.
    static VERSIONE: Cell<f64> = const { Cell::new(0.0) };
}

pub fn conf() -> Dati {
    CONF.with_borrow(Rc::clone)
}

pub fn film() -> Dati {
    FILM.with_borrow(Rc::clone)
}

pub fn fase() -> String {
    FASE.with_borrow(String::clone)
}

pub fn lavoro() -> String {
    LAVORO.with_borrow(String::clone)
}

pub fn occupato() -> bool {
    LAVORO.with_borrow(|l| !l.is_empty())
}

/// Si smette di seguire il lavoro.
pub fn lascia_lavoro() {
    GIRO.set(GIRO.get() + 1);
    LAVORO.set(String::new());
}

pub fn file_cambiati() {
    VERSIONE.set(adesso());
}

pub fn media(nome: &str) -> String {
    format!("/media/{}/{nome}?v={}", uri(&film().s("id")), VERSIONE.get())
}

pub fn url_film(dopo: &str) -> String {
    format!("/api/progetti/{}{dopo}", uri(&film().s("id")))
}

pub fn rotta(fase: &str) -> String {
    format!("#/film/{}/{fase}", uri(&film().s("id")))
}

/// Col motore «a mano» Troupe non genera niente da sé; le tavole possono farsi altrove, per esempio sul computer dell'utente.
pub fn tavole_pronte() -> bool {
    let c = conf();
    c.v("immagini_collegate") && c.v("modello_immagini") && !c.v("motore_immagini_manuale")
}

pub fn pronto() -> bool {
    let c = conf();
    c.v("video_collegato") && c.v("modello_video") && !c.v("motore_manuale")
}

/// A che punto è un film. Accetta sia una voce dell'elenco sia il dettaglio.
#[derive(Default)]
pub struct Avanti {
    pub totale: usize,
    pub tavole: usize,
    pub clip: usize,
    pub montato: bool,
    pub completo: bool,
    pub tavole_vecchie: bool,
    pub clip_vecchie: bool,
}

pub fn a_che_punto(f: &Value) -> Avanti {
    let totale = if f.c_e("inquadrature") { f.n("inquadrature") } else { f["budget"].n("clip") } as usize;
    let (file, superati, dettaglio) = (f.l("file"), f.l("superati"), f["file"].is_array());
    // tavole e clip fatte col prompt vecchio non contano: vanno rifatte
    let valida = |n: &str| contiene(file, n) && !contiene(superati, n);
    let nomi = |prefisso: &'static str| file.iter().filter_map(Value::as_str).filter(move |n| n.starts_with(prefisso));
    // una tavola è pronta quando ha tutte e due le vignette, inizio e fine
    let tavole = if dettaglio { nomi("storyboard_").filter(|n| valida(n) && valida(&n.replace("storyboard_", "fine_"))).count() } else { f.n("tavole") as usize };
    let clip = if dettaglio { nomi("clip_").filter(|n| valida(n)).count() } else { f.n("clip") as usize };
    // se quelle che mancano esistono già, ma col prompt vecchio, sono da rifare e non da fare
    let vecchie = |prefisso: &str| superati.iter().filter_map(Value::as_str).filter(|n| n.starts_with(prefisso)).count();
    Avanti {
        totale,
        tavole,
        clip,
        montato: if dettaglio { contiene(file, "film.mp4") && vecchie("clip_") == 0 } else { f.v("film") },
        completo: if f.c_e("completo") { f.v("completo") } else { !f.c_e("da_completare") },
        tavole_vecchie: totale > tavole && vecchie("storyboard_") >= totale - tavole,
        clip_vecchie: totale > clip && vecchie("clip_") >= totale - clip,
    }
}

/// Le lingue dei dialoghi. I film nascono nella lingua di Troupe: ci parlano i personaggi e ci scrivono gli agenti.
pub const LINGUE: [(&str, &str); 15] = [
    ("it", "italiano"), ("en", "inglese"), ("es", "spagnolo"), ("fr", "francese"), ("de", "tedesco"), ("pt", "portoghese"), ("ja", "giapponese"), ("zh", "cinese"),
    ("ko", "coreano"), ("ru", "russo"), ("pl", "polacco"), ("nl", "olandese"), ("ar", "arabo"), ("hi", "hindi"), ("tr", "turco"),
];

pub fn nome_lingua(codice: &str) -> Option<&'static str> {
    LINGUE.iter().find(|l| l.0 == codice).map(|l| l.1)
}
