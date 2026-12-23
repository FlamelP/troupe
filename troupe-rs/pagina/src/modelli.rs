//! Modelli: tre scelte in fila. Il mestiere, come ci si accede, di chi è il modello.
//! La cornice si disegna una volta sola: cambiando scheda cambia solo quello che c'è dentro.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use crate::base::*;
use crate::casa::{carica_stato, mostra_vista, nascosta, scorri, token};
use crate::film::scorda_voci;
use crate::impostazioni::campo_testo;
use crate::lavori;
use crate::stato::*;

struct Mestiere {
    id: &'static str,
    audio: bool,
    nome: &'static str,
    nessuno: &'static str,
    usa: &'static str,
    fatto: &'static str,
    qualita: &'static str,
    /// Cosa dire se la ricerca non trova niente.
    vuoto: &'static str,
    /// Cosa dire quando si spegne.
    spento: &'static str,
}

static MESTIERI: [Mestiere; 6] = [
    Mestiere {
        id: "scrittura",
        audio: false,
        nome: "Scrittura",
        nessuno: "Gli agenti non hanno ancora un modello.",
        usa: "Lo usano gli agenti",
        fatto: "Da adesso gli agenti scrivono con questo modello.",
        qualita: "meglio scrive",
        vuoto: "Nessun modello con questo nome nel formato giusto (GGUF). Prova con meno parole, per esempio «qwen».",
        spento: "",
    },
    Mestiere {
        id: "immagini",
        audio: false,
        nome: "Immagini",
        nessuno: "Nessuno disegna ancora le tavole.",
        usa: "Disegna le tavole",
        fatto: "Da adesso le tavole le disegna questo modello.",
        qualita: "più è fedele",
        vuoto: "Niente che Troupe sappia far girare. Per le immagini funzionano FLUX.2 klein e Z-Image Turbo, anche nelle varianti di altri autori.",
        spento: "",
    },
    Mestiere {
        id: "video",
        audio: false,
        nome: "Video",
        nessuno: "Nessuno gira ancora le clip.",
        usa: "Gira le clip",
        fatto: "Da adesso le clip le gira questo modello.",
        qualita: "più è fedele",
        vuoto: "Niente che Troupe sappia far girare. Per i video funzionano LTX-2.5, Wan 2.2, FastWan 2.2 e AniSora 3.2, anche nelle varianti di altri autori.",
        spento: "",
    },
    Mestiere {
        id: "voci",
        audio: true,
        nome: "Voci",
        nessuno: "Nessuno dà la voce ai personaggi: resta quella della clip, se il modello video la fa.",
        usa: "Fa le voci",
        fatto: "Da adesso le voci le fa questo modello.",
        qualita: "",
        vuoto: "",
        spento: "Le voci a parte sono spente.",
    },
    Mestiere {
        id: "suoni",
        audio: true,
        nome: "Suoni",
        nessuno: "Nessuno fa i suoni d'ambiente: restano quelli della clip, se il modello video li fa.",
        usa: "Fa i suoni",
        fatto: "Da adesso i suoni li fa questo modello.",
        qualita: "",
        vuoto: "",
        spento: "I suoni a parte sono spenti.",
    },
    Mestiere {
        id: "musica",
        audio: true,
        nome: "Musica",
        nessuno: "Nessuno compone ancora la musica.",
        usa: "Compone la musica",
        fatto: "Da adesso la musica la compone questo modello.",
        qualita: "",
        vuoto: "",
        spento: "Nessuno compone più la musica.",
    },
];
const ACCESSI: [(&str, &str); 3] = [("locale", "Sul tuo computer"), ("abbonamento", "Abbonamento"), ("api", "API")];
/// Quanti modelli si vedono prima di «Mostra tutti».
const POCHI: usize = 6;

#[derive(Clone)]
struct Ricerca {
    testo: String,
    voci: Option<Dati>,
}

thread_local! {
    static MESTIERE: Cell<&'static Mestiere> = const { Cell::new(&MESTIERI[0]) };
    static ACCESSO: Cell<&'static str> = const { Cell::new("locale") };
    /// Audio è una scheda sola con dentro tre mestieri: qui l'ultimo guardato.
    static ULTIMO_AUDIO: Cell<&'static str> = const { Cell::new("voci") };
    static ARCHIVIO: RefCell<Dati> = RefCell::default();
    /// «video/api» e i servizi con i loro modelli.
    static SERVIZI: RefCell<HashMap<String, Dati>> = RefCell::default();
    /// I più scaricati, per mestiere.
    static POPOLARI: RefCell<HashMap<&'static str, Dati>> = RefCell::default();
    /// La marca che si sta guardando, per ogni «video/api».
    static MARCA: RefCell<HashMap<String, String>> = RefCell::default();
    static TROVATI: RefCell<Option<Ricerca>> = RefCell::default();
    /// Repo e dettagli delle sue versioni; niente finché si aspettano.
    static VERSIONI: RefCell<HashMap<String, Option<Dati>>> = RefCell::default();
    static TUTTI: Cell<bool> = const { Cell::new(false) };
    static FILTRO: RefCell<String> = RefCell::default();
    /// Indirizzi di Ollama e ComfyUI.
    static CAMPI: RefCell<Dati> = RefCell::default();
    static MUTO: Cell<bool> = const { Cell::new(false) };
    static SONDAGGIO: Cell<i32> = const { Cell::new(0) };
    static SONDAGGIO_ACCESSO: Cell<i32> = const { Cell::new(0) };
}

fn archivio() -> Dati {
    ARCHIVIO.with_borrow(Rc::clone)
}

fn servizi(dove: &str) -> Option<Dati> {
    SERVIZI.with_borrow(|s| s.get(dove).cloned())
}

fn dove() -> String {
    format!("{}/{}", MESTIERE.get().id, ACCESSO.get())
}

fn mestiere(id: &str) -> Option<&'static Mestiere> {
    MESTIERI.iter().find(|m| m.id == id)
}

fn elenco(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |a| a)
}

