//! Le pagine sono scritte in italiano. Qui si traducono mentre compaiono, prima che si vedano: vale allo stesso modo
//! per i testi della pagina e per i messaggi che arrivano dal programma.
//!
//! Nei dizionari (web/lingue/*.json) {n} è un numero e {0}, {1}… un pezzo qualunque, che a sua volta si traduce.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use regex_lite::Regex;
use web_sys::{MutationObserver, MutationObserverInit, MutationRecord, Node};

use crate::base::*;

struct Modello {
    re: Regex,
    suo: String,
    posti: Vec<char>,
    inizio: Option<char>,
    peso: usize,
    /// La prima e l'ultima parte fissa: chi non le ha non serve provarlo con `re`.
    testa: String,
    coda: String,
}

struct Traduttore {
    lingua: String,
    testi: HashMap<String, String>,
    modelli: Vec<Modello>,
    pronti: RefCell<HashMap<String, String>>,
    mancanti: RefCell<BTreeSet<String>>,
}

thread_local!(static T: RefCell<Option<Rc<Traduttore>>> = const { RefCell::new(None) });

fn attivo() -> Option<Rc<Traduttore>> {
    T.with_borrow(|t| t.clone())
}

pub fn lingua() -> String {
    attivo().map_or("it".into(), |t| t.lingua.clone())
}

pub fn locale() -> &'static str {
    match lingua().as_str() {
        "en" => "en-US",
        "fr" => "fr-FR",
        "de" => "de-DE",
        "es" => "es-ES",
        _ => "it-IT",
    }
}

pub fn traduci(testo: &str) -> String {
    attivo().map_or_else(|| testo.into(), |t| t.traduci(testo))
}

/// Per la console: cosa non ha ancora una traduzione.
pub fn mancanti() -> Vec<String> {
    attivo().map(|t| t.mancanti.borrow().iter().cloned().collect()).unwrap_or_default()
}

fn ha_lettere(t: &str) -> bool {
    t.chars().any(char::is_alphabetic)
}

const NUMERO: &str = r"([~<]?\s?\$?\d[\d.,:]*|\?)";

impl Modello {
    fn nuovo(it: &str, suo: &str) -> Option<Modello> {
        let segnaposto = crate::rx!(r"\{(\w)\}");
        let (mut posti, mut forma, mut da, mut fissi) = (vec![], String::new(), 0, vec![]);
        for m in segnaposto.captures_iter(it) {
            let tutto = m.get(0)?;
            let posto = m[1].chars().next()?;
            fissi.push(&it[da..tutto.start()]);
            forma += &regex_lite::escape(&it[da..tutto.start()]);
            forma += if posto == 'n' { NUMERO } else { r"([\s\S]+?)" };
            posti.push(posto);
            da = tutto.end();
        }
        fissi.push(&it[da..]);
        forma += &regex_lite::escape(&it[da..]);
        // la prima lettera può essere maiuscola o minuscola: lo stesso testo apre una frase o ci sta in mezzo
        let inizio = it.chars().next().filter(|c| c.is_alphabetic());
        let forma = match inizio {
            Some(c) => format!("^[{}{}]{}$", c.to_lowercase(), c.to_uppercase(), &forma[c.len_utf8()..]),
            None => format!("^{forma}$"),
        };
        let testa = &fissi[0][inizio.map_or(0, char::len_utf8).min(fissi[0].len())..];
        Some(Modello { re: Regex::new(&forma).ok()?, suo: suo.into(), posti, inizio, peso: segnaposto.replace_all(it, "").chars().count(), testa: testa.into(), coda: fissi.last()?.to_string() })
    }

    fn forse(&self, t: &str) -> bool {
        let senza_prima = if self.inizio.is_some() { t.char_indices().nth(1).map_or("", |(i, _)| &t[i..]) } else { t };
        senza_prima.starts_with(&self.testa) && t.ends_with(&self.coda)
    }
}

impl Traduttore {
    fn esatto(&self, t: &str) -> Option<String> {
        if let Some(x) = self.testi.get(t) {
            return Some(x.clone());
        }
        let (basso, alto) = (minuscola(t), maiuscola(t));
        if basso != t && let Some(x) = self.testi.get(&basso) {
            return Some(maiuscola(x));
        }
        if alto != t && let Some(x) = self.testi.get(&alto) {
            return Some(if self.lingua == "de" { x.clone() } else { minuscola(x) });
        }
        None
    }

