//! I percorsi (#/, #/nuovo, #/film/<id>/<scheda>, #/modelli, #/impostazioni), la barra in alto, l'elenco dei film e la spesa.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use web_sys::ResizeObserver;

use crate::base::*;
use crate::lavori::{avanzamento, sta_fermandosi, titolo_lavoro};
use crate::stato::*;
use crate::traduci::{lingua, traduci};
use crate::{film as parte_film, impostazioni, lavori, modelli, nuovo};

// --- Percorsi ---------------------------------------------------------------------------

fn dove_siamo() -> String {
    finestra().location().hash().unwrap_or_default()
}

pub fn siamo_in(percorso: &str) -> bool {
    dove_siamo().starts_with(percorso)
}

pub fn vai(percorso: &str) {
    if dove_siamo() == percorso {
        mostra();
    } else {
        let _ = finestra().location().set_hash(percorso);
    }
}

/// Cambia l'indirizzo senza ridisegnare.
pub fn segna_percorso(percorso: &str) {
    if let Ok(h) = finestra().history() {
        let _ = h.replace_state_with_url(&JsValue::NULL, "", Some(percorso));
    }
}

pub fn nascosta(vista: &str) -> bool {
    uno(vista).is_none_or(|v| v.hidden())
}

pub fn mostra_vista(id: &str) {
    for v in tutti(".vista") {
        v.nascondi(v.id() != id);
    }
    let nav = match id {
        "vista-impostazioni" => "impostazioni",
        "vista-modelli" => "modelli",
        _ => "home",
    };
    for a in tutti("[data-nav]") {
        let questa = a.dato("nav").as_deref() == Some(nav);
        a.classe("attivo", questa);
        corrente(&a, questa.then_some("page"));
    }
    scorri(uno(".nav-principale"));
    in_cima();
}

pub fn corrente(el: &HtmlElement, come: Option<&str>) {
    match come {
        Some(c) => el.a_attr("aria-current", c),
        None => {
            let _ = el.remove_attribute("aria-current");
        }
    }
}

thread_local! {
    static POSTI: RefCell<HashMap<String, [i32; 4]>> = RefCell::default();
    // il carattere arriva dopo, o la finestra si stringe
    static MISURE: Option<ResizeObserver> = {
        let c = Closure::<dyn FnMut(js_sys::Array)>::new(|viste: js_sys::Array| viste.iter().for_each(|v| scorri(prop(&v, "target").dyn_into().ok())));
        let o = ResizeObserver::new(c.as_ref().unchecked_ref()).ok();
        c.forget();
        o
    };
}

/// Il riquadro della voce scelta scorre da una all'altra, nel menù e in tutte le schede.
/// Il posto si ricorda per nome: se la barra viene ridisegnata, riparte da dov'era.
pub fn scorri(nav: Option<HtmlElement>) {
    let Some(nav) = nav else { return };
    let Some(voce) = dentro(&nav, "[aria-current]").filter(|v| v.offset_width() > 0) else { return };
    let metti = |posto: [i32; 4]| {
        for (asse, n) in ["--x", "--y", "--l", "--a"].iter().zip(posto) {
            let _ = nav.style().set_property(asse, &format!("{n}px"));
        }
    };
    let nome = nav.dato("scorre").unwrap_or_default();
    let posto = [voce.offset_left(), voce.offset_top(), voce.offset_width(), voce.offset_height()];
    if !nav.class_list().contains("pronta") {
        metti(POSTI.with_borrow(|p| p.get(&nome).copied()).unwrap_or(posto));
        nav.offset_width(); // senza questa lettura il punto di partenza andrebbe perso
        nav.classe("pronta", true);
        MISURE.with(|m| m.iter().for_each(|m| m.observe(&nav)));
    }
    metti(posto);
    POSTI.with_borrow_mut(|p| p.insert(nome, posto));
    if nav.scroll_width() > nav.client_width() {
        nav.set_scroll_left(voce.offset_left() - (nav.client_width() - voce.offset_width()) / 2);
    }
}

