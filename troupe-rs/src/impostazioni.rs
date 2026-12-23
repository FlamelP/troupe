//! Le impostazioni della pagina (chiavi e modelli), salvate nel file .env.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::base::*;
pub use crate::sonori::RUOLI;
use crate::{audio, fornitori, lingue, motori, rx, testo_locale};

/// Il valore di chi sceglie di non far fare un ruolo a nessuno.
pub const NESSUNO: &str = "no";

pub fn mestiere(ruolo: &str) -> &'static str {
    match ruolo { "voci" => "le voci", "suoni" => "i suoni d'ambiente", _ => "la musica" }
}

struct Campo {
    gruppo: &'static str,
    chiave: String,
    etichetta: String,
    segreta: bool,
    aiuto: &'static str,
}

/// Quasi tutto si sceglie da elenchi: il testo libero resta solo per le chiavi e per i crediti, che nessuna API ci dice.
fn campi() -> Vec<Campo> {
    let mut v = vec![];
    let mut metti = |gruppo, chiave: &str, etichetta: &str, segreta, aiuto| v.push(Campo { gruppo, chiave: chiave.into(), etichetta: etichetta.into(), segreta, aiuto });
    metti("Agenti", "TROUPE_PROVIDER", "Quale AI usa la troupe", false, "Claude e OpenAI vogliono la loro chiave; un modello locale gira sul tuo computer, gratis.");
    for a in fornitori::API {
        metti("Agenti", a.chiave, &format!("Chiave {}", a.nome), true, a.dove);
    }
    for id in fornitori::tutti().filter(|id| *id != "locale") {
        metti("Agenti", &fornitori::variabile_modello(id), &format!("Modello {}", fornitori::nome(id)), false, "");
    }
    metti("Agenti", "TROUPE_LOCALE_DOVE", "Dove sta il modello", false, "Dalla pagina Modelli ne scarichi quanti ne vuoi, senza altri programmi.");
    metti("Agenti", "TROUPE_LOCALE_URL", "Indirizzo del modello locale", false,
        "Vuoto = Ollama su questo computer (http://localhost:11434). LM Studio: http://localhost:1234. Va bene ogni server compatibile con OpenAI. Se lo cambi, salva per vedere i suoi modelli.");
    metti("Agenti", "TROUPE_LOCALE_MODELLO", "Modello locale", false, "I modelli che hai già scaricato. Se guarda anche le immagini, controlla tavole e clip.");
    metti("Agenti", "TROUPE_LOCALE_CONTESTO", "Memoria di lavoro", false,
        "Quanto testo tiene a mente il modello, in token. Un film ne chiede circa 20.000: di più occupa più memoria del computer. Con LM Studio e gli altri impostala anche lì, uguale.");
    metti("Agenti", "TROUPE_LOCALE_CHIAVE", "Chiave del server locale", true, "Quasi sempre non serve: solo se il tuo server la chiede.");
    metti("Video", "TROUPE_MOTORE_VIDEO", "Chi gira le clip", false, "Un servizio a pagamento oppure il tuo computer.");
    metti("Video", "TROUPE_MOTORE_IMMAGINI", "Chi disegna lo storyboard", false, "Può essere diverso: per esempio le tavole gratis sul tuo computer e le clip su Higgsfield.");
    for (segrete, m) in [true, false].into_iter().flat_map(|x| motori::MOTORI.iter().map(move |m| (x, m))) {
        for (chiave, etichetta, aiuto) in if segrete { m.chiavi() } else { m.opzioni() } {
            metti("Video", chiave, etichetta, segrete, aiuto);
        }
    }
    metti("Video", "TROUPE_MODELLO_VIDEO", "Modello video", false, "L'elenco arriva dal motore, con durate e formati che ogni modello accetta.");
    metti("Video", "TROUPE_MODELLO_IMMAGINI", "Modello per lo storyboard", false, "Le tavole dello storyboard: costano molto meno dei video.");
    metti("Video", "TROUPE_PARTI_DA_STORYBOARD", "Parti dallo storyboard", false, "Se il modello lo permette, ogni clip parte dalla sua tavola: i personaggi restano più uguali.");
    metti("Video", "TROUPE_QUALITA_VIDEO", "Qualità delle clip", false,
        "Per i modelli che la offrono (Kling): pro e 4k si vedono meglio, ma Higgsfield li dà solo coi piani Pro e Ultimate. Se il tuo piano non li ha, Troupe gira in qualità base.");
    metti("Video", "TROUPE_AUDIO", "Audio", false,
        "A parte: clip mute, con le voci e i suoni scelti in Modelli mixati al montaggio. Dal modello video: voci e suoni li inventa il modello insieme al video, se li sa fare.");
    for ruolo in RUOLI {
        let (chi, quale) = audio::variabili(ruolo);
        metti("Audio", &chi, &format!("Chi fa {}", mestiere(ruolo)), false, "");
        metti("Audio", &quale, &format!("Modello per {}", mestiere(ruolo)), false, "");
    }
    metti("Audio", "ELEVENLABS_API_KEY", "Chiave ElevenLabs", true, "La crei sul sito di ElevenLabs.");
    metti("Video", "TROUPE_MODELLO_LABIALE", "Modello per il labiale", false,
        "Con l'audio a parte, le inquadrature con una battuta si girano con questo modello: riceve la voce e muove la bocca a tempo. Costa più di una clip muta.");
    metti("Lingua", lingue::CHIAVE, "Lingua di Troupe", false, "Vale per i menu e per quello che scrivono gli agenti nei film nuovi. La lingua dei dialoghi si sceglie film per film.");
    metti("Budget", "TROUPE_BUDGET_MENSILE", "Budget mensile per gli agenti", false, "Quanto vuoi spendere al mese in token di Claude o OpenAI. La percentuale in alto si calcola su questo.");
    metti("Budget", "TROUPE_CREDITI_PER_SECONDO", "Crediti per secondo di video", false, "Li trovi sul sito del motore, accanto al modello. Servono solo per la stima prima di girare.");
    metti("Budget", "TROUPE_RITENTATIVI_TAVOLE", "Rigenerazioni delle tavole", false,
        "Quante volte rifare una tavola che non mostra l'inizio chiesto dal regista, prima di girare. Una tavola costa molto meno di una clip.");
    metti("Budget", "TROUPE_RITENTATIVI", "Rigenerazioni del controllo qualità", false, "Quante volte rifare una clip bocciata.");
    v
}

