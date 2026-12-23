//! Le modifiche a mano: ogni testo del film si cambia dalla pagina, senza passare dagli agenti e senza spendere.
//!
//! Un ritocco arriva dappertutto dove si può fare con certezza (un nome cambia in tutto il film, una battuta anche
//! nell'inquadratura e nel prompt che la contengono). Quello che resta indietro finisce in bibbia["da_riportare"]:
//! la pagina lo dice, e la troupe lo sistema solo se il cliente lo chiede.

use serde_json::{json, Value};

use crate::agenti::AGENTI;
use crate::base::*;
use crate::rx;
use crate::studio::{battuta_di, compare, nomi_di, personaggi_della_foto, primo_nome, NARRATORE};

/// Campo, come si chiama, chi deve adeguarsi, se si può lasciare vuoto. «#» è la posizione nell'elenco.
static CAMPI: [(&str, &str, &str, bool); 32] = [
    ("brief.titolo", "Il titolo", "", false),
    ("brief.logline", "La frase che riassume il film", "", true),
    ("sceneggiatura.scene.#.luogo", "Il luogo", "regia", false),
    ("sceneggiatura.scene.#.momento", "Il momento", "regia", true),
    ("sceneggiatura.scene.#.cosa_succede", "Cosa succede", "regia", false),
    ("sceneggiatura.personaggi.#.nome", "Il nome", "", false),
    ("sceneggiatura.personaggi.#.ruolo", "Il ruolo", "", true),
    ("sceneggiatura.personaggi.#.carattere", "Il carattere", "prompt", true),
    ("dialoghi.battute.#.personaggio", "Chi parla", "", false),
    ("dialoghi.battute.#.battuta", "La battuta", "", false),
    ("dialoghi.battute.#.tono", "Il tono", "prompt", true),
    ("casting.personaggi.#.scheda_visiva_en", "L'aspetto", "prompt", true),
    ("casting.personaggi.#.recitazione", "La recitazione", "prompt", true),
    ("art_department.ambienti.#.ambiente_en", "L'ambiente", "prompt", true),
    ("art_department.costumi.#.costume_en", "Il costume", "prompt", true),
    ("fotografia.stile_generale", "Lo stile", "prompt", true),
    ("fotografia.palette", "La palette", "prompt", true),
    ("fotografia.pellicola_o_look", "La pellicola", "prompt", true),
    ("fotografia.color_grading", "Il color grading", "prompt", true),
    ("luci.schema_generale", "Le luci", "prompt", true),
    ("regia.inquadrature.#.azione", "L'azione", "prompt", false),
    ("regia.inquadrature.#.battuta", "La battuta", "", true),
    ("regia.inquadrature.#.durata_secondi", "La durata", "", false),
    ("regia.inquadrature.#.piano", "Il piano", "prompt", true),
    ("regia.inquadrature.#.movimento_camera", "La camera", "prompt", true),
    ("regia.inquadrature.#.recitazione", "La recitazione", "prompt", true),
    ("fotografia.inquadrature.#.ottica", "L'ottica", "prompt", true),
    ("fotografia.inquadrature.#.composizione", "La composizione", "prompt", true),
    ("luci.inquadrature.#.luce", "La luce", "prompt", true),
    ("prompt.inquadrature.#.prompt", "Il prompt", "", false),
    ("prompt.inquadrature.#.primo_fotogramma", "Il primo fotogramma", "", true),
    ("prompt.inquadrature.#.ultimo_fotogramma", "L'ultimo fotogramma", "", true),
];
const PER_INQUADRATURA: [&str; 4] = ["regia", "fotografia", "luci", "prompt"];
const DURATA_MASSIMA: i64 = 60;

/// Chi lavora per riportare un ritocco: dalla scena in giù cambia la regia, da un costume in giù bastano i prompt.
fn catena(a: &Value) -> &'static [&'static str] {
    match a.as_str() {
        Some("casting") => &["casting", "prompt", "supervisione", "continuity"],
        Some("regia") => &["regia", "fotografia", "luci", "prompt", "supervisione", "continuity"],
        _ => &["prompt", "supervisione", "continuity"],
    }
}

fn pulita(battuta: &str) -> String {
    battuta.split(|c| !di_parola(c)).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ").to_lowercase()
}

pub fn da_riportare(bibbia: &mut Value, cosa: &str, a: &str) {
    let voce = json!({"cosa": cosa, "a": a});
    if let Some(v) = assicura(bibbia, "da_riportare", json!([])).as_array_mut().filter(|v| !v.contains(&voce)) {
        v.push(voce);
    }
}

/// Quello che non c'è più non va riportato da nessuna parte.
fn scorda(bibbia: &mut Value, fine: &[String]) {
    if let Some(v) = bibbia.get_mut("da_riportare").and_then(Value::as_array_mut) {
        v.retain(|r| !fine.iter().any(|f| s(r, "cosa").ends_with(f)));
    }
}

