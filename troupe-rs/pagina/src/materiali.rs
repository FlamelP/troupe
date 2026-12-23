//! I file dati alla troupe, per un film nuovo o per uno che c'è già.

use std::cell::RefCell;

use crate::base::*;
use crate::stato::*;

const MAX_MB: u32 = 25;

#[derive(Clone)]
pub struct Materiale {
    pub nome: String,
    immagine: bool,
    pub uso: String,
    pub nota: String,
    dati: String,
    pub testo: Option<String>,
    anteprima: Option<String>,
}

impl Materiale {
    pub fn per_server(&self) -> Value {
        json!({"nome": self.nome, "dati": self.dati, "uso": self.uso, "nota": self.nota})
    }
}

thread_local! {
    pub static DEL_NUOVO: RefCell<Vec<Materiale>> = RefCell::default();
    /// Scelti per un film già esistente, non ancora caricati.
    pub static IN_ARRIVO: RefCell<Vec<Materiale>> = RefCell::default();
}

fn con_lista<T>(chi: &str, fai: impl FnOnce(&mut Vec<Materiale>) -> T) -> T {
    if chi == "nuovo" { DEL_NUOVO.with_borrow_mut(fai) } else { IN_ARRIVO.with_borrow_mut(fai) }
}

pub fn icona_uso(uso: &str) -> &'static str {
    match uso {
        "personaggio" => "persona",
        "ambiente" => "luogo",
        "stile" => "stile",
        "prodotto" => "prodotto",
        _ => "documento",
    }
}

fn tipo_file(file: &File) -> &'static str {
    let nome = file.name().to_lowercase();
    let finisce = |e: &[&str]| e.iter().any(|x| nome.ends_with(x));
    if file.type_().starts_with("image/") || finisce(&[".heic", ".heif"]) {
        "immagine"
    } else if finisce(&[".txt", ".md", ".pdf"]) {
        "testo"
    } else {
        "altro"
    }
}

async fn prepara(files: Vec<File>) -> R<Vec<Materiale>> {
    let mut pronti = vec![];
    for file in files {
        let (nome, tipo) = (file.name(), tipo_file(&file));
        if file.size() > f64::from(MAX_MB * 1024 * 1024) {
            avvisa(&format!("{nome} è troppo grande (massimo {MAX_MB} MB)."));
            continue;
        }
        if tipo == "altro" {
            avvisa(&format!("{nome}: posso usare immagini, .txt, .md e .pdf."));
            continue;
        }
        let (immagine, basso) = (tipo == "immagine", nome.to_lowercase());
        pronti.push(Materiale {
            immagine,
            uso: if immagine { "personaggio" } else { "documento" }.into(),
            nota: String::new(),
            dati: leggi_file(&file, false).await?,
            testo: if basso.ends_with(".txt") || basso.ends_with(".md") { Some(leggi_file(&file, true).await?) } else { None },
            anteprima: (immagine && file.type_().starts_with("image/")).then(|| web_sys::Url::create_object_url_with_blob(&file).ok()).flatten(),
            nome,
        });
    }
    Ok(pronti)
}

