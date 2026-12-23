//! Voci, suoni e musica: chi li fa, qualunque sia il motore che gira le clip.
//!
//! Ogni ruolo («voci», «suoni», «musica») ha il suo servizio e il suo modello, scelti nella pagina Modelli.
//! Chi non ha mai scelto e gira con l'abbonamento Higgsfield tiene le voci e i suoni di Higgsfield.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::prelude::*;
use serde_json::{json, Value};

use crate::base::*;
use crate::{fornitori, modelli, motori, registro, sonori};


pub static LINGUE: [(&str, &str); 15] = [("it", "italiano"), ("en", "inglese"), ("es", "spagnolo"), ("fr", "francese"), ("de", "tedesco"), ("pt", "portoghese"),
    ("ja", "giapponese"), ("zh", "cinese"), ("ko", "coreano"), ("ru", "russo"), ("pl", "polacco"), ("nl", "olandese"), ("ar", "arabo"), ("hi", "hindi"), ("tr", "turco")];

pub fn lingua(codice: &str) -> Option<&'static str> {
    LINGUE.iter().find(|l| l.0 == codice).map(|l| l.1)
}

/// «Italiano» → «it». Una lingua che non conosciamo resta vuota: il modello la capisce dal testo.
pub fn codice_lingua(nome: &str) -> &'static str {
    let nome = nome.trim().to_lowercase();
    LINGUE.iter().find(|l| l.0 == nome).or_else(|| LINGUE.iter().find(|l| nome.contains(l.1))).map_or("", |l| l.0)
}

fn manda(url: &str, corpo: Option<&Value>, attesa: f64, chiave: (&str, &str)) -> R<Vec<u8>> {
    let dati = corpo.map(|c| c.to_string());
    let metodo = if dati.is_some() { "POST" } else { "GET" };
    chiama(metodo, url, &[("Content-Type", "application/json"), chiave], dati.as_deref().map(str::as_bytes), attesa).and_then(corpo_di).map_err(|e| {
        Errore::Detto(match e {
            Rete::Giu(_) => format!("non riesco a collegarmi a {}: controlla la connessione", sito(url)),
            Rete::Stato(c, mut testo) => {
                if let Ok(v) = serde_json::from_str::<Value>(&testo) {
                    let d = [&v["detail"], &v["error"], &v].into_iter().find(|x| vero(x)).unwrap_or(&NIENTE);
                    testo = if d.is_object() { d["message"].as_str().filter(|m| !m.is_empty()).map(String::from).unwrap_or(testo) } else { parola(d) };
                }
                if testo.to_lowercase().contains("quota") || c == 402 {
                    testo = format!("il credito non basta: {testo}");
                } else if c == 401 || c == 429 {
                    testo = fornitori::errore_chiaro(Some(c), &testo);
                }
                if testo.is_empty() { format!("il servizio ha risposto {c}") } else { taglia(&testo, 300).into() }
            }
        })
    })
}

/// Qualunque formato arrivi, nel film c'è sempre un mp3. Quello di prima resta finché il nuovo non è pronto.
pub fn in_mp3(origine: &Path, uscita: &Path) -> R<()> {
    if !ha_ffmpeg() {
        return detto("per l'audio serve ffmpeg: installalo e riprova");
    }
    let provvisorio = FileProvvisorio(con_nome(uscita, &format!("{}_nuovo.mp3", radice(uscita))));
    let fatto = ffmpeg(["-i".as_ref(), origine.as_os_str(), "-vn".as_ref(), "-ar".as_ref(), "48000".as_ref(), "-b:a".as_ref(), "192k".as_ref(), provvisorio.0.as_os_str()]);
    if fatto.is_err() || !provvisorio.0.exists() {
        return detto("questo file audio non si legge");
    }
    Ok(std::fs::rename(&provvisorio.0, uscita)?)
}

// --- I servizi -----------------------------------------------------------------------------

