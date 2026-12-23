//! L'interfaccia di Troupe. Nessun framework: poche variabili di stato, viste ridisegnate a mano, percorsi nell'hash così
//! il tasto Indietro funziona. I clic e gli altri eventi si ascoltano una volta sola, sul documento.

#[macro_use]
mod base;
mod banco;
mod casa;
mod film;
mod impostazioni;
mod lavori;
mod materiali;
mod modelli;
mod nuovo;
mod stato;
mod traduci;

use base::*;
use lavori::{avvia, avvia_con};
use stato::*;
use wasm_bindgen::prelude::wasm_bindgen;
use web_sys::{HtmlDetailsElement, KeyboardEvent};

/// Comincia tutto da qui. `dati` è la lingua coi suoi testi, come li dà il programma.
#[wasm_bindgen]
pub fn parti(dati: &str) {
    traduci::accendi(&serde_json::from_str(dati).unwrap_or_default());
    if let Some(corpo) = documento().body() {
        corpo.nascondi(false);
    }
    eventi();
    intanto(async {
        if casa::carica_stato().await.is_err() {
            return avvisa("Non riesco a parlare con il server di Troupe: è acceso?");
        }
        casa::mostra();
        lavori::aggiorna_ora();
    });
}

/// Per la console: i testi della pagina che non hanno ancora una traduzione, uno per riga.
#[wasm_bindgen]
pub fn mancanti() -> String {
    traduci::mancanti().join("\n")
}

fn eventi() {
    ascolta("click", |e| {
        let Some(el) = bersaglio(&e) else { return };
        chiudi_menu(&el);
        if let Some(b) = el.risali("[data-ferma]") {
            return intanto(lavori::ferma(b));
        }
        if let Some((b, box_)) = el.risali("[data-salva-istruzione], [data-originale]").and_then(|b| Some((b.clone(), b.risali("[data-istruzione]")?))) {
            return intanto(impostazioni::salva_istruzione(b, box_));
        }
        clic(&e, &el);
    });
    ascolta("submit", invio);
    ascolta("change", cambio);
    ascolta("input", scrittura);
    ascolta("keydown", tasto);
    for evento in ["dragenter", "dragover"] {
        ascolta(evento, |e| {
            e.prevent_default(); // un file lasciato fuori dalla zona non deve aprirsi al posto della pagina
            zona(&e).iter().for_each(|z| z.classe("sopra", true));
        });
    }
    ascolta("dragleave", |e| zona(&e).iter().for_each(|z| z.classe("sopra", false)));
    ascolta("drop", |e| {
        e.prevent_default();
        let Some(z) = zona(&e) else { return };
        z.classe("sopra", false);
        let (files, chi) = (elenco_file(&prop(&prop(&e, "dataTransfer"), "files")), z.dato("zona").unwrap_or_default());
        match chi.strip_prefix("foto:") {
            Some(nome) => prova(materiali::aggiungi_foto(files, nome.into())),
            None => prova(materiali::ricevi(files, chi)),
        }
    });
    ascolta("visibilitychange", |_| {
        if !documento().hidden() && !conf().is_null() {
            lavori::aggiorna_ora();
        }
    });
    // questi non risalgono: si ascoltano in discesa
    for evento in ["timeupdate", "seeked"] {
        quando_succede(&documento(), evento, true, |e| banco::muovi_ago(&e));
    }
    quando_succede(&documento(), "toggle", true, |e| {
        if let Some(a) = bersaglio(&e).filter(|a| a.id() == "gruppo-avanzate") {
            impostazioni::avanzate_aperte(a.unchecked_ref::<HtmlDetailsElement>().open());
        }
    });
    quando_succede(&finestra(), "hashchange", false, |_| casa::mostra());
    quando_succede(&finestra(), "scroll", false, |_| impostazioni::rilegge());
    quando_succede(&finestra(), "beforeunload", false, |e| {
        if film::da_salvare() {
            e.prevent_default();
        }
    });
    // la pagina si allunga mentre arrivano i dati
    let c = Closure::<dyn FnMut()>::new(impostazioni::rilegge);
    if let (Ok(o), Some(corpo)) = (web_sys::ResizeObserver::new(c.as_ref().unchecked_ref()), documento().body()) {
        o.observe(&corpo);
        std::mem::forget(o);
    }
    c.forget();
    alla_chiusura("#dialogo-modifica", film::manda_modifica);
    alla_chiusura("#dialogo-genera", || avvia("/genera", json!({"numeri": DA_GIRARE.with_borrow(Vec::clone)})));
}