pub fn mostra() {
    let hash = dove_siamo();
    let mut pezzi = hash.trim_start_matches('#').split('/').skip(1);
    let (sezione, id, fase) = (pezzi.next().unwrap_or(""), pezzi.next().unwrap_or(""), pezzi.next().unwrap_or(""));
    if sezione != "film" && sezione != "lavoro" {
        lascia_lavoro();
    }
    let (id, fase) = (id.to_string(), fase.to_string());
    match sezione {
        "nuovo" => nuovo::mostra(),
        "modelli" => intanto(async move { modelli::mostra(&id, &fase).await }),
        "impostazioni" => prova(impostazioni::mostra()),
        "lavoro" => lavori::mostra_nuovo(&id),
        "film" if !id.is_empty() => {
            let id = js_sys::decode_uri_component(&id).map(String::from).unwrap_or(id);
            intanto(async move { parte_film::mostra(&id, &fase).await });
        }
        _ => intanto(mostra_home()),
    }
}

// --- Barra di stato -----------------------------------------------------------------------

pub async fn carica_stato() -> R<()> {
    let c = Rc::new(prendi("/api/stato").await?);
    CONF.set(c.clone());
    let motore = c.s("motore_nome");
    // in alto si vede solo quello che manca: se è tutto a posto basta una riga
    let mut manca = vec![];
    if !c.v("cervello") {
        manca.push("agenti".to_string());
    }
    if !pronto() && !c.v("motore_manuale") {
        manca.push(if c.v("video_collegato") { "modello video".into() } else { motore.clone() });
    }
    if !c.v("ffmpeg") {
        manca.push("ffmpeg".into());
    }
    if let Some(stato) = uno("#stato") {
        stato.set_class_name(if manca.is_empty() { "stato " } else { "stato manca" });
        stato.html(&if manca.is_empty() {
            format!("{}<span>Tutto collegato</span>", iconcina("fatto"))
        } else {
            format!("{}<span>Da collegare: {}</span>", iconcina("avviso"), esc(manca.iter().map(|m| traduci(m)).collect::<Vec<_>>().join(", ")))
        });
        let dice = [
            if c.v("cervello") { format!("Agenti: {}", c.s("cervello")) } else { "Aggiungi una chiave Claude o OpenAI, oppure un modello locale".into() },
            if pronto() { format!("{motore} pronto") } else { format!("Collega {motore} per storyboard e video") },
            if c.v("ffmpeg") { "ffmpeg presente: controllo qualità e montaggio attivi" } else { "Installa ffmpeg (brew install ffmpeg) per controllo qualità e montaggio" }.into(),
        ];
        stato.a_attr("title", &dice.iter().map(|d| traduci(d)).collect::<Vec<_>>().join(", "));
    }
    intanto(carica_consumi());
    let voce = |valore: i64, nome: &str| format!(r#"<label><input type="radio" name="modifica-agente" value="{valore}" {}><span>{}</span></label>"#, attr(valore == -1, "checked"), esc(nome));
    if let Some(box_) = uno("#modifica-agente") {
        box_.html(&(voce(-1, "Decide il produttore") + &unisci(c.l("agenti").iter().skip(1).enumerate(), |(n, a)| voce(n as i64, &a.s("nome")))));
    }
    Ok(())
}

// --- Spesa degli agenti: indicatore nella barra e riepilogo in Impostazioni ---------------

thread_local!(static CONSUMO: RefCell<Dati> = RefCell::default());

fn dollari(n: &Value) -> String {
    match n.as_f64() {
        None => "?".into(),
        Some(n) if n < 0.01 && n > 0.0 => format!("< ${}", n_locale(0.01, "{}")),
        Some(n) => format!("${}", n_locale(n, r#"{"minimumFractionDigits":2,"maximumFractionDigits":2}"#)),
    }
}

pub fn token(n: f64) -> String {
    if lingua() != "it" {
        n_locale(n, r#"{"notation":"compact","maximumFractionDigits":1}"#)
    } else if n >= 1e6 {
        format!("{} mln", n_locale(n / 1e6, r#"{"maximumFractionDigits":1}"#))
    } else if n >= 1e3 {
        format!("{} mila", (n / 1e3).round())
    } else {
        cifra(n)
    }
}

fn livello(p: &Value) -> &'static str {
    match p.as_f64() {
        Some(p) if p >= 100.0 => "oltre",
        Some(p) if p >= 80.0 => "vicino",
        _ => "",
    }
}

pub async fn carica_consumi() {
    let Ok(c) = prendi("/api/consumi").await else { return };
    let c = Rc::new(c);
    CONSUMO.set(c.clone());
    if !nascosta("#vista-impostazioni") {
        disegna_consumi();
    }
    let Some(box_) = uno("#consumo") else { return };
    if !conf().v("cervello") && !c.v("chiamate") {
        return box_.nascondi(true);
    }
    box_.nascondi(false);
    box_.set_class_name(&format!("consumo {}", livello(&c["percentuale"])));
    let (speso, percento) = (dollari(&c["dollari"]), c.n("percentuale"));
    if c.v("budget") {
        box_.set_title(&format!("Spesa degli agenti questo mese: {speso} su {}", dollari(&c["budget"])));
        box_.html(&format!(r#"<span class="barra-consumo"><i style="width:{}%"></i></span><strong>{}%</strong><span class="lungo">del budget</span>"#, percento.min(100.0), percento.round()));
    } else {
        box_.set_title("Spesa degli agenti questo mese: scegli un budget in Impostazioni per vedere la percentuale");
        box_.html(&format!(r#"<strong>{speso}</strong><span class="lungo">questo mese</span>"#));
    }
}

fn disegna_consumi() {
    let c = CONSUMO.with_borrow(Rc::clone);
    let Some(box_) = uno("#riepilogo-consumi").filter(|_| !c.is_null()) else { return };
    let (speso, budget, percento) = (dollari(&c["dollari"]), c.v("budget"), c.n("percentuale"));
    if let Some(nota) = uno("#indice [data-sezione='riepilogo-consumi'] small") {
        nota.testo(&if c.v("dollari") { format!("{speso} finora") } else { "niente da pagare".into() });
    }
    let mese = |m: &str| data(&format!("{m}-01").into(), "toLocaleDateString", r#"{"month":"long"}"#);
    let costo = |v: &Value| if vero(v) { dollari(v) } else { "gratis".into() };
    let (m, nome) = (&c["modello"], c["modello"].s("nome"));
    let chi = if nome.is_empty() {
        String::new()
    } else {
        match m.s("accesso").as_str() {
            "locale" => format!("Adesso scrive {nome}, sul tuo computer: è gratis."),
            "abbonamento" => format!("Adesso scrive {nome}, compreso nel tuo abbonamento: qui non si aggiunge niente."),
            _ if m.v("prezzo") => format!("Adesso scrive {nome}: {} per ogni milione di token letti, {} per ogni milione scritti.", dollari(&m["prezzo"][0]), dollari(&m["prezzo"][1])),
            _ => format!("Adesso scrive {nome}, che non è nel listino di Troupe: la sua spesa qui non si vede."),
        }
    };
    let livello = livello(&c["percentuale"]);
    let barra = if budget {
        let dice = if percento >= 100.0 {
            ": hai superato il budget. Troupe non blocca niente, il limite vero lo imposti sul sito del fornitore."
        } else if percento >= 80.0 {
            ": ci sei vicino."
        } else {
            "."
        };
        format!(
            r#"<div class="barra-grande {livello}" role="meter" aria-valuemin="0" aria-valuemax="100" aria-valuenow="{tondo}" aria-label="Budget usato">
        <i style="width:{largo}%"></i></div>
      <p class="aiuto">{tondo}% del budget mensile usato{dice}</p>"#,
            tondo = percento.round(),
            largo = percento.min(100.0)
        )
    } else {
        se(vero(m) && m.s("accesso") == "api", r#"<p class="aiuto">Scegli qui sopra un budget mensile per vedere la percentuale anche nella barra in alto.</p>"#)
    };
    let senza = c.l("senza_prezzo");
    let film = unisci(c.l("per_film"), |f| {
        let titolo = esc(f.s("titolo"));
        let titolo = if f.v("progetto") { format!(r##"<a href="#/film/{}">{titolo}</a>"##, uri(&f.s("progetto"))) } else { titolo };
        format!(r#"<tr><th scope="row">{titolo}</th><td>{}</td></tr>"#, costo(&f["dollari"]))
    });
    let mesi = c.l("per_mese");
    let massimo = mesi.iter().map(|x| x.n("dollari")).fold(0.01, f64::max);
    let righe = unisci(mesi.iter().rev(), |x| {
        format!(
            r#"<tr><th scope="row">{}</th><td class="tratto" aria-hidden="true"><i style="width:{}%"></i></td><td>{}</td></tr>"#,
            esc(maiuscola(&mese(&x.s("mese")))),
            x.n("dollari") / massimo * 100.0,
            costo(&x["dollari"])
        )
    });
    box_.html(&format!(
        r#"
    <div class="consumi-testa">
      <div>
        <h2 class="titoletto">Spesa degli agenti a {ora}</h2>
        <p class="aiuto">{chi}</p>
      </div>
      <p class="cifra-grande {livello}">{speso}{limite}</p>
    </div>
    {barra}
    {difetto}
    {film}
    {mesi}
    <details class="come-si-conta"><summary>Come si conta</summary>
      <p class="aiuto">Questo mese gli agenti hanno fatto {chiamate} {richieste}: {letti} token letti e {scritti} scritti.
        Troupe li moltiplica per il listino ufficiale, in dollari, aggiornato al {listino}. È una stima, e tavole, clip e audio non sono compresi.</p></details>"#,
        ora = esc(mese(&c.s("mese"))),
        chi = esc(chi),
        limite = se(budget, format!("<small> su {}</small>", dollari(&c["budget"]))),
        difetto = se(
            !senza.is_empty(),
            format!(r#"<p class="qc bocciata">{} Stima per difetto: {} non {} nel listino.</p>"#, iconcina("avviso"), esc(parole(senza, ", ")), if senza.len() == 1 { "è" } else { "sono" })
        ),
        film = se(!film.is_empty(), format!(r#"<table class="conto"><caption>Ogni film, questo mese</caption><tbody>{film}</tbody></table>"#)),
        mesi = se(mesi.len() > 1, format!(r#"<table class="conto mesi"><caption>Ultimi mesi</caption><tbody>{righe}</tbody></table>"#)),
        chiamate = c.i("chiamate"),
        richieste = if c.i("chiamate") == 1 { "richiesta" } else { "richieste" },
        letti = token(c.n("token_entrata")),
        scritti = token(c.n("token_uscita")),
        listino = data(&c["listino"].s("aggiornato").into(), "toLocaleDateString", r#"{"day":"numeric","month":"long","year":"numeric"}"#),
    ));
}

// --- I tuoi film --------------------------------------------------------------------------

thread_local!(static SUI_FILM: RefCell<Vec<Value>> = RefCell::default()); // i lavori in corso sui film, dall'ultima risposta

async fn rileggi_progetti() -> R<()> {
    PROGETTI.set(Rc::new(prendi("/api/progetti").await?));
    Ok(())
}

async fn mostra_home() {
    mostra_vista("vista-home");
    if let Err(e) = rileggi_progetti().await {
        avvisa(&e);
    }
    disegna_home("");
}

pub fn disegna_home(filtro: &str) {
    let (c, elenco) = (conf(), PROGETTI.with_borrow(Rc::clone));
    let progetti = elenco.as_array().map_or(&[][..], |a| a);
    let cerca = filtro.to_lowercase();
    let visibili: Vec<_> = progetti.iter().filter(|p| cerca.is_empty() || format!("{} {}", p.s("titolo"), p.s("logline")).to_lowercase().contains(&cerca)).collect();
    let ci_sono = !progetti.is_empty();
    let guida = se(
        !c.v("cervello") || !pronto() || !ci_sono,
        format!(
            r#"
      <section class="primi-passi" aria-labelledby="titolo-passi">
        <h2 class="titoletto" id="titolo-passi">Per cominciare</h2>
        <ol class="passi">
          {}
          {}
          {}
        </ol>
      </section>"#,
            passo_guida(
                c.v("cervello"),
                "Scegli chi scrive",
                "Un modello gratuito da scaricare sul tuo computer, il tuo abbonamento Claude o ChatGPT, oppure una chiave.",
                r##"<a class="btn btn-piccolo btn-primario" href="#/modelli/scrittura">Scegli un modello</a>"##
            ),
            passo_guida(
                pronto(),
                "Scegli chi disegna e gira",
                "Serve per tavole e clip. Puoi farlo anche dopo aver scritto il film.",
                r##"<a class="btn btn-piccolo" href="#/modelli/immagini">Scegli un modello</a>"##
            ),
            passo_guida(ci_sono, "Racconta la prima idea", "Basta una frase: il resto lo chiede il produttore.", r##"<a class="btn btn-piccolo" href="#/nuovo">Nuovo film</a>"##),
        ),
    );
    let film = if !ci_sono {
        String::new()
    } else if visibili.is_empty() {
        format!(r#"<p class="vuoto">Nessun film corrisponde a «{}».</p>"#, esc(filtro))
    } else {
        format!(r#"<ul class="elenco-film">{}</ul>"#, unisci(visibili, riga_film))
    };
    let Some(vista) = uno("#vista-home") else { return };
    vista.html(&format!(
        r##"
    <div class="testa-home">
      <h1 class="titolone">I tuoi film</h1>
      {cerca}
      <label class="btn importa">{carica} Importa<input type="file" id="importa" accept=".zip"></label>
      <a class="btn btn-primario" href="#/nuovo">{piu} Nuovo film</a>
    </div>

    {guida}

    {film}"##,
        cerca = se(
            ci_sono,
            format!(r#"<label class="cerca">{}<input type="search" id="cerca" placeholder="Cerca tra i film" value="{}" aria-label="Cerca tra i film"></label>"#, icona("cerca"), esc(filtro))
        ),
        carica = icona("carica"),
        piu = icona("piu"),
    ));
}

pub fn cerca_film(valore: &str) {
    disegna_home(valore);
    if let Some(campo) = uno("#cerca") {
        campo.fuoco();
        let fine = JsValue::from(valore.encode_utf16().count() as u32);
        chiama(&campo, "setSelectionRange", &[fine.clone(), fine]);
    }
}

fn passo_guida(fatto: bool, titolo: &str, testo: &str, azioni: &str) -> String {
    format!(
        r#"<li class="{}">{}<div><strong>{titolo}</strong>{}</div>
    {}</li>"#,
        if fatto { "fatto" } else { "" },
        icona(if fatto { "fatto" } else { "cerchio" }),
        se(!fatto, format!("<p>{testo}</p>")),
        se(!fatto, format!(r#"<div class="azioni">{azioni}</div>"#))
    )
}

/// Cosa manca a un film, in breve.
fn stato_breve(f: &Value) -> (bool, String) {
    let s = a_che_punto(f);
    if !s.completo {
        (false, "La troupe deve finire di scrivere".into())
    } else if s.tavole < s.totale && s.clip < s.totale {
        let n = s.totale - s.tavole;
        (false, format!("{n} {} da {}", if n == 1 { "tavola" } else { "tavole" }, if s.tavole_vecchie { "rifare" } else { "fare" }))
    } else if s.clip < s.totale {
        (false, format!("{} clip da {}", s.totale - s.clip, if s.clip_vecchie { "rigirare" } else { "girare" }))
    } else if s.montato {
        (true, "Film pronto".into())
    } else {
        (false, "Clip da montare".into())
    }
}

/// Sotto un film in elenco: a che punto è chi ci sta lavorando, oppure cosa gli manca.
fn stato_riga(p: &Value) -> String {
    if let Some(l) = SUI_FILM.with_borrow(|s| s.iter().find(|l| l["progetto"] == p["id"]).cloned()) {
        let dice = if l.v("ferma") { sta_fermandosi(&l.s("tipo")) } else { titolo_lavoro(&l.s("tipo")) };
        return format!(r#"<p class="stato-film">{dice}</p>{}"#, avanzamento(&l["adesso"]));
    }
    let (fatta, testo) = stato_breve(p);
    format!(
        r#"<p class="stato-film {}">{}<span class="aiuto">{}</span></p>"#,
        if fatta { "fatta" } else { "" },
        if p.v("in_lavorazione") { "La troupe sta lavorando".into() } else { esc(testo) },
        esc(quando(p.n("modificato")))
    )
}

/// I lavori vanno avanti mentre si guarda l'elenco; quando uno comincia o finisce si rileggono i film.
pub async fn aggiorna_elenco(sui_film: &[Value]) {
    let chi = |l: &[Value]| l.iter().map(|x| x.s("id")).collect::<Vec<_>>();
    let prima = SUI_FILM.replace(sui_film.to_vec());
    let vuoto = || PROGETTI.with_borrow(|p| p.as_array().is_none_or(Vec::is_empty));
    if nascosta("#vista-home") || vuoto() {
        return;
    }
    if chi(sui_film) != chi(&prima) {
        if rileggi_progetti().await.is_err() {
            return;
        }
        let cerca = uno("#cerca");
        if cerca.as_ref().is_none_or(|c| documento().active_element().as_ref() != Some(c)) {
            return disegna_home(&cerca.map(|c| valore(&c)).unwrap_or_default());
        }
    }
    let progetti = PROGETTI.with_borrow(Rc::clone);
    for p in progetti.as_array().into_iter().flatten() {
        metti(uno(&format!(r#"[data-stato-di="{}"]"#, sel(&p.s("id")))), &stato_riga(p));
    }
}

/// Un film in elenco è la striscia delle sue inquadrature.
fn riga_film(p: &Value) -> String {
    let id = uri(&p.s("id"));
    let numero = |n: &str| n.split(|c: char| !c.is_ascii_digit()).find(|x| !x.is_empty()).and_then(|x| x.parse::<i64>().ok());
    let tavole: HashMap<i64, &str> = p.l("immagini").iter().filter_map(Value::as_str).filter_map(|n| Some((numero(n)?, n))).collect();
    let caselle = unisci(1..=p.i("inquadrature").min(8), |n| match tavole.get(&n) {
        Some(t) => format!(r#"<img src="/media/{id}/{}" alt="" loading="lazy">"#, esc(t)),
        None => r#"<span class="vuota"></span>"#.into(),
    });
    format!(
        r##"<li><a class="riga-film" href="#/film/{id}">
      <div class="dati">
        <h2 class="nome-film">{}</h2>
        <p class="logline">{}</p>
        <div class="stato-riga" data-stato-di="{}">{}</div>
      </div>
      <div class="striscia" aria-hidden="true">{caselle}</div>
    </a></li>"##,
        esc(p.s("titolo")),
        esc(p.s("logline")),
        esc(p.s("id")),
        stato_riga(p)
    )
}

pub async fn importa(file: File) -> R<()> {
    let r = manda("/api/importa", json!({"nome": file.name(), "dati": leggi_file(&file, false).await?})).await?;
    informa("Progetto importato.");
    vai(&format!("#/film/{}", uri(&r.s("id"))));
    Ok(())
}