/// Id, nome e nota.
type Modello = (&'static str, &'static str, &'static str);

/// Cosa va fatto: una battuta, un suono d'ambiente o un brano.
pub enum Cosa<'a> {
    Voce { testo: &'a str, voce: &'a str, lingua: &'a str },
    Suono { testo: &'a str, durata: f64 },
    Musica { testo: &'a str, durata: f64 },
}

impl Cosa<'_> {
    fn ruolo(&self) -> &'static str {
        match self {
            Cosa::Voce { .. } => "voci",
            Cosa::Suono { .. } => "suoni",
            Cosa::Musica { .. } => "musica",
        }
    }
}

pub struct Servizio {
    pub id: &'static str,
    pub nome: &'static str,
    pub accesso: &'static str,
    pub guida: &'static str,
    /// Variabile ed etichetta.
    pub chiave: Option<(&'static str, &'static str)>,
    modelli: &'static [(&'static str, &'static [Modello])],
}

pub static SERVIZI: [Servizio; 4] = [
    Servizio { id: "troupe", nome: "Il tuo computer", accesso: "locale", guida: "", chiave: None, modelli: &[] },
    Servizio {
        id: "higgsfield-abbonamento", nome: "Higgsfield, abbonamento", accesso: "abbonamento", guida: "", chiave: None,
        modelli: &[("voci", &[("elevenlabs_v4", "ElevenLabs v4", "usa i crediti del piano")]), ("suoni", &[("mirelo_text_to_audio", "Mirelo", "usa i crediti del piano")])],
    },
    Servizio {
        id: "elevenlabs", nome: "ElevenLabs", accesso: "api", guida: "https://elevenlabs.io/app/settings/api-keys", chiave: Some(("ELEVENLABS_API_KEY", "Chiave ElevenLabs")),
        modelli: &[
            ("voci", &[("eleven_multilingual_v2", "Multilingual v2", "la più stabile, 29 lingue"), ("eleven_v3", "Eleven v3", "la più espressiva")]),
            ("suoni", &[("eleven_text_to_sound_v2", "Sound Effects v2", "fino a 30 secondi")]),
            ("musica", &[("music_v1", "Eleven Music", "fino a dieci minuti, serve un piano a pagamento")]),
        ],
    },
    Servizio {
        id: "gemini", nome: "Gemini", accesso: "api", guida: "https://aistudio.google.com/apikey", chiave: Some(("GEMINI_API_KEY", "Chiave Gemini")),
        modelli: &[("voci", &[("gemini-3.8-flash-tts", "Gemini 3.8 Flash TTS", "la più curata"), ("gemini-3.8-flash-lite-tts", "Gemini 3.8 Flash Lite TTS", "la più economica")])],
    },
];

const ELEVENLABS: &str = "https://api.elevenlabs.io";
static GEMINI_DONNE: &[(&str, &str)] = &[("Zephyr", "brillante"), ("Kore", "decisa"), ("Leda", "giovane"), ("Aoede", "leggera"), ("Callirrhoe", "rilassata"), ("Autonoe", "brillante"),
    ("Despina", "morbida"), ("Erinome", "limpida"), ("Laomedeia", "allegra"), ("Achernar", "delicata"), ("Gacrux", "matura"), ("Pulcherrima", "diretta"), ("Vindemiatrix", "gentile"), ("Sulafat", "calda")];
static GEMINI_UOMINI: &[(&str, &str)] = &[("Puck", "allegra"), ("Charon", "da documentario"), ("Fenrir", "eccitata"), ("Orus", "decisa"), ("Enceladus", "sussurrata"), ("Iapetus", "limpida"),
    ("Umbriel", "rilassata"), ("Algieba", "morbida"), ("Algenib", "roca"), ("Rasalgethi", "da documentario"), ("Alnilam", "decisa"), ("Schedar", "regolare"), ("Achird", "amichevole"),
    ("Zubenelgenubi", "informale"), ("Sadachbia", "vivace"), ("Sadaltager", "colta")];

/// La chiave con cui sono state lette, quando, e le voci.
static VOCI_ELEVENLABS: Mutex<Option<(String, f64, Vec<Value>)>> = Mutex::new(None);

fn eleven(percorso: &str, corpo: Option<Value>, attesa: f64) -> R<Vec<u8>> {
    manda(&format!("{ELEVENLABS}{percorso}"), corpo.as_ref(), attesa, ("xi-api-key", &env("ELEVENLABS_API_KEY")))
}

impl Servizio {
    pub fn elenco(&self, ruolo: &str) -> &'static [Modello] {
        self.modelli.iter().find(|m| m.0 == ruolo).map_or(&[], |m| m.1)
    }

    fn famiglia(modello: &str) -> Option<&'static sonori::Famiglia> {
        sonori::famiglia(s(&modelli::trova(modello)?, "famiglia"))
    }

    pub fn pronto(&self, modello: &str) -> bool {
        match self.id {
            "troupe" => Self::famiglia(modello).is_some(),
            "higgsfield-abbonamento" => true, // se il collegamento manca lo dice il motore, col motivo
            _ => self.chiave.is_some_and(|c| !env(c.0).is_empty()),
        }
    }

    pub fn voci(&self, modello: &str) -> R<Vec<Value>> {
        Ok(match self.id {
            "troupe" => Self::famiglia(modello).map(|f| f.voci.iter().map(|(i, n)| json!({"id": i, "nome": n, "anteprima": "da fare"})).collect()).unwrap_or_default(),
            "higgsfield-abbonamento" => motori::ABBONAMENTO.voci()?,
            "gemini" => {
                let di = |genere: &'static str, g: &'static [(&str, &str)]| g.iter().map(move |(n, tono)| json!({"id": n, "nome": format!("{n}, {genere}, {tono}"), "anteprima": "da fare"}));
                di("femminile", GEMINI_DONNE).chain(di("maschile", GEMINI_UOMINI)).collect()
            }
            _ => {
                let chiave = env("ELEVENLABS_API_KEY");
                if let Some(x) = chiudi(&VOCI_ELEVENLABS).as_ref().filter(|x| x.0 == chiave && ora() - x.1 < 300.0) {
                    return Ok(x.2.clone());
                }
                let r: Value = serde_json::from_slice(&eleven("/v1/voices", None, 30.0)?)?;
                let voci: Vec<Value> = lista(&r, "voices")
                    .iter()
                    .map(|v| {
                        let mut nome = vec![st(v, "name")];
                        nome.extend(["gender", "age", "accent"].iter().map(|k| st(&v["labels"], k)).filter(|t| !t.is_empty()));
                        json!({"id": v["voice_id"], "nome": nome.join(", "), "anteprima": st(v, "preview_url")})
                    })
                    .collect();
                *chiudi(&VOCI_ELEVENLABS) = Some((chiave, ora(), voci.clone()));
                voci
            }
        })
    }

    pub fn parla(&self, modello: &str, lingua: &str) -> bool {
        self.id != "troupe" || lingua.is_empty() || Self::famiglia(modello).is_none_or(|f| f.lingue.contains(&lingua))
    }

    /// Scrive il file, o dice perché no. Un motivo vuoto vuol dire che è già nel registro.
    fn fai(&self, modello: &str, cosa: &Cosa, uscita: &Path) -> R<()> {
        let dati = match (self.id, cosa) {
            ("troupe", _) => {
                let r = match *cosa {
                    Cosa::Voce { testo, voce, lingua } => sonori::Richiesta { testo, voce, lingua: if lingua.is_empty() { "en" } else { lingua }, ..Default::default() },
                    Cosa::Suono { testo, durata } | Cosa::Musica { testo, durata } => sonori::Richiesta { testo, durata, ..Default::default() },
                };
                return modelli::genera(modello, uscita, &modelli::Richiesta::Sonora(r));
            }
            ("higgsfield-abbonamento", _) => {
                let fatto = match *cosa {
                    Cosa::Voce { testo, voce, .. } => motori::ABBONAMENTO.genera_voce(testo, voce, uscita)?,
                    Cosa::Suono { testo, durata } => motori::ABBONAMENTO.genera_suono(testo, durata, uscita),
                    Cosa::Musica { .. } => false,
                };
                return if fatto { Ok(()) } else { detto("") };
            }
            ("elevenlabs", Cosa::Voce { testo, voce, .. }) => eleven(&format!("/v1/text-to-speech/{}", per_url(voce, "/")), Some(json!({"text": testo, "model_id": modello})), 180.0)?,
            ("elevenlabs", Cosa::Suono { testo, durata }) => {
                eleven("/v1/sound-generation", Some(json!({"text": testo, "model_id": modello, "duration_seconds": arrotonda(durata.clamp(0.5, 30.0), 1)})), 180.0)?
            }
            ("elevenlabs", Cosa::Musica { testo, durata }) => eleven(
                "/v1/music",
                Some(json!({"prompt": taglia(testo, 4000), "model_id": modello, "force_instrumental": true, "music_length_ms": (durata.clamp(3.0, 600.0) * 1000.0) as i64})),
                600.0,
            )?,
            (_, Cosa::Voce { testo, voce, .. }) => {
                let corpo = json!({"model": modello, "input": [{"type": "user_input", "content": [{"type": "text", "text": testo}]}],
                                   "response_format": {"type": "audio"}, "generation_config": {"speech_config": [{"voice": voce}]}});
                let r = manda("https://generativelanguage.googleapis.com/v1beta/interactions", Some(&corpo), 180.0, ("x-goog-api-key", &env("GEMINI_API_KEY")))?;
                let r: Value = serde_json::from_slice(&r)?;
                let mut passi = lista(&r, "steps").iter().filter(|p| p["type"] == "model_output").flat_map(|p| lista(p, "content"));
                let audio = passi.rfind(|c| c["type"] == "audio" && vero(&c["data"]));
                let Some(audio) = audio.and_then(|c| BASE64_STANDARD.decode(s(c, "data")).ok()) else { return detto("Gemini non ha mandato nessun audio: riprova o cambia modello") };
                audio
            }
            _ => return detto("questo servizio non lo sa fare: scegline un altro in Modelli"),
        };
        Ok(std::fs::write(uscita, dati)?)
    }
}