/// Le impostazioni a scelta chiusa: si accettano solo questi valori.
fn scelte(chiave: &str) -> Option<Vec<&'static str>> {
    let motori = || motori::MOTORI.iter().map(|m| m.id());
    Some(match chiave {
        "TROUPE_PROVIDER" => [""].into_iter().chain(fornitori::tutti()).collect(),
        lingue::CHIAVE => [""].into_iter().chain(lingue::LINGUE.iter().map(|l| l.codice)).collect(),
        "TROUPE_LOCALE_DOVE" => vec!["", "troupe", "server"],
        "TROUPE_LOCALE_CONTESTO" => vec!["", "16384", "32768", "65536", "131072"],
        "TROUPE_MOTORE_VIDEO" => motori().collect(),
        "TROUPE_MOTORE_IMMAGINI" => [""].into_iter().chain(motori()).collect(),
        "TROUPE_LOCALE_RISOLUZIONE" => vec!["", "svelta", "piena"],
        "TROUPE_PARTI_DA_STORYBOARD" => vec!["si", "no"],
        "TROUPE_QUALITA_VIDEO" => vec!["std", "pro", "4k"],
        "TROUPE_AUDIO" => vec!["a-parte", "modello"],
        "TROUPE_RITENTATIVI" | "TROUPE_RITENTATIVI_TAVOLE" => vec!["0", "1", "2", "3"],
        "TROUPE_BUDGET_MENSILE" => vec!["", "5", "10", "20", "50", "100", "200", "500"],
        _ if RUOLI.iter().any(|r| audio::variabili(r).0 == chiave) => ["", NESSUNO].into_iter().chain(audio::SERVIZI.iter().map(|x| x.id)).collect(),
        _ => return None,
    })
}

/// Nomi delle prime versioni, letti se il nome nuovo non c'è.
fn vecchio_nome(chiave: &str) -> &'static str {
    match chiave {
        "TROUPE_MODELLO_VIDEO" => "HIGGSFIELD_VIDEO_MODEL",
        "TROUPE_MODELLO_IMMAGINI" => "HIGGSFIELD_IMAGE_MODEL",
        "TROUPE_CREDITI_PER_SECONDO" => "HIGGSFIELD_CREDITI_PER_SECONDO",
        _ => "",
    }
}

pub fn leggi() -> Value {
    let di_chi = |chiave: &str| motori::MOTORI.iter().find(|m| m.chiavi().iter().chain(m.opzioni()).any(|c| c.0 == chiave)).map(|m| m.id());
    let voce = |c: Campo| {
        let valore = env_o(&c.chiave, &env(vecchio_nome(&c.chiave)));
        let mut v = json!({"gruppo": c.gruppo, "chiave": c.chiave, "etichetta": c.etichetta, "segreta": c.segreta, "aiuto": c.aiuto, "motore": di_chi(&c.chiave)});
        if c.segreta {
            v["impostata"] = (!valore.is_empty()).into();
            v["anteprima"] = if valore.chars().count() > 8 { format!("…{}", coda(&valore, 4)) } else { String::new() }.into();
        } else {
            v["valore"] = valore.into();
        }
        v
    };
    campi().into_iter().map(voce).collect()
}