/// Gli agenti che hanno appena lavorato hanno letto i testi nuovi: quelli non sono più indietro.
pub fn riportato(bibbia: &mut Value, fatti: &[&str]) {
    let mut resto = togli_campo(bibbia, "da_riportare").unwrap_or_default();
    if let Some(v) = resto.as_array_mut() {
        v.retain(|r| !catena(&r["a"]).iter().all(|c| fatti.contains(c)));
        if !v.is_empty() {
            bibbia["da_riportare"] = resto;
        }
    }
}

pub fn chi_adegua(bibbia: &Value) -> Vec<String> {
    let servono: Vec<&str> = lista(bibbia, "da_riportare").iter().flat_map(|r| catena(&r["a"])).copied().collect();
    AGENTI.iter().filter(|a| servono.contains(&a.chiave)).map(|a| a.chiave.into()).collect()
}

pub fn minuscola(testo: &str) -> String {
    let mut c = testo.chars();
    c.next().map_or(String::new(), |x| x.to_lowercase().chain(c).collect())
}

/// Le cose da riportare, in fila.
pub fn cose(bibbia: &Value, separate_da: &str) -> String {
    lista(bibbia, "da_riportare").iter().map(|r| minuscola(s(r, "cosa"))).collect::<Vec<_>>().join(separate_da)
}

/// Cosa dire agli agenti che riportano i ritocchi.
pub fn richiesta(bibbia: &Value) -> String {
    format!(
        "il cliente ha cambiato a mano questi testi, che nella bibbia trovi già nuovi: {}. \
         Adegua il tuo lavoro a quei cambiamenti e solo a quelli. Tutto il resto lascialo identico, parola per parola, \
         con le stesse inquadrature e gli stessi numeri: molti testi li ha scritti il cliente.",
        cose(bibbia, "; ")
    )
}

/// L'oggetto che sta in fondo a una strada: «dialoghi.battute.2».
fn in_fondo<'a>(bibbia: &'a mut Value, strada: &[&str]) -> Option<&'a mut Value> {
    let mut qui = bibbia;
    for passo in strada {
        qui = match qui {
            Value::Array(a) => a.get_mut(passo.parse::<usize>().ok()?)?,
            Value::Object(o) => o.get_mut(*passo)?,
            _ => return None,
        };
    }
    qui.is_object().then_some(qui)
}

/// A cosa appartiene un testo: serve a dire «L'aspetto di Iside», non «scheda_visiva_en».
fn di_chi(campo: &str, o: &Value) -> String {
    if campo.starts_with("sceneggiatura.personaggi") || campo.starts_with("casting") {
        format!(" di {}", st(o, "nome"))
    } else if campo.contains(".costumi.") {
        format!(" di {}", st(o, "personaggio"))
    } else if campo.contains(".scene.") {
        format!(" nella scena {}", parola(&o["numero"]))
    } else if campo.contains(".ambienti.") || campo.starts_with("dialoghi") {
        format!(" nella scena {}", parola(&o["scena"]))
    } else if campo.contains(".inquadrature.") {
        format!(" dell'inquadratura {}", parola(&o["numero"]))
    } else {
        String::new()
    }
}