fn gb(byte: f64) -> String {
    format!("{} GB", n_locale(byte / 1e9, if byte < 1e10 { r#"{"maximumFractionDigits":1}"# } else { r#"{"maximumFractionDigits":0}"# }))
}

fn adatto(v: &Value) -> String {
    let v = parola(v);
    let dice = match v.as_str() {
        "" => return String::new(),
        "si" => "ci sta comodo",
        "limite" => "al limite della memoria",
        _ => "troppo grande per questo computer",
    };
    format!(r#"<span class="adatto {v}">{dice}</span>"#)
}

fn fatto(testo: &str) -> String {
    format!(r#"<span class="gia">{} {testo}</span>"#, iconcina("fatto"))
}

fn ricomincia() {
    TUTTI.set(false);
    FILTRO.take();
    TROVATI.take();
}

pub async fn mostra(quale: &str, come: &str) {
    if nascosta("#vista-modelli") {
        mostra_vista("vista-modelli");
    }
    if uno("#marche").is_none()
        && let Some(v) = uno("#vista-modelli")
    {
        v.html(
            r#"
    <div class="testa-modelli">
      <h1 class="titolone">Modelli</h1>
      <p class="sottotitolo">Scegli chi scrive, chi disegna, chi gira e chi dà voce e musica. Ogni mestiere può avere un modello diverso.</p>
    </div>
    <section id="modelli-scaricamenti" aria-label="Scaricamenti"></section>
    <div class="barra-schede"><nav class="schede piene" id="mestieri" data-scorre="modelli" aria-label="Mestiere"></nav><nav class="segmenti" id="mestieri-audio" aria-label="Che audio"></nav></div>
    <p class="adesso" id="modello-adesso"></p>
    <div class="accessi"><nav class="segmenti" id="accessi" aria-label="Come accedere ai modelli"></nav><p class="aiuto" id="accesso-spiega"></p></div>
    <div class="scelta"><nav class="marche" id="marche" aria-label="Di chi è il modello"></nav><div class="pannello" id="pannello" aria-live="polite"></div></div>"#,
        );
    }
    let primo = archivio().is_null();
    if primo {
        aggiorna_archivio().await;
    }
    let nuovo = mestiere(quale).unwrap_or(MESTIERE.get());
    let accesso = |id: &str| ACCESSI.iter().find(|a| a.0 == id).map(|a| a.0);
    let nuovo_accesso = accesso(come).unwrap_or_else(|| {
        let suo = if quale.is_empty() { accesso(&archivio()["adesso"][nuovo.id].s("accesso")) } else { None };
        suo.unwrap_or(ACCESSO.get())
    });
    if nuovo.id != MESTIERE.get().id || nuovo_accesso != ACCESSO.get() {
        ricomincia();
    }
    MESTIERE.set(nuovo);
    if nuovo.audio {
        ULTIMO_AUDIO.set(nuovo.id);
    }
    ACCESSO.set(nuovo_accesso);
    disegna();
    intanto(aggiorna_archivio());
    carica_scelta(nuovo.id, nuovo_accesso, false).await;
    // il resto si prepara intanto, così passare da una scheda all'altra è immediato
    if primo {
        for m in &MESTIERI {
            for (a, _) in ACCESSI {
                carica_scelta(m.id, a, false).await;
            }
        }
    }
}

/// Senza `forza` quello già letto resta valido.
async fn carica_scelta(m: &'static str, a: &'static str, forza: bool) {
    let qui = format!("{m}/{a}");
    let mut lavori: Vec<Lavoro> = vec![];
    let dillo = |qui: &str, e: String| if qui == dove() { avvisa(&e) };
    if forza || servizi(&qui).is_none() {
        let qui = qui.clone();
        lavori.push(Box::pin(async move {
            match prendi(&format!("/api/archivio/servizi?tipo={m}&accesso={a}")).await {
                Ok(v) => drop(SERVIZI.with_borrow_mut(|s| s.insert(qui, Rc::new(v)))),
                Err(e) => dillo(&qui, e),
            }
        }));
    }
    if a == "locale" && POPOLARI.with_borrow(|p| !p.contains_key(m)) {
        let qui = qui.clone();
        lavori.push(Box::pin(async move {
            match prendi(&format!("/api/archivio/cerca?tipo={m}")).await {
                Ok(v) => drop(POPOLARI.with_borrow_mut(|p| p.insert(m, Rc::new(v)))),
                Err(e) => dillo(&qui, e),
            }
        }));
    }
    if lavori.is_empty() {
        return;
    }
    insieme(lavori).await;
    SERVIZI.with_borrow_mut(|s| {
        s.entry(qui.clone()).or_default();
    });
    if a == "locale" {
        POPOLARI.with_borrow_mut(|p| {
            p.entry(m).or_default();
        });
    }
    if qui == dove() {
        disegna();
    }
}

async fn aggiorna_archivio() {
    lascia_stare(SONDAGGIO.get());
    let ancora = |ms: i32| SONDAGGIO.set(dopo(ms, || intanto(aggiorna_archivio())));
    match prendi("/api/archivio").await {
        Ok(a) => {
            ARCHIVIO.set(Rc::new(a));
            MUTO.set(false);
        }
        Err(_) => {
            // il Mac in stop o Troupe che riparte: si riprova da soli, se no gli scaricamenti sembrano fermi per sempre
            if !MUTO.replace(true) {
                avvisa("Troupe non risponde: riprovo da solo.");
            }
            if !nascosta("#vista-modelli") {
                ancora(3000);
            }
            return;
        }
    }
    if nascosta("#vista-modelli") {
        return;
    }
    disegna();
    if archivio().l("scaricamenti").iter().any(|s| ["in_corso", "in_coda"].contains(&s.s("stato").as_str())) {
        lascia_stare(SONDAGGIO.get());
        ancora(1000);
    }
}

fn disegna() {
    if uno("#marche").is_none() {
        return;
    }
    let (m, accesso, a) = (MESTIERE.get(), ACCESSO.get(), archivio());
    let link = |nome: String, attivo: bool, percorso: String, classe: &str| format!(r##"<a {classe} href="#/modelli/{percorso}" {}>{nome}</a>"##, attr(attivo, r#"aria-current="page""#));
    let scheda = r#"class="scheda""#;
    // sotto ogni mestiere c'è chi lo fa adesso
    let chi = |id: &str| se(!a.is_null(), format!("<small>{}</small>", esc(o(a["adesso"][id].s("nome"), "nessuno"))));
    let audio = if m.audio { m.id } else { ULTIMO_AUDIO.get() };
    metti(
        uno("#mestieri"),
        &(unisci(MESTIERI.iter().filter(|x| !x.audio), |x| link(format!("<span>{}</span>{}", x.nome, chi(x.id)), x.id == m.id, format!("{}/{accesso}", x.id), scheda))
            + &link(format!("<span>Audio</span>{}", chi(audio)), m.audio, format!("{}/{accesso}", ULTIMO_AUDIO.get()), scheda)),
    );
    scorri(uno("#mestieri"));
    metti(
        uno("#mestieri-audio"),
        &if m.audio { unisci(MESTIERI.iter().filter(|x| x.audio), |x| link(format!("<span>{}</span>", x.nome), x.id == m.id, format!("{}/{accesso}", x.id), "")) } else { String::new() },
    );
    metti(uno("#accessi"), &unisci(ACCESSI, |(id, nome)| link(format!("<span>{nome}</span>"), id == accesso, format!("{}/{id}", m.id), "")));
    metti(
        uno("#accesso-spiega"),
        &match accesso {
            "locale" if a.is_null() => "Gratis, si scaricano e girano qui.".into(),
            "locale" => {
                let memoria = se(a.v("memoria"), format!("{} GB di memoria e ", (a.n("memoria") / 1_073_741_824.0).round()));
                format!("Gratis, si scaricano e girano qui. Hai {memoria}{} liberi sul disco.", gb(a.n("libero")))
            }
            "abbonamento" if m.id == "scrittura" => "Usi il piano che paghi già, senza chiavi.".into(),
            "abbonamento" => "Entri col tuo account e usi i crediti del piano che hai già.".to_string(),
            _ => "Incolli una chiave e paghi solo quello che usi.".into(),
        },
    );
    let ora = &a["adesso"][m.id];
    metti(
        uno("#modello-adesso"),
        &if a.is_null() {
            String::new()
        } else if vero(ora) {
            let smetti = se(m.audio, r#" <button class="btn btn-testo btn-piccolo" data-modello="usa-servizio" data-motore="no" data-id="">Non usarlo più</button>"#);
            format!("<span>In uso: <strong>{}</strong>, {}.</span>{smetti}", esc(ora.s("nome")), esc(ora.s("dove")))
        } else {
            format!("{} Scegline uno e premi Usa.", m.nessuno)
        },
    );
    disegna_scaricamenti();

    let Some(gruppi) = servizi(&dove()).filter(|_| !a.is_null()).map(gruppi) else {
        metti(uno("#marche"), "");
        return metti(uno("#pannello"), r#"<p class="vuoto">Leggo i modelli disponibili…</p>"#);
    };
    let aperta = MARCA.with_borrow(|x| x.get(&dove()).cloned());
    let quale = gruppi
        .iter()
        .position(|g| Some(&g.id) == aperta.as_ref())
        .or_else(|| gruppi.iter().position(|g| g.usato))
        .or_else(|| gruppi.iter().position(|g| g.pronto))
        .unwrap_or(0);
    let trovati = TROVATI.with_borrow(Option::clone);
    let cerca = se(
        accesso == "locale" && !m.audio,
        r#"<form id="form-modelli" role="search"><input type="search" id="cerca-modelli" placeholder="Cerca un modello" aria-label="Cerca un modello su Hugging Face"></form>"#,
    );
    metti(
        uno("#marche"),
        &(unisci(gruppi.iter().enumerate(), |(n, g)| {
            format!(
                r#"<button type="button" data-marca="{}" {}>
      <span>{}</span><small>{}</small></button>"#,
                esc(&g.id),
                attr(trovati.is_none() && n == quale, r#"aria-current="true""#),
                esc(&g.nome),
                if g.usato { format!("{} in uso", iconcina("fatto")) } else { esc(&g.nota) }
            )
        }) + &cerca),
    );
    metti(
        uno("#pannello"),
        &match (trovati, gruppi.get(quale)) {
            (Some(t), _) => risultati(&t),
            (None, Some(g)) => (g.disegna)(),
            // nessun abbonamento offre ancora la musica
            _ if m.id == "musica" => r#"<p class="vuoto">Nessun abbonamento offre ancora la musica qui. Falla sul tuo computer o con una API.</p>"#.into(),
            _ => r#"<p class="vuoto">Qui non c'è ancora niente.</p>"#.into(),
        },
    );
}

// --- Le marche e cosa c'è dentro ------------------------------------------------------------

struct Gruppo {
    id: String,
    nome: String,
    usato: bool,
    pronto: bool,
    nota: String,
    disegna: Box<dyn Fn() -> String>,
}

fn gruppi(elenco_servizi: Dati) -> Vec<Gruppo> {
    let m = MESTIERE.get();
    if ACCESSO.get() == "locale" {
        return gruppi_locali(&elenco_servizi);
    }
    let tutti = elenco(&elenco_servizi).iter();
    if m.id == "scrittura" || m.audio {
        return tutti
            .map(|s| {
                let (servizio, collegato) = (s.clone(), s.v("collegato"));
                Gruppo {
                    id: s.s("motore"),
                    nome: s.s("nome"),
                    usato: s.v("in_uso"),
                    pronto: collegato,
                    nota: se(collegato, "collegato"),
                    disegna: Box::new(move || testa_servizio(&servizio) + &modelli_servizio(&servizio, servizio.l("modelli"))),
                }
            })
            .collect();
    }
    let mut gruppi: Vec<Gruppo> = tutti.flat_map(marche).collect();
    if ACCESSO.get() == "abbonamento" {
        let usato = archivio()["adesso"][m.id]["motore"] == "manuale";
        gruppi.push(Gruppo {
            id: "a-mano".into(),
            nome: "A mano".into(),
            usato,
            pronto: false,
            nota: String::new(),
            disegna: Box::new(move || {
                format!(
                    r#"
    <h2>A mano</h2><p class="aiuto">Troupe prepara i prompt, tu generi dove vuoi (per esempio sul sito, dove valgono le generazioni illimitate del piano) e ricarichi i file.</p>
    <div>{}</div>"#,
                    if usato { fatto("in uso") } else { r#"<button class="btn btn-piccolo btn-primario" data-modello="usa-servizio" data-motore="manuale" data-id="">Lavora a mano</button>"#.into() }
                )
            }),
        });
    }
    gruppi
}

/// I modelli di un servizio, divisi per chi li fa.
fn marche(s: &Value) -> Vec<Gruppo> {
    let mut marche: Vec<(String, String, Vec<Value>)> = vec![];
    for m in s.l("modelli") {
        let nome = marca_di(&m.s("nome"));
        let chiave = nome.to_lowercase().replace(|c: char| c.is_whitespace() || c == '-', "");
        match marche.iter_mut().find(|x| x.0 == chiave) {
            Some(x) => x.2.push(m.clone()),
            None => marche.push((chiave, nome, vec![m.clone()])),
        }
    }
    let servizio = s.clone();
    if marche.is_empty() {
        return vec![Gruppo { id: s.s("motore"), nome: s.s("nome"), usato: false, pronto: false, nota: String::new(), disegna: Box::new(move || testa_servizio(&servizio)) }];
    }
    marche.sort_by_key(|x| std::cmp::Reverse(x.2.len()));
    marche
        .into_iter()
        .map(|(_, marca, mut voci)| {
            // da solo, meglio il nome intero: «Z Image», non «Z»
            let nome = if voci.len() > 1 { marca } else { prima_di_punto(&voci[0].s("nome")).into() };
            voci.sort_by(|a, b| (b["id"] == s["in_uso"]).cmp(&(a["id"] == s["in_uso"])).then(versione_di(&b.s("nome")).total_cmp(&versione_di(&a.s("nome")))));
            let servizio = servizio.clone();
            Gruppo {
                id: format!("{}/{nome}", s.s("motore")),
                nome,
                usato: voci.iter().any(|m| m["id"] == s["in_uso"]),
                pronto: false,
                nota: se(voci.len() > 1, voci.len().to_string()),
                disegna: Box::new(move || testa_servizio(&servizio) + &modelli_servizio(&servizio, &voci)),
            }
        })
        .collect()
}

fn prima_di_punto(nome: &str) -> &str {
    nome.split(" · ").next().unwrap_or(nome)
}

fn marca_di(nome: &str) -> String {
    let mut parole = prima_di_punto(nome).split(' ');
    let prima = parole.next().unwrap_or("");
    match parole.next() {
        Some(seconda) if ["Google", "Happy", "Ad", "Property", "Nano"].contains(&prima) => format!("{prima} {seconda}"),
        _ => prima.into(),
    }
}

fn versione_di(nome: &str) -> f64 {
    crate::rx!(r"\d+(\.\d+)?").find(nome).and_then(|m| m.as_str().parse().ok()).unwrap_or(0.0)
}

/// Cosa sa fare un modello di un servizio, per quanto lo dice il suo catalogo.
fn capacita(m: &Value) -> String {
    let mio = MESTIERE.get();
    if mio.id == "scrittura" || mio.audio {
        return o(m.s("nota"), if m["id"] != m["nome"] { m.s("id") } else { String::new() });
    }
    let durata = m.l("durate").last().map(|d| format!("fino a {} secondi", parola(d))).unwrap_or_default();
    [
        durata,
        se(mio.id == "video" && m.v("da_immagine"), "parte dalla tavola"),
        se(m.v("fine"), "arriva a un'immagine finale"),
        se(m.v("riferimenti"), "copia volti dalle foto"),
        se(m.v("voce"), "muove le labbra"),
    ]
    .into_iter()
    .filter(|x| !x.is_empty())
    .collect::<Vec<_>>()
    .join(", ")
}

fn testa_servizio(s: &Value) -> String {
    let (nome, collegato) = (esc(s.s("nome")), s.v("collegato"));
    let saldo = se(s.c_e("saldo"), format!(", {} crediti", n_locale(s.n("saldo"), "{}")));
    let guida = se(s.v("guida"), format!(r#"<a href="{}" target="_blank" rel="noopener">"#, esc(s.s("guida"))));
    let chiavi = unisci(s.l("chiavi"), |c| {
        let variabile = esc(c.s("variabile"));
        let campo = format!(
            r#"<form class="chiave" data-chiave="{variabile}">
      <label class="campo" for="chiave-{variabile}">{}</label>
      <div><input type="password" id="chiave-{variabile}" autocomplete="off" required placeholder="Incolla qui la chiave">
        <button class="btn {}">Salva</button></div>
      <span class="aiuto">{}</span></form>"#,
            esc(c.s("etichetta")),
            if collegato { "" } else { "btn-primario" },
            if guida.is_empty() { esc(c.s("aiuto")) } else { format!("La crei {guida}sul sito di {nome}</a>. Resta su questo computer.") }
        );
        if !collegato {
            return campo;
        }
        format!(
            r#"<details {}><summary>Cambia chiave</summary>{campo}
      <button class="btn btn-testo btn-piccolo btn-pericolo" data-cancella="{variabile}">Rimuovi la chiave</button></details>"#,
            attr(s.v("errore"), "open")
        )
    });
    format!(
        r#"<div class="testa-servizio"><h2>{nome}</h2>{}
      {}</div>
    {}
    {}
    {}{chiavi}"#,
        se(collegato, fatto(&format!("collegato{saldo}"))),
        se(
            s.v("accedi"),
            format!(
                r#"<button class="btn btn-piccolo {}" data-accedi-motore="{}">{}</button>"#,
                if collegato { "btn-testo" } else { "btn-primario" },
                esc(s.s("motore")),
                if collegato { "Cambia account" } else { "Collegati" }
            )
        ),
        se(s.v("testo") && MESTIERE.get().id == "scrittura", format!(r#"<p class="aiuto">{}</p>"#, esc(s.s("testo")))),
        se(
            s.v("installa"),
            format!("<p>Serve {}, il programma ufficiale, che qui non c'è ancora. {guida}Come si installa</a>. Poi torna qui e premi Collegati.</p>", esc(s.s("installa")))
        ),
        se(s.v("errore"), format!(r#"<p class="errore-servizio">{}</p>"#, esc(s.s("errore")))),
    )
}

fn modelli_servizio(s: &Value, voci: &[Value]) -> String {
    if voci.is_empty() {
        return String::new();
    }
    let (filtro, tutti) = (FILTRO.with_borrow(String::clone), TUTTI.get());
    let cerca = filtro.to_lowercase();
    let mut cercate: Vec<&Value> = voci.iter().filter(|m| format!("{} {}", m.s("nome"), m.s("id")).to_lowercase().contains(&cerca)).collect();
    let quanti = cercate.len();
    let pochi = !tutti && filtro.is_empty();
    if pochi {
        cercate.sort_by_key(|m| m["id"] != s["in_uso"]);
    }
    cercate.truncate(if pochi { POCHI } else { 60 });
    let righe = unisci(cercate, |m| {
        let azione = if m["id"] == s["in_uso"] {
            fatto(MESTIERE.get().usa)
        } else {
            se(
                s.v("collegato"),
                format!(
                    r#"<button class="btn btn-piccolo" data-modello="usa-servizio" data-motore="{}" data-id="{}" aria-label="Usa {}">Usa</button>"#,
                    esc(s.s("motore")),
                    esc(m.s("id")),
                    esc(m.s("nome"))
                ),
            )
        };
        format!(
            r#"<li>
      <div class="modello-dati"><strong>{}</strong><span>{}</span></div>
      <div class="modello-azioni">{azione}</div></li>"#,
            esc(m.s("nome").replace(" · ", ", ")),
            esc(capacita(m))
        )
    });
    format!(
        r#"{}
    <ul class="voci">{righe}</ul>
    {}
    {}"#,
        se(
            voci.len() > 12,
            format!(r#"<input type="search" id="filtro-modelli" value="{}" placeholder="Cerca fra {} modelli" aria-label="Cerca fra i modelli">"#, esc(&filtro), voci.len())
        ),
        se(quanti == 0, r#"<p class="vuoto">Nessun modello con questo nome.</p>"#),
        se(pochi && quanti > POCHI, format!(r#"<button class="btn btn-testo btn-piccolo" data-mostra-tutti>Mostra tutti e {quanti}</button>"#))
    )
}

#[derive(Default)]
struct Locali {
    miei: Vec<Value>,
    consigliati: Vec<Value>,
    altri: Vec<Value>,
}

fn gruppi_locali(altri_programmi: &Dati) -> Vec<Gruppo> {
    let (m, a) = (MESTIERE.get(), archivio());
    let mut per: Vec<(String, Locali)> = vec![];
    fn gruppo(per: &mut Vec<(String, Locali)>, nome: String) -> &mut Locali {
        let n = per.iter().position(|x| x.0 == nome).unwrap_or_else(|| {
            per.push((nome, Locali::default()));
            per.len() - 1
        });
        &mut per[n].1
    }
    let (consigliati, modelli) = (a.l("consigliati"), a.l("modelli"));
    for x in consigliati.iter().filter(|x| x["tipo"] == m.id) {
        let id = format!("{}/{}", x.s("repo"), x.s("file"));
        if !modelli.iter().any(|y| y["id"] == id.as_str()) {
            gruppo(&mut per, x.s("gruppo")).consigliati.push(x.clone());
        }
    }
    for x in modelli.iter().filter(|x| x["tipo"] == m.id) {
        gruppo(&mut per, x.s("gruppo")).miei.push(x.clone());
    }
    let popolari = POPOLARI.with_borrow(|p| p.get(m.id).cloned()).unwrap_or_default();
    for x in elenco(&popolari).iter().filter(|x| !consigliati.iter().any(|c| c["repo"] == x["repo"])) {
        gruppo(&mut per, x.s("gruppo")).altri.push(x.clone());
    }
    per.sort_by_key(|x| x.0 == "Altri"); // sempre in fondo
    let mut gruppi: Vec<Gruppo> = per
        .into_iter()
        .map(|(nome, g)| Gruppo {
            id: nome.clone(),
            usato: g.miei.iter().any(|x| x["id"] == a["in_uso"][m.id]),
            pronto: !g.miei.is_empty(),
            nota: se(!g.miei.is_empty(), "scaricato"),
            nome: nome.clone(),
            disegna: Box::new(move || pannello_locale(&nome, &g)),
        })
        .collect();
    if !m.audio {
        let programmi = altri_programmi.clone();
        gruppi.push(Gruppo {
            id: "programmi".into(),
            nome: if m.id == "scrittura" { "Ollama e altri" } else { "ComfyUI" }.into(),
            usato: elenco(altri_programmi).iter().any(|s| s.v("in_uso")),
            pronto: false,
            nota: String::new(),
            disegna: Box::new(move || disegna_programmi(elenco(&programmi))),
        });
    }
    gruppi
}

fn pannello_locale(nome: &str, g: &Locali) -> String {
    let tutti = TUTTI.get();
    let voci = |righe: String| format!(r#"<ul class="voci">{righe}</ul>"#);
    let miei = se(!g.miei.is_empty(), format!("<h3>Già scaricati</h3>{}", voci(unisci(&g.miei, riga_mia))));
    let consigliati = se(!g.consigliati.is_empty(), format!("{}{}", se(!g.miei.is_empty(), "<h3>Da scaricare</h3>"), voci(unisci(&g.consigliati, riga_consigliata))));
    let altri = se(
        !g.altri.is_empty(),
        format!(
            "<h3>{}</h3>{}\n        {}",
            if g.consigliati.is_empty() { "Da scaricare" } else { "Di altri autori" },
            voci(unisci(g.altri.iter().take(if tutti { 30 } else { 4 }), riga_trovata)),
            se(!tutti && g.altri.len() > 4, format!(r#"<button class="btn btn-testo btn-piccolo" data-mostra-tutti>Mostra tutti e {}</button>"#, g.altri.len()))
        ),
    );
    let chiusi = se(
        MESTIERE.get().id == "video",
        r##"<p class="aiuto nota-chiusi">Kling, Veo e Seedance non si possono scaricare: chi li fa non pubblica i file. Si usano con un <a href="#/modelli/video/abbonamento">abbonamento</a> o una <a href="#/modelli/video/api">API</a>.</p>"##,
    );
    format!("<h2>{}</h2>\n      {miei}\n      {consigliati}\n      {altri}\n      {chiusi}", esc(nome))
}

fn riga_mia(m: &Value) -> String {
    let (id, nome) = (esc(m.s("id")), esc(m.s("nome")));
    let guarda = if MESTIERE.get().id != "scrittura" { "" } else if m.v("vede") { "guarda le immagini" } else { "solo testo" };
    let dati: Vec<String> = [gb(m.n("byte")), guarda.into(), esc(m.s("licenza"))].into_iter().filter(|x| !x.is_empty()).collect();
    format!(
        r#"<li>
  <div class="modello-dati"><strong>{nome}</strong>
    <span>{}</span>{}</div>
  <div class="modello-azioni">
    {}
    <button class="btn btn-testo btn-piccolo btn-pericolo" data-modello="elimina" data-id="{id}" data-nome="{nome}" aria-label="Elimina {nome}">{}</button>
  </div></li>"#,
        dati.join(", "),
        adatto(&m["ci_sta"]),
        if m["id"] == archivio()["in_uso"][MESTIERE.get().id] { fatto(MESTIERE.get().usa) } else { format!(r#"<button class="btn btn-piccolo btn-primario" data-modello="usa" data-id="{id}">Usa</button>"#) },
        iconcina("cestino")
    )
}

/// Il bottone che apre le versioni di un modello e, se sono aperte, il loro elenco.
fn versioni(repo: &str, testo: &str) -> (String, String) {
    let v = VERSIONI.with_borrow(|v| v.get(repo).cloned());
    let aperte = matches!(v, Some(Some(_)));
    let bottone = format!(
        r#"<button class="btn btn-piccolo btn-testo {}" data-modello="versioni" data-repo="{}" aria-expanded="{aperte}">{}</button>"#,
        if matches!(v, Some(None)) { "attesa" } else { "" },
        esc(repo),
        if aperte { "Chiudi" } else { testo }
    );
    (bottone, v.flatten().map(|d| elenco_versioni(&d)).unwrap_or_default())
}

fn riga_consigliata(m: &Value) -> String {
    let (bottone, aperte) = if MESTIERE.get().audio { Default::default() } else { versioni(&m.s("repo"), "Altre versioni") };
    format!(
        r#"<li>
  <div class="modello-dati"><strong>{}{}</strong><span>{}{}</span>{}</div>
  <div class="modello-azioni">{}{bottone}</div>{aperte}</li>"#,
        esc(m.s("nome")),
        se(m["ci_sta"] != "no", r#" <span class="consigliata">consigliato</span>"#),
        esc(m.s("nota")),
        se(m.v("licenza"), format!(" Licenza {}.", esc(m.s("licenza")))),
        adatto(&m["ci_sta"]),
        bottone_scarica(&m.s("repo"), m, m["ci_sta"] == "si")
    )
}

fn riga_trovata(m: &Value) -> String {
    let repo = m.s("repo");
    let (autore, nome) = repo.split_once('/').unwrap_or(("", &repo));
    let nome = if nome.to_lowercase().ends_with("-gguf") { &nome[..nome.len() - 5] } else { nome };
    let (bottone, aperte) = versioni(&repo, "Scegli la versione");
    let dati: Vec<String> = [
        format!("di {}", esc(autore)),
        se(m.v("vede"), "guarda le immagini"),
        format!("{} scaricamenti", token(m.n("scaricato"))),
        se(m.v("riservato"), "chiede di accettare condizioni su Hugging Face"),
    ]
    .into_iter()
    .filter(|x| !x.is_empty())
    .collect();
    format!(
        r#"<li>
  <div class="modello-dati"><strong>{}</strong>
    <span>{}</span></div>
  <div class="modello-azioni">{bottone}</div>{aperte}</li>"#,
        esc(nome),
        dati.join(", ")
    )
}

fn risultati(t: &Ricerca) -> String {
    let voci = match t.voci.as_ref().map(|v| elenco(v)) {
        None => r#"<p class="vuoto">Cerco…</p>"#.into(),
        Some([]) => format!(r#"<p class="vuoto">{}</p>"#, MESTIERE.get().vuoto),
        Some(v) => format!(r#"<ul class="voci">{}</ul>"#, unisci(v, riga_trovata)),
    };
    format!(
        r#"<div class="testa-servizio"><h2>«{}» su Hugging Face</h2><button class="btn btn-testo btn-piccolo" data-chiudi-ricerca>Chiudi la ricerca</button></div>
    {voci}"#,
        esc(&t.testo)
    )
}

/// Ollama, LM Studio e ComfyUI: per chi li usa già.
fn disegna_programmi(programmi: &[Value]) -> String {
    let campi = CAMPI.with_borrow(Rc::clone);
    if campi.is_null() {
        prova(async {
            CAMPI.set(Rc::new(prendi("/api/impostazioni").await?));
            disegna();
            Ok(())
        });
        return r#"<p class="vuoto">Un attimo…</p>"#.into();
    }
    let scrive = MESTIERE.get().id == "scrittura";
    let quali: &[&str] = if scrive { &["TROUPE_LOCALE_URL", "TROUPE_LOCALE_CHIAVE"] } else { &["TROUPE_COMFYUI_URL"] };
    let indirizzi = unisci(quali, |k| elenco(&campi).iter().find(|c| c["chiave"] == *k).map(campo_testo).unwrap_or_default());
    let voci = unisci(programmi, |s| modelli_servizio(s, s.l("modelli")));
    if !scrive {
        dopo(0, || intanto(carica_flussi()));
    }
    format!(
        r#"<h2>{}</h2>
    <p class="aiuto">{}</p>
    {}
    {}
    <details><summary>Indirizzo del programma</summary><form id="form-programmi" class="chiave">{indirizzi}<div><button class="btn">Salva</button></div></form></details>"#,
        if scrive { "Ollama, LM Studio e altri" } else { "ComfyUI" },
        if scrive {
            "Se hai già un programma che fa girare i modelli, Troupe può usare i suoi."
        } else {
            "Se lo usi già: esporta un flusso con «File → Export (API)» e aggiungilo qui. Ogni flusso diventa un modello."
        },
        o(voci, format!(r#"<p class="vuoto">{}</p>"#, if scrive { "Non risponde nessun programma a questo indirizzo." } else { "Ancora nessun flusso pronto per questo mestiere." })),
        se(
            !scrive,
            format!(
                r#"<div class="impostazione"><div><label class="btn">{} Aggiungi un flusso<input type="file" class="nascosto" id="campo-flussi" accept=".json,application/json" multiple></label></div><div id="elenco-flussi"></div></div>"#,
                icona("carica")
            )
        )
    )
}

async fn carica_flussi() {
    let Some(box_) = uno("#elenco-flussi") else { return };
    let c = match prendi("/api/motori/comfyui/modelli").await {
        Ok(c) => c,
        Err(e) => return box_.testo(&e),
    };
    let riga = |nome: String, nota: String| {
        format!(
            r#"<li><span><strong>{0}</strong> <small class="aiuto">{1}</small></span>
      <button type="button" class="btn btn-testo btn-piccolo btn-pericolo" data-togli-flusso="{0}">Togli</button></li>"#,
            esc(nome),
            esc(nota)
        )
    };
    let righe = unisci(c.l("video"), |m| riga(m.s("nome"), "video".into()))
        + &unisci(c.l("immagini"), |m| riga(m.s("nome"), "immagini".into()))
        + &unisci(c.l("scartati"), |f| riga(f.s("nome"), format!("non si può usare: {}", f.s("errore"))));
    metti(Some(box_), &se(!righe.is_empty(), format!(r#"<ul class="flussi">{righe}</ul>"#)));
}

pub async fn aggiungi_flussi(files: Vec<File>) {
    for file in files {
        let fatto = async {
            let contenuto = leggi_file(&file, true).await?;
            manda("/api/flussi", json!({"nome": file.name(), "contenuto": contenuto})).await
        };
        match fatto.await {
            Ok(r) => informa(&format!("Flusso «{}» aggiunto: lo trovi tra i modelli per {}.", r.s("nome"), if r["tipo"] == "video" { "le clip" } else { "lo storyboard" })),
            Err(e) => avvisa(&e),
        }
    }
    flussi_cambiati().await;
}

async fn flussi_cambiati() {
    insieme(vec![Box::pin(carica_scelta("immagini", "locale", true)), Box::pin(carica_scelta("video", "locale", true))]).await;
    carica_flussi().await;
}

pub async fn togli_flusso(nome: String) -> R<()> {
    if conferma(&format!("Togliere «{nome}»?"), "Sparisce da Troupe. In ComfyUI il flusso e il modello restano.", "Togli", true).await {
        api("DELETE", &format!("/api/flussi/{}", uri(&nome)), None).await?;
        flussi_cambiati().await;
    }
    Ok(())
}

// --- Scaricamenti e versioni ------------------------------------------------------------------

fn disegna_scaricamenti() {
    let a = archivio();
    let elenco = a.l("scaricamenti");
    let righe = unisci(elenco, |s| {
        let (id, nome) = (esc(s.s("id")), esc(s.s("nome")));
        let azioni = match s.s("stato").as_str() {
            "in_corso" => format!(r#"<button class="btn btn-piccolo" data-modello="ferma" data-id="{id}">Ferma</button>"#),
            "in_coda" => format!(
                r#"<button class="btn btn-piccolo" data-modello="anticipa" data-id="{id}">Scarica prima</button>
             <button class="btn btn-testo btn-piccolo" data-modello="ferma" data-id="{id}">Togli dalla coda</button>"#
            ),
            _ => format!(
                r#"<button class="btn btn-piccolo btn-primario" data-modello="scarica" data-repo="{}" data-file="{}">Riprendi</button>
             <button class="btn btn-testo btn-piccolo btn-pericolo" data-modello="butta" data-id="{id}">Rinuncia</button>"#,
                esc(s.s("repo")),
                esc(s.s("file"))
            ),
        };
        format!(
            r#"
      <li data-scaricamento="{id}">
        <div class="modello-dati"><strong>{nome}</strong><span data-avanzamento></span>
          <div class="barra-grande" role="progressbar" aria-label="Scaricamento di {nome}" aria-valuemin="0" aria-valuemax="100"><i></i></div></div>
        <div class="modello-azioni">{azioni}</div>
      </li>"#
        )
    });
    metti(
        uno("#modelli-scaricamenti"),
        &se(
            !elenco.is_empty(),
            format!(
                r#"
    <h2 class="titoletto">In arrivo</h2>
    <ul class="modelli">{righe}</ul>"#
            ),
        ),
    );
    for s in elenco {
        let Some(riga) = uno(&format!(r#"[data-scaricamento="{}"]"#, sel(&s.s("id")))) else { continue };
        let quota = (s.n("fatti") / s.n("byte") * 100.0).min(100.0);
        if let Some(i) = dentro(&riga, ".barra-grande i") {
            let _ = i.style().set_property("width", &format!("{quota}%"));
        }
        if let Some(b) = dentro(&riga, ".barra-grande") {
            b.a_attr("aria-valuenow", &quota.round().to_string());
        }
        if let Some(t) = dentro(&riga, "[data-avanzamento]") {
            t.testo(&testo_scaricamento(s));
        }
    }
}

/// «2,2 MB al secondo, circa 35 minuti»: un file grande sembra fermo, se si guarda solo quanti GB sono arrivati.
fn andatura(s: &Value) -> String {
    // quanto era arrivato negli ultimi secondi, per ogni scaricamento
    thread_local!(static PASSI: RefCell<HashMap<String, VecDeque<(f64, f64)>>> = RefCell::default());
    let (ora, fatti) = (adesso(), s.n("fatti"));
    let (secondi, al_secondo) = PASSI.with_borrow_mut(|p| {
        let p = p.entry(s.s("id")).or_default();
        if p.back().is_some_and(|b| fatti < b.1 || fatti - b.1 > 5e8 * ((ora - b.0) / 1000.0).max(1.0)) {
            p.clear(); // un file nuovo o una ripresa, non velocità
        }
        if p.back().is_none_or(|b| ora - b.0 > 500.0) {
            p.push_back((ora, fatti));
        }
        while p.len() > 2 && ora - p[0].0 > 20000.0 {
            p.pop_front();
        }
        let secondi = (ora - p[0].0) / 1000.0;
        (secondi, (fatti - p[0].1) / secondi)
    });
    if secondi < 4.0 {
        return String::new();
    }
    if al_secondo < 1000.0 {
        return se(secondi >= 15.0, ", in attesa della rete");
    }
    let minuti = ((s.n("byte") - fatti) / al_secondo / 60.0).ceil();
    let decimale = |n: f64| n_locale(n, r#"{"maximumFractionDigits":1}"#);
    let manca = if minuti < 60.0 { format!("circa {minuti} {}", if minuti == 1.0 { "minuto" } else { "minuti" }) } else { format!("circa {} ore", decimale(minuti / 60.0)) };
    format!(", {} MB al secondo, {manca}", decimale(al_secondo / 1e6))
}

pub fn testo_scaricamento(s: &Value) -> String {
    let (fatti, byte) = (gb(s.n("fatti")), gb(s.n("byte")));
    match (s.s("stato").as_str(), s.s("fase").as_str()) {
        ("errore", _) => format!("Si è fermato: {}", s.s("errore")),
        ("fermo", _) => format!("In pausa a {fatti} su {byte}"),
        ("in_coda", _) if s.v("fatti") => format!("In coda, già arrivati {fatti} su {byte}"),
        ("in_coda", _) => format!("In coda, {byte}"),
        _ if s.v("ferma") => if s.v("cede") { "Cedo il posto…" } else { "Mi fermo…" }.into(),
        (_, "motore") => "Preparo il programma che lo fa girare…".into(),
        (_, "controllo") => "Controllo che sia arrivato intero…".into(),
        _ => format!("{} GB su {byte}{}", n_locale(s.n("fatti") / 1e9, r#"{"minimumFractionDigits":2,"maximumFractionDigits":2}"#), andatura(s)),
    }
}

/// `v` ha il file, quanto pesa, quanto manca e se ci sta.
fn bottone_scarica(repo: &str, v: &Value, principale: bool) -> String {
    let (a, file) = (archivio(), v.s("file"));
    let id = format!("{repo}/{file}");
    if a.l("modelli").iter().any(|m| m["id"] == id.as_str()) {
        return fatto("ce l'hai");
    }
    if let Some(s) = a.l("scaricamenti").iter().find(|s| s["id"] == id.as_str()) {
        return format!(r#"<span class="aiuto">{}</span>"#, if s["stato"] == "in_coda" { "in coda" } else { "in arrivo" });
    }
    format!(
        r#"<button class="btn btn-piccolo {}" data-modello="scarica" data-repo="{}" data-file="{}" data-ci-sta="{}">{} Scarica {}</button>"#,
        if principale { "btn-primario" } else { "" },
        esc(repo),
        esc(file),
        v.s("ci_sta"),
        iconcina("scarica"),
        gb(if v.c_e("manca") { v.n("manca") } else { v.n("byte") })
    )
}

fn elenco_versioni(d: &Value) -> String {
    let repo = d.s("repo");
    let riga = |v: &&Value| {
        format!(
            r#"<li><code>{}</code>{}{}
      {}</li>"#,
            esc(v.s("nome")),
            se(v.v("consigliata"), r#"<span class="consigliata">consigliata</span>"#),
            adatto(&v["ci_sta"]),
            bottone_scarica(&repo, v, false)
        )
    };
    let nota = |v: &&Value| v.v("consigliata") || crate::rx!(r"(?i)^(UD-)?(Q3_K_M|Q4_K_M|Q5_K_M|Q6_K|Q8_0)$").is_match(&v.s("nome"));
    let (mut principali, mut altre): (Vec<&Value>, Vec<&Value>) = d.l("versioni").iter().partition(nota);
    if principali.is_empty() {
        std::mem::swap(&mut principali, &mut altre);
    }
    let licenza = if d["licenza"] == "other" { "con condizioni sue".into() } else { o(d.s("licenza"), "non dichiarata") };
    format!(
        r#"<div class="versioni">
    <p class="aiuto">Stesso modello, più o meno compresso: più pesa, {}. Licenza: {}, <a href="{}" target="_blank" rel="noopener">leggi la scheda</a>.</p>
    <ul>{}</ul>
    {}</div>"#,
        MESTIERE.get().qualita,
        esc(licenza),
        esc(d.s("pagina")),
        unisci(&principali, riga),
        se(!altre.is_empty(), format!("<details><summary>Altre {} versioni</summary><ul>{}</ul></details>", altre.len(), unisci(&altre, riga)))
    )
}

// --- Azioni --------------------------------------------------------------------------------------

pub async fn azione(quale: String, el: HtmlElement) {
    let d = |nome: &str| el.dato(nome).unwrap_or_default();
    let (id, repo, motore) = (d("id"), d("repo"), d("motore"));
    if quale == "versioni" {
        if VERSIONI.with_borrow_mut(|v| v.remove(&repo)).is_none() {
            VERSIONI.with_borrow_mut(|v| v.insert(repo.clone(), None));
            disegna();
            let lette = prendi(&format!("/api/archivio/versioni?repo={}", uri(&repo))).await;
            VERSIONI.with_borrow_mut(|v| match lette {
                Ok(x) => drop(v.insert(repo.clone(), Some(Rc::new(x)))),
                Err(e) => {
                    v.remove(&repo);
                    avvisa(&e);
                }
            });
        }
        disegna();
        return uno(&format!(r#"[data-modello="versioni"][data-repo="{}"]"#, sel(&repo))).iter().for_each(Elemento::fuoco_fermo);
    }
    let si = match quale.as_str() {
        "scarica" if d("ci-sta") == "no" => {
            conferma("È più grande della tua memoria", "Potrebbe non accendersi, o rallentare tutto il computer. Meglio una versione più leggera.", "Scarica lo stesso", false).await
        }
        "elimina" => conferma(&format!("Eliminare {}?", d("nome")), "Si cancella dal computer. Per riaverlo bisogna scaricarlo di nuovo.", "Elimina", true).await,
        "butta" => conferma("Rinunciare a questo modello?", "La parte già scaricata si cancella.", "Rinuncia", true).await,
        _ => true,
    };
    if !si {
        return;
    }
    let per = MESTIERE.get();
    scorda_voci();
    let file = d("file");
    con_attesa(Some(el.clone()), async {
        let manda = |percorso: &str, corpo: Value| {
            let percorso = format!("/api/archivio/{percorso}");
            async move { api("POST", &percorso, Some(corpo)).await }
        };
        match quale.as_str() {
            "scarica" => {
                manda("scarica", json!({"repo": repo, "file": file})).await?;
                lavori::aggiorna_ora();
            }
            "usa" | "usa-servizio" => {
                manda("usa", if quale == "usa" { json!({"id": id}) } else { json!({"id": id, "motore": motore, "tipo": per.id}) }).await?;
                informa(match motore.as_str() {
                    "manuale" => "Da adesso generi tu e ricarichi i file in Troupe.",
                    "no" => per.spento,
                    _ => per.fatto,
                });
                // «in uso» si sposta: si rilegge questo mestiere, comunque ci si acceda
                let letti = ACCESSI.iter().filter(|a| servizi(&format!("{}/{}", per.id, a.0)).is_some());
                insieme(letti.map(|a| Box::pin(carica_scelta(per.id, a.0, true)) as Lavoro).collect()).await;
            }
            altra => drop(manda(altra, json!({"id": id})).await?),
        }
        rileggi_tutto().await;
        Ok(())
    })
    .await;
}

async fn rileggi_tutto() {
    let stato: Lavoro = Box::pin(async {
        if let Err(e) = carica_stato().await {
            avvisa(&e);
        }
    });
    insieme(vec![Box::pin(aggiorna_archivio()), stato]).await;
}

/// Dopo «Collegati» l'accesso avviene nel browser: si guarda ogni tanto se è riuscito, per tre minuti.
fn aspetta_accesso(giri: u32) {
    lascia_stare(SONDAGGIO_ACCESSO.get());
    let (m, a) = (MESTIERE.get().id, ACCESSO.get());
    let collegati = move || servizi(&format!("{m}/{a}")).map(|s| elenco(&s).iter().map(|s| s.v("collegato")).collect::<Vec<_>>());
    let prima = collegati();
    SONDAGGIO_ACCESSO.set(dopo(10000, move || {
        prova(async move {
            carica_scelta(m, a, true).await;
            if collegati() != prima {
                return carica_stato().await;
            }
            if giri > 1 && !nascosta("#vista-modelli") {
                aspetta_accesso(giri - 1);
            }
            Ok(())
        });
    }));
}

pub async fn accedi(motore: String) -> R<()> {
    api("POST", &format!("/api/motori/{motore}/accedi"), None).await?;
    informa("Si è aperta la pagina di accesso nel browser. Quando hai finito, torna qui.");
    aspetta_accesso(18);
    Ok(())
}

async fn salva_chiavi(modulo: &HtmlElement, valori: Value, messaggio: &str) {
    con_attesa(dentro(modulo, "button"), async {
        api("PUT", "/api/impostazioni", Some(json!({"valori": valori}))).await?;
        CAMPI.take();
        scorda_voci();
        insieme(vec![Box::pin(carica_scelta(MESTIERE.get().id, ACCESSO.get(), true)), Box::pin(rileggi_tutto())]).await;
        informa(messaggio);
        Ok(())
    })
    .await;
}

pub async fn salva_chiave(modulo: HtmlElement, variabile: String) {
    let Some(campo) = dentro(&modulo, "input") else { return };
    let chiave = valore(&campo).trim().to_string();
    metti_prop(&campo, "value", "");
    salva_chiavi(&modulo, json!({variabile: chiave}), "Chiave salvata.").await;
    // la stessa chiave può servire anche agli altri mestieri
    let (mio, accesso) = (MESTIERE.get().id, ACCESSO.get());
    for m in MESTIERI.iter().filter(|m| m.id != mio && servizi(&format!("{}/{accesso}", m.id)).is_some()) {
        intanto(carica_scelta(m.id, accesso, true));
    }
}

pub async fn salva_indirizzi(modulo: HtmlElement) {
    salva_chiavi(&modulo, Value::Object(dati_modulo(&modulo)), "Indirizzo salvato.").await;
}

pub async fn cancella_chiave(variabile: String) -> R<()> {
    if conferma("Rimuovere la chiave?", "Troupe non potrà più usarla finché non ne inserisci una nuova.", "Rimuovi", true).await {
        api("PUT", "/api/impostazioni", Some(json!({"cancella": [variabile]}))).await?;
        insieme(vec![Box::pin(carica_scelta(MESTIERE.get().id, ACCESSO.get(), true)), Box::pin(rileggi_tutto())]).await;
    }
    Ok(())
}

pub async fn cerca() {
    let testo = valore_di("#cerca-modelli").trim().to_string();
    if testo.is_empty() {
        return chiudi_ricerca();
    }
    TROVATI.set(Some(Ricerca { testo: testo.clone(), voci: None }));
    disegna();
    let tipo = MESTIERE.get().id;
    let voci = prendi(&format!("/api/archivio/cerca?tipo={tipo}&q={}", uri(&testo))).await.unwrap_or_else(|e| {
        avvisa(&e);
        json!([])
    });
    // se no è già partita un'altra ricerca
    let questa = tipo == MESTIERE.get().id && TROVATI.with_borrow_mut(|t| t.as_mut().filter(|t| t.testo == testo).map(|t| t.voci = Some(Rc::new(voci)))).is_some();
    if questa {
        disegna();
    }
}

pub fn chiudi_ricerca() {
    if TROVATI.take().is_some() {
        disegna();
    }
}

pub fn scegli_marca(marca: String) {
    MARCA.with_borrow_mut(|m| m.insert(dove(), marca));
    ricomincia();
    disegna();
}

pub fn mostra_tutti() {
    TUTTI.set(true);
    disegna();
}

pub fn filtra(testo: &str) {
    FILTRO.set(testo.trim().into());
    disegna();
}