/// Quando una finestrella si chiude col pulsante di conferma.
fn alla_chiusura(quale: &'static str, fai: fn()) {
    if let Some(d) = uno(quale) {
        quando_succede(&d, "close", false, move |_| {
            if dialogo(quale).is_some_and(|d| d.return_value() == "ok") {
                fai();
            }
        });
    }
}

fn zona(e: &Event) -> Option<HtmlElement> {
    bersaglio(e)?.risali("[data-zona]")
}

fn menu_aperto() -> Option<HtmlElement> {
    uno(".menu[open]")
}

fn chiudi_menu(el: &HtmlElement) {
    if let Some(m) = menu_aperto().filter(|m| !m.contains(Some(el)) || el.risali(".tendina button:not([data-ferma]), .lavori a").is_some()) {
        m.unchecked_into::<HtmlDetailsElement>().set_open(false);
    }
}

fn tasto(e: Event) {
    let k: &KeyboardEvent = e.unchecked_ref();
    let (tasto, el) = (k.key(), bersaglio(&e));
    if let Some((el, bozza)) = el.and_then(|el| Some((el.clone(), el.dato("bozza").filter(|b| !b.is_empty())?))) {
        if tasto == "Escape" {
            return film::lascia(&bozza);
        }
        if tasto == "Enter" && !k.is_composing() && (k.meta_key() || k.ctrl_key() || el.tag_name() == "INPUT") {
            e.prevent_default();
            return intanto(film::salva(bozza));
        }
    }
    if tasto == "Escape"
        && let Some(m) = menu_aperto()
    {
        m.unchecked_ref::<HtmlDetailsElement>().set_open(false);
        dentro(&m, "summary").iter().for_each(Elemento::fuoco);
    }
}

fn invio(e: Event) {
    let Some(modulo) = bersaglio(&e) else { return };
    let chiave = modulo.dato("chiave").filter(|c| !c.is_empty());
    let mio = ["form-procedura", "form-impostazioni", "modulo-nuovo", "form-programmi", "form-modelli"].contains(&modulo.id().as_str());
    if mio || chiave.is_some() {
        e.prevent_default();
    }
    if let Some(c) = chiave {
        return intanto(modelli::salva_chiave(modulo, c));
    }
    match modulo.id().as_str() {
        "form-procedura" => nuovo::avanti(),
        "form-impostazioni" => intanto(impostazioni::salva(modulo, prop(&e, "submitter").dyn_into().ok())),
        "modulo-nuovo" => intanto(film::aggiungi(modulo)),
        "form-programmi" => intanto(modelli::salva_indirizzi(modulo)),
        "form-modelli" => intanto(modelli::cerca()),
        _ => {}
    }
}

fn cambio(e: Event) {
    let Some(el) = bersaglio(&e) else { return };
    if let Some(chi) = el.dato("voce") {
        return prova(film::cambia_voce(chi, valore(&el)));
    }
    if let Some(dove) = el.dato("carica-file") {
        if let Some(file) = file_scelti(&el).into_iter().next() {
            prova(film::carica_file(file, dove));
        }
    } else if let Some(chi) = el.dato("foto-di") {
        prova(materiali::aggiungi_foto(file_scelti(&el), chi));
    } else if let Some(chi) = el.dato("carica") {
        prova(materiali::ricevi(file_scelti(&el), chi));
    } else if let Some(dove) = el.dato("uso") {
        materiali::cambia_uso(&dove, valore(&el));
    } else if el.id() == "importa" {
        if let Some(file) = file_scelti(&el).into_iter().next() {
            prova(casa::importa(file));
        }
    } else if el.id() == "campo-flussi" {
        intanto(modelli::aggiungi_flussi(file_scelti(&el)));
    }
}