// --- Chi fa cosa -----------------------------------------------------------------------------

pub fn variabili(ruolo: &str) -> (String, String) {
    (format!("TROUPE_{}", ruolo.to_uppercase()), format!("TROUPE_MODELLO_{}", ruolo.to_uppercase()))
}

pub fn servizio(id: &str) -> Option<&'static Servizio> {
    SERVIZI.iter().find(|x| x.id == id)
}

/// Il servizio e il modello di un ruolo; niente se non lo fa nessuno.
pub fn scelto(ruolo: &str) -> Option<(&'static Servizio, String)> {
    let (chi, quale) = variabili(ruolo);
    let (mut chi, mut quale) = (env(&chi), env(&quale));
    if chi.is_empty() && ruolo != "musica" && env_o("TROUPE_MOTORE_VIDEO", motori::predefinito()) == "higgsfield-abbonamento" {
        (chi, quale) = ("higgsfield-abbonamento".into(), String::new());
    }
    let x = servizio(&chi)?;
    if quale.is_empty() {
        quale = x.elenco(ruolo).first().map(|m| m.0.into()).unwrap_or_default();
    }
    Some((x, quale))
}

/// Chi fa un ruolo, per ricordare quanto ci mette.
pub fn firma(ruolo: &str) -> (&'static str, String) {
    scelto(ruolo).map_or(("", String::new()), |(x, m)| (x.id, m))
}