    fn frase(&self, t: &str, livello: u8) -> Option<String> {
        if !ha_lettere(t) {
            return Some(t.into());
        }
        if let Some(x) = self.esatto(t) {
            return Some(x);
        }
        let punto = ["...", "…", ".", ":"].iter().find_map(|p| t.strip_suffix(p).filter(|x| !x.is_empty()).map(|x| (x, *p)));
        match punto {
            Some((prima, segno)) => {
                if let Some(x) = self.esatto(prima) {
                    return Some(x + segno);
                }
            }
            None => {
                if let Some(x) = self.esatto(&format!("{t}.")) {
                    return Some(x.strip_suffix('.').unwrap_or(&x).into());
                }
            }
        }
        if livello > 3 {
            return None;
        }
        for m in self.modelli.iter().filter(|m| m.forse(t)) {
            let Some(trovati) = m.re.captures(t) else { continue };
            let (mut pezzi, mut numeri) = (HashMap::new(), std::collections::VecDeque::new());
            for (i, p) in m.posti.iter().enumerate() {
                let x = &trovati[i + 1];
                if *p == 'n' {
                    numeri.push_back(x.to_string());
                } else {
                    pezzi.insert(*p, self.frase(x, livello + 1).unwrap_or_else(|| x.into()));
                }
            }
            let suo = crate::rx!(r"( de )?\{(\w)\}").replace_all(&m.suo, |c: &regex_lite::Captures| {
                let p = c[2].chars().next().unwrap_or('n');
                let pezzo = if p == 'n' { numeri.pop_front().unwrap_or_default() } else { pezzi.get(&p).cloned().unwrap_or_default() };
                let di = c.get(1).map_or("", |x| x.as_str());
                let vocale = pezzo.to_lowercase().starts_with(['a', 'e', 'i', 'o', 'u', 'h', 'à', 'â', 'é', 'è', 'ê', 'î', 'ô', 'û']);
                format!("{}{pezzo}", if self.lingua == "fr" && !di.is_empty() && vocale { " d'" } else { di })
            });
            let mia = t.chars().next();
            return Some(if m.inizio.is_some() && m.inizio != mia && self.lingua != "de" {
                if mia.is_some_and(|c| c.is_uppercase() || !c.is_lowercase()) { maiuscola(&suo) } else { minuscola(&suo) }
            } else {
                suo.into_owned()
            });
        }
        if let Some((prima, segno)) = punto && let Some(x) = self.frase(prima, livello + 1) {
            return Some(x + segno);
        }
        for taglio in [". ", ": ", "; ", ", "] {
            if !t.contains(taglio) {
                continue;
            }
            if let Some(parti) = t.split(taglio).map(|p| self.frase(p, livello + 1)).collect::<Option<Vec<_>>>() {
                let tra = if self.lingua == "fr" && taglio.starts_with([':', ';']) { format!("\u{a0}{taglio}") } else { taglio.into() };
                return Some(parti.join(&tra));
            }
        }
        None
    }

    fn traduci(&self, testo: &str) -> String {
        if testo.is_empty() || testo.chars().count() > 900 || !ha_lettere(testo) {
            return testo.into();
        }
        if let Some(x) = self.pronti.borrow().get(testo) {
            return x.clone();
        }
        // davanti possono esserci spazi e un simbolo («⚠️ …»), dietro spazi: si rimettono com'erano
        let senza_coda = testo.trim_end();
        let dopo = &testo[senza_coda.len()..];
        let mut cuore = senza_coda.trim_start();
        if let Some((segno, resto)) = cuore.split_once(char::is_whitespace)
            && !segno.is_empty()
            && !segno.chars().any(|c| c.is_alphanumeric() || "«\"“'~<$(#?+".contains(c))
        {
            cuore = resto.trim_start();
        }
        let prima = &senza_coda[..senza_coda.len() - cuore.len()];
        let suo = match self.frase(&cuore.split_whitespace().collect::<Vec<_>>().join(" "), 0) {
            None => {
                self.mancanti.borrow_mut().insert(cuore.into());
                testo.into()
            }
            // «Manca un minuto» può cominciare con un pezzo minuscolo
            Some(x) => format!("{prima}{}{dopo}", if cuore.starts_with(char::is_uppercase) { maiuscola(&x) } else { x }),
        };
        let mut pronti = self.pronti.borrow_mut();
        if pronti.len() > 4000 {
            pronti.clear(); // tempi e percentuali cambiano di continuo
        }
        pronti.insert(testo.into(), suo.clone());
        suo
    }