fn scrittura(e: Event) {
    let Some(el) = bersaglio(&e) else { return };
    let testo = valore(&el);
    if let Some(dove) = el.dato("bozza") {
        film::scrivi_bozza(&dove, testo);
    } else if let Some(dove) = el.dato("nota") {
        materiali::cambia_nota(&dove, testo);
    } else if let Some(box_) = el.risali("[data-istruzione]") {
        impostazioni::scritta(&box_, testo);
    } else {
        match el.id().as_str() {
            "campo-stile" | "campo-tono" => nuovo::segna_suggerimenti(),
            "cerca" => casa::cerca_film(&testo),
            "filtro-modelli" => modelli::filtra(&testo),
            "cerca-modelli" if testo.is_empty() => modelli::chiudi_ricerca(),
            _ => {}
        }
    }
}

const CLICCABILI: &str = "[data-azione], [data-tentativi], [data-usa-tentativo], [data-vignetta], [data-passo], [data-apri-inq], [data-vai-inq], [data-ascolta], \
[data-apri], [data-scena], [data-togli], [data-tavola], [data-gira], [data-tocca], [data-salva-testo], [data-lascia-testo], [data-nuovo], [data-lascia-nuovo], \
[data-togli-parte], [data-elimina-materiale], [data-cancella], [data-marca], [data-mostra-tutti], [data-chiudi-ricerca], [data-copia-prompt], [data-accedi-motore], \
[data-togli-flusso], [data-suggerisci], [data-modello], [data-sezione]";

fn clic(e: &Event, dove: &HtmlElement) {
    let Some(el) = dove.risali(CLICCABILI).filter(|el| !prop(el, "disabled").is_truthy()) else { return };
    let d = |nome: &str| el.dato(nome).filter(|x| !x.is_empty());
    let n = |x: &str| x.parse::<i64>().unwrap_or(0);

    if let Some(azione) = d("azione") {
        e.prevent_default();
        return fai(&azione, &el);
    }
    if let Some(x) = d("modello") {
        intanto(modelli::azione(x, el.clone()));
    } else if let Some(x) = d("sezione") {
        impostazioni::vai_alla_sezione(el.clone(), &x);
    } else if let Some(x) = d("passo") {
        nuovo::vai_al_passo(n(&x) as usize);
    } else if let Some(x) = d("suggerisci") {
        nuovo::suggerisci(&x, &d("valore").unwrap_or_default());
    } else if let Some(x) = d("apri-inq") {
        banco::apri_dettagli(&el, &x);
    } else if let Some(x) = d("vai-inq") {
        banco::scegli(n(&x), "");
    } else if let Some(x) = d("apri") {
        banco::apri(n(&x));
    } else if let Some(x) = d("scena") {
        banco::mostra_in_scena(&x, x != "tavola" && x != "fine");
    } else if d("ascolta").is_some() {
        banco::ascolta(&el);
    } else if let Some(x) = d("togli") {
        materiali::togli(&x);
    } else if let Some(x) = d("tentativi") {
        banco::apri_tentativi(&x, banco::aperta());
    } else if let Some(x) = d("usa-tentativo") {
        intanto(banco::usa_tentativo(x));
    } else if let Some(x) = d("vignetta") {
        let (numero, quale) = x.split_once(':').unwrap_or((&x, ""));
        banco::scegli(n(numero), quale);
        casa::vai(&rotta("film"));
    } else if let Some(x) = d("tavola") {
        avvia("/storyboard", json!({"numeri": [n(&x)], "parte": d("parte").unwrap_or_default()}));
    } else if let Some(x) = d("gira") {
        prova(lavori::chiedi_conferma(vec![n(&x)]));
    } else if let Some(x) = d("tocca") {
        // chi sta selezionando vuole copiare
        let selezione = finestra().get_selection().ok().flatten().map(|s| String::from(s.to_string())).unwrap_or_default();
        if el.tag_name() != "SPAN" || selezione.is_empty() {
            film::tocca(&x);
        }
    } else if let Some(x) = d("salva-testo") {
        intanto(film::salva(x));
    } else if let Some(x) = d("lascia-testo") {
        film::lascia(&x);
    } else if let Some(x) = d("nuovo") {
        film::mostra_nuovo(x, d("in-scena").map(|s| n(&s)), d("di"));
    } else if el.has_attribute("data-lascia-nuovo") {
        film::lascia_nuovo();
    } else if let Some(x) = d("togli-parte") {
        let quale = d("quale").unwrap_or_default();
        let quale = quale.parse::<i64>().map(Value::from).unwrap_or(quale.into());
        prova(film::togli_parte(x, quale));
    } else if let Some(x) = d("elimina-materiale") {
        prova(film::togli_materiale(x));
    } else if let Some(x) = d("marca") {
        modelli::scegli_marca(x);
    } else if el.has_attribute("data-mostra-tutti") {
        modelli::mostra_tutti();
    } else if el.has_attribute("data-chiudi-ricerca") {
        if let Some(c) = uno("#cerca-modelli") {
            metti_prop(&c, "value", "");
        }
        modelli::chiudi_ricerca();
    } else if let Some(x) = d("copia-prompt") {
        intanto(banco::copia_prompt(x));
    } else if let Some(x) = d("togli-flusso") {
        prova(modelli::togli_flusso(x));
    } else if let Some(x) = d("accedi-motore") {
        prova(modelli::accedi(x));
    } else if let Some(x) = d("cancella") {
        prova(modelli::cancella_chiave(x));
    }
}