pub fn attivo(ruolo: &str) -> bool {
    scelto(ruolo).is_some_and(|(x, m)| x.pronto(&m))
}

fn richiesto(ruolo: &str) -> R<(&'static Servizio, String)> {
    let mestiere = match ruolo { "voci" => "le voci", "suoni" => "i suoni d'ambiente", _ => "la musica" };
    scelto(ruolo).filter(|(x, m)| x.pronto(m)).ok_or_else(|| Errore::Detto(format!("nessuno fa {mestiere}: scegli un modello in Modelli, alla voce Audio")))
}

pub fn voci() -> R<Vec<Value>> {
    let (x, m) = richiesto("voci")?;
    let mut v = x.voci(&m)?;
    for voce in &mut v {
        assicura(voce, "anteprima", "".into());
    }
    Ok(v)
}

/// Genera e mette in mp3. Se non riesce il motivo finisce nel registro.
pub fn genera(cosa: &Cosa, file: &Path) -> R<bool> {
    let grezzo = FileProvvisorio(con_nome(file, &format!("{}_grezzo.wav", radice(file))));
    motori::riuscito((|| {
        let (x, m) = richiesto(cosa.ruolo())?;
        if let Cosa::Voce { lingua: l, .. } = cosa {
            if !x.parla(&m, l) {
                return detto(format!("il modello delle voci non parla {}: scegline un altro in Modelli", lingua(l).unwrap_or(l)));
            }
        }
        x.fai(&m, cosa, &grezzo.0)?;
        in_mp3(&grezzo.0, file)
    })())
}

pub enum Assaggio {
    Indirizzo(String),
    File(PathBuf),
}

/// Come suona una voce: l'indirizzo dell'assaggio del servizio, oppure un file fatto qui una volta sola.
pub fn anteprima(voce: &str, testo: &str, lingua: &str, dove: &Path) -> R<Assaggio> {
    let voci = voci()?;
    let Some(info) = voci.iter().find(|v| v["id"] == voce) else { return detto("questa voce non c'è più nell'elenco") };
    match s(info, "anteprima") {
        "" => return detto("questo servizio non offre un assaggio delle voci"),
        "da fare" => {}
        url => return Ok(Assaggio::Indirizzo(url.into())),
    }
    let (x, m) = richiesto("voci")?;
    let chiave = [x.id, &m, voce, lingua, testo].join("|");
    let sha = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, chiave.as_bytes());
    let nome: String = sha.as_ref().iter().take(10).map(|b| format!("{b:02x}")).collect();
    let file = dove.join(format!("{nome}.mp3"));
    if !file.exists() {
        std::fs::create_dir_all(dove)?;
        let ultimo = Arc::new(Mutex::new(String::new()));
        let scrivi = ultimo.clone();
        let fatta = registro::con_log(move |m| *chiudi(&scrivi) = m.into(), || genera(&Cosa::Voce { testo, voce, lingua }, &file))?;
        if !fatta {
            let motivo = chiudi(&ultimo).trim_matches([' ', '⚠', '\u{fe0f}']).to_string();
            return detto(if motivo.is_empty() { "la voce non è arrivata".into() } else { motivo });
        }
    }
    Ok(Assaggio::File(file))
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn lingue() {
        assert_eq!((codice_lingua(" Italiano "), codice_lingua("en"), codice_lingua("inglese britannico"), codice_lingua("klingon")), ("it", "en", "en", ""));
    }
}
