//! Un film aperto: la cornice con le schede e il prossimo passo, i testi che si cambiano sul posto, copione, cast, look, materiali e note.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use crate::banco::{self, catena, durata_film, montato, numeri_senza};
use crate::base::*;
use crate::casa::{mostra_vista, scorri, segna_percorso, vai};
use crate::lavori::{avvia, blocca, disegna_nel_film, segui_nel_film};
use crate::materiali::{self, IN_ARRIVO, icona_uso};
use crate::stato::*;

pub const OCCUPATA: &str = "La troupe sta lavorando su questo film: riprova quando ha finito.";

/// Ogni parte del film, la scheda in cui sta e il suo nome fra le sorelle.
const PARTI: [(&str, &str, &str); 9] = [
    ("film", "film", ""),
    ("storyboard", "storyboard", ""),
    ("copione", "copione", "Testo"),
    ("cast", "copione", "Cast"),
    ("look", "copione", "Look"),
    ("materiali", "materiali", "Foto e documenti"),
    ("musica", "materiali", "Musica"),
    ("note", "materiali", "Note"),
    ("esporta", "esporta", ""),
];

pub fn scheda_di(fase: &str) -> &'static str {
    PARTI.iter().find(|p| p.0 == fase).map_or("film", |p| p.1)
}

/// Sei matite colorate: un'inquadratura ha lo stesso colore nel copione, nella tabella e nel montaggio.
pub fn matita(numero: i64) -> String {
    format!("--matita:var(--matita-{})", (numero - 1).rem_euclid(6) + 1)
}

pub async fn mostra(id: &str, quale: &str) {
    mostra_vista("vista-film");
    if film().s("id") != id {
        IN_ARRIVO.take();
        DA_APPLICARE.set(false);
        NUOVO.take();
        BOZZE.take();
        banco::ricomincia();
    }
    match prendi(&format!("/api/progetti/{}", uri(id))).await {
        Ok(f) => FILM.set(Rc::new(f)),
        Err(e) => {
            avvisa(&e);
            return vai("#/");
        }
    }
    file_cambiati();
    let f = film();
    // gli indirizzi di prima portano al posto giusto
    let scelta = match quale {
        "" if f.c_e("da_completare") => "copione",
        "scrittura" => "copione",
        "mondo" => "cast",
        x if PARTI.iter().any(|p| p.0 == x) => x,
        _ => "film",
    };
    FASE.set(scelta.into());
    let lavoro_suo = f.s("lavoro");
    if !lavoro_suo.is_empty() && LAVORO_VISTO.with_borrow(|l| l.s("id") != lavoro_suo) {
        LAVORO_VISTO.set(Rc::new(prendi(&format!("/api/lavori/{lavoro_suo}")).await.unwrap_or_default()));
    }
    disegna();
    segui_il_suo();
}

/// Se su questo film c'è un lavoro in corso, lo si segue.
fn segui_il_suo() {
    let suo = film().s("lavoro");
    if !suo.is_empty() && lavoro() != suo {
        segui_nel_film(&suo);
    }
}