    fn testo(&self, nodo: &web_sys::CharacterData) {
        let padre: Option<HtmlElement> = nodo.parent_element().map(JsCast::unchecked_into);
        if padre.as_ref().is_some_and(|p| p.risali(SUOI).is_some()) {
            return;
        }
        let ora = nodo.data();
        // la stessa parola può volerne due diverse: «Film» nel menu sono tanti, nella scheda è uno
        let suo = padre.and_then(|p| p.dato("voce")).filter(|v| !v.is_empty()).and_then(|v| self.testi.get(&v).cloned()).unwrap_or_else(|| self.traduci(&ora));
        if suo != ora {
            nodo.set_data(&suo);
        }
    }

    fn attributi(&self, el: &HtmlElement) {
        if el.risali(r#"[translate="no"]"#).is_some() {
            return;
        }
        for a in ATTRIBUTI {
            if let Some(ora) = el.get_attribute(a).filter(|x| !x.is_empty()) {
                let suo = self.traduci(&ora);
                if suo != ora {
                    el.a_attr(a, &suo);
                }
            }
        }
    }

    fn tutto(&self, radice: Node) {
        match radice.node_type() {
            Node::TEXT_NODE => self.testo(radice.unchecked_ref()),
            Node::ELEMENT_NODE => {
                self.attributi(radice.unchecked_ref());
                // 5: elementi e testi
                let Ok(giro) = documento().create_tree_walker_with_what_to_show(&radice, 5) else { return };
                while let Ok(Some(n)) = giro.next_node() {
                    if n.node_type() == Node::TEXT_NODE { self.testo(n.unchecked_ref()) } else { self.attributi(n.unchecked_ref()) }
                }
            }
            _ => {}
        }
    }
}

/// Quello che ha scritto il cliente, o la troupe per il suo film, resta com'è.
const SUOI: &str = r#"[translate="no"], script, style, pre, code, textarea, .toccabile, .nome-film, .logline, .en"#;
const ATTRIBUTI: [&str; 4] = ["title", "aria-label", "placeholder", "alt"];

/// `dati`: {"lingua": "en", "testi": {…}}. Da qui in poi la pagina si traduce da sé.
pub fn accendi(dati: &Value) {
    let lingua = dati.s("lingua");
    let Some(radice) = documento().document_element() else { return };
    let _ = radice.set_attribute("lang", &lingua);
    if lingua == "it" {
        return;
    }
    let testi: HashMap<String, String> = dati["testi"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), parola(v))).collect();
    // nell'ordine del dizionario: a parità di peso vince chi viene prima
    let mut modelli: Vec<Modello> = dati["testi"].as_object().into_iter().flatten().filter(|(k, _)| k.contains('{')).filter_map(|(k, v)| Modello::nuovo(k, &parola(v))).filter(|m| !m.posti.is_empty() && m.peso > 1).collect();
    modelli.sort_by_key(|m| std::cmp::Reverse(m.peso));
    let t = Rc::new(Traduttore { lingua, testi, modelli, pronti: Default::default(), mancanti: Default::default() });
    T.set(Some(t.clone()));
    t.tutto(radice.clone().into());
    let segui = Closure::<dyn FnMut(js_sys::Array, MutationObserver)>::new(move |cambi: js_sys::Array, guarda: MutationObserver| {
        for c in cambi.iter().map(|c| c.unchecked_into::<MutationRecord>()) {
            match c.type_().as_str() {
                "childList" => {
                    let nuovi = c.added_nodes();
                    (0..nuovi.length()).filter_map(|i| nuovi.item(i)).for_each(|n| t.tutto(n));
                }
                "characterData" => c.target().iter().for_each(|n| t.testo(n.unchecked_ref())),
                _ => c.target().iter().for_each(|n| t.attributi(n.unchecked_ref())),
            }
        }
        guarda.take_records(); // le scritture appena fatte da qui non vanno rilette
    });
    let come = MutationObserverInit::new();
    come.set_subtree(true);
    come.set_child_list(true);
    come.set_character_data(true);
    come.set_attributes(true);
    come.set_attribute_filter(&ATTRIBUTI.iter().map(|a| JsValue::from(*a)).collect::<js_sys::Array>());
    if let Ok(guarda) = MutationObserver::new(segui.as_ref().unchecked_ref()) {
        let _ = guarda.observe_with_options(&radice, &come);
    }
    segui.forget();
}
