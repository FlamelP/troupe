//! Il banco di montaggio: uno schermo, la striscia delle inquadrature, quella aperta. E lo storyboard, la musica, le uscite.

use std::cell::{Cell, RefCell};

use web_sys::{HtmlAudioElement, HtmlMediaElement};

use crate::base::*;
use crate::casa::{corrente, vai};
use crate::film::{Testo, matita, posto_inquadratura, ridisegna, sostituisci, testa_fase, testo, testo_con};
use crate::lavori::{avvia_con, blocca};
use crate::stato::*;

thread_local! {
    /// L'inquadratura scelta sul banco.
    static APERTA: Cell<i64> = const { Cell::new(0) };
    /// Il prompt e le note di regia di quella inquadratura.
    static DETTAGLI: Cell<bool> = const { Cell::new(false) };
    /// Cosa c'è sullo schermo: «tavola», «fine», «clip» o il nome di un montato. Vuoto: decide Troupe.
    static SCENA: RefCell<String> = RefCell::default();
}

pub fn ricomincia() {
    APERTA.set(0);
    DETTAGLI.set(false);
    SCENA.take();
}

pub fn in_scena_adesso(che: &str) {
    SCENA.set(che.into());
}

/// Il link porta al banco, con questa aperta.
pub fn scegli(numero: i64, che: &str) {
    APERTA.set(numero);
    in_scena_adesso(che);
}

pub fn apri_nuova(numero: i64) {
    scegli(numero, "");
    DETTAGLI.set(true);
    file_cambiati();
}

pub fn aperta() -> i64 {
    APERTA.get()
}

// --- I file di un'inquadratura ------------------------------------------------------------------------

/// Un anello: il file, se c'è, e il suo stato: fatta, vecchia (il prompt è cambiato dopo) o manca.
pub struct Anello {
    pub file: Option<String>,
    pub stato: &'static str,
}

impl Anello {
    pub fn fatta(&self) -> bool {
        self.stato == "fatta"
    }
}

pub struct Catena {
    pub tavola: Anello,
    pub fine: Anello,
    pub clip: Anello,
    suono: Option<String>,
    voce: Option<String>,
    registrata: Option<String>,
    audio: &'static str,
}

impl Catena {
    fn anello(&self, tipo: &str) -> Option<&Anello> {
        match tipo {
            "tavola" => Some(&self.tavola),
            "fine" => Some(&self.fine),
            "clip" => Some(&self.clip),
            _ => None,
        }
    }
}

pub fn catena(f: &Value, numero: i64) -> Catena {
    let c = |inizio: &str, est: &str| Some(format!("{inizio}_{numero:02}.{est}")).filter(|n| contiene(f.l("file"), n));
    let stato = |nome: Option<&String>| match nome {
        None => "manca",
        Some(n) if contiene(f.l("superati"), n) => "vecchia",
        _ => "fatta",
    };
    let anello = |file: Option<String>| Anello { stato: stato(file.as_ref()), file };
    let (suono, voce, registrata) = (c("suono", "mp3"), c("voce", "mp3"), c("registrata", "mp3"));
    Catena {
        tavola: anello(c("storyboard", "jpg")),
        fine: anello(c("fine", "jpg")),
        clip: anello(c("clip", "mp4")),
        audio: stato(registrata.as_ref().or(voce.as_ref()).or(suono.as_ref())),
        suono,
        voce,
        registrata,
    }
}

fn verticale() -> &'static str {
    if ["9:16", "4:5"].contains(&film()["bibbia"]["brief"].s("formato").as_str()) { "verticale" } else { "" }
}

/// Si guarda e si scarica anche se è di prima delle ultime modifiche.
pub fn montato() -> bool {
    contiene(film().l("file"), "film.mp4")
}

/// La durata vera è la somma delle inquadrature: il regista può allungarle per far stare le battute.
pub fn durata_film() -> f64 {
    film()["bibbia"]["prompt"].l("inquadrature").iter().map(|i| i.n("durata_secondi")).sum()
}

/// Le inquadrature che non hanno ancora una clip (o una tavola), oppure ne hanno una fatta col prompt vecchio.
pub fn numeri_senza(cosa: &str) -> Vec<i64> {
    let f = film();
    let manca = |n: &i64| {
        let c = catena(&f, *n);
        if cosa == "clip" { !c.clip.fatta() } else { !c.tavola.fatta() || !c.fine.fatta() }
    };
    f["bibbia"]["prompt"].l("inquadrature").iter().map(|i| i.i("numero")).filter(manca).collect()
}

pub fn tutti_i_numeri() -> Vec<i64> {
    film()["bibbia"]["prompt"].l("inquadrature").iter().map(|i| i.i("numero")).collect()
}

/// Ogni inquadratura col secondo in cui comincia nel film: numero, inizio, durata.
fn tempi() -> Vec<(i64, f64, f64)> {
    let (f, mut inizio) = (film(), 0.0);
    f["bibbia"]["prompt"]
        .l("inquadrature")
        .iter()
        .map(|i| {
            let (da, dura) = (inizio, Some(i.n("durata_secondi")).filter(|d| *d > 0.0).unwrap_or(1.0));
            inizio += dura;
            (i.i("numero"), da, dura)
        })
        .collect()
}

// --- Il banco -------------------------------------------------------------------------------------------

pub fn scheda_film(f: &Value) -> String {
    let inq = f["bibbia"]["regia"].l("inquadrature");
    if !inq.iter().any(|i| i.i("numero") == aperta()) {
        // si parte da quella che ha bisogno di qualcosa
        let clip = numeri_senza("clip");
        let prima = numeri_senza("tavola").into_iter().find(|n| clip.contains(n)).or(clip.first().copied());
        APERTA.set(prima.or(inq.first().map(|i| i.i("numero"))).unwrap_or(0));
    }
    format!(
        r#"
    <div class="banco {}">
      <div class="palco" id="palco">{}</div>
      {}
      <section class="aperta" id="aperta" aria-label="Inquadratura aperta" style="{}">{}</section>
    </div>"#,
        verticale(),
        palco(f),
        striscia(f),
        matita(aperta()),
        inquadratura_aperta(f)
    )
}