pub fn disegna() {
    let f = film();
    let (b, s, fase) = (&f["bibbia"], a_che_punto(&f), fase());
    let br = &b["brief"];
    let secondi = o(se(durata_film() > 0.0, cifra(durata_film())), br.s("durata_secondi"));
    let conta = |n: usize, uno: &str, tanti: &str| if n == 0 { format!("nessun {tanti}") } else { format!("{n} {}", if n == 1 { uno } else { tanti }) };
    let schede = [
        ("film", "Film", if s.totale > 0 { conta(s.totale, "inquadratura", "inquadrature") } else { "da scrivere".into() }),
        ("storyboard", "Storyboard", if s.totale > 0 { format!("{} di {} tavole", s.tavole, s.totale) } else { "da scrivere".into() }),
        ("copione", "Copione", if b.v("sceneggiatura") { conta(b["sceneggiatura"].l("scene").len(), "scena", "scene") } else { "da scrivere".into() }),
        ("materiali", "Materiali", if f.l("materiali").is_empty() { "nessuno".into() } else { conta(f.l("materiali").len(), "file", "file") }),
        ("esporta", "Esporta", if !montato() { "da montare" } else if s.montato { "film pronto" } else { "da rimontare" }.into()),
    ];
    let schede = unisci(schede, |(id, nome, ora)| {
        format!(
            r#"<a class="scheda" href="{}" {}><span {}>{nome}</span><small>{ora}</small></a>"#,
            rotta(id),
            attr(scheda_di(&fase) == id, r#"aria-current="page""#),
            attr(id == "film", r#"data-voce="Il film (scheda)""#)
        )
    });
    let formato = match br.s("formato").as_str() {
        "16:9" => "orizzontale 16:9".into(),
        "9:16" => "verticale 9:16".into(),
        "1:1" => "quadrato".into(),
        "4:5" => "verticale 4:5".into(),
        "21:9" => "cinema 21:9".into(),
        altro => altro.to_string(),
    };
    let piattaforma = br.s("piattaforma");
    let dati = [se(!secondi.is_empty(), format!("{secondi} secondi")), formato, piattaforma.strip_suffix('.').unwrap_or(&piattaforma).into()];
    TESTI.take();
    let Some(vista) = uno("#vista-film") else { return };
    vista.html(&format!(
        r##"
    <div class="sopra-film"><a class="indietro" href="#/">{} Tutti i film</a>
      <details class="menu gestisci"><summary class="btn btn-testo btn-piccolo">Gestisci</summary>
        <div class="tendina">
          <button data-azione="rinomina">{} Rinomina</button>
          <button data-azione="duplica">{} Duplica</button>
          <button data-azione="stampa">{} Stampa il copione</button>
          <button class="pericolo" data-azione="elimina">{} Elimina</button>
        </div></details></div>
    <header class="testa-film">
      <div class="titolo-film">
        <h1 class="nome-film">{}</h1>
        <p class="aiuto">{}</p>
      </div>
      <div id="prossimo">{}</div>
    </header>
    <div class="barra-schede">
      <nav class="schede piene" id="parti" data-scorre="film" aria-label="Parti del film">
        {schede}
      </nav>
    </div>
    {}
    <div id="fase">{}</div>"##,
        iconcina("indietro"),
        iconcina("scrittura"),
        iconcina("copia"),
        iconcina("stampa"),
        iconcina("cestino"),
        esc(o(br.s("titolo"), "Senza titolo")),
        dati.iter().filter(|x| !x.is_empty()).map(esc).collect::<Vec<_>>().join(", "),
        prossimo(&f, &s, &fase, APPENA_FINITO.take()),
        if f.c_e("da_completare") { String::new() } else { barra_ritocchi(b) },
        contenuto(&f, &fase),
    ));
    scorri(uno("#parti"));
    let visto = LAVORO_VISTO.with_borrow(Rc::clone);
    if f.v("lavoro") && visto["id"] == f["lavoro"] && visto["stato"] == "in_corso" {
        disegna_nel_film(&visto);
    }
    if occupato() {
        blocca();
    }
}

fn prossimo(f: &Value, s: &Avanti, fase: &str, cambiata: bool) -> String {
    let c = conf();
    let banda = |testo: String, azioni: String, classe: &str| {
        format!(
            r#"<section class="prossimo{} {classe}" aria-live="polite"><p class="testo">{testo}</p>{}</section>"#,
            if cambiata { " cambiata" } else { "" },
            se(!azioni.is_empty(), format!(r#"<div class="azioni">{azioni}</div>"#))
        )
    };
    let b = |testo: String, azioni: String| banda(testo, azioni, "");
    let scegli = |mestiere: &str, testo: &str| format!(r##"<a class="btn btn-primario" href="#/modelli/{mestiere}">{testo}</a>"##);
    if !s.completo {
        if !c.v("cervello") {
            return b("<strong>La troupe si è fermata a metà.</strong> Manca il modello che scrive.".into(), scegli("scrittura", "Scegli chi scrive"));
        }
        let chi = c["agenti"][(f.i("da_completare") + 1) as usize].s("nome");
        return b(
            format!("<strong>La troupe si è fermata prima di finire.</strong> Tocca a {}. Succede se un agente va in errore o manca una chiave.", esc(chi)),
            r#"<button class="btn btn-primario" data-azione="riprendi">Fai ripartire la troupe</button>"#.into(),
        );
    }
    let vedi = se(fase != "film", format!(r#"<a class="btn btn-testo" href="{}">Vedi le inquadrature</a>"#, rotta("film")));
    let clip_mancanti = s.totale.saturating_sub(s.clip);
    if c.v("motore_manuale") && clip_mancanti > 0 {
        return b(format!("<strong>Mancano {clip_mancanti} clip.</strong> Copia il prompt di ogni inquadratura, generala dove vuoi e carica qui il file."), vedi);
    }
    if s.tavole < s.totale && clip_mancanti > 0 {
        if !tavole_pronte() {
            return b("<strong>Il copione è pronto.</strong> Ora servono le tavole, e un modello che le disegni.".into(), scegli("immagini", "Scegli chi disegna"));
        }
        let mancanti = s.totale - s.tavole;
        if f["bibbia"]["prompt"].l("inquadrature").iter().all(|i| catena(f, i.i("numero")).tavola.fatta()) {
            return b(
                "<strong>Mancano le vignette di fine.</strong> Dicono alla clip dove deve arrivare.".into(),
                format!(r#"{vedi}<button class="btn btn-primario" data-azione="storyboard-mancanti">Disegna le vignette di fine</button>"#),
            );
        }
        let (rifare, perche, rifai) = if s.tavole_vecchie {
            ("rifare", "I prompt sono cambiati dopo che le hai fatte.", "Rifai")
        } else {
            ("fare", "Costano molto meno delle clip e mostrano subito il look.", "Fai")
        };
        return b(
            format!("<strong>{mancanti} {} da {rifare}.</strong> {perche}", if mancanti == 1 { "tavola" } else { "tavole" }),
            format!(r#"{vedi}<button class="btn btn-primario" data-azione="storyboard-mancanti">{rifai} le tavole</button>"#),
        );
    }
    if clip_mancanti > 0 {
        if !pronto() {
            return b("<strong>Le tavole sono pronte.</strong> Ora servono le clip, e un modello che le giri.".into(), scegli("video", "Scegli chi gira"));
        }
        return b(
            format!("<strong>{clip_mancanti} clip da {}</strong>{}. Prima di partire vedi il costo.", if s.clip_vecchie { "rigirare" } else { "girare" }, stima_crediti(f)),
            format!(
                r#"{vedi}<button class="btn btn-rec" data-azione="gira">{}</button>"#,
                if s.clip_vecchie { "Rigira le clip" } else if clip_mancanti == s.totale { "Gira il film" } else { "Gira le clip mancanti" }
            ),
        );
    }
    if !s.montato {
        let come = if c.v("ffmpeg") { "Rigira una clip per rimontare il film." } else { "Installa ffmpeg (brew install ffmpeg) per montarle in un unico film, oppure scaricale." };
        return b(
            format!("<strong>Le clip sono girate.</strong> {come}"),
            format!(r#"<a class="btn btn-primario" href="{}" download>{} Scarica le clip</a>"#, url_film("/esporta/media"), icona("scarica")),
        );
    }
    let guarda = se(fase != "film", format!(r#"<a class="btn btn-testo" href="{}">Guardalo</a>"#, rotta("film")));
    let esporta = se(fase != "esporta", format!(r#"<a class="btn btn-primario" href="{}">Esporta</a>"#, rotta("esporta")));
    banda("<strong>Il film è pronto.</strong>".into(), format!("{guarda}\n    {esporta}"), "calmo")
}

fn stima_crediti(f: &Value) -> String {
    let al_secondo = f["budget"].n("crediti_per_secondo");
    if al_secondo == 0.0 {
        return String::new();
    }
    let numeri = numeri_senza("clip");
    let secondi: f64 = f["bibbia"]["prompt"].l("inquadrature").iter().filter(|i| numeri.contains(&i.i("numero"))).map(|i| i.n("durata_secondi")).sum();
    format!(", circa {} crediti", (secondi * al_secondo).round())
}

fn contenuto(f: &Value, fase: &str) -> String {
    if f.c_e("da_completare") && scheda_di(fase) != "materiali" {
        return r#"<p class="vuoto">Questa parte si riempie quando la troupe ha finito di scrivere.</p>"#.into();
    }
    match fase {
        "storyboard" => banco::scheda_storyboard(f),
        "copione" => format!(
            r#"
    {}
    <div class="con-lato">{}<div>{}</div></div>"#,
            testa_fase("Premi un testo per cambiarlo. Le righe colorate sono le inquadrature e la parte di scena che coprono.", CHIEDI),
            vista_copione(f),
            riquadro_modifica(&f["bibbia"])
        ),
        "cast" => testa_fase("Volti, costumi e voci che restano gli stessi per tutto il film. Premi un testo per cambiarlo.", CHIEDI) + &vista_cast(f),
        "look" => testa_fase("Stile, luce e ambienti, uguali per tutto il film. Premi un testo per cambiarlo.", CHIEDI) + &vista_look(f),
        "materiali" => vista_materiali(f),
        "musica" => banco::vista_musica(f),
        "note" => vista_note(f),
        "esporta" => banco::scheda_esporta(f),
        _ => banco::scheda_film(f),
    }
}

const CHIEDI: &str = r#"<button class="btn" data-azione="modifica">Chiedi una modifica</button>"#;

/// In cima a ogni parte: le parti sorelle, a cosa serve quella aperta, cosa ci si può fare.
pub fn testa_fase(spiegazione: &str, azioni: &str) -> String {
    let ora = fase();
    let sorelle = unisci(PARTI.iter().filter(|p| p.1 == scheda_di(&ora)), |(id, _, nome)| {
        format!(r#"<a href="{}" {}><span>{nome}</span></a>"#, rotta(id), attr(*id == ora, r#"aria-current="page""#))
    });
    format!(
        r#"<div class="testa-fase"><div><nav class="segmenti" aria-label="Cosa guardare">{sorelle}</nav>
    <p class="sottotitolo">{spiegazione}</p></div>
    {}</div>"#,
        se(!azioni.is_empty(), format!(r#"<div class="azioni">{azioni}</div>"#))
    )
}

// --- Testi che si cambiano sul posto --------------------------------------------------------------

/// Com'è scritto adesso un testo e come si presenta: per aprirlo e richiuderlo senza ridisegnare la pagina.
#[derive(Clone)]
pub struct Testo {
    pub valore: String,
    pub nome: String,
    /// Lo veste senza toccare quello che si salva.
    pub mostra: fn(&str) -> String,
    /// Lo fa scegliere da un elenco.
    pub scelte: Option<Vec<String>>,
    pub corto: bool,
    pub numero: bool,
}

impl Default for Testo {
    fn default() -> Self {
        Testo { valore: String::new(), nome: String::new(), mostra: |v| v.into(), scelte: None, corto: false, numero: false }
    }
}

#[derive(Clone, PartialEq)]
struct Nuovo {
    cosa: String,
    scena: Option<i64>,
    personaggio: Option<String>,
}

thread_local! {
    static TESTI: RefCell<HashMap<String, Testo>> = RefCell::default();
    /// Quello che si sta scrivendo: sopravvive se la pagina si ridisegna.
    static BOZZE: RefCell<BTreeMap<String, String>> = RefCell::default();
    /// Cosa si sta aggiungendo.
    static NUOVO: RefCell<Option<Nuovo>> = RefCell::default();
}

/// Un testo del film. `nome` completa «Cambia …».
pub fn testo(dove: &str, valore: &str, nome: &str) -> String {
    testo_con(dove, valore, nome, Testo::default())
}

pub fn corto(dove: &str, valore: &str, nome: &str) -> String {
    testo_con(dove, valore, nome, Testo { corto: true, ..Testo::default() })
}

pub fn testo_con(dove: &str, valore: &str, nome: &str, come: Testo) -> String {
    TESTI.with_borrow_mut(|t| t.insert(dove.into(), Testo { valore: valore.into(), nome: nome.into(), ..come }));
    format!(r#"<span class="vivo" data-testo="{}">{}</span>"#, esc(dove), dentro_testo(dove))
}

fn trova_testo(dove: &str) -> Testo {
    TESTI.with_borrow(|t| t.get(dove).cloned()).unwrap_or_default()
}

fn dentro_testo(dove: &str) -> String {
    let (t, dove_) = (trova_testo(dove), esc(dove));
    let nome = esc(&t.nome);
    let Some(bozza) = BOZZE.with_borrow(|b| b.get(dove).cloned()) else {
        if t.valore.is_empty() {
            return format!(r#"<button class="btn btn-testo btn-piccolo scrivi" data-tocca="{dove_}">Scrivi {nome}</button>"#);
        }
        return format!(
            r#"<span class="toccabile" data-tocca="{dove_}">{}</span><button class="matitina" data-tocca="{dove_}" aria-label="Cambia {nome}" title="Cambia {nome}">{}</button>"#,
            esc((t.mostra)(&t.valore)),
            iconcina("scrittura")
        );
    };
    let attributi = format!(r#"data-bozza="{dove_}" aria-label="{}""#, esc(maiuscola(&t.nome)));
    let campo = if let Some(scelte) = &t.scelte {
        let scelte = unisci(scelte, |s| format!(r#"<option value="{0}" {1}>{0}</option>"#, esc(s), attr(*s == bozza, "selected")));
        format!("<select {attributi}>{scelte}</select>")
    } else if t.corto {
        format!(r#"<input {attributi} value="{}" {}>"#, esc(&bozza), attr(t.numero, r#"type="number" min="1" max="60""#))
    } else {
        let righe = bozza.encode_utf16().count().div_ceil(62).clamp(2, 14);
        format!(r#"<textarea {attributi} rows="{righe}">{}</textarea>"#, esc(&bozza))
    };
    format!(
        r#"<span class="ritocco">{campo}<span class="azioni-inq"><button class="btn btn-primario btn-piccolo" data-salva-testo="{dove_}">Salva</button><button class="btn btn-testo btn-piccolo" data-lascia-testo="{dove_}">Lascia com'era</button></span></span>"#
    )
}

fn box_testo(dove: &str) -> Option<HtmlElement> {
    uno(&format!(r#"[data-testo="{}"]"#, sel(dove)))
}

fn riscrivi(dove: &str) -> Option<HtmlElement> {
    let b = box_testo(dove)?;
    b.html(&dentro_testo(dove));
    Some(b)
}

pub fn tocca(dove: &str) {
    if occupato() {
        return avvisa(OCCUPATA);
    }
    BOZZE.with_borrow_mut(|b| {
        b.entry(dove.into()).or_insert_with(|| trova_testo(dove).valore);
    });
    let Some(campo) = riscrivi(dove).and_then(|b| dentro(&b, "[data-bozza]")) else { return };
    campo.fuoco();
    if prop(&campo, "type").as_string().as_deref() != Some("number") {
        let fine = JsValue::from(valore(&campo).encode_utf16().count() as u32);
        chiama(&campo, "setSelectionRange", &[fine.clone(), fine]);
    }
}

pub fn scrivi_bozza(dove: &str, testo: String) {
    BOZZE.with_borrow_mut(|b| b.insert(dove.into(), testo));
}

pub fn lascia(dove: &str) {
    BOZZE.with_borrow_mut(|b| b.remove(dove));
    riscrivi(dove).and_then(|b| dentro(&b, "button")).iter().for_each(Elemento::fuoco_fermo);
}

/// Il film arrivato dal server prende il posto di quello sulla pagina, che resta dov'era.
pub fn ridisegna(arrivato: Value) {
    let y = finestra().scroll_y().unwrap_or(0.0);
    FILM.set(Rc::new(arrivato));
    disegna();
    finestra().scroll_to_with_x_and_y(0.0, y);
    segui_il_suo(); // se sono cambiate le clip, il film si rimonta
}

pub async fn salva(dove: String) {
    let Some(b) = box_testo(&dove) else { return };
    let Some(campo) = dentro(&b, "[data-bozza]") else { return };
    let (valore, prima) = (valore(&campo).trim().to_string(), trova_testo(&dove).valore);
    if valore == prima.trim() {
        return lascia(&dove);
    }
    con_attesa(dentro(&b, "[data-salva-testo]"), async {
        let arrivato = match dove.strip_prefix("materiale:") {
            Some(m) => api("PATCH", &url_film(&format!("/materiali/{}", uri(m))), Some(json!({"nota": valore}))).await?,
            None => api("PUT", &url_film("/testi"), Some(json!({"ritocchi": [{"dove": dove, "valore": valore, "prima": prima}]}))).await?,
        };
        BOZZE.with_borrow_mut(|b| b.remove(&dove));
        ridisegna(arrivato);
        box_testo(&dove).and_then(|b| dentro(&b, "button")).iter().for_each(Elemento::fuoco_fermo);
        Ok(())
    })
    .await;
}

fn cambiata(dove: &str, bozza: &str) -> bool {
    bozza.trim() != trova_testo(dove).valore.trim()
}

pub fn da_salvare() -> bool {
    BOZZE.with_borrow(|b| b.iter().any(|(d, t)| cambiata(d, t)))
}

/// Aggiungere e togliere spostano i testi nell'elenco: prima si chiude quello che si sta scrivendo.
pub fn bozze_chiuse() -> bool {
    BOZZE.with_borrow_mut(|b| b.retain(|d, t| cambiata(d, t)));
    let Some(prima) = BOZZE.with_borrow(|b| b.keys().next().cloned()) else { return true };
    avvisa("Hai un testo ancora aperto: salvalo o lascialo com'era, poi riprova.");
    if let Some(b) = box_testo(&prima) {
        vai_al_centro(&b, web_sys::ScrollLogicalPosition::Center);
    }
    false
}

// --- Aggiungere e togliere -----------------------------------------------------------------------

fn chi_parla() -> Vec<String> {
    let f = film();
    f["bibbia"]["sceneggiatura"].l("personaggi").iter().map(|p| p.s("nome")).chain(["Voce narrante".into()]).collect()
}

/// Il posto dove compare il modulo per aggiungere qualcosa, se è quello aperto.
pub fn posto(cosa: &str, scena: Option<i64>, personaggio: Option<&str>) -> String {
    if !NUOVO.with_borrow(|n| n.as_ref().is_some_and(|n| n.cosa == cosa && n.scena == scena && n.personaggio.as_deref() == personaggio)) {
        return String::new();
    }
    let (conferma, campi) = match cosa {
        "battuta" => (
            "Aggiungi la battuta",
            format!(
                r#"<label class="campo">Chi parla<select name="personaggio">{}</select></label>
    <label class="campo">Battuta<textarea name="battuta" rows="2" required></textarea></label><label class="campo">Tono, se serve<input name="tono"></label>"#,
                unisci(chi_parla(), |n| format!("<option>{}</option>", esc(n)))
            ),
        ),
        "scena" => (
            "Aggiungi la scena",
            r#"<label class="campo">Luogo<input name="luogo" required></label><label class="campo">Momento<input name="momento" placeholder="Per esempio: notte"></label>
    <label class="campo">Cosa succede<textarea name="cosa_succede" rows="3" required></textarea></label>"#
                .into(),
        ),
        "inquadratura" => ("Aggiungi l'inquadratura", r#"<label class="campo">Cosa si vede<textarea name="azione" rows="3" required></textarea></label>"#.into()),
        "personaggio" => ("Aggiungi il personaggio", r#"<label class="campo">Nome<input name="nome" maxlength="60" required></label>"#.into()),
        _ => ("Aggiungi il costume", r#"<label class="campo">Com'è vestito, in inglese<textarea name="costume_en" rows="3" required></textarea></label>"#.into()),
    };
    format!(
        r#"<form class="modulo-nuovo" id="modulo-nuovo">{campi}
  <div class="azioni-inq"><button class="btn btn-primario btn-piccolo">{conferma}</button><button type="button" class="btn btn-testo btn-piccolo" data-lascia-nuovo>Annulla</button></div></form>"#
    )
}

/// Il modulo per un'inquadratura nuova, se è aperto, qualunque sia la scena.
pub fn posto_inquadratura() -> String {
    let scena = NUOVO.with_borrow(|n| n.as_ref().and_then(|n| n.scena));
    posto("inquadratura", scena, None)
}

pub fn mostra_nuovo(cosa: String, scena: Option<i64>, personaggio: Option<String>) {
    if !bozze_chiuse() {
        return;
    }
    NUOVO.set(Some(Nuovo { cosa, scena, personaggio }));
    ridisegna((*film()).clone());
    uno("#modulo-nuovo :is(input, textarea, select)").iter().for_each(Elemento::fuoco);
    if let Some(m) = uno("#modulo-nuovo") {
        vai_al_centro(&m, web_sys::ScrollLogicalPosition::Nearest);
    }
}

pub fn lascia_nuovo() {
    NUOVO.take();
    ridisegna((*film()).clone());
}

pub async fn aggiungi(modulo: HtmlElement) {
    let Some(n) = NUOVO.with_borrow(Option::clone) else { return };
    let numeri = |f: &Value| f["bibbia"]["regia"].l("inquadrature").iter().map(|i| i.i("numero")).collect::<Vec<_>>();
    let erano = numeri(&film());
    con_attesa(dentro(&modulo, "button"), async {
        let mut dati = serde_json::Map::new();
        if let Some(s) = n.scena {
            dati.insert("scena".into(), s.into());
        }
        if let Some(p) = n.personaggio {
            dati.insert("personaggio".into(), p.into());
        }
        dati.extend(dati_modulo(&modulo));
        let arrivato = manda(&url_film("/parti"), json!({"cosa": n.cosa, "dati": dati})).await?;
        NUOVO.take();
        if n.cosa == "inquadratura"
            && let Some(nata) = numeri(&arrivato).into_iter().find(|x| !erano.contains(x))
        {
            banco::apri_nuova(nata);
        }
        ridisegna(arrivato);
        Ok(())
    })
    .await;
}

pub async fn togli_parte(cosa: String, quale: Value) -> R<()> {
    if !bozze_chiuse() {
        return Ok(());
    }
    let nome = parola(&quale);
    let (titolo, testo) = match cosa.as_str() {
        "battuta" => ("Togliere questa battuta?".into(), "Sparisce dal copione e dall'inquadratura che la dice.".into()),
        "scena" => {
            let f = film();
            let sue = f["bibbia"]["regia"].l("inquadrature").iter().filter(|i| i.s("scena") == nome).count();
            let testo = match sue {
                0 => "Le altre scene si rinumerano.".into(),
                1 => "Con lei esce dal film anche la sua inquadratura.".into(),
                n => format!("Con lei escono dal film anche le sue {n} inquadrature."),
            };
            (format!("Togliere la scena {nome}?"), testo)
        }
        "personaggio" => (format!("Togliere {nome} dal cast?"), "Spariscono la scheda, i costumi e la voce. Le sue foto restano nei Materiali.".into()),
        "costume" => ("Togliere questo costume?".into(), "I prompt lo descrivono finché non li aggiorni.".into()),
        _ => (format!("Togliere l'inquadratura {nome}?"), "Tavola e clip escono dal film. Se annulli tornano anche loro.".to_string()),
    };
    if conferma(&titolo, &format!("{testo} Puoi annullare subito dopo."), "Togli", true).await {
        let arrivato = manda(&url_film("/parti/togli"), json!({"cosa": cosa, "quale": quale})).await?;
        file_cambiati();
        ridisegna(arrivato);
    }
    Ok(())
}

/// Dopo un ritocco: cosa resta indietro, chi può riportarlo nel film e come tornare a prima.
fn barra_ritocchi(b: &Value) -> String {
    let (indietro, m) = (b.l("da_riportare"), &b["ultima_modifica"]);
    let fresca = m.v("a_mano") && adesso() / 1000.0 - m.n("quando") < 3600.0;
    if indietro.is_empty() && !fresca {
        return String::new();
    }
    let cose: Vec<String> = indietro.iter().map(|r| minuscola(&r.s("cosa"))).collect();
    let elenco = if cose.len() > 4 { format!("{} e altre {} cose", cose[..3].join(", "), cose.len() - 3) } else { cose.join(", ") };
    let dice = if indietro.is_empty() { format!("<strong>Salvato:</strong> {}.", esc(minuscola(&m.s("richiesta")))) } else { format!("<strong>Da riportare nelle inquadrature:</strong> {}.", esc(elenco)) };
    let riporta = if indietro.is_empty() {
        ""
    } else if conf().v("cervello") {
        r#"<button class="btn btn-piccolo" data-azione="riporta">Riporta nel film</button>"#
    } else {
        r##"<a class="btn btn-piccolo" href="#/modelli/scrittura">Scegli chi scrive per riportarli</a>"##
    };
    format!(
        r#"<section class="ritocchi" aria-live="polite">
    <p>{dice}</p>
    <div class="azioni-inq">{}
      {riporta}</div>
  </section>"#,
        se(fresca, r#"<button class="btn btn-testo btn-piccolo" data-azione="annulla-modifica">Annulla l'ultimo ritocco</button>"#)
    )
}

pub async fn riporta() {
    let testo = "La troupe aggiorna regia e prompt dove serve, usando il modello di scrittura. Tavole e clip non si rifanno da sole: quelle col prompt cambiato restano segnate.";
    if bozze_chiuse() && conferma("Riportare i tuoi ritocchi nel film?", testo, "Riporta", false).await {
        avvia("/riporta", json!({}));
    }
}

// --- Copione ---------------------------------------------------------------------------------------

/// Cosa ha fatto l'ultima modifica della troupe, con il bottone per annullarla.
fn riquadro_modifica(b: &Value) -> String {
    let m = &b["ultima_modifica"];
    if m.is_null() || m.v("a_mano") {
        return String::new();
    }
    let ora = data(&(m.n("quando") * 1000.0).into(), "toLocaleString", r#"{"day":"numeric","month":"short","hour":"2-digit","minute":"2-digit"}"#);
    let (copione, cambiati) = (m.v("copione_cambiato"), m.l("cambiati"));
    let cosa = if copione {
        let parti = match m.l("scene").len() + m.l("battute").len() {
            0 => "non ci sono righe nuove",
            1 => "è evidenziata la parte cambiata",
            _ => "sono evidenziate le parti cambiate",
        };
        let tolte = match m.i("battute_tolte") {
            0 => String::new(),
            1 => " (tolta una battuta)".into(),
            n => format!(" (tolte {n} battute)"),
        };
        format!("Nel copione {parti}{tolte}.")
    } else if cambiati.is_empty() {
        "Nessuno ha cambiato niente: prova a dirlo in un altro modo o scegli tu l'agente.".into()
    } else {
        "Il copione è rimasto uguale: la modifica ha toccato solo il lavoro che viene dopo.".into()
    };
    format!(
        r#"<section class="ultima-modifica {}" aria-live="polite">
    <div>
      <p><strong>Ultima modifica</strong>, {}, fatta da {}</p>
      <p class="richiesta">«{}»</p>
      <p class="aiuto">{}{}</p>
    </div>
    <button class="btn btn-piccolo" data-azione="annulla-modifica">Annulla la modifica</button>
  </section>"#,
        if copione { "" } else { "invariata" },
        esc(ora),
        esc(m.s("affidata_a")),
        esc(m.s("richiesta")),
        esc(cosa),
        se(!cambiati.is_empty(), format!(" Hanno cambiato qualcosa: {}.", esc(parole(cambiati, ", "))))
    )
}

fn vista_copione(f: &Value) -> String {
    let b = &f["bibbia"];
    let (m, battute, scene) = (&b["ultima_modifica"], b["dialoghi"].l("battute"), b["sceneggiatura"].l("scene"));
    let rev = |si: bool| if si { "rev" } else { "" };
    // le righe della segretaria di edizione: ogni inquadratura scende lungo la scena che copre
    let riga = |i: &Value| {
        let n = i.i("numero");
        let c = catena(f, n);
        let parola = match c.clip.stato {
            "fatta" => "clip pronta",
            "vecchia" => "clip da rigirare",
            _ => "clip da girare",
        };
        format!(
            r#"<a class="riga-copione {}" style="{}" href="{}" data-vai-inq="{n}" aria-label="Inquadratura {n}, {parola}" title="Inquadratura {n}, {parola}">
      <b>{n}</b>{}<i></i></a>"#,
            c.clip.stato,
            matita(n),
            rotta("film"),
            c.tavola.file.map(|t| format!(r#"<img src="{}" alt="" loading="lazy">"#, media(&t))).unwrap_or_default()
        )
    };
    let scena = |(k, s): (usize, &Value)| {
        let (n, qui) = (s.s("numero"), Some(s.i("numero")));
        let sue = unisci(battute.iter().enumerate().filter(|(_, d)| d["scena"] == s["numero"]), |(n, d)| {
            let chi = d.s("personaggio");
            let tono = se(
                d.v("tono"),
                format!(
                    r#"<p class="tono">{}</p>"#,
                    testo_con(&format!("dialoghi.battute.{n}.tono"), &d.s("tono"), "il tono", Testo { mostra: |v| format!("({v})"), corto: true, ..Testo::default() })
                ),
            );
            format!(
                r#"
        <div class="battuta {}">
          <p class="personaggio">{}
            <button class="matitina via" data-togli-parte="battuta" data-quale="{n}" aria-label="Togli la battuta di {}" title="Togli la battuta">{}</button></p>
          {tono}
          <p>{}</p>
        </div>"#,
                rev(m.l("battute").contains(&n.into())),
                testo_con(&format!("dialoghi.battute.{n}.personaggio"), &chi, "chi parla", Testo { scelte: Some(chi_parla()), ..Testo::default() }),
                esc(&chi),
                iconcina("cestino"),
                testo(&format!("dialoghi.battute.{n}.battuta"), &d.s("battuta"), "la battuta")
            )
        });
        let piu = iconcina("piu");
        format!(
            r#"<section class="scena">
      <div class="testo-scena">
      <p class="intestazione">{n}. {luogo}, {momento}</p>
      <p class="azione {rev}">{succede}</p>
      {sue}
      {nuova_battuta}{nuova_inquadratura}
      <details class="menu cambia-scena"><summary class="btn btn-testo btn-piccolo">Aggiungi o togli</summary><div class="tendina">
        <button data-nuovo="battuta" data-in-scena="{n}">{piu} Una battuta</button>
        <button data-nuovo="inquadratura" data-in-scena="{n}">{piu} Un'inquadratura</button>
        <button data-nuovo="scena" data-in-scena="{n}">{piu} Una scena dopo questa</button>
        {togli}
      </div></details>
      {nuova_scena}
      </div>
      <div class="righe">{righe}</div>
    </section>"#,
            luogo = corto(&format!("sceneggiatura.scene.{k}.luogo"), &s.s("luogo"), "il luogo"),
            momento = corto(&format!("sceneggiatura.scene.{k}.momento"), &s.s("momento"), "il momento"),
            rev = rev(m.l("scene").contains(&s["numero"])),
            succede = testo(&format!("sceneggiatura.scene.{k}.cosa_succede"), &s.s("cosa_succede"), "cosa succede"),
            nuova_battuta = posto("battuta", qui, None),
            nuova_inquadratura = posto("inquadratura", qui, None),
            togli = se(scene.len() > 1, format!(r#"<button class="pericolo" data-togli-parte="scena" data-quale="{n}">{} Togli questa scena</button>"#, iconcina("cestino"))),
            nuova_scena = posto("scena", qui, None),
            righe = unisci(b["regia"].l("inquadrature").iter().filter(|i| i["scena"] == s["numero"]), riga),
        )
    };
    format!(
        r#"<article class="copione">
    <header><p class="titolo-copione">{}</p>
    <p class="sotto-copione">{}</p></header>
    {}
  </article>"#,
        corto("brief.titolo", &b["brief"].s("titolo"), "il titolo"),
        testo("brief.logline", &b["brief"].s("logline"), "la frase che riassume il film"),
        unisci(scene.iter().enumerate(), scena)
    )
}

// --- Cast e look -------------------------------------------------------------------------------------

fn vista_cast(f: &Value) -> String {
    let b = &f["bibbia"];
    let (schede, costumi) = (b["casting"].l("personaggi"), b["art_department"].l("costumi"));
    let personaggio = |(k, p): (usize, &Value)| {
        let (nome, suo) = (p.s("nome"), format!("sceneggiatura.personaggi.{k}"));
        let nome_ = esc(&nome);
        let scheda = schede.iter().position(|s| s["nome"] == p["nome"]).map(|n| {
            let s = &schede[n];
            format!(
                r#"<dt>Recitazione</dt><dd>{}</dd>
        <dt>Aspetto</dt><dd class="en" lang="en">{}</dd>"#,
                testo(&format!("casting.personaggi.{n}.recitazione"), &s.s("recitazione"), "la recitazione"),
                testo(&format!("casting.personaggi.{n}.scheda_visiva_en"), &s.s("scheda_visiva_en"), "l'aspetto")
            )
        });
        let suoi = unisci(costumi.iter().enumerate().filter(|(_, c)| c["personaggio"] == p["nome"]), |(m, c)| {
            let scene = c.s("scene");
            format!(
                r#"<dt>Costume{}
          <button class="matitina via" data-togli-parte="costume" data-quale="{m}" aria-label="Togli questo costume di {nome_}" title="Togli il costume">{}</button></dt><dd class="en" lang="en">{}</dd>"#,
                se(scene.contains(|c: char| c.is_ascii_digit()), format!(", scene {}", esc(&scene))),
                iconcina("cestino"),
                testo(&format!("art_department.costumi.{m}.costume_en"), &c.s("costume_en"), "il costume")
            )
        });
        format!(
            r#"
    <article class="scheda-testo">
      <header><h4>{}</h4><p>{}</p>
        {}</header>
      {}
      <dl>
        <dt>Carattere</dt><dd>{}</dd>
        {}
        {suoi}
      </dl>
      {}
      <div class="azioni-inq fondo-scheda"><button class="btn btn-testo btn-piccolo" data-nuovo="costume" data-di="{nome_}">Aggiungi un costume</button>
        <button class="btn btn-testo btn-piccolo" data-togli-parte="personaggio" data-quale="{nome_}">Togli dal cast</button></div>
    </article>"#,
            corto(&format!("{suo}.nome"), &nome, "il nome"),
            testo(&format!("{suo}.ruolo"), &p.s("ruolo"), "il ruolo"),
            scelta_voce(b, &nome),
            foto_di(f, &nome),
            testo(&format!("{suo}.carattere"), &p.s("carattere"), "il carattere"),
            scheda.unwrap_or_default(),
            posto("costume", None, Some(&nome))
        )
    };
    let narra = b["regia"].l("inquadrature").iter().any(|i| i.v("battuta") && !i.s("battuta").chars().take(40).any(|c| c == ':'));
    let aggiungendo = NUOVO.with_borrow(|n| n.as_ref().is_some_and(|n| n.cosa == "personaggio"));
    format!(
        r#"<section class="blocco"><h3 class="titoletto">Personaggi</h3>{}
    {}
    {}
    {}</section>"#,
        unisci(b["sceneggiatura"].l("personaggi").iter().enumerate(), personaggio),
        se(
            narra,
            format!(r#"<article class="scheda-testo"><header><h4>Voce narrante</h4><p>Dice le battute senza un personaggio</p>{}</header></article>"#, scelta_voce(b, "Voce narrante"))
        ),
        posto("personaggio", None, None),
        se(!aggiungendo, format!(r#"<button class="btn spazio-sopra" data-nuovo="personaggio">{} Aggiungi un personaggio</button>"#, iconcina("piu")))
    )
}

/// Le foto di un personaggio: quante se ne vuole, viso e figura intera, da più lati.
fn foto_di(f: &Value, nome: &str) -> String {
    let nome_ = esc(nome);
    let sue: Vec<&Value> = f.l("materiali").iter().filter(|m| contiene(m.l("personaggi"), nome)).collect();
    let foto = unisci(sue.iter().enumerate(), |(n, m)| {
        let (n, file) = (n + 1, esc(m.s("file")));
        let vista = if m.v("anteprima") {
            format!(r#"<a href="{0}" target="_blank" rel="noopener"><img src="{0}" alt="{nome_}, foto {n}" loading="lazy"></a>"#, media(&m.s("anteprima")))
        } else {
            format!(r#"<span class="aiuto">{file}</span>"#)
        };
        format!(
            r#"<figure>{vista}
      <button class="btn-icona" data-elimina-materiale="{file}" aria-label="Togli la foto {n} di {nome_}">{}</button></figure>"#,
            iconcina("chiudi")
        )
    });
    format!(
        r#"<div class="foto-cast" data-zona="foto:{nome_}">
    {foto}
    <label class="aggiungi-foto">{}<span>{}</span><input type="file" class="nascosto" multiple accept="image/*,.heic" data-foto-di="{nome_}" aria-label="Aggiungi foto di {nome_}"></label>
    {}
  </div>"#,
        icona("piu"),
        if sue.is_empty() { "Aggiungi foto" } else { "Altre foto" },
        se(sue.is_empty(), r#"<p class="aiuto">Viso e figura intera, anche da più lati. Se il modello sa guardare le foto, tavole e clip le copiano.</p>"#)
    )
}

fn vista_look(f: &Value) -> String {
    let b = &f["bibbia"];
    let foto = &b["fotografia"];
    let riga = |nome: &str, dove: &str, valore: String| format!("<dt>{nome}</dt><dd >{}</dd>", testo(dove, &valore, &minuscola(nome)));
    let ambienti = unisci(b["art_department"].l("ambienti").iter().enumerate(), |(n, a)| {
        format!(r#"<dt>Scena {}</dt><dd class="en" lang="en">{}</dd>"#, esc(a.s("scena")), testo(&format!("art_department.ambienti.{n}.ambiente_en"), &a.s("ambiente_en"), "l'ambiente"))
    });
    format!(
        r#"
    <section class="blocco"><h3 class="titoletto">Look</h3>
      <div class="scheda-testo"><dl>{}{}{}
        {}{}</dl></div>
    </section>
    <section class="blocco"><h3 class="titoletto">Ambienti</h3>
      <div class="scheda-testo"><dl>{ambienti}</dl></div>
    </section>"#,
        riga("Stile", "fotografia.stile_generale", foto.s("stile_generale")),
        riga("Palette", "fotografia.palette", foto.s("palette")),
        riga("Pellicola", "fotografia.pellicola_o_look", foto.s("pellicola_o_look")),
        riga("Color grading", "fotografia.color_grading", foto.s("color_grading")),
        riga("Luci", "luci.schema_generale", b["luci"].s("schema_generale"))
    )
}

// --- Le voci --------------------------------------------------------------------------------------------

thread_local! {
    /// Arrivano dal motore una volta sola; finché non ci sono, i menu dicono che le stanno caricando.
    static VOCI: RefCell<Option<Vec<Value>>> = RefCell::default();
    static VOCI_CHIESTE: Cell<bool> = const { Cell::new(false) };
}

pub fn scorda_voci() {
    VOCI.take();
    VOCI_CHIESTE.set(false);
}

fn scelta_voce(b: &Value, nome: &str) -> String {
    let nome_ = esc(nome);
    se(
        conf()["audio"].v("voci"),
        format!(
            r#"<div class="voce-cast"><label class="campo">Voce
    <select data-voce="{nome_}">{}</select></label>
    <button class="btn btn-piccolo suono" data-azione="assaggia" data-chi="{nome_}">{} <span>Ascolta</span></button></div>"#,
            if conf()["audio"].v("voci") { opzioni_voce(&b["voci"].s(nome)) } else { String::new() },
            iconcina("audio")
        ),
    )
}

fn opzioni_voce(scelta: &str) -> String {
    let Some(voci) = VOCI.with_borrow(Option::clone) else {
        if !VOCI_CHIESTE.replace(true) {
            intanto(carica_voci());
        }
        return r#"<option value="">Carico le voci…</option>"#.into();
    };
    format!(r#"<option value="" {}>La sceglie la troupe</option>"#, attr(scelta.is_empty(), "selected"))
        + &unisci(&voci, |v| format!(r#"<option value="{}" {}>{}</option>"#, esc(v.s("id")), attr(v["id"] == scelta, "selected"), esc(v.s("nome"))))
}

async fn carica_voci() {
    match prendi("/api/voci").await {
        Ok(r) => {
            VOCI.set(Some(r.l("voci").to_vec()));
            let f = film();
            for el in tutti("select[data-voce]") {
                el.html(&opzioni_voce(&f["bibbia"]["voci"].s(&el.dato("voce").unwrap_or_default())));
            }
        }
        Err(e) => {
            VOCI_CHIESTE.set(false);
            avvisa(&e);
        }
    }
}

pub async fn cambia_voce(personaggio: String, voce: String) -> R<()> {
    let arrivato = api("PUT", &url_film("/voci"), Some(json!({"personaggio": personaggio, "voce": voce}))).await?;
    let mut f = (*film()).clone();
    if let (Some(f), Value::Object(nuovo)) = (f.as_object_mut(), arrivato) {
        f.extend(nuovo);
    }
    FILM.set(Rc::new(f));
    informa(&format!("Voce di {personaggio} salvata. Rifai i suoni in Inquadrature per averla nel film."));
    Ok(())
}

pub async fn assaggia(b: HtmlElement) {
    let chi = b.dato("chi").unwrap_or_default();
    let voce = valore_di(&format!(r#"select[data-voce="{}"]"#, sel(&chi)));
    if voce.is_empty() {
        return avvisa("Scegli prima una voce dall'elenco.");
    }
    if b.dato("per").as_deref() != Some(&voce) {
        con_attesa(Some(b.clone()), async {
            let r = manda(&url_film("/voci/assaggio"), json!({"personaggio": chi, "voce": voce})).await?;
            b.a_attr("data-ascolta", &r.s("url"));
            b.a_attr("data-per", &voce);
            Ok(())
        })
        .await;
        if b.dato("per").as_deref() != Some(&voce) {
            return;
        }
    }
    banco::ascolta(&b);
}

// --- Materiali e note ---------------------------------------------------------------------------------

fn vista_materiali(f: &Value) -> String {
    let (c, materiali) = (conf(), f.l("materiali"));
    let schede = unisci(materiali, |m| {
        let (uso, file, anteprima) = (m.s("uso"), m.s("file"), m.v("anteprima"));
        let nome_uso = o(c["usi_materiale"].s(&uso), uso.as_str());
        let usi: Vec<String> = [nome_uso, m.s("personaggio")].into_iter().filter(|x| !x.is_empty()).collect();
        let (file_, segno) = (esc(&file), icona_uso(&uso));
        format!(
            r#"
      <article class="scheda-materiale">
        <div class="anteprima" {}>{}</div>
        <div class="corpo">
          <div class="riga"><span class="uso">{} {}</span>
            <button class="btn-icona" data-elimina-materiale="{file_}" aria-label="Togli {file_}">{}</button></div>
          <p>{}</p>
          {}
        </div>
      </article>"#,
            se(anteprima, format!(r#"style="background-image:url('{}')""#, media(&m.s("anteprima")))),
            se(!anteprima, icona(segno)),
            iconcina(segno),
            esc(usi.join(", ")),
            iconcina("cestino"),
            testo(&format!("materiale:{file}"), &m.s("nota"), "una nota per la troupe"),
            se(m["tipo"] == "altro", format!(r#"<p class="qc bocciata">{} Formato non leggibile dagli agenti</p>"#, iconcina("avviso")))
        )
    });
    format!(
        r#"
    {}
    {}
    {}
    <section class="blocco"><h3 class="titoletto">Aggiungi materiali</h3>
      {}
      <div class="spazio-sopra"><button class="btn btn-primario" id="carica-materiali" data-azione="carica-materiali" {}>Aggiungi al film</button></div>
    </section>"#,
        testa_fase("Foto, moodboard, prodotto e documenti che la troupe usa come riferimento.", ""),
        se(
            DA_APPLICARE.get() && !f.c_e("da_completare"),
            r#"<section class="prossimo"><p class="testo"><strong>Materiali nuovi aggiunti.</strong> La troupe non li ha ancora usati.</p>
      <div class="azioni"><button class="btn btn-primario" data-azione="applica-materiali">Fai rifare il lavoro con i nuovi materiali</button></div></section>"#
        ),
        if materiali.is_empty() { r#"<p class="vuoto spazio-sotto">Questo film non ha ancora materiali.</p>"#.into() } else { format!(r#"<div class="griglia-materiali">{schede}</div>"#) },
        materiali::zona("film"),
        attr(IN_ARRIVO.with_borrow(Vec::is_empty), "hidden")
    )
}

fn vista_note(f: &Value) -> String {
    let b = &f["bibbia"];
    let elenco = |note: Vec<String>| if note.is_empty() { r#"<p class="vuoto">Nessuna nota.</p>"#.into() } else { format!(r#"<ul class="note">{}</ul>"#, unisci(note, |n| format!("<li>{}</li>", esc(n)))) };
    let note = |v: &Value| elenco(v.l("note").iter().map(parola).collect());
    let controlli = |cosa: &str, v: &[Value]| {
        elenco(
            v.iter()
                .map(|r| {
                    let esito = if r.v("ok") { "approvata".into() } else { format!("bocciata. {}", parole(r.l("problemi"), "; ")) };
                    format!("{cosa} {}, tentativo {}: {esito}", r.s("inquadratura"), r.s("tentativo"))
                })
                .collect(),
        )
    };
    let nome = |k: &str| {
        match k {
            "tipo_video" => "Tipo di video",
            "durata_secondi" => "Durata (s)",
            "formato" => "Formato",
            "piattaforma" => "Piattaforma",
            "parlato" => "Parole",
            "lingua_dialoghi" => "Lingua",
            "lingua_testi" => "Lingua dei testi",
            "stile" => "Stile",
            "tono" => "Tono",
            "note" => "Note",
            altro => altro,
        }
        .to_string()
    };
    let scelte: Vec<String> = b["impostazioni"].as_object().into_iter().flatten().map(|(k, v)| format!("{}: {}", nome(k), parola(v))).collect();
    format!(
        r#"
    {}
    <section class="blocco"><h3 class="titoletto">Script doctor</h3>{}</section>
    <section class="blocco"><h3 class="titoletto">Continuity</h3>{}</section>
    <section class="blocco"><h3 class="titoletto">Controllo delle tavole</h3>
      {}</section>
    <section class="blocco"><h3 class="titoletto">Controllo qualità</h3>
      {}</section>
    <section class="blocco"><h3 class="titoletto">La tua idea</h3><ul class="note"><li>{}</li></ul></section>
    {}"#,
        testa_fase("Cosa hanno corretto i revisori e cosa avevi chiesto tu.", ""),
        note(&b["script_doctor"]),
        note(&b["continuity"]),
        controlli("Tavola", f.l("controllo_tavole")),
        controlli("Inquadratura", f.l("controllo_qualita")),
        esc(b.s("idea")),
        if scelte.is_empty() { String::new() } else { format!(r#"<section class="blocco"><h3 class="titoletto">Le tue scelte</h3>{}</section>"#, elenco(scelte)) }
    )
}

// --- Azioni sul film ---------------------------------------------------------------------------------

pub fn chiedi_modifica() {
    if let Some(n) = uno("#modifica-nota") {
        metti_prop(&n, "value", "");
    }
    if let Some(r) = uno(r#"input[name="modifica-agente"][value="-1"]"#) {
        metti_prop(&r, "checked", true);
    }
    if let Some(d) = dialogo("#dialogo-modifica") {
        let _ = d.show_modal();
    }
}

pub fn manda_modifica() {
    let agente: i64 = uno(r#"input[name="modifica-agente"]:checked"#).and_then(|r| valore(&r).parse().ok()).unwrap_or(-1);
    avvia("/modifica", json!({"agente": agente, "nota": valore_di("#modifica-nota")}));
}

pub async fn annulla_modifica() -> R<()> {
    let a_mano = film()["bibbia"]["ultima_modifica"].v("a_mano");
    let testo = "Il film torna com'era prima: copione, cast, regia e prompt. Tavole e clip già fatte restano.";
    if !bozze_chiuse() || (!a_mano && !conferma("Annullare l'ultima modifica?", testo, "Annulla la modifica", false).await) {
        return Ok(());
    }
    let arrivato = api("POST", &url_film("/annulla"), None).await?;
    file_cambiati();
    ridisegna(arrivato);
    informa(if a_mano { "Ritocco annullato." } else { "Modifica annullata: il film è tornato com'era." });
    Ok(())
}

pub async fn rinomina() -> R<()> {
    let ora = film()["bibbia"]["brief"].s("titolo");
    let titolo = chiedi(Domanda { titolo: "Rinomina il film", campo: Some(&ora), conferma: "Rinomina", ..Domanda::default() }).await;
    if let Some(titolo) = titolo.filter(|t| !t.is_empty()) {
        api("PATCH", &url_film(""), Some(json!({"titolo": titolo}))).await?;
        mostra(&film().s("id"), &fase()).await;
    }
    Ok(())
}

pub async fn duplica() -> R<()> {
    let copia = api("POST", &url_film("/duplica"), None).await?;
    informa("Copia creata: puoi cambiarla senza toccare l'originale.");
    vai(&format!("#/film/{}/{}", uri(&copia.s("id")), fase()));
    Ok(())
}

pub async fn elimina() -> R<()> {
    let titolo = film()["bibbia"]["brief"].s("titolo");
    let testo = "Il film sparisce dall'elenco e finisce nel cestino (cartella output/.cestino), da dove puoi ancora recuperarlo a mano.";
    if conferma(&format!("Eliminare «{titolo}»?"), testo, "Elimina", true).await {
        api("DELETE", &url_film(""), None).await?;
        informa(&format!("«{titolo}» spostato nel cestino."));
        FILM.take();
        vai("#/");
    }
    Ok(())
}

pub fn stampa() {
    if fase() != "copione" {
        FASE.set("copione".into());
        segna_percorso(&rotta("copione"));
    }
    disegna();
    dopo(100, || drop(chiama(&finestra(), "print", &[])));
}

/// Il film arrivato dal server, senza tornare dov'era la pagina.
pub fn sostituisci(arrivato: Value) {
    FILM.set(Rc::new(arrivato));
    disegna();
}

pub async fn carica_materiali(b: HtmlElement) {
    con_attesa(Some(b), async {
        let materiali: Vec<Value> = IN_ARRIVO.with_borrow(|l| l.iter().map(|m| m.per_server()).collect());
        let arrivato = manda(&url_film("/materiali"), json!({"materiali": materiali})).await?;
        IN_ARRIVO.take();
        DA_APPLICARE.set(true);
        sostituisci(arrivato);
        Ok(())
    })
    .await;
}

pub async fn togli_materiale(nome: String) -> R<()> {
    let testo = "Il file viene cancellato dal film e la troupe non lo userà più nelle prossime modifiche.";
    if conferma("Togliere questo materiale?", testo, "Togli", true).await {
        ridisegna(api("DELETE", &url_film(&format!("/materiali/{}", uri(&nome))), None).await?);
    }
    Ok(())
}

/// Un file messo al posto di una tavola, una clip, una voce o della musica. `dove` è «clip:3».
pub async fn carica_file(file: File, dove: String) -> R<()> {
    let (tipo, numero) = dove.split_once(':').unwrap_or((&dove, "0"));
    if file.size() > 300.0 * 1024.0 * 1024.0 {
        return Err("Il file è troppo grande (massimo 300 MB).".into());
    }
    informa(&format!("Carico {}…", file.name()));
    let arrivato = manda(&url_film(&format!("/carica/{tipo}/{numero}")), json!({"nome": file.name(), "dati": leggi_file(&file, false).await?})).await?;
    file_cambiati();
    sostituisci(arrivato);
    let cosa = match tipo {
        "tavola" => "Tavola",
        "fine" => "Vignetta di fine",
        "clip" => "Clip",
        _ => "Voce",
    };
    informa(&if tipo == "musica" { "Musica caricata.".into() } else { format!("{cosa} dell'inquadratura {numero} caricata.") });
    Ok(())
}