/// Aggiorna le righe esistenti (anche quelle commentate) e aggiunge le nuove in fondo.
fn scrivi_env(valori: &BTreeMap<String, String>) -> R<()> {
    let testo = std::fs::read_to_string(file_env()).unwrap_or_default();
    let mut righe: Vec<String> = testo.lines().map(String::from).collect();
    for (chiave, valore) in valori {
        let nuova = format!("{chiave}={valore}");
        let sua = |r: &&mut String| r.split_once('=').is_some_and(|(k, _)| k.trim_start().trim_start_matches('#').trim() == chiave);
        match righe.iter_mut().find(sua) {
            Some(r) => *r = nuova,
            None => righe.push(nuova),
        }
    }
    let file = file_env();
    std::fs::create_dir_all(casa())?;
    #[cfg(unix)]
    {
        // ci sono le chiavi: le legge solo chi usa Troupe, da subito
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&file)?;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::write(&file, righe.join("\n") + "\n")?;
    Ok(())
}

/// Se il catalogo non si raggiunge non blocchiamo il salvataggio.
fn modello_valido(modello: &str, motore: &dyn motori::Motore, tipo: &str) -> bool {
    motore.catalogo(false).map_or(true, |c| lista(&c, tipo).iter().any(|m| m["id"] == modello))
}

pub fn salva(valori: &BTreeMap<String, String>, cancella: &[String]) -> R<()> {
    let ammesse = campi();
    let nuovo = |k: &str| valori.get(k).map(|v| v.trim().to_string());
    let motore_id = nuovo("TROUPE_MOTORE_VIDEO").filter(|v| !v.is_empty()).unwrap_or_else(|| env_o("TROUPE_MOTORE_VIDEO", motori::predefinito()));
    let immagini = nuovo("TROUPE_MOTORE_IMMAGINI").unwrap_or_else(|| env("TROUPE_MOTORE_IMMAGINI"));
    let immagini = if immagini.is_empty() { motore_id.clone() } else { immagini };
    let mut da_scrivere = BTreeMap::new();
    for (chiave, valore) in valori {
        let Some(campo) = ammesse.iter().find(|c| c.chiave == *chiave) else { continue };
        let (valore, etichetta) = (valore.trim().replace(['\n', '\r'], ""), &campo.etichetta);
        if campo.segreta && valore.is_empty() {
            continue; // chiave segreta lasciata vuota: resta quella di prima
        }
        if scelte(chiave).is_some_and(|x| !x.contains(&valore.as_str())) {
            return http(400, format!("«{etichetta}»: scegli una delle voci dell'elenco."));
        }
        let dal_catalogo = match chiave.as_str() {
            "TROUPE_MODELLO_VIDEO" => motori::motore(&motore_id).map(|m| (m, "video")),
            "TROUPE_MODELLO_IMMAGINI" => motori::motore(&immagini).map(|m| (m, "immagini")),
            // senza audio a parte il labiale non si usa: il valore resta lì, ma non deve bloccare il salvataggio
            "TROUPE_MODELLO_LABIALE" => motori::motore(&motore_id).filter(|m| m.audio()).map(|m| (m, "video")),
            _ => None,
        };
        if let Some((m, tipo)) = dal_catalogo.filter(|_| !valore.is_empty() && valore != "no") {
            if !modello_valido(&valore, m, tipo) {
                return http(400, format!("«{etichetta}»: il modello non è nel catalogo di {}.", m.nome()));
            }
        }
        if !valore.is_empty() && ["TROUPE_LOCALE_URL", "TROUPE_COMFYUI_URL"].contains(&chiave.as_str()) && !rx!(r"^https?://[^\s/]+").is_match(&valore) {
            return http(400, format!("«{etichetta}» deve cominciare con http://"));
        }
        if !valore.is_empty() && chiave == "TROUPE_CREDITI_PER_SECONDO" && !valore.parse::<f64>().is_ok_and(|x| x >= 0.0) {
            return http(400, format!("«{etichetta}» deve essere un numero positivo."));
        }
        da_scrivere.insert(chiave.clone(), valore);
    }
    for chiave in cancella.iter().filter(|k| ammesse.iter().any(|c| c.chiave == **k)) {
        da_scrivere.insert(chiave.clone(), String::new());
    }
    scrivi_env(&da_scrivere)?;
    da_scrivere.iter().for_each(|(k, v)| metti_env(k, v));
    Ok(())
}

/// Il modello che scrive, se lo tiene Troupe.
pub fn scrittore_di_troupe() -> bool {
    crate::studio::fornitore_attivo() == Some("locale") && testo_locale::dove() == "troupe"
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn ogni_scelta_ha_il_suo_campo() {
        let c = campi();
        assert!(c.iter().filter(|c| c.segreta).all(|c| scelte(&c.chiave).is_none()));
        for k in ["TROUPE_PROVIDER", "TROUPE_VOCI", "TROUPE_MOTORE_VIDEO", "TROUPE_BUDGET_MENSILE", "TROUPE_LOCALE_RISOLUZIONE"] {
            assert!(c.iter().any(|c| c.chiave == k) && scelte(k).is_some(), "{k}");
        }
    }
}