/// Cosa si vede sullo schermo: la scelta di chi guarda, oppure il film, la clip o la tavola, il primo che c'è.
fn in_scena(f: &Value) -> String {
    let (c, scena) = (catena(f, aperta()), SCENA.with_borrow(String::clone));
    let c_e = match c.anello(&scena) {
        Some(a) => a.file.is_some(),
        None => contiene(f.l("file"), &scena),
    };
    if c_e {
        scena
    } else if montato() {
        "film.mp4".into()
    } else if c.clip.file.is_some() {
        "clip".into()
    } else if c.tavola.file.is_some() {
        "tavola".into()
    } else {
        String::new()
    }
}

fn palco(f: &Value) -> String {
    let (che, c, n) = (in_scena(f), catena(f, aperta()), aperta());
    let del_film = che.starts_with("film");
    let nome = match che.as_str() {
        "clip" => format!("Clip dell'inquadratura {n}"),
        "tavola" => format!("Inizio dell'inquadratura {n}"),
        "fine" => format!("Fine dell'inquadratura {n}"),
        _ => "Il film".into(),
    };
    let dice = if che.is_empty() {
        String::new()
    } else if che == "film.mp4" {
        se(!a_che_punto(f).montato, "Questo montaggio è di prima delle ultime modifiche.")
    } else if del_film {
        let codice = che.trim_start_matches("film_").trim_end_matches(".mp4");
        format!("Doppiato in {}.", nome_lingua(codice).unwrap_or("un'altra lingua"))
    } else {
        format!("{nome}.")
    };
    let file = c.anello(&che).and_then(|a| a.file.clone()).unwrap_or_else(|| che.clone());
    let schermo = if che.is_empty() {
        format!(r#"<p class="schermo posto">Inquadratura {n}: ancora da disegnare</p>"#)
    } else if che == "tavola" || che == "fine" {
        format!(r#"<a class="schermo" href="{0}" target="_blank" rel="noopener" title="Apri a grandezza piena"><img src="{0}" alt="{nome}"></a>"#, media(&file))
    } else {
        // «#t=» apre il film già sull'inquadratura scelta
        let da = if del_film { tempi().iter().find(|t| t.0 == n).map_or(0.0, |t| t.1) + 0.15 } else { 0.01 };
        format!(r#"<video class="schermo" id="schermo" data-che="{che}" src="{}#t={da}" controls playsinline preload="metadata" aria-label="{nome}"></video>"#, media(&file))
    };
    let torna = se(che != "film.mp4" && montato(), r#"<button class="btn btn-testo btn-piccolo" data-scena="film.mp4">Torna al film</button>"#);
    format!("{schermo}\n    {}", se(!dice.is_empty(), format!(r#"<p class="didascalia"><span>{dice}</span>{torna}</p>"#)))
}

fn parola_stato(tipo: &str, stato: &str) -> &'static str {
    match (tipo, stato) {
        ("clip", "fatta") => "girata",
        ("clip", "manca") => "da girare",
        (_, "fatta") => "fatta",
        (_, "manca") => "da fare",
        ("fine", _) => "da rifare",
        _ => "col prompt vecchio",
    }
}

fn striscia(f: &Value) -> String {
    let (s, mut stati) = (a_che_punto(f), vec![]);
    let pezzi = unisci(tempi(), |(n, _, dura)| {
        let c = catena(f, n);
        let stato = c.clip.stato;
        stati.push(stato);
        let dice = format!("Inquadratura {n}, clip {}, tavola {}", parola_stato("clip", stato), parola_stato("tavola", c.tavola.stato));
        let coppia = unisci([&c.tavola.file, &c.fine.file].into_iter().flatten(), |x| format!(r#"<img src="{}" alt="" loading="lazy">"#, media(x)));
        format!(
            r#"<button class="fotogramma {stato}" style="{};flex-grow:{dura}" data-apri="{n}" {} aria-label="{dice}" title="{dice}">
      <i class="filo"></i>{}<b>{n}</b></button>"#,
            matita(n),
            attr(n == aperta(), r#"aria-current="true""#),
            se(c.tavola.file.is_some(), format!(r#"<span class="coppia">{coppia}</span>"#))
        )
    });
    let mut tutto = String::new();
    let mut voce = |si: bool, azione: &str, segno: &str, testo: &str| {
        if si {
            tutto += &format!(r#"<button data-azione="{azione}">{} {testo}</button>"#, iconcina(segno));
        }
    };
    voce(tavole_pronte() && s.tavole > 0, "storyboard-tutto", "tavola", "Rifai tutte le tavole");
    voce(pronto() && s.clip > 0, "gira-tutto", "ripresa", "Rigira tutte le clip");
    voce(conf().v("audio_a_parte") && f.l("file").iter().any(|n| parola(n).starts_with("clip_")), "rifai-audio", "audio", "Rifai voci e suoni");
    let legenda = unisci(["fatta", "vecchia", "manca"].iter().filter(|x| stati.contains(x)), |x| format!(r#"<span class="{x}">{}</span>"#, parola_stato("clip", x)));
    let scena = f["bibbia"]["regia"].l("inquadrature").iter().find(|i| i.i("numero") == aperta()).map(|i| i.s("scena")).unwrap_or_default();
    format!(
        r#"<div class="striscia-banco">
    <div class="fotogrammi" id="fotogrammi" role="group" aria-label="Inquadrature">{pezzi}<i class="ago" id="ago" hidden></i></div>
    <div class="sotto-striscia"><p class="aiuto">{tavole} di {totale} tavole, {clip} di {totale} clip</p>
      {legenda}
      <button class="btn btn-testo btn-piccolo" data-nuovo="inquadratura" data-in-scena="{scena}">Aggiungi un'inquadratura</button>
      {tutto}</div>
    {nuova}
  </div>"#,
        tavole = s.tavole,
        totale = s.totale,
        clip = s.clip,
        legenda = se(stati.iter().any(|x| *x != "fatta"), format!(r#"<p class="legenda aiuto">{legenda}</p>"#)),
        tutto = se(!tutto.is_empty(), format!(r#"<details class="menu"><summary class="btn btn-testo btn-piccolo">Rifai tutto</summary><div class="tendina">{tutto}</div></details>"#)),
        nuova = posto_inquadratura(),
    )
}

/// La catena dell'inquadratura scelta: prompt, tavola, clip, suono. La matita scende lungo gli anelli.
fn inquadratura_aperta(f: &Value) -> String {
    let (n, b, conf) = (aperta(), &f["bibbia"], conf());
    // dove sta quest'inquadratura nella parte di ogni mestiere, e cosa ci ha scritto
    let cerca = |parte: &str| {
        let elenco = b[parte].l("inquadrature");
        elenco.iter().position(|x| x.i("numero") == n).map(|k| (format!("{parte}.inquadrature.{k}"), &elenco[k]))
    };
    let Some((mia, i)) = cerca("regia") else { return String::new() };
    let (prompt, luce, foto) = (cerca("prompt"), cerca("luci"), cerca("fotografia"));
    let (c, a_mano, vista, battuta) = (catena(f, n), conf.v("motore_manuale"), in_scena(f), i.s("battuta"));

    let esito = |tipo: &str, controlli: &str| {
        let suoi: Vec<&Value> = f.l(controlli).iter().filter(|x| x.i("inquadratura") == n && (x["parte"] == "fine") == (tipo == "fine")).collect();
        // un file messo a mano non è nessuno dei tentativi: il controllo non ne sa niente
        let scelto = if suoi.iter().any(|x| x.get("scelto").is_some()) { suoi.iter().find(|x| x.v("scelto")) } else { suoi.last() }.copied();
        let quanti = tentativi(f, tipo, n).len();
        let stato = c.anello(tipo).map_or("manca", |a| a.stato);
        let bocciata = || {
            format!(
                r#"<details class="qc bocciata"><summary>{} Bocciata al controllo</summary><p>{}</p></details>"#,
                iconcina("avviso"),
                esc(parole(scelto.unwrap_or(&Value::Null).l("problemi"), "; "))
            )
        };
        // il prompt l'ha cambiato il controllo, non chi sta lavorando al film: si dice perché
        let corretto = scelto.is_some_and(|x| !x.v("ok") && x.v("primo_fotogramma_corretto") && prompt.as_ref().is_some_and(|p| p.1["primo_fotogramma"] == x["primo_fotogramma_corretto"]));
        let dice = match (stato, scelto) {
            ("vecchia", _) if tipo == "tavola" && corretto => bocciata() + r#"<p class="aiuto">Il controllo ha corretto il prompt. Rifalla per vedere la differenza.</p>"#,
            ("vecchia", _) => format!(r#"<p class="qc vecchia">{}</p>"#, if tipo == "fine" { "L'inizio o il prompt sono cambiati dopo" } else { "Il prompt è cambiato dopo" }),
            ("fatta", Some(x)) if x.v("ok") => format!(r#"<p class="qc approvata">{} Controllata</p>"#, iconcina("fatto")),
            ("fatta", Some(_)) => bocciata(),
            _ => format!(r#"<p class="aiuto">{}</p>"#, maiuscola(parola_stato(tipo, stato))),
        };
        dice + &se(quanti > 1, format!(r#"<button class="btn btn-testo btn-piccolo confronta" data-tentativi="{tipo}">Confronta i {quanti} tentativi</button>"#))
    };
    let carica = |tipo: &str, testo: &str, formati: &str| {
        format!(r#"<label class="btn btn-testo btn-piccolo">{testo}<input type="file" class="nascosto" accept="{formati}" data-carica-file="{tipo}:{n}"></label>"#)
    };
    let anello = |nome: &str, stato: &str, sotto: String, azioni: String, miniatura: String| {
        format!(r#"<div class="anello {stato}"><i class="filo" aria-hidden="true"></i>{miniatura}<div class="cosa"><h4>{nome}</h4>{sotto}</div><div class="azioni-inq">{azioni}</div></div>"#)
    };
    let miniatura = |tipo: &str| {
        let Some(file) = c.anello(tipo).and_then(|a| a.file.as_ref()) else { return r#"<span class="miniatura vuota"></span>"#.into() };
        let (dice, dentro) = match tipo {
            "tavola" => ("Guarda l'inizio sullo schermo", format!(r#"<img src="{}" alt="">"#, media(file))),
            "fine" => ("Guarda la fine sullo schermo", format!(r#"<img src="{}" alt="">"#, media(file))),
            _ => ("Guarda la clip sullo schermo", format!(r#"<video src="{}#t=0.5" muted playsinline preload="metadata" tabindex="-1"></video>"#, media(file))),
        };
        format!(r#"<button class="miniatura" data-scena="{tipo}" aria-pressed="{}" aria-label="{dice}">{dentro}</button>"#, vista == tipo)
    };
    let nota = |nome: &str, dove: String, valore: String| format!("<dt>{nome}</dt><dd>{}</dd>", testo(&dove, &valore, &minuscola(nome)));

    let prompt_scritto = prompt.as_ref().is_some_and(|p| p.1.v("prompt"));
    let scritti = prompt.as_ref().map(|(dove, p)| {
        let en = |nome: &str, campo: &str, cosa: &str| format!(r#"<dt>{nome}</dt><dd class="en" lang="en">{}</dd>"#, testo(&format!("{dove}.{campo}"), &p.s(campo), cosa));
        en("Prompt della clip", "prompt", "il prompt della clip") + &en("Vignetta di inizio", "primo_fotogramma", "il primo fotogramma") + &en("Vignetta di fine", "ultimo_fotogramma", "l'ultimo fotogramma")
    });
    let mut note = String::new();
    if battuta.is_empty() {
        note += &nota("Battuta", format!("{mia}.battuta"), String::new());
    }
    for (nome, campo) in [("Piano", "piano"), ("Camera", "movimento_camera"), ("Recitazione", "recitazione")] {
        note += &nota(nome, format!("{mia}.{campo}"), i.s(campo));
    }
    if let Some((dove, x)) = &foto {
        note += &nota("Ottica", format!("{dove}.ottica"), x.s("ottica"));
        note += &nota("Composizione", format!("{dove}.composizione"), x.s("composizione"));
    }
    if let Some((dove, x)) = &luce {
        note += &nota("Luce", format!("{dove}.luce"), x.s("luce"));
    }

    let vignetta = |tipo: &str, nome: &str, parte: &str| {
        let file = c.anello(tipo).and_then(|a| a.file.as_ref()).is_some();
        let puo = tavole_pronte() && (tipo == "tavola" || c.tavola.file.is_some());
        let rifai = se(
            !a_mano,
            format!(r#"<button class="btn btn-piccolo" data-tavola="{n}" data-parte="{parte}" {}>{}</button>"#, attr(!puo, "disabled"), if file { "Rifai" } else { "Disegna" }),
        );
        anello(nome, c.anello(tipo).map_or("", |a| a.stato), esito(tipo, "controllo_tavole"), rifai + &carica(tipo, "Carica", "image/jpeg,image/png,image/webp"), miniatura(tipo))
    };
    let gira = se(!a_mano, format!(r#"<button class="btn btn-piccolo" data-gira="{n}" {}>{}</button>"#, attr(!pronto(), "disabled"), if c.clip.file.is_some() { "Rigira" } else { "Gira" }));
    let suoni = [("Tua voce", c.registrata.as_ref()), ("Voce", c.voce.as_ref().filter(|_| c.registrata.is_none())), ("Ambiente", c.suono.as_ref())];
    let suoni = unisci(suoni.into_iter().filter_map(|(nome, f)| Some((nome, f?))), |(nome, f)| {
        format!(r#"<button class="btn btn-piccolo suono" data-ascolta="{}">{} <span>{nome}</span></button>"#, esc(media(f)), iconcina("audio"))
    });
    let con_audio = conf.v("audio_a_parte") || !battuta.is_empty() || c.audio != "manca";
    let suono = if !con_audio {
        String::new()
    } else {
        let sotto = if !suoni.is_empty() {
            format!(r#"<div class="suoni">{suoni}</div>"#)
        } else {
            format!(r#"<p class="aiuto">{}</p>"#, if c.clip.file.is_some() { "Nessun suono a parte" } else { "Arriva con la clip" })
        };
        let azioni = if battuta.is_empty() {
            String::new()
        } else if c.registrata.is_some() {
            format!(r#"<button class="btn btn-testo btn-piccolo" data-azione="togli-registrata" data-numero="{n}">Togli la tua voce</button>"#)
        } else {
            carica("voce", "Carica la tua voce", "audio/*")
        };
        anello("Suono", c.audio, sotto, azioni, String::new())
    };
    let dettagli = DETTAGLI.get();
    format!(
        r#"
    <header><b class="numero">{n}</b><div><h3>{durata}, scena {scena}</h3>
      <p>{azione}</p>
      {dice}</div></header>
    {anello_prompt}
    <div class="dettagli-inq" id="dettagli-{n}" {chiusi}>
      <dl>
        {scritti}
      </dl>
      <p class="aiuto">Se cambi un prompt, tavola e clip restano ma segnate come vecchie finché non le rifai.</p>
      <dl>
        {note}
      </dl>
      {togli}
    </div>
    {inizio}{fine}
    {clip}
    {suono}"#,
        durata = testo_con(&format!("{mia}.durata_secondi"), &i.s("durata_secondi"), "la durata", Testo { mostra: |v| format!("{v} secondi"), corto: true, numero: true, ..Testo::default() }),
        scena = esc(i.s("scena")),
        azione = testo(&format!("{mia}.azione"), &i.s("azione"), "cosa si vede"),
        dice = if battuta.is_empty() {
            String::new()
        } else {
            format!(r#"<p class="battuta-inq">{}</p>"#, testo_con(&format!("{mia}.battuta"), &battuta, "la battuta", Testo { mostra: fra_virgolette, ..Testo::default() }))
        },
        anello_prompt = anello(
            "Prompt",
            if prompt_scritto { "fatta" } else { "manca" },
            r#"<p class="aiuto">E le note di regia</p>"#.into(),
            format!(
                r#"<button class="btn btn-piccolo" data-apri-inq="{n}" aria-expanded="{dettagli}" aria-controls="dettagli-{n}">{}</button><button class="btn btn-testo btn-piccolo" data-copia-prompt="{n}">Copia</button>"#,
                if dettagli { "Chiudi" } else { "Apri" }
            ),
            String::new()
        ),
        chiusi = attr(!dettagli, "hidden"),
        scritti = scritti.unwrap_or_default(),
        togli = se(
            b["regia"].l("inquadrature").len() > 1,
            format!(r#"<div><button class="btn btn-testo btn-piccolo" data-togli-parte="inquadratura" data-quale="{n}">Togli questa inquadratura</button></div>"#)
        ),
        inizio = vignetta("tavola", "Inizio", "inizio"),
        fine = vignetta("fine", "Fine", "fine"),
        clip = anello("Clip", c.clip.stato, esito("clip", "controllo_qualita"), gira + &carica("clip", "Carica", "video/mp4,video/quicktime,video/webm"), miniatura("clip")),
    )
}

fn fra_virgolette(v: &str) -> String {
    if v.contains(['«', '"', '“']) { v.into() } else { format!("«{v}»") }
}

/// Cambia lo schermo senza ridisegnare il resto.
pub fn mostra_in_scena(che: &str, parti: bool) {
    in_scena_adesso(che);
    let f = film();
    if let Some(p) = uno("#palco") {
        p.html(&palco(&f));
    }
    let vista = in_scena(&f);
    let premuto = |el: &HtmlElement, si: bool| el.a_attr("aria-pressed", if si { "true" } else { "false" });
    for m in tutti(".miniatura[data-scena]") {
        premuto(&m, m.dato("scena").as_deref() == Some(&vista));
    }
    for b in tutti(r#"[data-azione="guarda"]"#) {
        let suo = b.dato("file").as_deref() == Some(&vista);
        premuto(&b, suo);
        b.testo(if suo { "Torna all'originale" } else { "Guarda" });
    }
    if let Some(a) = uno("#ago") {
        a.nascondi(true);
    }
    if parti && let Some(v) = schermo() {
        suona(&v, "");
    }
}

fn schermo() -> Option<HtmlMediaElement> {
    uno("#schermo").map(JsCast::unchecked_into)
}

/// Fa partire un video o un suono; se non riesce dice `errore`, quando c'è.
fn suona(m: &HtmlMediaElement, errore: &'static str) {
    let Ok(p) = m.play() else { return };
    intanto(async move {
        if aspetta(p).await.is_err() && !errore.is_empty() {
            avvisa(errore);
        }
    });
}

/// Le clip vere durano un filo più del previsto: i tempi si adattano alla durata del montato.
fn scala(v: &HtmlMediaElement) -> f64 {
    let previsto = tempi().last().map_or(0.0, |t| t.1 + t.2);
    if v.duration().is_finite() && v.duration() > 0.0 && previsto > 0.0 { v.duration() / previsto } else { 1.0 }
}

/// Apre un'inquadratura: il film va al suo punto, oppure lo schermo mostra la sua clip o la sua tavola.
pub fn apri(numero: i64) {
    APERTA.set(numero);
    for p in tutti(".fotogramma") {
        corrente(&p, (p.dato("apri") == Some(numero.to_string())).then_some("true"));
    }
    let f = film();
    let che = in_scena(&f);
    match schermo().filter(|v| che.starts_with("film") && v.unchecked_ref::<HtmlElement>().dato("che").as_deref() == Some(&che)) {
        Some(v) => v.set_current_time(tempi().iter().find(|t| t.0 == numero).map_or(0.0, |t| t.1) * scala(&v) + 0.05),
        None => mostra_in_scena(&SCENA.with_borrow(String::clone), false),
    }
    if let Some(b) = uno("#aperta") {
        b.html(&inquadratura_aperta(&f));
        b.a_attr("style", &matita(numero));
    }
    if occupato() {
        blocca();
    }
}

/// L'ago segue il film lungo la striscia.
pub fn muovi_ago(e: &Event) {
    let Some(v) = bersaglio(e).filter(|v| v.id() == "schermo" && v.dato("che").is_some_and(|c| c.starts_with("film"))) else { return };
    let video: &HtmlMediaElement = v.unchecked_ref();
    let ora = video.current_time() / scala(video);
    let Some((n, da, dura)) = tempi().into_iter().rfind(|t| t.1 <= ora) else { return };
    let (Some(pezzo), Some(ago)) = (uno(&format!(r#".fotogramma[data-apri="{n}"]"#)), uno("#ago")) else { return };
    ago.nascondi(false);
    let x = f64::from(pezzo.offset_left()) + f64::from(pezzo.offset_width()) * ((ora - da) / dura).min(1.0);
    let _ = ago.style().set_property("transform", &format!("translateX({x}px)"));
}

pub fn apri_dettagli(el: &HtmlElement, numero: &str) {
    let Some(d) = uno(&format!("#dettagli-{numero}")) else { return };
    let apri = d.hidden();
    d.nascondi(!apri);
    DETTAGLI.set(apri);
    el.a_attr("aria-expanded", if apri { "true" } else { "false" });
    el.testo(if apri { "Chiudi" } else { "Apri" });
}

pub async fn copia_prompt(numero: String) {
    let f = film();
    let testo = f["bibbia"]["prompt"].l("inquadrature").iter().find(|i| i.s("numero") == numero).map(|i| i.s("prompt")).unwrap_or_default();
    let appunti = prop(&prop(&finestra(), "navigator"), "clipboard");
    let copiato = match chiama(&appunti, "writeText", &[testo.into()]) {
        Some(p) => aspetta(p.unchecked_into()).await.is_ok(),
        None => false,
    };
    if copiato { informa(&format!("Prompt dell'inquadratura {numero} copiato.")) } else { avvisa("Non riesco a copiare: premi Modifica e copialo da lì.") }
}

// --- Storyboard --------------------------------------------------------------------------------------------

/// Come una pagina di fumetto: ogni inquadratura è una striscia di due vignette, da dove parte la clip a dove arriva.
pub fn scheda_storyboard(f: &Value) -> String {
    let (b, conf) = (&f["bibbia"], conf());
    let puo = tavole_pronte() && !conf.v("motore_manuale");
    let strisce = unisci(tutti_i_numeri(), |n| {
        let c = catena(f, n);
        let i = b["regia"].l("inquadrature").iter().find(|x| x.i("numero") == n).cloned().unwrap_or_default();
        let vignetta = |tipo: &str, a: &Anello, nome: &str, altrimenti: &str| match &a.file {
            Some(file) => format!(
                r#"<button class="vignetta {0}" data-vignetta="{n}:{tipo}" aria-label="Inquadratura {n}, {nome}" title="Inquadratura {n}, {nome}"><img src="{1}" alt="" loading="lazy">{2}</button>"#,
                a.stato,
                media(file),
                se(a.stato == "vecchia", "<small>Da rifare</small>")
            ),
            None => format!(r#"<div class="vignetta vuota"><p>{altrimenti}</p></div>"#),
        };
        format!(
            r#"<li class="tavola-fumetto" style="{}">
      <div class="vignette">{}{}</div>
      <div class="racconto"><b class="numero">{n}</b><div><p>{}</p>
        {}
        <p class="aiuto">{} secondi</p></div>
        {}</div></li>"#,
            matita(n),
            vignetta("tavola", &c.tavola, "inizio", "Inizio da disegnare"),
            vignetta("fine", &c.fine, "fine", "Fine da disegnare"),
            esc(i.s("azione")),
            se(i.v("battuta"), format!(r#"<p class="battuta-inq">{}</p>"#, esc(fra_virgolette(&i.s("battuta"))))),
            esc(i.s("durata_secondi")),
            se(puo, format!(r#"<button class="btn btn-testo btn-piccolo" data-tavola="{n}">{}</button>"#, if c.tavola.file.is_some() { "Rifai" } else { "Disegna" }))
        )
    });
    let avviso = se(
        conf.v("video_collegato") && !conf.v("video_arriva") && !conf.v("motore_manuale"),
        r##"<p class="nota-storyboard">Il modello video che usi parte dalla prima vignetta, ma non sa arrivare alla seconda: segue solo il prompt. <a href="#/modelli/video">Scegli un altro modello</a></p>"##,
    );
    format!(
        r#"<div class="testa-fase"><p class="sottotitolo">Ogni inquadratura ha due vignette: da dove parte la clip e dove arriva. Lette in fila raccontano il film.</p>
      {}</div>
    {avviso}<ol class="fumetto {}">{strisce}</ol>"#,
        se(puo && a_che_punto(f).tavole > 0, r#"<div class="azioni"><button class="btn btn-piccolo" data-azione="storyboard-tutto">Rifai tutto</button></div>"#),
        verticale()
    )
}

// --- Tentativi ------------------------------------------------------------------------------------------------

/// I tentativi fatti per una vignetta o una clip, ognuno col suo file. Ci sono solo quando il controllo ne ha bocciato almeno uno.
fn tentativi(f: &Value, tipo: &str, n: i64) -> Vec<(String, Value)> {
    let (inizio, est) = match tipo {
        "tavola" => ("storyboard", "jpg"),
        "fine" => ("fine", "jpg"),
        _ => ("clip", "mp4"),
    };
    f.l(if tipo == "clip" { "controllo_qualita" } else { "controllo_tavole" })
        .iter()
        .filter(|x| x.i("inquadratura") == n && (x["parte"] == "fine") == (tipo == "fine"))
        .map(|x| (format!("{inizio}_{n:02}_{}.{est}", x.s("tentativo")), x.clone()))
        .filter(|(nome, _)| contiene(f.l("tentativi"), nome))
        .collect()
}

pub fn apri_tentativi(tipo: &str, n: i64) {
    let cosa = match tipo {
        "tavola" => "Inizio",
        "fine" => "Fine",
        _ => "Clip",
    };
    if let Some(t) = uno("#tentativi-titolo") {
        t.testo(&format!("{cosa} dell'inquadratura {n}"));
    }
    let righe = unisci(tentativi(&film(), tipo, n), |(file, x)| {
        let (quale, scelto) = (x.s("tentativo"), x.v("scelto"));
        let file = media(&format!("tentativi/{file}"));
        let vista = if tipo == "clip" {
            format!(r#"<video src="{file}#t=0.5" controls playsinline preload="metadata" aria-label="Tentativo {quale}"></video>"#)
        } else {
            format!(r#"<a href="{file}" target="_blank" rel="noopener" title="Apri a grandezza piena"><img src="{file}" alt="Tentativo {quale}"></a>"#)
        };
        format!(
            r#"<li class="{}">{vista}
      <div class="testa-tentativo"><h3>Tentativo {quale}</h3>{}</div>
      {}</li>"#,
            if scelto { "scelto" } else { "" },
            if scelto {
                format!(r#"<span class="in-uso">{} In uso</span>"#, iconcina("fatto"))
            } else {
                format!(r#"<button type="button" class="btn btn-piccolo" data-usa-tentativo="{tipo}:{n}:{quale}">Usa questo</button>"#)
            },
            if x.v("ok") { r#"<p class="qc approvata">Passa il controllo</p>"#.into() } else { format!(r#"<p class="difetti">{}</p>"#, esc(parole(x.l("problemi"), "; "))) }
        )
    });
    if let Some(t) = uno("#tentativi") {
        t.html(&format!(r#"<ol class="tentativi {}">{righe}</ol>"#, verticale()));
    }
    if let Some(d) = dialogo("#dialogo-tentativi").filter(|d| !d.open()) {
        let _ = d.show_modal();
    }
}

/// `scelta` è «clip:3:2»: cosa, inquadratura, tentativo.
pub async fn usa_tentativo(scelta: String) {
    let abilita = |si: bool| tutti("[data-usa-tentativo]").iter().for_each(|b| b.abilita(si));
    abilita(false);
    match manda(&url_film(&format!("/tentativo/{}", scelta.replace(':', "/"))), json!({})).await {
        Ok(arrivato) => {
            let mut pezzi = scelta.split(':');
            let (tipo, n) = (pezzi.next().unwrap_or(""), pezzi.next().and_then(|n| n.parse().ok()).unwrap_or(0));
            file_cambiati();
            in_scena_adesso(tipo);
            ridisegna(arrivato);
            apri_tentativi(tipo, n);
            uno("#dialogo-tentativi .azioni-dialogo button").iter().for_each(Elemento::fuoco);
        }
        Err(e) => {
            avvisa(&e);
            abilita(true);
        }
    }
}

// --- Le uscite --------------------------------------------------------------------------------------------------

pub fn scheda_esporta(f: &Value) -> String {
    format!(r#"<div class="uscite">{}{}</div>"#, uscite(f), altre_lingue(f))
}

fn uscite(f: &Value) -> String {
    let (montato, nomi) = (montato(), f.l("file"));
    let comincia = |inizio: &str| nomi.iter().map(parola).find(|n| n.starts_with(inizio));
    let parla = f["bibbia"]["regia"].l("inquadrature").iter().any(|i| !i.s("battuta").trim().is_empty());
    let uscita = |tipo: &str| url_film(&format!("/esporta/{tipo}"));
    // l'ultima si stampa, le altre si scaricano
    let file = |segno: &str, nome: &str, cosa: &str, come: &str| {
        let dentro = |freccia: &str| format!("{}<span><strong>{nome}</strong><small>{cosa}</small></span>{}", icona(segno), iconcina(freccia));
        if come == "stampa" { format!(r#"<li><button type="button" data-azione="stampa">{}</button></li>"#, dentro("stampa")) } else { format!(r#"<li><a href="{}" download>{}</a></li>"#, uscita(come), dentro("scarica")) }
    };
    let stato = if !montato {
        "<strong>Il film non è ancora montato</strong><span>Si monta da solo appena ci sono le clip</span>".into()
    } else {
        let dice = if a_che_punto(f).montato { "Il film è pronto da pubblicare" } else { "Questo montaggio è di prima delle ultime modifiche" };
        format!("<strong>{dice}</strong><span>{} secondi, in mp4</span>", cifra(durata_film()))
    };
    format!(
        r#"<section class="esportazioni">
      <div class="uscita">
        {}
        <div>
          <p>{stato}</p>
          <div class="azioni">{}
            {}</div>
        </div>
      </div>
      <ul class="file">
        {}
        {}
        {}
        {}
        {}
      </ul></section>"#,
        comincia("storyboard_").map(|n| format!(r#"<img src="{}" alt="">"#, media(&n))).unwrap_or_default(),
        se(montato, format!(r#"<a class="btn btn-primario" href="{}" download>{} Scarica il film</a>"#, uscita("film"), icona("scarica"))),
        se(montato && parla, format!(r#"<a class="btn btn-testo" href="{}" download>Sottotitoli</a>"#, uscita("srt"))),
        se(comincia("clip_").or(comincia("storyboard_")).is_some(), file("pellicola", "Clip e tavole", "Separate, per montarle altrove", "media")),
        file("note", "Prompt", "Uno per inquadratura, da usare in altri programmi", "prompt"),
        file("documento", "Script completo", "Copione, cast, look e prompt in un testo", "script"),
        file("scrittura", "Copione", "Da stampare o salvare in PDF", "stampa"),
        file("cartella", "Progetto intero", "Si riapre in Troupe su un altro computer", "pacchetto")
    )
}

fn altre_lingue(f: &Value) -> String {
    let b = &f["bibbia"];
    if !b["regia"].l("inquadrature").iter().any(|i| i.v("battuta")) {
        return String::new();
    }
    let (fatte, voci) = (f.l("doppiaggi"), conf()["audio"].v("voci"));
    let mia = o(o(b["impostazioni"].s("lingua_dialoghi"), b["brief"].s("lingua_dialoghi")), "italiano").to_lowercase();
    let righe = unisci(fatte, |x| {
        let (codice, nome) = (x.s("codice"), esc(x.s("nome")));
        let link = |tipo: &str, testo: &str| format!(r#"<a class="btn btn-testo btn-piccolo" href="{}?lingua={codice}" download>{testo}</a>"#, url_film(&format!("/esporta/{tipo}")));
        let nota = if x.v("vecchio") {
            r#"<span class="qc vecchia">Le battute sono cambiate dopo</span>"#
        } else if x.v("pronto") {
            ""
        } else {
            r#"<span class="qc bocciata">Mancano delle battute: premi Rifai</span>"#
        };
        format!(
            r#"<li><div><strong>{}</strong>{nota}</div>
      <div>{}
        {}
        <button class="btn btn-testo btn-piccolo btn-pericolo" data-azione="togli-lingua" data-lingua="{codice}" data-nome="{nome}" aria-label="Togli il doppiaggio in {nome}">{}</button></div></li>"#,
            maiuscola(&x.s("nome")),
            se(
                x.v("pronto"),
                format!(r#"<button class="btn btn-piccolo" data-azione="guarda" data-file="film_{codice}.mp4" aria-pressed="false">Guarda</button>{}{}"#, link("film", "Scarica"), link("srt", "Sottotitoli"))
            ),
            se(voci, format!(r#"<button class="btn btn-testo btn-piccolo" data-azione="doppia" data-lingua="{codice}">Rifai</button>"#)),
            iconcina("cestino")
        )
    });
    let restano = LINGUE.iter().filter(|(codice, nome)| !mia.contains(nome) && !fatte.iter().any(|x| x["codice"] == *codice));
    let fondo = if !voci {
        r##"<p class="aiuto">Per doppiarlo scegli chi fa le voci in <a href="#/modelli/voci">Modelli</a>.</p>"##.into()
    } else if !montato() {
        r#"<p class="aiuto">Si può fare quando il film è montato.</p>"#.into()
    } else {
        format!(
            r#"<div class="azioni-inq"><select id="nuova-lingua" aria-label="Lingua del doppiaggio">{}</select>
        <button class="btn btn-piccolo" data-azione="doppia">Doppia</button></div>"#,
            unisci(restano, |(codice, nome)| format!(r#"<option value="{codice}">{}</option>"#, maiuscola(nome)))
        )
    };
    format!(
        r#"<section class="colonna"><h2 class="titoletto">Altre lingue</h2>
    <p class="aiuto">Rifà solo le voci, tradotte. Le labbra restano quelle dell'originale.</p>
    {}
    {fondo}</section>"#,
        se(!fatte.is_empty(), format!(r#"<ul class="lingue">{righe}</ul>"#))
    )
}

/// Il lettore passa al film doppiato, e ripremendo torna all'originale.
pub fn guarda(b: &HtmlElement) {
    let file = b.dato("file").unwrap_or_default();
    if fase() != "film" {
        in_scena_adesso(&file);
        return vai(&rotta("film"));
    }
    let premuto = b.get_attribute("aria-pressed").as_deref() == Some("true");
    mostra_in_scena(if premuto { "film.mp4" } else { &file }, true);
}

pub async fn togli_lingua(codice: String, nome: String) -> R<()> {
    if conferma(&format!("Togliere il doppiaggio in {nome}?"), "Si cancellano le sue voci e il suo film. L'originale resta.", "Togli", true).await {
        sostituisci(api("DELETE", &url_film(&format!("/doppiaggio/{codice}")), None).await?);
    }
    Ok(())
}

// --- Suoni e musica ------------------------------------------------------------------------------------------

thread_local! {
    /// Un solo lettore per tutti i suoni: ne parte uno alla volta, ripremendo si ferma.
    static LETTORE: Option<HtmlAudioElement> = {
        let l = HtmlAudioElement::new().ok();
        if let Some(l) = &l {
            quando_succede(l, "play", false, |_| {
                let suo = DI_CHI.with_borrow(String::clone);
                tutti("[data-ascolta]").iter().filter(|b| b.dato("ascolta").as_ref() == Some(&suo)).for_each(|b| b.a_attr("aria-pressed", "true"));
            });
            for evento in ["pause", "ended"] {
                quando_succede(l, evento, false, |_| tutti("[data-ascolta][aria-pressed=true]").iter().for_each(|b| drop(b.remove_attribute("aria-pressed"))));
            }
        }
        l
    };
    static DI_CHI: RefCell<String> = RefCell::default();
}

pub fn ascolta(b: &HtmlElement) {
    let suono = b.dato("ascolta").unwrap_or_default();
    LETTORE.with(|l| {
        let Some(l) = l else { return };
        let mio = DI_CHI.with_borrow(|d| *d == suono) && !l.paused();
        let _ = l.pause();
        if mio {
            return;
        }
        l.set_src(&suono);
        DI_CHI.set(suono);
        suona(l, "Non riesco a riprodurre questo suono.");
    });
}

pub fn vista_musica(f: &Value) -> String {
    let testa = testa_fase("Un brano sotto tutto il film. Si abbassa da solo quando qualcuno parla.", "");
    if f.c_e("da_completare") {
        return format!(
            r#"{testa}
    <p class="vuoto">Si sceglie quando la troupe ha finito di scrivere.</p>"#
        );
    }
    let (m, c_e, sa) = (&f["bibbia"]["musica"], contiene(f.l("file"), "musica.mp3"), conf()["audio"].v("musica"));
    let volume = o(m.s("volume"), "media");
    let brano = se(
        c_e,
        format!(
            r#"<div class="brano"><button class="btn btn-piccolo suono" data-ascolta="{}">{} <span>Ascolta</span></button>
        <p>{}</p>
        <button class="btn btn-testo btn-piccolo btn-pericolo" data-azione="togli-musica">Togli</button></div>
      <div class="volume"><span class="campo" id="nome-volume">Volume</span><div class="segmenti" role="group" aria-labelledby="nome-volume">{}</div></div>"#,
            esc(media("musica.mp3")),
            iconcina("audio"),
            if m.v("caricata") { esc(m.s("caricata")) } else { format!(r#"<span class="en" lang="en">{}</span>"#, esc(m.s("prompt"))) },
            unisci([("bassa", "Basso"), ("media", "Medio"), ("alta", "Alto")], |(id, nome)| format!(
                r#"<button type="button" data-azione="volume" data-volume="{id}" aria-pressed="{}">{nome}</button>"#,
                id == volume
            ))
        ),
    );
    format!(
        r##"{testa}
    <section class="colonna">
    {brano}
    {}
    <div class="azioni-inq">{}<label class="btn btn-piccolo {}">Carica un brano<input type="file" class="nascosto" accept="audio/*" data-carica-file="musica:0"></label></div>
    {}</section>"##,
        se(sa, format!(r#"<label class="campo">Che musica vuoi <input id="richiesta-musica" value="{}" placeholder="Se resta vuoto decide la troupe"></label>"#, esc(m.s("richiesta")))),
        se(sa, format!(r#"<button class="btn btn-piccolo" data-azione="musica">{}</button>"#, if c_e { "Componi un altro brano" } else { "Componi" })),
        if sa { "btn-testo" } else { "" },
        se(!sa, r##"<p class="aiuto">Per farla comporre alla troupe scegli un modello in <a href="#/modelli/musica">Modelli</a>.</p>"##)
    )
}

pub async fn togli_musica() {
    if conferma("Togliere la musica?", "Il brano si cancella e il film si rimonta senza.", "Togli", true).await {
        avvia_con("DELETE", "/musica", None);
    }
}

pub async fn togli_registrata(numero: String) {
    let testo = format!("La registrazione dell'inquadratura {numero} si cancella. Torna la voce generata, se c'è.");
    if conferma("Togliere la tua voce?", &testo, "Togli", true).await {
        avvia_con("DELETE", &format!("/registrata/{numero}"), None);
    }
}