/// Cambia un testo e quello che ne dipende. Restituisce cosa è cambiato, in parole. `prima` è il testo che il cliente
/// aveva davanti: se nel frattempo è diventato un altro, il ritocco si rifiuta invece di finire nel posto sbagliato.
pub fn cambia(bibbia: &mut Value, dove: &str, valore: &str, prima: Option<&str>) -> R<String> {
    let campo = rx!(r"\.\d+\.").replace_all(dove, ".#.").into_owned();
    let Some((_, nome, a, vuoto)) = CAMPI.iter().find(|c| c.0 == campo) else { return detto("Questo testo non si può cambiare da qui.") };
    let mut strada: Vec<&str> = dove.split('.').collect();
    let chiave = strada.pop().unwrap_or("");
    let Some(oggetto) = in_fondo(bibbia, &strada) else { return detto("Questo testo non c'è più: ricarica la pagina.") };
    let (vecchio, nuovo) = (st(oggetto, chiave), valore.trim());
    if prima.is_some_and(|p| p.trim() != vecchio.trim()) {
        return detto("Questo testo è cambiato mentre lo scrivevi: ricarica la pagina e riprova.");
    }
    if nuovo.is_empty() && !vuoto {
        return detto(format!("{nome}: qui un testo serve, non può restare vuoto."));
    }
    let cosa = format!("{nome}{}", di_chi(&campo, oggetto));
    if nuovo == vecchio {
        return Ok(cosa);
    }
    let era = oggetto.clone();
    if chiave == "nome" {
        rinomina(bibbia, &vecchio, nuovo)?;
        return Ok(format!("Il nome di {vecchio}, che ora è {nuovo}"));
    }
    if chiave == "durata_secondi" {
        let Some(secondi) = nuovo.parse::<i64>().ok().filter(|x| (1..=DURATA_MASSIMA).contains(x)) else {
            return detto(format!("La durata è un numero di secondi, da 1 a {DURATA_MASSIMA}."));
        };
        for parte in ["regia", "prompt"] {
            dentro_mut(bibbia, parte, "inquadrature").iter_mut().filter(|i| i["numero"] == era["numero"]).for_each(|i| i["durata_secondi"] = secondi.into());
        }
        return Ok(cosa);
    }
    if campo == "dialoghi.battute.#.personaggio" && nuovo != NARRATORE && !nomi_di(bibbia, "sceneggiatura").iter().any(|x| x == nuovo) {
        return detto(format!("{nuovo} non è nel cast: prima aggiungi il personaggio."));
    }
    let mut adesso = era.clone();
    adesso[chiave] = nuovo.into();
    if let Some(o) = in_fondo(bibbia, &strada) {
        o[chiave] = nuovo.into();
    }
    if campo.starts_with("dialoghi") && chiave != "tono" {
        battuta_dal_copione(bibbia, &era, &adesso, &cosa);
    } else if campo == "regia.inquadrature.#.battuta" {
        battuta_dalla_regia(bibbia, &era, &adesso, &cosa);
    } else if !a.is_empty() && !(*a == "prompt" && !vecchio.is_empty() && nei_prompt(bibbia, &campo, &adesso, &vecchio, nuovo)) {
        da_riportare(bibbia, &cosa, a);
    }
    Ok(cosa)
}

/// Aspetto, costumi, ambienti e look stanno nei prompt parola per parola: dove ci sono si sostituiscono.
/// Vero se così sono a posto tutte le inquadrature che riguardano.
fn nei_prompt(bibbia: &mut Value, campo: &str, oggetto: &Value, vecchio: &str, nuovo: &str) -> bool {
    let punto = |t: &str| t.trim().trim_end_matches('.').to_string();
    let (vecchio, nuovo) = (punto(vecchio), punto(nuovo));
    if vecchio.chars().count() < 12 {
        return false; // troppo corto per sapere che è proprio lui
    }
    let chi = if vero(&oggetto["personaggio"]) { s(oggetto, "personaggio") } else { s(oggetto, "nome") };
    let numeri: Vec<i64> = dentro(bibbia, "prompt", "inquadrature").iter().map(|i| n(i, "numero")).collect();
    let riguarda: Vec<bool> = numeri
        .iter()
        .map(|x| {
            if campo.contains(".inquadrature.") {
                *x == n(oggetto, "numero")
            } else if campo.contains(".ambienti.") {
                crate::studio::regia_di(bibbia, *x)["scena"] == oggetto["scena"]
            } else {
                chi.is_empty() || compare(bibbia, chi, *x)
            }
        })
        .collect();
    let mut tutte = true;
    for (i, _) in dentro_mut(bibbia, "prompt", "inquadrature").iter_mut().zip(riguarda).filter(|x| x.1) {
        let mut trovato = false;
        for dove in ["prompt", "primo_fotogramma", "ultimo_fotogramma"] {
            if s(i, dove).contains(&vecchio) {
                i[dove] = s(i, dove).replace(&vecchio, &nuovo).into();
                trovato = true;
            }
        }
        tutte &= trovato;
    }
    tutte
}

// --- Battute -----------------------------------------------------------------

fn stessa_voce(uno: &str, altro: &str) -> bool {
    primo_nome(uno) == primo_nome(altro)
}

fn e_sua(inquadratura: &Value, chi: &str) -> bool {
    battuta_di(inquadratura).is_some_and(|b| stessa_voce(&b.0, chi))
}

/// Le inquadrature in cui `chi` dice proprio quella battuta: numero e parole come sono scritte lì.
fn inquadrature_con(bibbia: &Value, chi: &str, battuta: &str) -> Vec<(i64, String)> {
    let tutte = dentro(bibbia, "regia", "inquadrature").iter();
    tutte.filter_map(|i| battuta_di(i).map(|b| (n(i, "numero"), b))).filter(|(_, b)| stessa_voce(&b.0, chi) && pulita(&b.1) == pulita(battuta)).map(|(x, b)| (x, b.1)).collect()
}

fn battuta_scritta(chi: &str, battuta: &str) -> Value {
    if chi == NARRATORE { format!("«{battuta}»") } else { format!("{chi}: «{battuta}»") }.into()
}

fn scrivi_in_regia(bibbia: &mut Value, numero: i64, battuta: Value) {
    if let Some(i) = dentro_mut(bibbia, "regia", "inquadrature").iter_mut().find(|i| n(i, "numero") == numero) {
        i["battuta"] = battuta;
    }
}

