//! Gli attrezzi della pagina: cercare e cambiare elementi, leggere JSON, parlare col programma, date e numeri.

use std::future::Future;
use std::pin::Pin;

use js_sys::{Array, Function, Reflect};
pub use serde_json::{Value, json};
pub use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::JsFuture;
pub use web_sys::{Element, Event, EventTarget, File, HtmlElement};

pub type R<T> = Result<T, String>;

// --- Testi ------------------------------------------------------------------------------

/// Un testo dentro l'HTML.
pub fn esc(testo: impl AsRef<str>) -> String {
    let t = testo.as_ref();
    let mut u = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            '&' => u += "&amp;",
            '<' => u += "&lt;",
            '>' => u += "&gt;",
            '"' => u += "&quot;",
            '\'' => u += "&#39;",
            c => u.push(c),
        }
    }
    u
}

pub fn icona(nome: &str) -> String {
    format!(r##"<svg class="icona " aria-hidden="true"><use href="#i-{nome}"/></svg>"##)
}

pub fn iconcina(nome: &str) -> String {
    format!(r##"<svg class="icona piccola" aria-hidden="true"><use href="#i-{nome}"/></svg>"##)
}

fn prima_lettera(t: &str, come: impl Fn(char) -> String) -> String {
    let mut c = t.chars();
    c.next().map(|x| come(x) + c.as_str()).unwrap_or_default()
}

pub fn maiuscola(t: &str) -> String {
    prima_lettera(t, |c| c.to_uppercase().collect())
}

pub fn minuscola(t: &str) -> String {
    prima_lettera(t, |c| c.to_lowercase().collect())
}

/// `testo` se è vero, se no niente.
pub fn se(vero: bool, testo: impl Into<String>) -> String {
    if vero { testo.into() } else { String::new() }
}

/// Un attributo senza valore, per esempio `disabled`.
pub fn attr(vero: bool, nome: &'static str) -> &'static str {
    if vero { nome } else { "" }
}

/// Tutti i pezzi di un elenco, uno dopo l'altro.
pub fn unisci<T>(elenco: impl IntoIterator<Item = T>, pezzo: impl FnMut(T) -> String) -> String {
    elenco.into_iter().map(pezzo).collect()
}

pub fn uri(t: &str) -> String {
    js_sys::encode_uri_component(t).into()
}

/// Un numero come lo scriverebbe la pagina: «5», non «5.0».
pub fn cifra(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { (n as i64).to_string() } else { n.to_string() }
}

/// Un'espressione regolare, compilata una volta sola.
#[macro_export]
macro_rules! rx {
    ($e:expr) => {{
        static RX: std::sync::OnceLock<regex_lite::Regex> = std::sync::OnceLock::new();
        RX.get_or_init(|| regex_lite::Regex::new($e).unwrap())
    }};
}

// --- JSON -------------------------------------------------------------------------------

/// Leggere un JSON senza inciampare: quello che manca è vuoto, zero o falso.
pub trait Leggi {
    fn s(&self, campo: &str) -> String;
    fn n(&self, campo: &str) -> f64;
    fn v(&self, campo: &str) -> bool;
    fn l(&self, campo: &str) -> &[Value];
    fn c_e(&self, campo: &str) -> bool;
    fn i(&self, campo: &str) -> i64 {
        self.n(campo) as i64
    }
}

impl Leggi for Value {
    fn s(&self, campo: &str) -> String {
        parola(&self[campo])
    }
    fn n(&self, campo: &str) -> f64 {
        numero(&self[campo])
    }
    fn v(&self, campo: &str) -> bool {
        vero(&self[campo])
    }
    fn l(&self, campo: &str) -> &[Value] {
        self[campo].as_array().map_or(&[], |a| a)
    }
    fn c_e(&self, campo: &str) -> bool {
        !self[campo].is_null()
    }
}

pub fn parola(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => cifra(n.as_f64().unwrap_or(0.0)),
        Value::Array(a) => a.iter().map(parola).collect::<Vec<_>>().join(","),
        altro => altro.to_string(),
    }
}

pub fn numero(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).unwrap_or(0.0)
}

pub fn vero(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// C'è quella parola nell'elenco?
pub fn contiene(elenco: &[Value], cosa: &str) -> bool {
    elenco.iter().any(|x| x == cosa)
}

pub fn parole(elenco: &[Value], tra: &str) -> String {
    elenco.iter().map(parola).collect::<Vec<_>>().join(tra)
}

/// Il primo testo non vuoto.
pub fn o(a: String, b: impl Into<String>) -> String {
    if a.is_empty() { b.into() } else { a }
}

// --- Pagina -----------------------------------------------------------------------------

pub fn finestra() -> web_sys::Window {
    web_sys::window().expect("una finestra")
}

pub fn documento() -> web_sys::Document {
    finestra().document().expect("una pagina")
}

pub fn uno(sel: &str) -> Option<HtmlElement> {
    documento().query_selector(sel).ok()?.map(JsCast::unchecked_into)
}

pub fn dentro(radice: &Element, sel: &str) -> Option<HtmlElement> {
    radice.query_selector(sel).ok()?.map(JsCast::unchecked_into)
}

pub fn tutti(sel: &str) -> Vec<HtmlElement> {
    documento().query_selector_all(sel).map(nodi).unwrap_or_default()
}

pub fn tutti_dentro(radice: &Element, sel: &str) -> Vec<HtmlElement> {
    radice.query_selector_all(sel).map(nodi).unwrap_or_default()
}

fn nodi(l: web_sys::NodeList) -> Vec<HtmlElement> {
    (0..l.length()).filter_map(|i| l.item(i)).map(JsCast::unchecked_into).collect()
}

/// Un valore dentro un selettore, qualunque cosa contenga.
pub fn sel(valore: &str) -> String {
    let css = Reflect::get(&finestra(), &"CSS".into()).unwrap_or_default();
    chiama(&css, "escape", &[valore.into()]).and_then(|v| v.as_string()).unwrap_or_default()
}

/// Chiama un metodo che web-sys non ha, o che cambia da un elemento all'altro.
pub fn chiama(su: &JsValue, metodo: &str, argomenti: &[JsValue]) -> Option<JsValue> {
    let f: Function = Reflect::get(su, &metodo.into()).ok()?.dyn_into().ok()?;
    f.apply(su, &argomenti.iter().collect::<Array>()).ok()
}

pub fn prop(su: &JsValue, nome: &str) -> JsValue {
    Reflect::get(su, &nome.into()).unwrap_or_default()
}

pub fn metti_prop(su: &JsValue, nome: &str, valore: impl Into<JsValue>) {
    let _ = Reflect::set(su, &nome.into(), &valore.into());
}

pub fn valore(el: &Element) -> String {
    prop(el, "value").as_string().unwrap_or_default()
}

pub fn valore_di(sel: &str) -> String {
    uno(sel).map(|e| valore(&e)).unwrap_or_default()
}

pub trait Elemento {
    /// `data-…`, se c'è.
    fn dato(&self, nome: &str) -> Option<String>;
    fn html(&self, html: &str);
    fn testo(&self, testo: &str);
    fn nascondi(&self, si: bool);
    fn abilita(&self, si: bool);
    fn a_attr(&self, nome: &str, valore: &str);
    fn classe(&self, nome: &str, si: bool);
    fn risali(&self, sel: &str) -> Option<HtmlElement>;
    fn fuoco(&self);
    fn fuoco_fermo(&self);
}

impl Elemento for HtmlElement {
    fn dato(&self, nome: &str) -> Option<String> {
        self.get_attribute(&format!("data-{nome}"))
    }
    fn html(&self, html: &str) {
        self.set_inner_html(html);
    }
    fn testo(&self, testo: &str) {
        self.set_text_content(Some(testo));
    }
    fn nascondi(&self, si: bool) {
        self.set_hidden(si);
    }
    fn abilita(&self, si: bool) {
        let _ = self.toggle_attribute_with_force("disabled", !si);
    }
    fn a_attr(&self, nome: &str, valore: &str) {
        let _ = self.set_attribute(nome, valore);
    }
    fn classe(&self, nome: &str, si: bool) {
        let _ = self.class_list().toggle_with_force(nome, si);
    }
    fn risali(&self, sel: &str) -> Option<HtmlElement> {
        self.closest(sel).ok()?.map(JsCast::unchecked_into)
    }
    fn fuoco(&self) {
        let _ = self.focus();
    }
    fn fuoco_fermo(&self) {
        let come = web_sys::FocusOptions::new();
        come.set_prevent_scroll(true);
        let _ = self.focus_with_options(&come);
    }
}

pub fn bersaglio(e: &Event) -> Option<HtmlElement> {
    let nodo: web_sys::Node = e.target()?.dyn_into().ok()?;
    if nodo.node_type() == web_sys::Node::ELEMENT_NODE { Some(nodo.unchecked_into()) } else { nodo.parent_element().map(JsCast::unchecked_into) }
}

pub fn vai_al_centro(el: &Element, dove: web_sys::ScrollLogicalPosition) {
    let come = web_sys::ScrollIntoViewOptions::new();
    come.set_block(dove);
    el.scroll_into_view_with_scroll_into_view_options(&come);
}

pub fn in_cima() {
    finestra().scroll_to_with_x_and_y(0.0, 0.0);
}

/// Ridisegna solo se è cambiato qualcosa: niente sfarfallii, e il fuoco resta dov'era.
pub fn metti(el: Option<HtmlElement>, html: &str) {
    let Some(el) = el else { return };
    if prop(&el, "_html").as_string().as_deref() == Some(html) {
        return;
    }
    let chi: Option<HtmlElement> = documento().active_element().filter(|a| el.contains(Some(a))).map(JsCast::unchecked_into);
    let segno = chi.as_ref().and_then(|c| if c.id().is_empty() { c.dato("marca").map(|m| format!(r#"[data-marca="{}"]"#, sel(&m))) } else { Some(format!("#{}", sel(&c.id()))) });
    let scritto = chi.filter(|c| c.tag_name() == "INPUT").map(|c| (valore(&c), prop(&c, "selectionStart")));
    el.html(html);
    metti_prop(&el, "_html", html);
    let Some(nuovo) = segno.and_then(|s| dentro(&el, &s)) else { return };
    nuovo.fuoco_fermo();
    if let Some((testo, punto)) = scritto {
        metti_prop(&nuovo, "value", testo);
        if punto.as_f64().is_some() {
            chiama(&nuovo, "setSelectionRange", &[punto.clone(), punto]);
        }
    }
}

// --- Eventi e tempo -----------------------------------------------------------------------

pub fn quando_succede(su: &EventTarget, evento: &str, in_discesa: bool, fai: impl FnMut(Event) + 'static) {
    let c = Closure::<dyn FnMut(Event)>::new(fai);
    let _ = su.add_event_listener_with_callback_and_bool(evento, c.as_ref().unchecked_ref(), in_discesa);
    c.forget(); // dura quanto la pagina
}

pub fn ascolta(evento: &str, fai: impl FnMut(Event) + 'static) {
    quando_succede(&documento(), evento, false, fai);
}

pub fn dopo(ms: i32, fai: impl FnOnce() + 'static) -> i32 {
    finestra().set_timeout_with_callback_and_timeout_and_arguments_0(Closure::once_into_js(fai).unchecked_ref(), ms).unwrap_or(0)
}

pub fn lascia_stare(timer: i32) {
    finestra().clear_timeout_with_handle(timer);
}

pub async fn aspetta(promessa: js_sys::Promise) -> Result<JsValue, JsValue> {
    JsFuture::from(promessa).await
}

pub fn intanto(fai: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(fai);
}

pub async fn pausa(ms: i32) {
    let _ = aspetta(js_sys::Promise::new(&mut |si, _| {
        let _ = finestra().set_timeout_with_callback_and_timeout_and_arguments_0(&si, ms);
    }))
    .await;
}

pub type Lavoro = Pin<Box<dyn Future<Output = ()>>>;

/// Più lavori nello stesso momento: finisce quando sono finiti tutti.
pub async fn insieme(lavori: Vec<Lavoro>) {
    let promesse: Vec<_> = lavori
        .into_iter()
        .map(|l| {
            wasm_bindgen_futures::future_to_promise(async move {
                l.await;
                Ok(JsValue::UNDEFINED)
            })
        })
        .collect();
    for p in promesse {
        let _ = aspetta(p).await;
    }
}

/// Un lavoro che può andare storto: se succede si dice perché.
pub fn prova(fai: impl Future<Output = R<()>> + 'static) {
    intanto(async move {
        if let Err(e) = fai.await {
            avvisa(&e);
        }
    });
}

// --- Il programma --------------------------------------------------------------------------

pub async fn api(metodo: &str, percorso: &str, corpo: Option<Value>) -> R<Value> {
    let come = web_sys::RequestInit::new();
    come.set_method(metodo);
    let teste = web_sys::Headers::new().map_err(motivo)?;
    teste.set("Content-Type", "application/json").map_err(motivo)?;
    come.set_headers(&teste);
    if let Some(c) = corpo {
        come.set_body(&c.to_string().into());
    }
    let r: web_sys::Response = aspetta(finestra().fetch_with_str_and_init(percorso, &come)).await.map_err(motivo)?.unchecked_into();
    let testo = match r.text() {
        Ok(p) => aspetta(p).await.ok().and_then(|t| t.as_string()).unwrap_or_default(),
        Err(_) => String::new(),
    };
    let dati: Value = serde_json::from_str(&testo).unwrap_or_else(|_| json!({}));
    if !r.ok() {
        return Err(dati["detail"].as_str().map_or_else(|| format!("Errore {}", r.status()), Into::into));
    }
    Ok(dati)
}

pub async fn prendi(percorso: &str) -> R<Value> {
    api("GET", percorso, None).await
}

pub async fn manda(percorso: &str, corpo: Value) -> R<Value> {
    api("POST", percorso, Some(corpo)).await
}

pub fn motivo(e: JsValue) -> String {
    prop(&e, "message").as_string().or_else(|| e.as_string()).unwrap_or_else(|| "Qualcosa è andato storto".into())
}

fn messaggio(testo: &str, classe: &str) {
    thread_local!(static TIMER: std::cell::Cell<i32> = const { std::cell::Cell::new(0) });
    let Some(box_) = uno("#avviso") else { return };
    box_.testo(testo);
    box_.set_class_name(classe);
    box_.nascondi(false);
    lascia_stare(TIMER.get());
    TIMER.set(dopo(6000, move || box_.nascondi(true)));
}

pub fn avvisa(testo: &str) {
    messaggio(testo, "avviso ");
}

pub fn informa(testo: &str) {
    messaggio(testo, "avviso info");
}

/// Il pulsante gira finché non è finita.
pub async fn con_attesa(bottone: Option<HtmlElement>, fai: impl Future<Output = R<()>>) {
    if let Some(b) = &bottone {
        b.abilita(false);
        b.classe("attesa", true);
    }
    if let Err(e) = fai.await {
        avvisa(&e);
    }
    if let Some(b) = &bottone {
        b.abilita(true);
        b.classe("attesa", false);
    }
}

pub fn dialogo(sel: &str) -> Option<web_sys::HtmlDialogElement> {
    uno(sel).map(JsCast::unchecked_into)
}

pub struct Domanda<'a> {
    pub titolo: &'a str,
    pub testo: &'a str,
    pub campo: Option<&'a str>,
    pub conferma: &'a str,
    pub pericolo: bool,
}

impl Default for Domanda<'_> {
    fn default() -> Self {
        Domanda { titolo: "", testo: "", campo: None, conferma: "Conferma", pericolo: false }
    }
}

/// Finestra di conferma o di richiesta di un testo. Restituisce il testo, oppure niente se si annulla.
pub async fn chiedi(d: Domanda<'_>) -> Option<String> {
    let (finestrella, campo) = (dialogo("#dialogo-domanda")?, uno("#domanda-campo")?);
    uno("#domanda-titolo")?.testo(d.titolo);
    uno("#domanda-testo")?.testo(d.testo);
    uno("#domanda-testo")?.nascondi(d.testo.is_empty());
    campo.nascondi(d.campo.is_none());
    metti_prop(&campo, "value", d.campo.unwrap_or(""));
    uno("#domanda-ok")?.testo(d.conferma);
    uno("#domanda-ok")?.set_class_name(if d.pericolo { "btn btn-rec" } else { "btn btn-primario" });
    finestrella.show_modal().ok()?;
    if d.campo.is_some() {
        chiama(&campo, "select", &[]);
    }
    let chiusa = js_sys::Promise::new(&mut |risolvi, _| {
        let una = web_sys::AddEventListenerOptions::new();
        una.set_once(true);
        let _ = finestrella.add_event_listener_with_callback_and_add_event_listener_options("close", &risolvi, &una);
    });
    let _ = aspetta(chiusa).await;
    (finestrella.return_value() == "ok").then(|| if d.campo.is_some() { valore(&campo).trim().to_string() } else { "sì".into() })
}

pub async fn conferma(titolo: &str, testo: &str, conferma: &str, pericolo: bool) -> bool {
    chiedi(Domanda { titolo, testo, conferma, pericolo, campo: None }).await.is_some()
}

/// I file scelti in un campo, che poi si svuota: così si può riscegliere lo stesso.
pub fn file_scelti(campo: &Element) -> Vec<File> {
    let v = elenco_file(&prop(campo, "files"));
    metti_prop(campo, "value", "");
    v
}

pub fn elenco_file(v: &JsValue) -> Vec<File> {
    if v.is_falsy() { vec![] } else { Array::from(v).iter().map(JsCast::unchecked_into).collect() }
}

/// Il contenuto di un file come indirizzo `data:`, o come testo.
pub async fn leggi_file(file: &File, come_testo: bool) -> R<String> {
    let nome = file.name();
    let errore = |_| format!("Non riesco a leggere {nome}");
    if come_testo {
        return Ok(aspetta(file.text()).await.map_err(errore)?.as_string().unwrap_or_default());
    }
    let lettore = Reflect::construct(prop(&finestra(), "FileReader").unchecked_ref::<Function>(), &Array::new()).map_err(errore)?;
    let letto = js_sys::Promise::new(&mut |si, no| {
        metti_prop(&lettore, "onload", si);
        metti_prop(&lettore, "onerror", no);
        chiama(&lettore, "readAsDataURL", &[file.into()]);
    });
    aspetta(letto).await.map_err(errore)?;
    Ok(prop(&lettore, "result").as_string().unwrap_or_default())
}

/// I campi di un modulo, coi loro nomi.
pub fn dati_modulo(modulo: &HtmlElement) -> serde_json::Map<String, Value> {
    web_sys::FormData::new_with_form(modulo.unchecked_ref())
        .ok()
        .and_then(|d| chiama(&prop(&finestra(), "Object"), "fromEntries", &[d.into()]))
        .and_then(|d| js_sys::JSON::stringify(&d).ok())
        .and_then(|t| serde_json::from_str(&String::from(t)).ok())
        .unwrap_or_default()
}

// --- Date e numeri nella lingua di chi legge -------------------------------------------------

pub fn adesso() -> f64 {
    js_sys::Date::now()
}

fn opzioni(come: &str) -> JsValue {
    js_sys::JSON::parse(come).unwrap_or_default()
}

/// `metodo`: toLocaleDateString, toLocaleTimeString o toLocaleString.
pub fn data(d: &JsValue, metodo: &str, come: &str) -> String {
    let d = js_sys::Date::new(d);
    chiama(&d, metodo, &[crate::traduci::locale().into(), opzioni(come)]).and_then(|v| v.as_string()).unwrap_or_default()
}

pub fn n_locale(n: f64, come: &str) -> String {
    // un numero nudo non è un oggetto: il metodo si prende dal suo prototipo
    let n_ = JsValue::from(n);
    let metodo = prop(&js_sys::Object::get_prototype_of(&n_), "toLocaleString").dyn_into::<js_sys::Function>().ok();
    metodo.and_then(|m| m.call2(&n_, &crate::traduci::locale().into(), &opzioni(come)).ok()?.as_string()).unwrap_or_else(|| cifra(n))
}

pub fn quando(secondi: f64) -> String {
    let minuti = ((adesso() / 1000.0 - secondi) / 60.0).round();
    let ore = (minuti / 60.0).round();
    if minuti < 1.0 {
        "adesso".into()
    } else if minuti < 60.0 {
        format!("{minuti} min fa")
    } else if ore < 24.0 {
        format!("{ore} {} fa", if ore == 1.0 { "ora" } else { "ore" })
    } else {
        data(&(secondi * 1000.0).into(), "toLocaleDateString", r#"{"day":"numeric","month":"short"}"#)
    }
}
