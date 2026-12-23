//! I lavori in corso: la troupe che scrive un film nuovo, quelli dentro un film, il menù in alto con tutti quanti.

use std::cell::Cell;
use std::rc::Rc;

use web_sys::HtmlDetailsElement;

use crate::base::*;
use crate::casa::{self, mostra_vista, segna_percorso, siamo_in, vai};
use crate::film as parte_film;
use crate::modelli;
use crate::stato::*;

pub fn titolo_lavoro(tipo: &str) -> &'static str {
    match tipo {
        "troupe" => "La troupe sta lavorando",
        "storyboard" => "Sto facendo lo storyboard",
        "video" => "Si gira",
        "audio" => "Faccio voci e suoni",
        "musica" => "Compongo la musica",
        "doppiaggio" => "Doppio il film",
        "montaggio" => "Rimonto il film",
        _ => "Lavoro in corso",
    }
}

/// Un servizio a pagamento non si può richiamare indietro: si aspetta il pezzo già chiesto, che così resta.
pub fn sta_fermandosi(tipo: &str) -> &'static str {
    if tipo == "troupe" { "Mi fermo appena arriva la risposta…" } else { "Mi fermo appena finisce questo pezzo…" }
}

// --- Quanto manca -------------------------------------------------------------------------

/// «circa 12 minuti»: più è lontano, meno si finge di sapere il minuto.
fn quanto_manca(secondi: &Value, almeno: bool) -> String {
    let Some(secondi) = secondi.as_f64() else { return String::new() };
    let (minuti, prima) = ((secondi / 60.0).ceil(), if almeno { "almeno" } else { "circa" });
    if secondi < 60.0 {
        return if almeno { "circa un minuto" } else { "meno di un minuto" }.into();
    }
    if minuti < 60.0 {
        return if minuti == 1.0 { format!("{prima} un minuto") } else { format!("{prima} {} minuti", if minuti > 20.0 { (minuti / 5.0).round() * 5.0 } else { minuti }) };
    }
    let (ore, resto) = ((minuti / 60.0).floor(), ((minuti % 60.0) / 10.0).round() * 10.0);
    let ore = if ore == 1.0 { "un'ora".into() } else { format!("{ore} ore") };
    format!("{prima} {ore}{}", se(resto > 0.0 && resto < 60.0, format!(" e {resto} minuti")))
}

fn durata(s: f64) -> String {
    if s < 1.5 {
        "1 secondo".into()
    } else if s < 60.0 {
        format!("{} secondi", s.round())
    } else if s < 3600.0 {
        format!("{} min", (s / 60.0).round())
    } else {
        format!("{} h {} min", (s / 3600.0).floor(), (s % 3600.0 / 60.0).round())
    }
}

fn percento(q: f64) -> String {
    format!("{}%", (q * 100.0).round())
}