fn parole_nel_prompt(bibbia: &mut Value, numero: i64, vecchia: &str, nuova: &str) -> bool {
    match dentro_mut(bibbia, "prompt", "inquadrature").iter_mut().find(|i| n(i, "numero") == numero) {
        Some(i) if !vecchia.is_empty() && s(i, "prompt").contains(vecchia) => {
            i["prompt"] = s(i, "prompt").replace(vecchia, nuova).into();
            true
        }
        _ => false,
    }
}

fn battuta_dal_copione(bibbia: &mut Value, era: &Value, adesso: &Value, cosa: &str) {
    let inquadrature = inquadrature_con(bibbia, s(era, "personaggio"), s(era, "battuta"));
    if inquadrature.is_empty() {
        return da_riportare(bibbia, cosa, "regia");
    }
    let (chi, battuta) = (s(adesso, "personaggio"), s(adesso, "battuta"));
    for (numero, dette) in inquadrature {
        scrivi_in_regia(bibbia, numero, battuta_scritta(chi, battuta));
        if !parole_nel_prompt(bibbia, numero, &dette, battuta) || s(era, "personaggio") != chi {
            da_riportare(bibbia, cosa, "prompt");
        }
    }
}

fn battuta_dalla_regia(bibbia: &mut Value, era: &Value, adesso: &Value, cosa: &str) {
    if let (Some(prima), Some(dopo)) = (battuta_di(era), battuta_di(adesso)) {
        for d in dentro_mut(bibbia, "dialoghi", "battute") {
            if d["scena"] == adesso["scena"] && stessa_voce(s(d, "personaggio"), &prima.0) && pulita(s(d, "battuta")) == pulita(&prima.1) {
                d["battuta"] = dopo.1.clone().into();
            }
        }
        if prima.0 == dopo.0 && parole_nel_prompt(bibbia, n(adesso, "numero"), &prima.1, &dopo.1) {
            return;
        }
    }
    da_riportare(bibbia, cosa, "prompt");
}

// --- Nomi --------------------------------------------------------------------

fn libero(bibbia: &Value, nome: &str, salvo: &str) -> R<()> {
    if nome.chars().count() > 60 || nome.contains(':') {
        return detto("Il nome deve essere corto e senza due punti.");
    }
    let altri = nomi_di(bibbia, "sceneggiatura").into_iter().filter(|x| x != salvo).chain([NARRATORE.to_string()]);
    if altri.into_iter().any(|x| stessa_voce(&x, nome)) {
        return detto(format!("C'è già un personaggio che si chiama {}: scegli un nome che non si confonda.", nome.split_whitespace().next().unwrap_or(nome)));
    }
    Ok(())
}

/// Cambia ogni forma dove è una parola intera. `forme` va dalla più lunga alla più corta.
fn scambia(testo: &str, forme: &[(&str, &str)]) -> String {
    let (mut nuovo, mut i, mut prima) = (String::with_capacity(testo.len()), 0, None);
    while let Some(c) = testo[i..].chars().next() {
        let resto = &testo[i..];
        let intera = |f: &str| !f.is_empty() && resto.starts_with(f) && !resto[f.len()..].chars().next().is_some_and(di_parola);
        if let Some((f, con)) = forme.iter().find(|(f, _)| !prima.is_some_and(di_parola) && intera(f)) {
            nuovo += con;
            i += f.len();
            prima = f.chars().last();
        } else {
            nuovo.push(c);
            i += c.len_utf8();
            prima = Some(c);
        }
    }
    nuovo
}