/// Elenco modificabile dei materiali scelti ma non ancora caricati.
fn elenco(chi: &str) -> String {
    let lista = con_lista(chi, |l| l.clone());
    let (c, mut n) = (conf(), 0);
    unisci(&lista, |m| {
        let dove = format!("{chi}:{n}");
        n += 1;
        let nome = esc(&m.nome);
        let usi = unisci(c["usi_materiale"].as_object().into_iter().flatten(), |(valore, come)| {
            format!(r#"<option value="{valore}" {}>{}</option>"#, attr(*valore == m.uso, "selected"), esc(parola(come)))
        });
        format!(
            r#"
    <div class="materiale">
      <span class="anteprima" {sfondo}>{segno}</span>
      <span class="nome-file">{nome}<small>{tipo}</small></span>
      <select data-uso="{dove}" aria-label="A cosa serve {nome}">{usi}</select>
      <input data-nota="{dove}" value="{nota}" placeholder="{aiuto}" aria-label="Nota su {nome}">
      <button type="button" class="btn-icona" data-togli="{dove}" aria-label="Togli {nome}">{chiudi}</button>
    </div>"#,
            sfondo = m.anteprima.as_ref().map(|a| format!(r#"style="background-image:url('{a}')""#)).unwrap_or_default(),
            segno = se(m.anteprima.is_none(), icona(icona_uso(&m.uso))),
            tipo = if m.immagine { "Immagine" } else { "Documento" },
            nota = esc(&m.nota),
            aiuto = if m.uso == "personaggio" { "Chi è? Es. Gennaro, il barista" } else { "Nota per la troupe (facoltativa)" },
            chiudi = icona("chiudi"),
        )
    })
}

pub fn zona(chi: &str) -> String {
    format!(
        r#"
    <div class="zona" data-zona="{chi}">
      <div class="elenco-materiali" id="elenco-{chi}">{}</div>
      <label class="trascina">
        <input type="file" multiple accept="image/*,.heic,.txt,.md,.pdf" data-carica="{chi}">
        {}
        <span><strong>Trascina qui i file</strong> oppure clicca per sceglierli</span>
        <span class="aiuto">Immagini, .txt, .md e .pdf, fino a {MAX_MB} MB l'uno</span>
      </label>
    </div>"#,
        elenco(chi),
        icona("carica")
    )
}

fn ridisegna(chi: &str) {
    if let Some(e) = uno(&format!("#elenco-{chi}")) {
        e.html(&elenco(chi));
    }
    if let Some(b) = uno("#carica-materiali") {
        b.nascondi(IN_ARRIVO.with_borrow(Vec::is_empty));
    }
}

pub async fn ricevi(files: Vec<File>, chi: String) -> R<()> {
    let pronti = prepara(files).await?;
    con_lista(&chi, |l| l.extend(pronti));
    ridisegna(&chi);
    Ok(())
}

/// `dove` è «nuovo:2»: la lista e il posto.
fn cambia(dove: &str, fai: impl FnOnce(&mut Vec<Materiale>, usize)) -> Option<&str> {
    let (chi, n) = dove.split_once(':')?;
    let n: usize = n.parse().ok()?;
    con_lista(chi, |l| if n < l.len() { fai(l, n) });
    Some(chi)
}

pub fn cambia_uso(dove: &str, uso: String) {
    cambia(dove, |l, n| l[n].uso = uso).into_iter().for_each(ridisegna);
}

pub fn cambia_nota(dove: &str, nota: String) {
    cambia(dove, |l, n| l[n].nota = nota);
}

pub fn togli(dove: &str) {
    cambia(dove, |l, n| drop(l.remove(n))).into_iter().for_each(ridisegna);
}

/// Le foto di un personaggio partono subito: a chi servono si sa già.
pub async fn aggiungi_foto(files: Vec<File>, personaggio: String) -> R<()> {
    if occupato() {
        return Err(crate::film::OCCUPATA.into());
    }
    let foto: Vec<_> = files.into_iter().filter(|f| tipo_file(f) == "immagine").collect();
    if foto.is_empty() {
        return Err("Qui servono immagini: JPG, PNG, WebP o HEIC.".into());
    }
    let pronte: Vec<_> = prepara(foto)
        .await?
        .iter()
        .map(|m| {
            let mut v = m.per_server();
            v["uso"] = "personaggio".into();
            v["personaggio"] = personaggio.as_str().into();
            v
        })
        .collect();
    let n = pronte.len();
    if n == 0 {
        return Ok(());
    }
    informa(&if n == 1 { "Carico la foto…".into() } else { format!("Carico {n} foto…") });
    crate::film::ridisegna(manda(&url_film("/materiali"), json!({"materiali": pronte})).await?);
    informa(&format!("{} a {personaggio}.", if n == 1 { "Foto aggiunta".into() } else { format!("{n} foto aggiunte") }));
    Ok(())
}
