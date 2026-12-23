//! Le lingue di Troupe. I testi nascono in italiano; i dizionari sono gli stessi delle pagine, che traducono da sé anche
//! i messaggi in arrivo da qui: `t` serve solo a quello che non passa da una pagina (menu, domande di sistema, copione).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use serde_json::Value;

use crate::base::*;

pub const CHIAVE: &str = "TROUPE_LINGUA";

pub struct Lingua {
    pub codice: &'static str,
    /// Come la chiama un italiano: le istruzioni degli agenti sono in italiano.
    pub nome: &'static str,
    testi: &'static str,
}

pub static LINGUE: [Lingua; 5] = [
    Lingua { codice: "it", nome: "italiano", testi: "{}" },
    Lingua { codice: "en", nome: "inglese", testi: include_str!("../../troupe/web/lingue/en.json") },
    Lingua { codice: "fr", nome: "francese", testi: include_str!("../../troupe/web/lingue/fr.json") },
    Lingua { codice: "de", nome: "tedesco", testi: include_str!("../../troupe/web/lingue/de.json") },
    Lingua { codice: "es", nome: "spagnolo", testi: include_str!("../../troupe/web/lingue/es.json") },
];

/// La prima lingua che Troupe conosce in un elenco come «pt-BR, fr-FR;q=0.9, en;q=0.8».
fn prima_nota(elenco: &str) -> Option<usize> {
    elenco.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '=' && c != '.' && c != '_')
        .find_map(|p| LINGUE.iter().position(|l| p.get(..2).is_some_and(|x| x.eq_ignore_ascii_case(l.codice)) && !p[2..].starts_with(|c: char| c.is_ascii_alphanumeric())))
}

fn del_sistema() -> usize {
    static LETTA: OnceLock<usize> = OnceLock::new();
    *LETTA.get_or_init(|| {
        let mut detta = String::new();
        if cfg!(target_os = "macos") {
            detta = comando("defaults").args(["read", "-g", "AppleLanguages"]).output().map(|u| String::from_utf8_lossy(&u.stdout).into_owned()).unwrap_or_default();
        }
        prima_nota(&detta).or_else(|| prima_nota(&env("LANG"))).unwrap_or(1) // chi parla un'altra lingua trova l'inglese
    })
}

/// Quella del browser, saputa alla prima pagina: vale finché non se ne sceglie una nelle impostazioni.
static DEL_BROWSER: AtomicUsize = AtomicUsize::new(usize::MAX);

pub fn attiva() -> &'static Lingua {
    let scelta = env(CHIAVE);
    LINGUE.iter().find(|l| l.codice == scelta).unwrap_or_else(|| {
        let b = DEL_BROWSER.load(Ordering::Relaxed);
        LINGUE.get(b).unwrap_or_else(|| &LINGUE[del_sistema()])
    })
}

/// lingua.js: la lingua e i testi per le pagine.
pub fn pagina(del_browser: &str) -> String {
    if !del_browser.is_empty() {
        DEL_BROWSER.store(prima_nota(del_browser).unwrap_or(1), Ordering::Relaxed);
    }
    let l = attiva();
    format!("const LINGUA = \"{}\";\nconst TESTI = {};\n", l.codice, l.testi)
}

/// Un testo nella lingua attiva; se manca nel dizionario resta in italiano. Si cerca riga per riga, senza tenere
/// in memoria un dizionario che serve di rado.
pub fn t(testo: &str) -> String {
    traduci(testo, attiva())
}

fn traduci(testo: &str, lingua: &Lingua) -> String {
    let chiave = format!("\n{}: ", Value::from(testo));
    lingua.testi.find(&chiave)
        .and_then(|i| lingua.testi[i + chiave.len()..].lines().next())
        .and_then(|r| serde_json::from_str(r.trim_end_matches(',')).ok())
        .unwrap_or_else(|| testo.trim_end_matches(" (menu)").into()) // «Annulla» del menu non è quello dei pulsanti
}

/// Cosa sapere sulla lingua, per chi scrive il film. `impostazioni` sono quelle del film: la lingua resta quella di quando è nato.
pub fn regola(impostazioni: &Value) -> String {
    let l = st(impostazioni, "lingua_testi");
    if l.is_empty() || l == LINGUE[0].nome {
        return String::new();
    }
    format!("\n\nLINGUA DI LAVORO: il cliente legge in {l}. Tutto ciò che le istruzioni ti chiedono di scrivere in italiano (titolo, storia, \
domande, note, motivi, problemi) scrivilo in {l}. Non cambiare i nomi dei campi JSON né i valori fissi indicati nelle istruzioni \
(es. «Voce narrante»), e lascia in inglese ciò che ti è chiesto in inglese.")
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn riconosce_la_lingua() {
        assert_eq!(prima_nota("fr-FR,fr;q=0.9,en;q=0.8"), Some(2));
        assert_eq!(prima_nota("pt-BR, de;q=0.5"), Some(3));
        assert_eq!(prima_nota("(\n    \"es-ES\",\n    \"it-IT\"\n)"), Some(4));
        assert_eq!(prima_nota("it_IT.UTF-8"), Some(0));
        assert_eq!(prima_nota("ja, zh;q=0.9"), None);
    }

    /// Ogni dizionario ha gli stessi testi, con gli stessi segnaposto, e il cercatore li trova uno per uno.
    #[test]
    fn dizionari_completi() {
        let leggi = |l: &Lingua| serde_json::from_str::<serde_json::Map<String, Value>>(l.testi).unwrap();
        let segnaposto = |t: &str| {
            let mut v: Vec<String> = t.split('{').skip(1).filter_map(|p| p.split_once('}').map(|x| x.0.into())).collect();
            v.sort();
            v
        };
        let inglese = leggi(&LINGUE[1]);
        for l in &LINGUE[1..] {
            let suo = leggi(l);
            assert_eq!(suo.len(), inglese.len(), "{}", l.codice);
            for (it, x) in &suo {
                let x = x.as_str().unwrap();
                assert!(inglese.contains_key(it), "{}: {it}", l.codice);
                assert_eq!(segnaposto(it), segnaposto(x), "{}: {it}", l.codice);
                assert_eq!(traduci(it, l), x, "{}", l.codice);
            }
        }
    }

    #[test]
    fn regola_solo_per_gli_altri() {
        assert_eq!(regola(&serde_json::json!({})), "");
        assert!(regola(&serde_json::json!({"lingua_testi": "francese"})).contains("legge in francese"));
    }
}