fn rinomina(bibbia: &mut Value, vecchio: &str, nuovo: &str) -> R<()> {
    libero(bibbia, nuovo, vecchio)?;
    // le foto riconosciute dalla nota restano sue anche col nome nuovo
    let sue: Vec<bool> = lista(bibbia, "materiali").iter().map(|v| personaggi_della_foto(bibbia, v) == [vecchio]).collect();
    for (v, _) in lista_mut(bibbia, "materiali").iter_mut().zip(sue).filter(|x| x.1) {
        v["personaggio"] = nuovo.into();
    }
    // «Fèixū (Fei)» nelle azioni è scritto anche «Fèixū»: cambiano tutte e due le forme
    let corto = |x: &'_ str| x.split('(').next().unwrap_or("").trim().to_string();
    let (cv, cn) = (corto(vecchio), corto(nuovo));
    let forme: &[(&str, &str)] = if cv == vecchio { &[(vecchio, &cn)] } else { &[(vecchio, nuovo), (&cv, &cn)] };
    let campi: [(&str, &str, &[&str]); 4] = [
        ("sceneggiatura", "scene", &["cosa_succede"]),
        ("sceneggiatura", "personaggi", &["ruolo", "carattere"]),
        ("regia", "inquadrature", &["azione", "recitazione", "piano", "movimento_camera", "inizio", "riferimento_di_scala"]),
        ("casting", "personaggi", &["recitazione"]),
    ];
    for (parte, elenco, campi) in campi {
        for o in dentro_mut(bibbia, parte, elenco) {
            for c in campi {
                if let Some(testo) = o[*c].as_str().map(|x| scambia(x, forme)) {
                    o[*c] = testo.into();
                } else if o[*c].is_null() {
                    togli_campo(o, c); // guardarlo non deve crearlo
                }
            }
        }
    }
    for i in dentro_mut(bibbia, "regia", "inquadrature") {
        if let Some(b) = battuta_di(i).filter(|b| stessa_voce(&b.0, vecchio)) {
            i["battuta"] = battuta_scritta(nuovo, &b.1);
        }
    }
    for (parte, elenco, campo) in [("sceneggiatura", "personaggi", "nome"), ("casting", "personaggi", "nome"), ("dialoghi", "battute", "personaggio"), ("art_department", "costumi", "personaggio")] {
        for o in dentro_mut(bibbia, parte, elenco) {
            if !s(o, campo).is_empty() && stessa_voce(s(o, campo), vecchio) {
                o[campo] = nuovo.into();
            }
        }
    }
    for r in lista_mut(bibbia, "da_riportare") {
        r["cosa"] = scambia(s(r, "cosa"), forme).into();
    }
    if let Some(Value::Object(voci)) = bibbia.get_mut("voci") {
        *voci = std::mem::take(voci).into_iter().map(|(x, v)| (if stessa_voce(&x, vecchio) { nuovo.into() } else { x }, v)).collect();
    }
    Ok(())
}

// --- Aggiungere e togliere ----------------------------------------------------

/// Mette un oggetto in un elenco della bibbia; senza `posto`, in fondo.
fn metti(bibbia: &mut Value, parte: &str, elenco: &str, posto: Option<usize>, o: Value) {
    if let Some(v) = assicura(assicura(bibbia, parte, json!({})), elenco, json!([])).as_array_mut() {
        v.insert(posto.unwrap_or(v.len()).min(v.len()), o);
    }
}

/// Tiene solo gli oggetti di un elenco che passano la prova.
fn tieni(bibbia: &mut Value, parte: &str, elenco: &str, prova: impl Fn(&Value) -> bool) {
    if let Some(v) = bibbia.get_mut(parte).and_then(|p| p.get_mut(elenco)).and_then(Value::as_array_mut) {
        v.retain(prova);
    }
}

pub fn aggiungi(bibbia: &mut Value, cosa: &str, dati: &Value) -> R<String> {
    let testo = |k: &str| st(dati, k).trim().to_string();
    let nel_cast = |b: &Value, chi: &str| nomi_di(b, "sceneggiatura").iter().any(|x| x == chi);
    match cosa {
        "personaggio" => {
            let nome = testo("nome");
            if nome.is_empty() {
                return detto("Scrivi il nome del personaggio.");
            }
            libero(bibbia, &nome, "")?;
            metti(bibbia, "sceneggiatura", "personaggi", None, json!({"nome": nome, "ruolo": "", "carattere": ""}));
            if bibbia.get("casting").is_some() {
                metti(bibbia, "casting", "personaggi", None, json!({"nome": nome, "scheda_visiva_en": "", "descrizione_breve_en": "", "recitazione": ""}));
            }
            return Ok(format!("{nome} nel cast"));
        }
        "costume" => {
            let (chi, costume) = (testo("personaggio"), testo("costume_en"));
            if !nel_cast(bibbia, &chi) || costume.is_empty() {
                return detto("Scrivi com'è vestito il personaggio.");
            }
            metti(bibbia, "art_department", "costumi", None, json!({"personaggio": chi, "scene": "tutte", "costume_en": costume}));
            let dice = format!("Il costume di {chi}");
            da_riportare(bibbia, &dice, "prompt");
            return Ok(dice);
        }
        _ => {}
    }
    let Some(dopo) = dentro(bibbia, "sceneggiatura", "scene").iter().position(|x| x["numero"] == dati["scena"] && !dati["scena"].is_null()) else {
        return detto("Questa scena non c'è più: ricarica la pagina.");
    };
    let scena = n(dati, "scena");
    match cosa {
        "battuta" => {
            let (chi, battuta) = (testo("personaggio"), testo("battuta"));
            if chi != NARRATORE && !nel_cast(bibbia, &chi) {
                return detto("Scegli chi dice la battuta.");
            }
            if battuta.is_empty() {
                return detto("Scrivi la battuta.");
            }
            let posto = dentro(bibbia, "dialoghi", "battute").iter().rposition(|b| n(b, "scena") <= scena).map_or(0, |x| x + 1);
            metti(bibbia, "dialoghi", "battute", Some(posto), json!({"scena": scena, "personaggio": chi, "battuta": battuta, "tono": testo("tono")}));
            let dice = format!("Una battuta nuova nella scena {scena}");
            da_riportare(bibbia, &dice, "regia");
            Ok(dice)
        }
        "scena" => {
            if testo("cosa_succede").is_empty() {
                return detto("Scrivi cosa succede nella scena.");
            }
            let nuova = scena + 1;
            sposta_scene(bibbia, |x| if x > scena { x + 1 } else { x });
            let luogo = Some(testo("luogo")).filter(|l| !l.is_empty()).unwrap_or("Luogo da scrivere".into());
            metti(bibbia, "sceneggiatura", "scene", Some(dopo + 1), json!({"numero": nuova, "luogo": luogo, "momento": testo("momento"), "cosa_succede": testo("cosa_succede")}));
            let dice = format!("La scena {nuova} (nuova)");
            da_riportare(bibbia, &dice, "regia");
            Ok(dice)
        }
        "inquadratura" => {
            if testo("azione").is_empty() {
                return detto("Scrivi cosa si vede nell'inquadratura.");
            }
            let numero = n(dati, "numero"); // lo decide chi conosce i file: un numero già usato si porterebbe dietro la clip di prima
            let ultima = dentro(bibbia, "regia", "inquadrature").iter().rfind(|i| n(i, "scena") <= scena).map(|i| n(i, "numero"));
            let nuove = [
                json!({"numero": numero, "scena": scena, "durata_secondi": 5, "piano": "", "movimento_camera": "", "azione": testo("azione"), "recitazione": "", "battuta": ""}),
                json!({"numero": numero, "ottica": "", "composizione": "", "profondita_di_campo": ""}),
                json!({"numero": numero, "luce": ""}),
                json!({"numero": numero, "durata_secondi": 5, "prompt": "", "primo_fotogramma": "", "ultimo_fotogramma": ""}),
            ];
            for (parte, nuova) in PER_INQUADRATURA.into_iter().zip(nuove) {
                // se in questa parte quella prima non c'è, si va in fondo
                let posto = match ultima {
                    None => Some(0),
                    Some(u) => dentro(bibbia, parte, "inquadrature").iter().position(|i| n(i, "numero") == u).map(|x| x + 1),
                };
                metti(bibbia, parte, "inquadrature", posto, nuova);
            }
            let dice = format!("L'inquadratura {numero} (nuova)");
            da_riportare(bibbia, &dice, "prompt");
            Ok(dice)
        }
        _ => detto("Questo non si può aggiungere da qui."),
    }
}

/// Rinumera le scene ovunque siano citate: battute, ambienti, inquadrature e costumi («1, 3»).
fn sposta_scene(bibbia: &mut Value, nuovo: impl Fn(i64) -> i64) {
    for (parte, elenco, campo) in [("sceneggiatura", "scene", "numero"), ("dialoghi", "battute", "scena"), ("art_department", "ambienti", "scena"), ("regia", "inquadrature", "scena")] {
        for o in dentro_mut(bibbia, parte, elenco) {
            if let Some(x) = o.get(campo).and_then(Value::as_i64) {
                o[campo] = nuovo(x).into();
            }
        }
    }
    let nuovo = |t: &str| t.parse().map(|x| nuovo(x).to_string()).unwrap_or_else(|_| t.into());
    for r in lista_mut(bibbia, "da_riportare") {
        r["cosa"] = rx!(r"scena (\d+)").replace_all(s(r, "cosa"), |c: &regex_lite::Captures| format!("scena {}", nuovo(&c[1]))).into_owned().into();
    }
    for c in dentro_mut(bibbia, "art_department", "costumi") {
        if let Some(scene) = c.get("scene").and_then(Value::as_str) {
            c["scene"] = rx!(r"\d+").replace_all(scene, |c: &regex_lite::Captures| nuovo(&c[0])).into_owned().into();
        }
    }
}

/// Toglie l'elemento in quella posizione, se c'è ancora.
fn strappa(bibbia: &mut Value, parte: &str, elenco: &str, quale: &Value) -> Option<Value> {
    let quale = quale.as_u64()? as usize;
    let v = bibbia.get_mut(parte)?.get_mut(elenco)?.as_array_mut()?;
    (quale < v.len()).then(|| v.remove(quale))
}

pub fn togli(bibbia: &mut Value, cosa: &str, quale: &Value) -> R<String> {
    match cosa {
        "battuta" => {
            let Some(via) = strappa(bibbia, "dialoghi", "battute", quale) else { return detto("Questa battuta non c'è più: ricarica la pagina.") };
            let dice = format!("Una battuta tolta a {}", s(&via, "personaggio"));
            for (numero, _) in inquadrature_con(bibbia, s(&via, "personaggio"), s(&via, "battuta")) {
                scrivi_in_regia(bibbia, numero, "".into());
                da_riportare(bibbia, &dice, "prompt");
            }
            Ok(dice)
        }
        "costume" => {
            let Some(via) = strappa(bibbia, "art_department", "costumi", quale) else { return detto("Questo costume non c'è più: ricarica la pagina.") };
            let dice = format!("Un costume tolto a {}", s(&via, "personaggio"));
            da_riportare(bibbia, &dice, "prompt");
            Ok(dice)
        }
        "personaggio" => {
            let chi = quale.as_str().unwrap_or("");
            if !nomi_di(bibbia, "sceneggiatura").iter().any(|x| x == chi) {
                return detto("Questo personaggio non c'è più: ricarica la pagina.");
            }
            let regia = dentro(bibbia, "regia", "inquadrature");
            if dentro(bibbia, "dialoghi", "battute").iter().any(|d| stessa_voce(s(d, "personaggio"), chi)) || regia.iter().any(|i| e_sua(i, chi)) {
                return detto(format!("{chi} ha ancora delle battute: prima toglile o dalle a un altro."));
            }
            let si_vede = regia.iter().any(|i| compare(bibbia, chi, n(i, "numero")));
            let dice = format!("{chi} fuori dal cast");
            scorda(bibbia, &[format!(" di {chi}")]);
            if si_vede {
                da_riportare(bibbia, &dice, "regia");
            }
            for v in lista_mut(bibbia, "materiali").iter_mut().filter(|v| v.get("personaggio").is_some_and(|p| p == chi)) {
                togli_campo(v, "personaggio");
            }
            for (parte, elenco, campo) in [("sceneggiatura", "personaggi", "nome"), ("casting", "personaggi", "nome"), ("art_department", "costumi", "personaggio")] {
                tieni(bibbia, parte, elenco, |o| o[campo] != chi);
            }
            if let Some(voci) = bibbia.get_mut("voci") {
                togli_campo(voci, chi);
            }
            Ok(dice)
        }
        "inquadratura" => {
            let regia = dentro(bibbia, "regia", "inquadrature");
            if !regia.iter().any(|i| i["numero"] == *quale) {
                return detto("Questa inquadratura non c'è più: ricarica la pagina.");
            }
            if regia.len() == 1 {
                return detto("È l'unica inquadratura: un film deve averne almeno una.");
            }
            scorda(bibbia, &[format!("inquadratura {quale}"), format!("inquadratura {quale} (nuova)")]);
            for parte in PER_INQUADRATURA {
                tieni(bibbia, parte, "inquadrature", |i| i["numero"] != *quale);
            }
            Ok(format!("L'inquadratura {quale} (tolta)"))
        }
        "scena" => {
            let scene = dentro(bibbia, "sceneggiatura", "scene");
            if !scene.iter().any(|x| x["numero"] == *quale) {
                return detto("Questa scena non c'è più: ricarica la pagina.");
            }
            let regia = dentro(bibbia, "regia", "inquadrature");
            let sue: Vec<Value> = regia.iter().filter(|i| i["scena"] == *quale).map(|i| i["numero"].clone()).collect();
            if scene.len() == 1 || !sue.is_empty() && sue.len() == regia.len() {
                return detto("È l'unica scena con delle inquadrature: un film deve averne almeno una.");
            }
            for x in &sue {
                togli(bibbia, "inquadratura", x)?;
            }
            scorda(bibbia, &[format!(" scena {quale}"), format!(" scena {quale} (nuova)")]);
            for (parte, elenco, campo) in [("sceneggiatura", "scene", "numero"), ("dialoghi", "battute", "scena"), ("art_department", "ambienti", "scena")] {
                tieni(bibbia, parte, elenco, |o| o[campo] != *quale);
            }
            let tolta = intero(quale);
            sposta_scene(bibbia, |x| if x > tolta { x - 1 } else { x });
            Ok(format!("La scena {quale} (tolta)"))
        }
        _ => detto("Questo non si può togliere da qui."),
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    fn film() -> Value {
        json!({
            "sceneggiatura": {"scene": [{"numero": 1, "luogo": "Molo", "momento": "alba", "cosa_succede": "Iside arriva"}, {"numero": 2, "luogo": "Faro", "momento": "notte", "cosa_succede": "Omar aspetta"}],
                              "personaggi": [{"nome": "Iside (Isi)", "ruolo": "", "carattere": ""}, {"nome": "Omar", "ruolo": "", "carattere": ""}]},
            "casting": {"personaggi": [{"nome": "Iside (Isi)", "scheda_visiva_en": "tall elf with silver hair", "descrizione_breve_en": "the elf woman"}, {"nome": "Omar", "descrizione_breve_en": "the old man"}]},
            "dialoghi": {"battute": [{"scena": 1, "personaggio": "Iside (Isi)", "battuta": "Eccomi, finalmente."}]},
            "art_department": {"costumi": [{"personaggio": "Omar", "scene": "1, 2", "costume_en": "coat"}], "ambienti": [{"scena": 2, "ambiente_en": "x"}]},
            "regia": {"inquadrature": [{"numero": 1, "scena": 1, "azione": "Iside scende", "battuta": "Iside: «Eccomi, finalmente.»", "durata_secondi": 5}, {"numero": 2, "scena": 2, "azione": "Omar fuma", "durata_secondi": 5}]},
            "fotografia": {"inquadrature": []}, "luci": {"inquadrature": []},
            "prompt": {"inquadrature": [{"numero": 1, "prompt": "the elf woman, tall elf with silver hair, says «Eccomi, finalmente.»", "durata_secondi": 5}, {"numero": 2, "prompt": "the old man", "durata_secondi": 5}]},
            "voci": {"Iside (Isi)": "v1"}
        })
    }

    #[test]
    fn una_battuta_arriva_nel_prompt() {
        let mut b = film();
        cambia(&mut b, "dialoghi.battute.0.battuta", "Sono qui.", Some("Eccomi, finalmente.")).unwrap();
        assert_eq!(b["regia"]["inquadrature"][0]["battuta"], "Iside (Isi): «Sono qui.»");
        assert!(s(&b["prompt"]["inquadrature"][0], "prompt").contains("«Sono qui.»"));
        assert!(b.get("da_riportare").is_none());
        assert!(cambia(&mut b, "dialoghi.battute.0.battuta", "x", Some("altro")).is_err());
        assert!(cambia(&mut b, "dialoghi.battute.9.battuta", "x", None).is_err());
        assert!(cambia(&mut b, "idea", "x", None).is_err());
    }

    #[test]
    fn un_nome_cambia_dappertutto() {
        let mut b = film();
        cambia(&mut b, "sceneggiatura.personaggi.0.nome", "Nora", None).unwrap();
        assert_eq!(b["sceneggiatura"]["scene"][0]["cosa_succede"], "Nora arriva");
        assert_eq!(b["regia"]["inquadrature"][0]["battuta"], "Nora: «Eccomi, finalmente.»");
        assert_eq!((&b["voci"]["Nora"], &b["dialoghi"]["battute"][0]["personaggio"]), (&json!("v1"), &json!("Nora")));
        assert!(b["regia"]["inquadrature"][0].get("piano").is_none());
        assert!(cambia(&mut b, "sceneggiatura.personaggi.0.nome", "omar il vecchio", None).is_err());
    }

    #[test]
    fn aspetto_nei_prompt_o_da_riportare() {
        let mut b = film();
        cambia(&mut b, "casting.personaggi.0.scheda_visiva_en", "short elf with red hair", None).unwrap();
        assert!(s(&b["prompt"]["inquadrature"][0], "prompt").contains("short elf with red hair"));
        assert!(b.get("da_riportare").is_none());
        cambia(&mut b, "sceneggiatura.scene.0.luogo", "Porto", None).unwrap();
        assert_eq!(b["da_riportare"][0], json!({"cosa": "Il luogo nella scena 1", "a": "regia"}));
        assert_eq!(chi_adegua(&b), ["regia", "fotografia", "luci", "prompt", "supervisione", "continuity"]);
        riportato(&mut b, &["regia", "fotografia", "luci", "prompt", "supervisione", "continuity"]);
        assert!(b.get("da_riportare").is_none());
    }

    #[test]
    fn scene_aggiunte_e_tolte() {
        let mut b = film();
        aggiungi(&mut b, "scena", &json!({"scena": 1, "cosa_succede": "Piove"})).unwrap();
        assert_eq!(b["regia"]["inquadrature"][1]["scena"], 3);
        assert_eq!(b["art_department"]["costumi"][0]["scene"], "1, 3");
        aggiungi(&mut b, "inquadratura", &json!({"scena": 2, "azione": "Gocce", "numero": 7})).unwrap();
        assert_eq!(b["regia"]["inquadrature"][1]["numero"], 7);
        assert_eq!(b["prompt"]["inquadrature"][1]["numero"], 7);
        togli(&mut b, "scena", &json!(2)).unwrap();
        assert_eq!(b["regia"]["inquadrature"].as_array().unwrap().len(), 2);
        assert_eq!(b["regia"]["inquadrature"][1]["scena"], 2);
        assert_eq!(b["da_riportare"], json!([]));
        assert!(togli(&mut b, "personaggio", &json!("Iside (Isi)")).is_err());
        togli(&mut b, "battuta", &json!(0)).unwrap();
        togli(&mut b, "personaggio", &json!("Iside (Isi)")).unwrap();
        assert!(b["voci"].get("Iside (Isi)").is_none());
    }
}