/// La barra con la percentuale, quanto manca e a che ora finisce.
pub fn avanzamento(a: &Value) -> String {
    let Some(quota) = a["quota"].as_f64() else { return String::new() };
    let almeno = a.v("almeno");
    let manca = quanto_manca(&a["mancano"], almeno);
    let tempo = if !manca.is_empty() {
        let alle = if a.n("mancano") > 300.0 {
            let ora = data(&(adesso() + a.n("mancano") * 1000.0).into(), "toLocaleTimeString", r#"{"hour":"2-digit","minute":"2-digit"}"#);
            if almeno { format!(", non prima delle {ora}") } else { format!(", finisce verso le {ora}") }
        } else {
            String::new()
        };
        format!("Manca {manca}{alle}")
    } else if a.v("finale") {
        "Ultima fase, quanto dura dipende dal computer".into()
    } else if quota > 0.9 {
        "Ci siamo quasi".into()
    } else {
        "È la prima volta con questo modello: il tempo arriva strada facendo".into()
    };
    let p = percento(quota);
    format!(
        r#"<div class="avanzamento"><div class="barra-grande" role="progressbar" aria-label="Avanzamento" aria-valuemin="0" aria-valuemax="100" aria-valuenow="{}"><i style="width:{p}"></i></div>
    <strong>{p}</strong><p>{tempo}</p></div>"#,
        (quota * 100.0).round()
    )
}

/// «Tavola 2 di 4, circa 6 minuti»: a che punto è, in poche parole.
fn a_che_punto_e(l: &Value) -> String {
    let a = &l["adesso"];
    if !a.v("passo") {
        return o(a.s("cosa"), "In lavorazione");
    }
    let passo = a.l("passo");
    let dove = if numero(&passo[1]) > 1.0 {
        let pezzo = a.l("pezzi").iter().find(|p| p["stato"] == "ora").map(|p| p.s("nome")).unwrap_or_default();
        format!("{}, {} di {}", o(pezzo, "Pezzo"), parola(&passo[0]), parola(&passo[1]))
    } else {
        a.s("cosa")
    };
    let manca = if a.v("finale") && !a.c_e("mancano") { "ultima fase".into() } else { quanto_manca(&a["mancano"], a.v("almeno")) };
    [dove, if a.v("quota") { percento(a.n("quota")) } else { String::new() }, manca].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")
}

/// Una riga per tavola, clip o agente: cosa, stato, tempo.
fn tabella(a: &Value) -> String {
    let pezzi = a.l("pezzi");
    if pezzi.len() < 2 {
        return String::new(); // con un pezzo solo dice già tutto la riga sopra
    }
    let righe = unisci(pezzi, |p| {
        let stato = p.s("stato");
        let ora = stato == "ora";
        let (segno, dice) = match stato.as_str() {
            "fatto" => (iconcina("fatto"), "Fatto"),
            "ora" => (r#"<span class="gira" aria-hidden="true"></span>"#.into(), "In lavorazione"),
            "fallito" => (iconcina("avviso"), "Non riuscito"),
            "bocciato" => (iconcina("avviso"), "Bocciata al controllo"),
            _ => (String::new(), "In attesa"),
        };
        let tempo = if ["fatto", "bocciato"].contains(&stato.as_str()) {
            durata(p.n("secondi"))
        } else if p.v("previsti") {
            format!("{} {}", if ora && a.v("almeno") { "almeno" } else { "circa" }, durata(p.n("previsti")))
        } else {
            String::new()
        };
        format!(
            r#"<tr class="{stato}"><th scope="row">{}{}</th>
      <td><span class="segno">{segno}</span>{dice}{}</td>
      <td>{tempo}</td></tr>"#,
            esc(p.s("nome")),
            se(ora && a.v("cosa"), format!("<small>{}</small>", esc(a.s("cosa")))),
            se(p.v("quota"), format!(", {}", percento(p.n("quota"))))
        )
    });
    format!(
        r#"<div class="scorri-lavoro"><table class="tabella-lavoro"><thead class="solo-voce"><tr><th>Cosa</th><th>Stato</th><th>Tempo</th></tr></thead><tbody>
    {righe}</tbody></table></div>"#
    )
}

fn bottone_ferma(l: &Value, dove: &str) -> String {
    if l["tipo"] == "montaggio" {
        return String::new(); // dura pochi secondi
    }
    let (id, ferma) = (esc(l.s("id")), l.v("ferma"));
    format!(r#"<button class="btn btn-piccolo" id="ferma-{dove}-{id}" data-ferma="{id}" {}>{}</button>"#, attr(ferma, "disabled"), if ferma { "Mi fermo…" } else { "Ferma" })
}

// --- La troupe al lavoro su un film nuovo ---------------------------------------------------

fn ruoli(agente: usize, finito: bool, a: &Value) -> String {
    let c = conf();
    unisci(c.l("agenti").iter().enumerate(), |(n, ruolo)| {
        let (stato, dice) = if finito || n < agente { ("fatto", "Fatto") } else if n == agente { ("ora", "In lavorazione") } else { ("", "In attesa") };
        let tempo = match a.l("pezzi").iter().find(|p| p["nome"] == ruolo["nome"]) {
            Some(p) if p["stato"] == "fatto" => durata(p.n("secondi")),
            Some(p) if p.v("previsti") => format!("circa {}", durata(p.n("previsti"))),
            _ => String::new(),
        };
        format!(
            r#"<li class="ruolo {stato}"><span class="n">{}</span>
      <span class="nome">{}</span><span class="tempo">{tempo}</span><span class="fase">{dice}</span></li>"#,
            se(stato == "fatto", iconcina("fatto")),
            esc(ruolo.s("nome"))
        )
    })
}

pub fn mostra_nuovo(id: &str) {
    mostra_vista("vista-lavoro");
    if let Some(v) = uno("#vista-lavoro") {
        v.html(&format!(
            r#"
    <h1 class="titolone">La troupe è al lavoro</h1>
    <p class="sottotitolo">Ogni ruolo legge il lavoro di chi lo precede. Ci vuole qualche minuto: puoi restare qui o tornare ai tuoi film.</p>
    <div id="ferma-nuovo"></div>
    <div id="manca-nuovo"></div>
    <ol class="ruoli" id="ruoli">{}</ol>
    <div class="errore" id="errore-lavoro" hidden></div>"#,
            ruoli(0, false, &Value::Null)
        ));
    }
    aggiorna_ora();
    segui(
        id,
        |stato| {
            let corre = stato["stato"] == "in_corso";
            metti(uno("#ferma-nuovo"), &if corre { bottone_ferma(stato, "nuovo") } else { String::new() });
            metti(uno("#ruoli"), &ruoli(stato.n("agente") as usize, stato["stato"] == "finito", &stato["adesso"]));
            metti(uno("#manca-nuovo"), &if corre { avanzamento(&stato["adesso"]) } else { String::new() });
        },
        |stato| {
            intanto(casa::carica_consumi());
            let progetto = stato.s("progetto");
            if stato["stato"] == "finito" {
                informa("La troupe ha finito: ecco il tuo film.");
                return vai(&format!("#/film/{}/copione", uri(&progetto)));
            }
            aggiorna_ora();
            let fermato = stato["stato"] == "fermato";
            if fermato {
                informa(if progetto.is_empty() { "Fermato prima di cominciare: non è stato creato nessun film." } else { "Fermato: quello che è già scritto resta, puoi riprendere quando vuoi." });
            }
            if !progetto.is_empty() {
                return vai(&format!("#/film/{}", uri(&progetto)));
            }
            if fermato {
                return vai("#/");
            }
            if let Some(e) = uno("#errore-lavoro") {
                e.testo(&format!("Qualcosa è andato storto: {}", stato.s("errore")));
                e.nascondi(false);
            }
        },
    );
}

/// Segue un lavoro in background finché finisce.
fn segui(id: &str, aggiorna: impl Fn(&Dati) + 'static, fine: impl FnOnce(&Dati) + 'static) {
    lascia_lavoro();
    LAVORO.set(id.into());
    let (giro, percorso) = (GIRO.get(), format!("/api/lavori/{id}"));
    intanto(async move {
        loop {
            let stato = prendi(&percorso).await;
            if GIRO.get() != giro {
                return;
            }
            let Ok(stato) = stato.map(Rc::new) else { return lascia_lavoro() };
            aggiorna(&stato);
            if stato["stato"] != "in_corso" {
                lascia_lavoro();
                return fine(&stato);
            }
            pausa(1200).await;
            if GIRO.get() != giro {
                return;
            }
        }
    });
}

// --- Tutti i lavori, da ogni pagina -----------------------------------------------------------

thread_local! {
    static SONDAGGIO: Cell<i32> = const { Cell::new(0) };
    static CHIESTO: Cell<u32> = const { Cell::new(0) };
}

pub fn aggiorna_ora() {
    intanto(aggiorna());
}

async fn aggiorna() {
    lascia_stare(SONDAGGIO.get());
    let questa = CHIESTO.get() + 1;
    CHIESTO.set(questa);
    let mut attivi = 0;
    // se non risponde, Troupe riparte: si riprova da soli
    if !documento().hidden()
        && let Ok(l) = prendi("/api/lavori").await
    {
        if CHIESTO.get() != questa {
            return; // nel frattempo l'ha chiesto qualcun altro
        }
        attivi = l.l("film").len() + l.l("modelli").len();
        disegna(l.l("film"), l.l("modelli"));
        casa::aggiorna_elenco(l.l("film")).await;
    }
    if CHIESTO.get() == questa {
        SONDAGGIO.set(dopo(if attivi > 0 { 2000 } else { 8000 }, aggiorna_ora));
    }
}

fn disegna(sui_film: &[Value], in_arrivo: &[Value]) {
    let quanti = sui_film.len() + in_arrivo.len();
    let Some(box_) = uno("#lavori") else { return };
    box_.nascondi(quanti == 0);
    if quanti == 0 {
        return box_.unchecked_ref::<HtmlDetailsElement>().set_open(false);
    }
    metti(
        uno("#lavori-conto"),
        &format!(
            r#"<span class="gira" aria-hidden="true"></span><span class="quanti">{quanti}</span><span class="parole">{}</span>"#,
            if quanti == 1 { "lavoro in corso" } else { "lavori in corso" }
        ),
    );
    let riga = |titolo: String, dove: String, testo: String, quota: Option<f64>, bottone: String| {
        format!(
            r#"<li><a href="{dove}">{}</a>{bottone}
    <span class="punto">{}</span>
    {}</li>"#,
            esc(titolo),
            esc(testo),
            quota.map(|q| format!(r#"<div class="barra-grande" aria-hidden="true"><i style="width:{}%"></i></div>"#, (q * 100.0).round())).unwrap_or_default()
        )
    };
    let film = unisci(sui_film, |l| {
        let dove = if l.v("progetto") { format!("#/film/{}", uri(&l.s("progetto"))) } else { format!("#/lavoro/{}", l.s("id")) };
        let punto = if l.v("ferma") { sta_fermandosi(&l.s("tipo")).into() } else { a_che_punto_e(l) };
        riga(o(l.s("titolo"), "Film nuovo"), dove, punto, l["adesso"]["quota"].as_f64(), bottone_ferma(l, "alto"))
    });
    let modelli = unisci(in_arrivo, |s| {
        let id = esc(s.s("id"));
        let bottone = format!(
            r#"<button class="btn btn-piccolo" id="ferma-alto-{id}" data-ferma="{id}" data-modello-in-arrivo {}>{}</button>"#,
            attr(s.v("ferma"), "disabled"),
            if s["stato"] == "in_coda" { "Togli" } else { "Ferma" }
        );
        riga(s.s("nome"), "#/modelli".into(), modelli::testo_scaricamento(s), Some(s.n("fatti") / s.n("byte")), bottone)
    });
    metti(uno("#lavori-elenco"), &format!("<ul>{film}\n    {modelli}</ul>"));
}

pub async fn ferma(b: HtmlElement) {
    b.abilita(false);
    let id = b.dato("ferma").unwrap_or_default();
    let fatto = if b.has_attribute("data-modello-in-arrivo") { manda("/api/archivio/ferma", json!({"id": id})).await } else { api("POST", &format!("/api/lavori/{id}/ferma"), None).await };
    if let Err(e) = fatto {
        b.abilita(true);
        avvisa(&e);
    }
    aggiorna_ora();
}

// --- Dentro un film ------------------------------------------------------------------------------

/// Finché si lavora non si può avviare altro. Guardare e ascoltare sì.
pub fn blocca() {
    for el in tutti(
        "#fase [data-azione]:not([data-azione=guarda], [data-azione=assaggia], [data-azione=stampa]), #fase [data-tavola], #fase [data-gira], \
#fase :is([data-tocca], [data-salva-testo], [data-nuovo], [data-togli-parte], [data-elimina-materiale]), .ritocchi button, #modulo-nuovo button, .gestisci .tendina button",
    ) {
        metti_prop(&el, "disabled", true);
    }
}

pub fn disegna_nel_film(stato: &Value) {
    let Some(box_) = uno("#prossimo") else { return };
    let a = &stato["adesso"];
    let scorso = dentro(&box_, ".scorri-lavoro").map(|l| l.scroll_top());
    let dice = if stato.v("ferma") { sta_fermandosi(&stato.s("tipo")).into() } else if a.l("pezzi").len() > 1 { String::new() } else { a.s("cosa") };
    metti(
        Some(box_.clone()),
        &format!(
            r#"<section class="prossimo in-corso">
    <div class="testa-lavoro"><p class="testo"><strong>{}</strong>
      <span>{}</span></p>
    {}</div>
    {}
    {}
  </section>"#,
            titolo_lavoro(&stato.s("tipo")),
            esc(dice),
            bottone_ferma(stato, "qui"),
            avanzamento(a),
            tabella(a)
        ),
    );
    if let Some(lista) = dentro(&box_, ".scorri-lavoro") {
        match (scorso, dentro(&lista, "tr.ora")) {
            (None, Some(ora)) => {
                let prima = ora.previous_element_sibling().map(JsCast::unchecked_into::<HtmlElement>).unwrap_or(ora);
                lista.set_scroll_top(prima.offset_top());
            }
            (y, _) => lista.set_scroll_top(y.unwrap_or(0)),
        }
    }
    blocca();
}

const RIPROVA: &str = "Riprova: se succede ancora, scegli un altro modello in Modelli.";

pub fn segui_nel_film(id: &str) {
    aggiorna_ora();
    segui(
        id,
        |stato| {
            LAVORO_VISTO.set(stato.clone());
            if stato["stato"] == "in_corso" {
                disegna_nel_film(stato);
            }
        },
        |stato| finito_nel_film(stato),
    );
}

fn finito_nel_film(stato: &Value) {
    let (tipo, esito, fatti, richiesti) = (stato.s("tipo"), stato.s("stato"), stato.i("fatti"), stato.i("richiesti"));
    let registro: Vec<&str> = stato.l("log").iter().filter_map(Value::as_str).collect();
    // un lavoro può finire senza risultati (filtro di Higgsfield, richiesta rifiutata): lo diciamo, col motivo
    let motivo = o(registro.iter().rev().find(|r| r.contains("⚠️")).map(|r| r.trim_start_matches(|c: char| !c.is_alphabetic()).to_string()).unwrap_or_default(), RIPROVA);
    aggiorna_ora();
    if esito == "errore" {
        avvisa(&format!("Qualcosa è andato storto: {}", stato.s("errore")));
    } else if esito == "fermato" {
        informa(if stato.v("tutto_o_niente") { "Fermato: il film è rimasto com'era." } else { "Fermato: quello che era già pronto resta." });
    } else if stato.c_e("fatti") && fatti == 0 {
        let niente = match tipo.as_str() {
            "video" => "Nessuna clip è arrivata",
            "audio" => "Nessun suono è arrivato",
            "musica" => "La musica non è arrivata",
            "doppiaggio" => "Nessuna battuta è arrivata",
            _ => "Nessuna tavola è arrivata",
        };
        avvisa(&format!("{niente}. {motivo}"));
    } else if stato.c_e("fatti") && fatti < richiesti {
        // qualcuna è arrivata e qualcuna no: diciamo quali mancano e perché
        let mancanti: Vec<&str> = registro.iter().filter_map(|r| crate::rx!(r"❌ \D*#(\d+)").captures(r)?.get(1).map(|m| m.as_str())).collect();
        let cosa = match tipo.as_str() {
            "video" => "clip",
            "audio" => "inquadrature con l'audio",
            "doppiaggio" => "battute",
            _ => "tavole",
        };
        avvisa(&format!("Arrivate {fatti} {cosa} su {richiesti}{}. {motivo}", se(!mancanti.is_empty(), format!(": manca la #{}", mancanti.join(", #")))));
    } else {
        informa(&match tipo.as_str() {
            "troupe" => "La troupe ha finito.".into(),
            "storyboard" => format!("Storyboard: {fatti} {}.", if fatti == 1 { "tavola fatta" } else { "tavole fatte" }),
            "video" => format!("Riprese: {fatti} {}.", if fatti == 1 { "clip girata" } else { "clip girate" }),
            "audio" => "Voci e suoni pronti: il film è rimontato.".into(),
            "musica" => "La musica è pronta.".into(),
            "doppiaggio" => "Il film doppiato è pronto.".into(),
            "montaggio" => "Il film è aggiornato.".into(),
            _ => "Fatto.".into(),
        });
    }
    if tipo == "troupe" {
        DA_APPLICARE.set(false);
    }
    // si guarda subito quello che è appena arrivato
    crate::banco::in_scena_adesso(match tipo.as_str() {
        "storyboard" => "tavola",
        "video" => "clip",
        _ => "",
    });
    intanto(casa::carica_consumi());
    let progetto = stato.s("progetto");
    if film().s("id") != progetto || progetto.is_empty() {
        return;
    }
    APPENA_FINITO.set(true);
    if siamo_in(&format!("#/film/{}", uri(&progetto))) {
        // dopo una modifica della troupe si torna al copione, dove sono evidenziate le parti cambiate
        let ora = fase();
        let nuova = if tipo == "troupe" && esito == "finito" && parte_film::scheda_di(&ora) != "materiali" { "copione".into() } else { ora.clone() };
        if nuova != ora {
            segna_percorso(&rotta(&nuova));
        }
        intanto(async move { parte_film::mostra(&progetto, &nuova).await });
    }
}

/// Comincia un lavoro sul film aperto e lo segue.
pub fn avvia(percorso: &str, corpo: Value) {
    avvia_con("POST", percorso, Some(corpo));
}

pub fn avvia_con(metodo: &'static str, percorso: &str, corpo: Option<Value>) {
    let dove = url_film(percorso);
    prova(async move {
        segui_nel_film(&api(metodo, &dove, corpo).await?.s("id"));
        Ok(())
    });
}

// --- Prima di girare -----------------------------------------------------------------------------

pub async fn chiedi_conferma(numeri: Vec<i64>) -> R<()> {
    DA_GIRARE.set(numeri.clone());
    let f = film();
    let scelte: Vec<&Value> = f["bibbia"]["prompt"].l("inquadrature").iter().filter(|i| numeri.contains(&i.i("numero"))).collect();
    if let Some(t) = uno("#genera-titolo") {
        t.testo(&if let [una] = scelte[..] { format!("Gira l'inquadratura {}", una.s("numero")) } else { "Prima di girare".into() });
    }
    let Some(box_) = uno("#budget") else { return Ok(()) };
    box_.html(r#"<div class="scheletro"></div>"#);
    if let Some(d) = dialogo("#dialogo-genera") {
        let _ = d.show_modal();
    }
    let b = manda(&url_film("/stima"), json!({"numeri": numeri}))
        .await
        .unwrap_or_else(|_| json!({"clip": scelte.len(), "secondi": scelte.iter().map(|i| i.n("durata_secondi")).sum::<f64>(), "crediti": null, "ritentativi": 0}));
    let esatta = b.v("esatta");
    let cifre = |n: &Value| if n.is_null() { "?".into() } else { n_locale(numero(n), r#"{"maximumFractionDigits":2}"#) };
    let circa = |n: &Value| if n.is_null() || esatta { cifre(n) } else { format!("~{}", cifre(n)) };
    let basta = !b.c_e("saldo") || !b.c_e("crediti") || b.n("saldo") >= b.n("crediti");
    let saldo = se(
        b.c_e("saldo"),
        format!(
            r#"<p class="{}">{} Saldo attuale: {} crediti{}.</p>"#,
            if basta { "aiuto" } else { "qc bocciata" },
            se(!basta, iconcina("avviso")),
            cifre(&b["saldo"]),
            se(!basta, ": non bastano per tutte le clip")
        ),
    );
    let dice = if !b.c_e("crediti") {
        r##"Per avere la stima, scrivi in <a href="#/impostazioni">Impostazioni</a> quanti crediti costa un secondo di video."##.into()
    } else if b.v("ritentativi") {
        let n = b.i("ritentativi");
        format!("Fino a {} crediti se il controllo qualità rigira tutto ({n} {}).", circa(&b["crediti_max"]), if n == 1 { "tentativo extra" } else { "tentativi extra" })
    } else {
        String::new()
    };
    box_.html(&format!(
        r#"
    <div class="cifre">
      <div class="cifra"><b>{}</b><span>clip</span></div>
      <div class="cifra"><b>{}s</b><span>di video</span></div>
      <div class="cifra"><b>{}</b><span>{}</span></div>
    </div>
    {saldo}
    <p class="sottotitolo">{dice}
      {}</p>"#,
        b.s("clip"),
        b.s("secondi"),
        circa(&b["crediti"]),
        if esatta { "crediti, stima del motore" } else { "crediti stimati" },
        se(!conf().v("ffmpeg"), " Senza ffmpeg il controllo qualità e il montaggio vengono saltati.")
    ));
    Ok(())
}
