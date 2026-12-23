//! Un film nuovo, in quattro passi.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use serde_json::Map;

use crate::base::*;
use crate::casa::{mostra_vista, nascosta, vai};
use crate::materiali::{self, DEL_NUOVO};
use crate::stato::*;
use crate::traduci::{lingua, traduci};

thread_local! {
    static PASSO: Cell<usize> = const { Cell::new(1) };
    static IDEA: RefCell<String> = RefCell::default();
    static SCELTE: RefCell<Map<String, Value>> = RefCell::new(scelte_di_partenza());
    static DOMANDE: RefCell<Option<Vec<String>>> = RefCell::default();
    static RISPOSTE: RefCell<BTreeMap<usize, String>> = RefCell::default();
}

fn mia_lingua() -> &'static str {
    nome_lingua(&lingua()).unwrap_or("italiano")
}

fn scelte_di_partenza() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("lingua_dialoghi".into(), mia_lingua().into());
    if lingua() != "it" {
        m.insert("lingua_testi".into(), mia_lingua().into());
    }
    m
}

fn azzera() {
    PASSO.set(1);
    IDEA.take();
    SCELTE.set(scelte_di_partenza());
    DEL_NUOVO.take();
    DOMANDE.take();
    RISPOSTE.take();
}

pub fn mostra() {
    mostra_vista("vista-nuovo");
    disegna();
}

pub fn vai_al_passo(passo: usize) {
    raccogli();
    PASSO.set(passo);
    disegna();
}

