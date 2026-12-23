//! Impostazioni: solo come si lavora. Chi scrive, disegna e gira si sceglie in Modelli.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use web_sys::HtmlDetailsElement;

use crate::base::*;
use crate::casa::{carica_consumi, carica_stato, corrente, mostra_vista, nascosta, scorri};
use crate::stato::*;
use crate::traduci::lingua;

thread_local! {
    static MOTORI: RefCell<Vec<Value>> = RefCell::default();
    static ISTRUZIONI: RefCell<Vec<Value>> = RefCell::default();
    static AVANZATE: Cell<bool> = const { Cell::new(false) };
    /// Chiave e testo scritto, non ancora salvato.
    static BOZZE: RefCell<HashMap<String, String>> = RefCell::default();
    /// Mentre si va alla sezione premuta, l'indice resta su quella.
    static ARRIVO: Cell<f64> = const { Cell::new(0.0) };
}

pub async fn mostra() -> R<()> {
    mostra_vista("vista-impostazioni");
    let lavori: Vec<Lavoro> = vec![
        Box::pin(async {
            if let Ok(m) = prendi("/api/motori").await {
                MOTORI.set(m.as_array().cloned().unwrap_or_default());
            }
        }),
        Box::pin(async { ISTRUZIONI.set(prendi("/api/istruzioni").await.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()) }),
    ];
    insieme(lavori).await;
    disegna(&prendi("/api/impostazioni").await?);
    Ok(())
}

// --- Avanzate: le istruzioni degli agenti -----------------------------------------------------

fn quante_cambiate() -> String {
    match ISTRUZIONI.with_borrow(|i| i.iter().filter(|v| v.v("cambiata")).count()) {
        0 => "originali".into(),
        1 => "1 modificata".into(),
        n => format!("{n} modificate"),
    }
}

fn bozza(chiave: &str) -> Option<String> {
    BOZZE.with_borrow(|b| b.get(chiave).cloned())
}

fn segno(v: &Value) -> &'static str {
    if bozza(&v.s("chiave")).is_some() {
        "Da salvare"
    } else if v.v("cambiata") {
        "Modificata"
    } else {
        ""
    }
}

fn istruzione(chiave: &str) -> Value {
    ISTRUZIONI.with_borrow(|i| i.iter().find(|v| v["chiave"] == chiave).cloned()).unwrap_or_default()
}