fn fai(azione: &str, el: &HtmlElement) {
    let d = |nome: &str| el.dato(nome).unwrap_or_default();
    match azione {
        "modifica" => film::chiedi_modifica(),
        "riporta" => intanto(film::riporta()),
        "riprendi" => avvia("/riprendi", json!({})),
        "annulla-modifica" => prova(film::annulla_modifica()),
        "storyboard-mancanti" => avvia("/storyboard", json!({"numeri": banco::numeri_senza("tavola"), "mancanti": true})),
        "storyboard-tutto" => avvia("/storyboard", json!({"numeri": null})),
        "gira" => prova(lavori::chiedi_conferma(banco::numeri_senza("clip"))),
        "gira-tutto" => prova(lavori::chiedi_conferma(banco::tutti_i_numeri())),
        "rifai-audio" => avvia("/audio", json!({})),
        "musica" => avvia("/musica", json!({"richiesta": valore_di("#richiesta-musica")})),
        "togli-musica" => intanto(banco::togli_musica()),
        "volume" => avvia_con("PUT", "/musica", Some(json!({"volume": d("volume")}))),
        "doppia" => avvia("/doppiaggio", json!({"lingua": o(d("lingua"), valore_di("#nuova-lingua"))})),
        "guarda" => banco::guarda(el),
        "assaggia" => intanto(film::assaggia(el.clone())),
        "togli-lingua" => prova(banco::togli_lingua(d("lingua"), d("nome"))),
        "togli-registrata" => intanto(banco::togli_registrata(d("numero"))),
        "rinomina" => prova(film::rinomina()),
        "duplica" => prova(film::duplica()),
        "elimina" => prova(film::elimina()),
        "stampa" => film::stampa(),
        "carica-materiali" => intanto(film::carica_materiali(el.clone())),
        "applica-materiali" => avvia(
            "/modifica",
            json!({"agente": 0, "nota": "Il cliente ha aggiunto nuovi materiali (vedi «materiali» nella bibbia e le immagini allegate): usali in tutto il film."}),
        ),
        _ => {}
    }
}