fn disegna() {
    let (p, scrive) = (PASSO.get(), conf().v("cervello"));
    let indicatore = unisci(["Idea", "Il film", "Materiali", "Domande"].iter().enumerate(), |(n, nome)| {
        let n = n + 1;
        format!(
            r#"<li class="{}" {}>
          {}</li>"#,
            if n < p { "fatto" } else if n == p { "ora" } else { "" },
            attr(n == p, r#"aria-current="step""#),
            if n < p { format!(r#"<button type="button" data-passo="{n}">{nome}</button>"#) } else { nome.to_string() }
        )
    });
    let contenuto = match p {
        1 => passo_idea(),
        2 => passo_film(),
        3 => passo_materiali(),
        _ => passo_domande(),
    };
    let Some(vista) = uno("#vista-nuovo") else { return };
    vista.html(&format!(
        r#"
    <div class="procedura">
      <ol class="indicatore" aria-label="Passi">
        {indicatore}
      </ol>
      <form id="form-procedura" novalidate>
        {contenuto}
        <div class="piede-procedura">
          {indietro}
          <span class="spazio"></span>
          {avanti}
        </div>
      </form>
    </div>"#,
        indietro = if p > 1 { format!(r#"<button type="button" class="btn" data-passo="{}">Indietro</button>"#, p - 1) } else { r##"<a class="btn btn-testo" href="#/">Annulla</a>"##.into() },
        avanti = if p < 4 {
            r#"<button class="btn btn-primario" type="submit">Avanti</button>"#.into()
        } else {
            format!(r#"<button class="btn btn-primario" type="submit" id="si-gira" {}>Ciak, si gira</button>"#, attr(!scrive, "disabled"))
        }
    ));
    match p {
        1 => uno("#idea").iter().for_each(Elemento::fuoco),
        2 => segna_suggerimenti(),
        4 if scrive && DOMANDE.with_borrow(Option::is_none) => intanto(carica_domande()),
        _ => {}
    }
}

fn passo_idea() -> String {
    format!(
        r#"
    <h1 class="titolone">Raccontami la tua idea</h1>
    <p class="sottotitolo">Una frase o una pagina intera. La troupe parte da qui; tutto quello che non decidi tu lo decide lei.</p>
    <textarea id="idea" name="idea" aria-label="La tua idea" placeholder="Es. Un vecchio barista di Napoli apre il bar all'alba, e ogni mattina il primo cliente è un gatto che sembra capire tutto…">{}</textarea>"#,
        IDEA.with_borrow(|i| esc(i))
    )
}

const STILI: [&str; 12] = [
    "Cinematografico realistico", "Spot pubblicitario patinato", "Documentario", "Animazione 3D", "Anime", "Noir in bianco e nero", "Vintage anni '70",
    "Videoclip musicale", "Horror", "Fantasy", "Fantascienza", "Stop motion",
];
const TONI: [&str; 8] = ["Ironico", "Poetico", "Epico", "Drammatico", "Inquietante", "Emozionante", "Divertente", "Elegante"];

/// Pulsanti di suggerimento sotto un campo: lo stile si sostituisce, i toni si sommano.
fn suggerimenti(campo: &str, voci: &[&str]) -> String {
    let voci = unisci(voci, |v| {
        let v = esc(traduci(v));
        format!(r#"<button type="button" class="suggerimento" data-suggerisci="{campo}" data-valore="{v}">{v}</button>"#)
    });
    format!(r#"<div class="suggerimenti" role="group" aria-label="Suggerimenti">{voci}</div>"#)
}

/// Una scelta da un elenco: il valore e come si presenta.
fn scelta(nome: &str, opzioni: &[(&str, &str)], vuoto: &str) -> String {
    let ora = SCELTE.with_borrow(|s| s.get(nome).map(parola).unwrap_or_default());
    let opzioni = unisci(opzioni, |(v, t)| format!(r#"<option value="{}" {}>{}</option>"#, esc(v), attr(ora == *v, "selected"), esc(t)));
    format!(r#"<select name="{nome}"><option value="">{vuoto}</option>{opzioni}</select>"#)
}

fn passo_film() -> String {
    let i = SCELTE.with_borrow(|s| Value::Object(s.clone()));
    let tipo = o(i.s("tipo_video"), "racconto");
    let tipi = unisci(
        [("racconto", "Racconto con personaggi", "storia, protagonisti e dialoghi"), ("reportage", "Reportage ritrovato", "luoghi impossibili ripresi come footage vero, senza dialoghi")],
        |(v, t, nota)| {
            format!(
                r#"<label><input type="radio" name="tipo_video" value="{v}" {}>
            <span>{t}<small class="aiuto">{nota}</small></span></label>"#,
                attr(tipo == v, "checked")
            )
        },
    );
    let formati = unisci(
        [
            ("", "Decide il produttore", ""), ("16:9", "16:9 orizzontale", "16/9"), ("9:16", "9:16 verticale", "9/16"), ("1:1", "1:1 quadrato", "1/1"),
            ("4:5", "4:5 post", "4/5"), ("21:9", "21:9 cinema", "21/9"),
        ],
        |(v, t, r)| {
            format!(
                r#"<label><input type="radio" name="formato" value="{v}" {}>
            <span>{}{t}</span></label>"#,
                attr(i.s("formato") == v, "checked"),
                se(!r.is_empty(), format!(r#"<i class="forma" style="--r:{r}"></i>"#))
            )
        },
    );
    let parla = if i.c_e("lingua_dialoghi") { i.s("lingua_dialoghi") } else { mia_lingua().into() };
    let altre = ["piattaforma", "parlato", "note"].iter().any(|k| i.v(k)) || parla != mia_lingua();
    let uguali = |v: &[&'static str]| v.iter().map(|x| (*x, *x)).collect::<Vec<_>>();
    format!(
        r#"
    <h1 class="titolone">Il film</h1>
    <p class="sottotitolo">Fissa solo quello che ti sta a cuore. Quello che lasci libero lo decide la troupe.</p>
    <div class="griglia-campi">
      <div class="campo largo"><span>Tipo di video</span>
        <div class="segmenti" role="radiogroup" aria-label="Tipo di video">
          {tipi}
        </div>
      </div>
      <div class="campo largo"><span>Formato</span>
        <div class="segmenti" role="radiogroup" aria-label="Formato">
          {formati}
        </div>
      </div>
      <label class="campo">Durata {durata}</label>
      <div class="campo largo"><label for="campo-stile">Stile visivo</label>
        <input id="campo-stile" name="stile" value="{stile}" placeholder="Scrivi o scegli qui sotto" autocomplete="off">
        {stili}</div>
      <div class="campo largo"><label for="campo-tono">Tono</label>
        <input id="campo-tono" name="tono" value="{tono}" placeholder="Scrivi o scegli qui sotto (anche più di uno)" autocomplete="off">
        {toni}</div>
      <details class="altre largo" {aperte}><summary>Altre scelte: piattaforma, parole, lingua, note</summary>
      <div class="griglia-campi">
      <label class="campo">Piattaforma {piattaforma}</label>
      <label class="campo">Parole {parlato}</label>
      <label class="campo">Lingua dei dialoghi {dialoghi}</label>
      <label class="campo largo">Note per la troupe
        <textarea name="note" rows="3" placeholder="Riferimenti, cose da evitare, obblighi (es. logo nell'ultima inquadratura)">{note}</textarea></label>
      </div></details>
    </div>
"#,
        durata = scelta(
            "durata_secondi",
            &[("10", "10 secondi"), ("15", "15 secondi"), ("20", "20 secondi"), ("30", "30 secondi"), ("45", "45 secondi"), ("60", "1 minuto"), ("90", "1 minuto e mezzo"), ("120", "2 minuti")],
            "Decide il produttore"
        ),
        stile = esc(i.s("stile")),
        stili = suggerimenti("stile", &STILI),
        tono = esc(i.s("tono")),
        toni = suggerimenti("tono", &TONI),
        aperte = attr(altre, "open"),
        piattaforma = scelta(
            "piattaforma",
            &uguali(&["Instagram / TikTok", "YouTube", "Spot pubblicitario", "Sito web", "Presentazione", "Festival / cortometraggio"]),
            "Decide il produttore"
        ),
        parlato = scelta("parlato", &uguali(&["Dialoghi", "Voce narrante", "Dialoghi e voce narrante", "Nessuna parola, solo immagini"]), "Decide lo sceneggiatore"),
        dialoghi = scelta(
            "lingua_dialoghi",
            &[("italiano", "Italiano"), ("inglese", "Inglese"), ("spagnolo", "Spagnolo"), ("francese", "Francese"), ("tedesco", "Tedesco"), ("portoghese", "Portoghese"), ("giapponese", "Giapponese")],
            "Decide il produttore"
        ),
        note = esc(i.s("note")),
    )
}

/// Evidenzia i suggerimenti già presenti nei campi.
pub fn segna_suggerimenti() {
    for b in tutti("[data-suggerisci]") {
        let campo = valore_di(&format!("#campo-{}", b.dato("suggerisci").unwrap_or_default()));
        let suo = b.dato("valore").unwrap_or_default().to_lowercase();
        b.a_attr("aria-pressed", if campo.split(',').any(|v| v.trim().to_lowercase() == suo) { "true" } else { "false" });
    }
}

pub fn suggerisci(quale: &str, voce: &str) {
    let Some(campo) = uno(&format!("#campo-{quale}")) else { return };
    let nuovo = if quale == "tono" {
        // i toni si sommano (e si tolgono ripremendo); lo stile si sostituisce
        let ora = valore(&campo);
        let mut valori: Vec<&str> = ora.split(',').map(str::trim).filter(|v| !v.is_empty()).collect();
        match valori.iter().position(|v| v.to_lowercase() == voce.to_lowercase()) {
            Some(i) => drop(valori.remove(i)),
            None => valori.push(voce),
        }
        valori.join(", ")
    } else {
        voce.into()
    };
    metti_prop(&campo, "value", nuovo);
    segna_suggerimenti();
}

fn passo_materiali() -> String {
    format!(
        r#"
    <h1 class="titolone">Materiali</h1>
    <p class="sottotitolo">Foto dei personaggi e dei luoghi, una moodboard, il prodotto o il logo, una sceneggiatura o un brief. Per ogni file scegli a cosa serve: il casting copia i volti, lo scenografo i luoghi, il direttore della fotografia lo stile. Facoltativo.</p>
    {}"#,
        materiali::zona("nuovo")
    )
}

fn passo_domande() -> String {
    if !conf().v("cervello") {
        return r##"<h1 class="titolone">Il produttore</h1>
      <p class="nota-riquadro">Per far lavorare la troupe serve un modello che scriva. <a href="#/modelli/scrittura">Sceglilo in Modelli</a>: quello che hai scritto finora resta qui.</p>"##
            .into();
    }
    let domande = DOMANDE.with_borrow(|d| match d {
        None => r#"<div class="scheletro"></div>"#.repeat(3),
        Some(d) if d.is_empty() => r#"<p class="nota-riquadro">Il produttore ha tutto quello che gli serve. Si può girare.</p>"#.into(),
        Some(d) => unisci(d.iter().enumerate(), |(n, testo)| {
            format!(
                r#"
        <label class="domanda"><p>{}</p>
          <input data-risposta="{n}" value="{}" placeholder="La tua risposta"></label>"#,
                esc(testo),
                RISPOSTE.with_borrow(|r| r.get(&n).map(esc).unwrap_or_default())
            )
        }),
    });
    format!(
        r#"
    <h1 class="titolone">Il produttore chiede</h1>
    <p class="sottotitolo">Rispondi a quello che vuoi. Dove lasci vuoto decide lui.</p>
    <div id="domande">{domande}</div>"#
    )
}

async fn carica_domande() {
    let materiali = DEL_NUOVO.with_borrow(|l| l.iter().map(|m| json!({"nome": m.nome, "uso": m.uso, "nota": m.nota, "testo": m.testo})).collect::<Vec<_>>());
    let corpo = json!({"idea": IDEA.with_borrow(String::clone), "impostazioni": impostazioni(), "materiali": materiali});
    let domande = match manda("/api/domande", corpo).await {
        Ok(r) => r.l("domande").iter().map(parola).collect(),
        Err(e) => {
            avvisa(&e);
            vec![]
        }
    };
    DOMANDE.set(Some(domande));
    if PASSO.get() == 4 && !nascosta("#vista-nuovo") {
        disegna();
    }
}

/// Le scelte fatte, senza quelle lasciate vuote.
fn impostazioni() -> Map<String, Value> {
    let mut m: Map<String, Value> = SCELTE.with_borrow(|s| s.iter().filter(|(_, v)| !parola(v).trim().is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect());
    if let Some(d) = m.get_mut("durata_secondi") {
        *d = (numero(d) as i64).into();
    }
    m
}

/// Salva quello che c'è sullo schermo prima di cambiare passo.
fn raccogli() {
    let Some(form) = uno("#form-procedura") else { return };
    match PASSO.get() {
        1 => IDEA.set(valore_di("#idea").trim().into()),
        2 => {
            let prima = impostazioni();
            SCELTE.with_borrow_mut(|s| s.extend(dati_modulo(&form)));
            if impostazioni() != prima {
                DOMANDE.take(); // nuove scelte, nuove domande
            }
        }
        3 => drop(DOMANDE.take()),
        _ => {}
    }
    for campo in tutti_dentro(&form, "[data-risposta]") {
        if let Some(n) = campo.dato("risposta").and_then(|n| n.parse().ok()) {
            RISPOSTE.with_borrow_mut(|r| r.insert(n, valore(&campo)));
        }
    }
}

pub fn avanti() {
    raccogli();
    let p = PASSO.get();
    if p == 1 && IDEA.with_borrow(String::is_empty) {
        avvisa("Scrivi prima la tua idea.");
        return uno("#idea").iter().for_each(Elemento::fuoco);
    }
    if p < 4 {
        PASSO.set(p + 1);
        disegna();
        return in_cima();
    }
    intanto(con_attesa(uno("#si-gira"), async {
        let risposte: Vec<_> = DOMANDE
            .with_borrow(|d| d.clone())
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(n, d)| json!([d, o(RISPOSTE.with_borrow(|r| r.get(&n).map(|x| x.trim().to_string()).unwrap_or_default()), "Decidi tu.")]))
            .collect();
        let materiali = DEL_NUOVO.with_borrow(|l| l.iter().map(|m| m.per_server()).collect::<Vec<_>>());
        let corpo = json!({"idea": IDEA.with_borrow(String::clone), "risposte": risposte, "impostazioni": impostazioni(), "materiali": materiali});
        let lavoro = manda("/api/progetti", corpo).await?;
        azzera();
        vai(&format!("#/lavoro/{}", lavoro.s("id")));
        Ok(())
    }));
}