fn blocco_avanzate() -> String {
    let voci = ISTRUZIONI.with_borrow(Vec::clone);
    if voci.is_empty() {
        return String::new();
    }
    let mut gruppi: Vec<String> = vec![];
    for v in &voci {
        if !gruppi.contains(&v.s("gruppo")) {
            gruppi.push(v.s("gruppo"));
        }
    }
    let sezioni = unisci(&gruppi, |g| {
        let voci = unisci(voci.iter().filter(|v| v.s("gruppo") == *g), |v| {
            let (chiave, nome) = (v.s("chiave"), esc(v.s("nome")));
            let bozza = bozza(&chiave);
            let fisso = se(
                v.v("fisso"),
                format!(r#"<div class="fisso"><p class="aiuto">In fondo Troupe aggiunge sempre questo, per poter leggere la risposta:</p><pre>{}</pre></div>"#, esc(v.s("fisso"))),
            );
            format!(
                r#"
        <details class="istruzione" data-istruzione="{chiave}"><summary><span>{nome}</span><small>{}</small></summary>
          <div class="corpo-istruzione">
            <textarea id="istruzione-{chiave}" aria-label="Istruzioni: {nome}" spellcheck="false" maxlength="20000">{}</textarea>
            <div class="azioni"><button type="button" class="btn btn-piccolo" data-salva-istruzione {}>Salva</button>
              <button type="button" class="btn btn-testo btn-piccolo" data-originale {}>Rimetti l'originale</button></div>
            {fisso}
          </div></details>"#,
                segno(v),
                esc(bozza.clone().unwrap_or_else(|| v.s("testo"))),
                attr(bozza.is_none(), "disabled"),
                attr(!v.v("cambiata") && bozza.is_none(), "hidden")
            )
        });
        format!(r#"<section><h3 class="etichetta">{}</h3>{voci}</section>"#, esc(g))
    });
    format!(
        r#"<details class="gruppo fisarmonica" id="gruppo-avanzate" {}>
    <summary><h2 class="titoletto">Avanzate</h2><span class="aiuto">Le istruzioni che riceve ogni agente. Riscrivile come vuoi: valgono dal prossimo lavoro.</span></summary>
    <div class="istruzioni">{sezioni}</div></details>"#,
        attr(AVANZATE.get(), "open")
    )
}

pub fn avanzate_aperte(si: bool) {
    AVANZATE.set(si);
}

/// Aggiorna solo la voce toccata: le altre aperte restano come sono.
fn aggiorna_istruzione(box_: &HtmlElement) {
    let v = istruzione(&box_.dato("istruzione").unwrap_or_default());
    let in_bozza = bozza(&v.s("chiave")).is_some();
    if let Some(e) = dentro(box_, "summary small") {
        e.testo(segno(&v));
    }
    if let Some(e) = dentro(box_, "[data-salva-istruzione]") {
        e.abilita(in_bozza);
    }
    if let Some(e) = dentro(box_, "[data-originale]") {
        e.nascondi(!v.v("cambiata") && !in_bozza);
    }
    if let Some(e) = uno("#indice [data-sezione='gruppo-avanzate'] small") {
        e.testo(&quante_cambiate());
    }
}

pub fn scritta(box_: &HtmlElement, testo: String) {
    let chiave = box_.dato("istruzione").unwrap_or_default();
    let uguale = istruzione(&chiave).s("testo") == testo;
    BOZZE.with_borrow_mut(|b| if uguale { b.remove(&chiave) } else { b.insert(chiave, testo) });
    aggiorna_istruzione(box_);
}

pub async fn salva_istruzione(b: HtmlElement, box_: HtmlElement) {
    let Some(campo) = dentro(&box_, "textarea") else { return };
    let chiave = box_.dato("istruzione").unwrap_or_default();
    let (v, originale) = (istruzione(&chiave), b.has_attribute("data-originale"));
    let scorda = || BOZZE.with_borrow_mut(|b| drop(b.remove(&chiave)));
    if originale && !v.v("cambiata") {
        // non era mai stata salvata: basta togliere la bozza
        scorda();
        metti_prop(&campo, "value", v.s("testo"));
        return aggiorna_istruzione(&box_);
    }
    if originale && !conferma("Rimettere le istruzioni originali?", &format!("Quelle che hai scritto per «{}» si perdono.", v.s("nome")), "Rimetti l'originale", false).await {
        return;
    }
    let testo = if originale { String::new() } else { valore(&campo) };
    con_attesa(Some(b), async {
        let nuova = api("PUT", &format!("/api/istruzioni/{chiave}"), Some(json!({"testo": testo}))).await?;
        ISTRUZIONI.with_borrow_mut(|i| {
            if let Some(v) = i.iter_mut().find(|v| v["chiave"] == chiave.as_str())
                && let (Some(v), Some(n)) = (v.as_object_mut(), nuova.as_object())
            {
                v.extend(n.clone());
            }
        });
        scorda();
        let v = istruzione(&chiave);
        metti_prop(&campo, "value", v.s("testo"));
        informa(if v.v("cambiata") { "Istruzioni salvate: valgono dal prossimo lavoro." } else { "Rimesse le istruzioni originali." });
        Ok(())
    })
    .await;
    aggiorna_istruzione(&box_);
}

// --- Le altre ---------------------------------------------------------------------------------------

pub fn campo_testo(c: &Value) -> String {
    let (chiave, segreta) = (c.s("chiave"), c.v("segreta"));
    let segnaposto = if segreta && c.v("impostata") {
        "Lascia vuoto per tenere quella attuale"
    } else {
        match chiave.as_str() {
            "TROUPE_LOCALE_URL" => "http://localhost:11434",
            "TROUPE_COMFYUI_URL" => "http://127.0.0.1:8188",
            _ => "",
        }
    };
    format!(
        r#"
    <div class="impostazione">
      <label class="campo" for="campo-{chiave}">{}</label>
      <input {} id="campo-{chiave}" name="{chiave}" value="{}" placeholder="{segnaposto}" autocomplete="off" spellcheck="false">
      <span class="aiuto">{}</span>
    </div>"#,
        esc(c.s("etichetta")),
        attr(segreta, r#"type="password""#),
        esc(c.s("valore")),
        esc(c.s("aiuto"))
    )
}

/// Pulsanti a scelta unica: per le impostazioni che hanno poche risposte possibili. Ogni opzione è valore, testo e nota.
fn scelta_unica(chiave: &str, etichetta: &str, ora: &str, opzioni: &[(&str, &str, &str)], aiuto: &str) -> String {
    let etichetta = esc(etichetta);
    let voci = unisci(opzioni, |(v, testo, nota)| {
        format!(
            r#"<label><input type="radio" name="{chiave}" value="{v}" {}>
          <span>{testo}{}</span></label>"#,
            attr(ora == *v, "checked"),
            se(!nota.is_empty(), format!(r#"<small class="aiuto">{nota}</small>"#))
        )
    });
    format!(
        r#"
    <div class="impostazione">
      <span class="campo">{etichetta}</span>
      <div class="segmenti" role="radiogroup" aria-label="{etichetta}" {}>
        {voci}
      </div>
      <span class="aiuto">{}</span>
    </div>"#,
        attr(chiave == "TROUPE_LINGUA", r#"translate="no""#),
        esc(aiuto)
    )
}

const LINGUE_DI_TROUPE: [(&str, &str, &str); 5] = [("it", "Italiano", ""), ("en", "English", ""), ("fr", "Français", ""), ("de", "Deutsch", ""), ("es", "Español", "")];

struct Gruppo {
    id: &'static str,
    nome: &'static str,
    spiega: &'static str,
    ora: String,
    voci: String,
}

/// Ogni voce compare solo se cambia qualcosa coi modelli scelti adesso.
fn disegna(campi: &Value) {
    let c = conf();
    let per = |chiave: &str| campi.as_array().into_iter().flatten().find(|x| x["chiave"] == chiave).cloned().unwrap_or_default();
    let ora = |chiave: &str, predefinito: &str| o(per(chiave).s("valore"), predefinito);
    let scelta = |chiave: &str, predefinito: &str, opzioni: &[(&str, &str, &str)]| {
        let x = per(chiave);
        scelta_unica(chiave, &x.s("etichetta"), &o(x.s("valore"), predefinito), opzioni, &x.s("aiuto"))
    };
    let motore = MOTORI.with_borrow(|m| m.iter().find(|m| m["id"] == c["motore_video"]).cloned()).unwrap_or_default();
    let volte = [("0", "Mai", ""), ("1", "1 volta", ""), ("2", "2 volte", ""), ("3", "3 volte", "")];
    let labiale = per("TROUPE_MODELLO_LABIALE");
    let mut riprese = scelta("TROUPE_PARTI_DA_STORYBOARD", "si", &[("si", "Sì", ""), ("no", "No", "")]);
    if c["audio"].v("voci") || c["audio"].v("suoni") {
        riprese += &scelta("TROUPE_AUDIO", "a-parte", &[("a-parte", "A parte", "consigliato"), ("modello", "Dal modello video", "più veloce, meno controllo")]);
    }
    if motore.v("audio") {
        riprese += &scelta("TROUPE_QUALITA_VIDEO", "pro", &[("std", "Std", "la più economica"), ("pro", "Pro", "consigliata"), ("4k", "4K", "la più cara")]);
        riprese += &format!(
            r#"<div class="impostazione"><label class="campo" for="campo-labiale">{}</label>
      <select id="campo-labiale" disabled><option>Leggo i modelli…</option></select><span class="aiuto">{}</span></div>"#,
            esc(labiale.s("etichetta")),
            esc(labiale.s("aiuto"))
        );
    }
    if motore["id"] == "troupe" {
        riprese += &scelta("TROUPE_LOCALE_RISOLUZIONE", "", &[("", "Decide Troupe", ""), ("svelta", "Svelta", "480p"), ("piena", "Piena", "720p")]);
    }
    let tavole = per("TROUPE_RITENTATIVI_TAVOLE");
    let controlli = scelta_unica("TROUPE_RITENTATIVI_TAVOLE", &tavole.s("etichetta"), &o(tavole.s("valore"), "0"), &volte, "Una tavola costa molto meno di una clip.") + &scelta("TROUPE_RITENTATIVI", "1", &volte);
    let limite = ora("TROUPE_BUDGET_MENSILE", "");
    let dollari = ["5", "10", "20", "50", "100", "200", "500"].map(|d| (d, format!("${d}")));
    let limiti: Vec<_> = std::iter::once(("", "Nessuno", "")).chain(dollari.iter().map(|(d, t)| (*d, t.as_str(), ""))).collect();
    let mut budget = scelta_unica("TROUPE_BUDGET_MENSILE", "Limite mensile", &limite, &limiti, "Serve ad avvisarti: la percentuale in alto si calcola su questo.");
    if !motore.is_null() && !motore.v("stima") && motore["id"] != "troupe" && motore["id"] != "comfyui" {
        let crediti = per("TROUPE_CREDITI_PER_SECONDO");
        budget += &format!(
            r#"<div class="impostazione"><label class="campo" for="campo-crediti">{}</label>
        <input id="campo-crediti" name="TROUPE_CREDITI_PER_SECONDO" type="number" inputmode="decimal" min="0" step="0.1" value="{}"><span class="aiuto">{}</span></div>"#,
            esc(crediti.s("etichetta")),
            esc(crediti.s("valore")),
            esc(crediti.s("aiuto"))
        );
    }
    // sotto ogni sezione c'è la scelta attuale: si legge tutto senza scorrere
    let mia = lingua();
    let nome_lingua = LINGUE_DI_TROUPE.iter().find(|l| l.0 == mia).map_or("", |l| l.1);
    let lingua_x = per("TROUPE_LINGUA");
    let mut gruppi = vec![
        Gruppo { id: "lingua", nome: "Lingua", spiega: "", ora: nome_lingua.into(), voci: scelta_unica("TROUPE_LINGUA", &lingua_x.s("etichetta"), &mia, &LINGUE_DI_TROUPE, &lingua_x.s("aiuto")) },
        Gruppo { id: "riprese", nome: "Riprese", spiega: "Come nascono le clip.", ora: if ora("TROUPE_PARTI_DA_STORYBOARD", "si") == "si" { "dalle tavole" } else { "senza tavole" }.into(), voci: riprese },
        Gruppo {
            id: "controlli",
            nome: "Controlli",
            spiega: "Quante volte rifare da sola quello che non viene bene. Ogni volta si paga di nuovo.",
            ora: match ora("TROUPE_RITENTATIVI", "1").as_str() {
                "0" => "spenti".into(),
                "1" => "1 volta".into(),
                n => format!("{n} volte"),
            },
            voci: controlli,
        },
    ];
    if c["fornitore"] == "locale" {
        gruppi.push(Gruppo {
            id: "scrittura",
            nome: "Scrittura",
            spiega: "Per il modello che gira sul tuo computer.",
            ora: format!("{}k token", (ora("TROUPE_LOCALE_CONTESTO", "32768").parse::<f64>().unwrap_or(0.0) / 1024.0).round()),
            voci: scelta("TROUPE_LOCALE_CONTESTO", "32768", &[("16384", "16.000", "film corti"), ("32768", "32.000", "consigliata"), ("65536", "64.000", ""), ("131072", "128.000", "")]),
        });
    }
    gruppi.push(Gruppo {
        id: "budget",
        nome: "Budget",
        spiega: "Quanto puoi spendere al mese per gli agenti che usano una chiave.",
        ora: if limite.is_empty() { "senza limite".into() } else { format!("${limite} al mese") },
        voci: budget,
    });
    let mut indice: Vec<(String, &str, String)> = gruppi.iter().map(|g| (format!("gruppo-{}", g.id), g.nome, g.ora.clone())).collect();
    indice.push(("riepilogo-consumi".into(), "Spesa", String::new()));
    if ISTRUZIONI.with_borrow(|i| !i.is_empty()) {
        indice.push(("gruppo-avanzate".into(), "Avanzate", quante_cambiate()));
    }
    let Some(vista) = uno("#vista-impostazioni") else { return };
    vista.html(&format!(
        r##"
    <div class="impostazioni">
      <div class="testa-impostazioni">
        <h1 class="titolone">Impostazioni</h1>
        <p class="sottotitolo">Come lavora la troupe. Account e chiavi stanno in <a href="#/modelli">Modelli</a>.</p>
        <nav class="schede piene" id="indice" data-scorre="impostazioni" aria-label="Sezioni">{indice}</nav>
      </div>
      <div class="corpo-impostazioni">
        <form id="form-impostazioni">
          {gruppi}
          <div class="salva"><button class="btn btn-primario" type="submit">Salva le impostazioni</button></div>
        </form>
        <section class="gruppo" id="riepilogo-consumi" aria-live="polite"></section>
        {avanzate}
      </div>
    </div>"##,
        indice = unisci(&indice, |(id, nome, valore)| format!(r#"<button type="button" class="scheda" data-sezione="{id}"><span>{nome}</span><small>{}</small></button>"#, esc(valore))),
        gruppi = unisci(&gruppi, |g| format!(
            r#"
            <section class="gruppo" id="gruppo-{}">
              <div><h2 class="titoletto">{}</h2>{}</div>
              {}
            </section>"#,
            g.id,
            g.nome,
            se(!g.spiega.is_empty(), format!(r#"<p class="aiuto">{}</p>"#, g.spiega)),
            g.voci
        )),
        avanzate = blocco_avanzate(),
    ));
    if motore.v("audio") {
        intanto(carica_labiale(motore.s("id"), o(labiale.s("valore"), "seedance_2_0_mini")));
    }
    intanto(carica_consumi());
    segna_sezione(None);
}

/// L'indice segna la sezione che si sta leggendo; in fondo alla pagina è sempre l'ultima.
pub fn segna_sezione(scelta: Option<HtmlElement>) {
    let voci = tutti("#indice [data-sezione]");
    let (Some(prima), Some(ultima), Some(radice)) = (voci.first(), voci.last(), documento().document_element()) else { return };
    if nascosta("#vista-impostazioni") {
        return;
    }
    let f = finestra();
    let margine = f.get_computed_style(&radice).ok().flatten().and_then(|s| s.get_property_value("scroll-padding-top").ok()).and_then(|v| v.trim_end_matches("px").parse::<f64>().ok());
    let soglia = margine.unwrap_or(0.0) + 40.0;
    let (y, alta) = (f.scroll_y().unwrap_or(0.0), f.inner_height().ok().and_then(|h| h.as_f64()).unwrap_or(0.0));
    let in_fondo = y > 0.0 && alta + y >= f64::from(radice.scroll_height()) - 2.0;
    let letta = || {
        voci.iter().rfind(|v| {
            documento().get_element_by_id(&v.dato("sezione").unwrap_or_default()).is_some_and(|s| {
                let r = s.get_bounding_client_rect();
                r.height() > 0.0 && r.top() <= soglia
            })
        })
    };
    let ora = scelta.unwrap_or_else(|| if in_fondo { ultima } else { letta().unwrap_or(prima) }.clone());
    if ora.has_attribute("aria-current") {
        return;
    }
    for v in &voci {
        corrente(v, (*v == ora).then_some("true"));
    }
    scorri(uno("#indice"));
}

pub fn rilegge() {
    if adesso() > ARRIVO.get() {
        segna_sezione(None);
    }
}

pub fn vai_alla_sezione(el: HtmlElement, quale: &str) {
    if quale == "gruppo-avanzate"
        && let Some(a) = uno("#gruppo-avanzate")
    {
        a.unchecked_into::<HtmlDetailsElement>().set_open(true);
    }
    let fermo = chiama(&finestra(), "matchMedia", &["(prefers-reduced-motion: reduce)".into()]).is_some_and(|m| prop(&m, "matches").is_truthy());
    ARRIVO.set(adesso() + 900.0);
    segna_sezione(Some(el));
    if let Some(s) = documento().get_element_by_id(quale) {
        let come = web_sys::ScrollIntoViewOptions::new();
        come.set_block(web_sys::ScrollLogicalPosition::Start);
        come.set_behavior(if fermo { web_sys::ScrollBehavior::Auto } else { web_sys::ScrollBehavior::Smooth });
        s.scroll_into_view_with_scroll_into_view_options(&come);
    }
}

async fn carica_labiale(motore: String, attuale: String) {
    let letti = prendi(&format!("/api/motori/{motore}/modelli")).await;
    let Some(campo) = uno("#campo-labiale") else { return };
    match letti {
        Ok(m) => {
            let voci = unisci(m.l("video").iter().filter(|m| m.v("voce")), |m| format!(r#"<option value="{}">{}</option>"#, esc(m.s("id")), esc(m.s("nome"))));
            campo.html(&format!(r#"<option value="no">Nessuno: voce sopra la clip</option>{voci}"#));
            metti_prop(&campo, "value", attuale);
            campo.a_attr("name", "TROUPE_MODELLO_LABIALE"); // senza elenco non si salva niente
            campo.abilita(true);
        }
        Err(e) => campo.html(&format!("<option>{}</option>", esc(e))),
    }
}

pub async fn salva(modulo: HtmlElement, bottone: Option<HtmlElement>) {
    let valori = dati_modulo(&modulo);
    con_attesa(bottone, async {
        let nuova = valori.get("TROUPE_LINGUA").map(parola).unwrap_or_default();
        api("PUT", "/api/impostazioni", Some(json!({"valori": valori}))).await?;
        if nuova != lingua() {
            let _ = finestra().location().reload();
            return Ok(());
        }
        carica_stato().await?;
        let y = finestra().scroll_y().unwrap_or(0.0);
        disegna(&prendi("/api/impostazioni").await?); // l'indice mostra le scelte nuove
        finestra().scroll_to_with_x_and_y(0.0, y);
        informa("Impostazioni salvate.");
        Ok(())
    })
    .await;
}
