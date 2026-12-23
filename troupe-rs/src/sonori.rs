//! I modelli per voci, suoni e musica che girano sul computer, con il motore audio.cpp.
//!
//! Stanno tutti nello stesso posto su Hugging Face, già nel formato giusto: qui c'è scritto quali sono e come si comandano.

pub const REPO: &str = "audio-cpp/audio.cpp-gguf";
pub const RUOLI: [&str; 3] = ["voci", "suoni", "musica"];

pub struct Famiglia {
    pub id: &'static str,
    pub tipo: &'static str,
    pub nome: &'static str,
    pub famiglia: &'static str,
    pub file: &'static str,
    pub titolo: &'static str,
    pub gb: f64,
    pub licenza: &'static str,
    /// I secondi che sa fare in una volta.
    pub massimo: f64,
    pub altro: &'static [&'static str],
    /// L'opzione con cui riceve la voce scelta.
    pub voce: &'static str,
    pub voci: &'static [(&'static str, &'static str)],
    pub lingue: &'static [&'static str],
    pub nota: &'static str,
}

pub static FAMIGLIE: &[Famiglia] = &[
    Famiglia {
        id: "supertonic", tipo: "voci", nome: "Supertonic", famiglia: "supertonic", file: "Supertonic-3-GGUF/supertonic-3-q8_0.gguf",
        titolo: "Supertonic 3", gb: 0.45, licenza: "OpenRAIL, con limiti d'uso", massimo: 0.0, altro: &[],
        voce: "--voice-id", voci: &[("F1", "Voce femminile 1"), ("F2", "Voce femminile 2"), ("F3", "Voce femminile 3"), ("F4", "Voce femminile 4"), ("F5", "Voce femminile 5"), ("M1", "Voce maschile 1"), ("M2", "Voce maschile 2"), ("M3", "Voce maschile 3"), ("M4", "Voce maschile 4"), ("M5", "Voce maschile 5")],
        lingue: &["en", "ko", "ja", "ar", "bg", "cs", "da", "de", "el", "es", "et", "fi", "fr", "hi", "hr", "hu", "id", "it", "lt", "lv", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sv", "tr", "uk", "vi"],
        nota: "Parla italiano e altre 30 lingue, con dieci voci. Leggero: va su qualunque computer.",
    },
    Famiglia {
        id: "qwen3-tts", tipo: "voci", nome: "Qwen", famiglia: "qwen3_tts", file: "Qwen3-TTS-12Hz-1.7B-CustomVoice-GGUF/qwen3-tts-12hz-1.7b-customvoice-q8_0.gguf",
        titolo: "Qwen3 TTS 1.7B", gb: 2.82, licenza: "Apache 2.0", massimo: 0.0, altro: &[],
        voce: "--speaker", voci: &[("serena", "Serena, femminile"), ("vivian", "Vivian, femminile"), ("ono_anna", "Anna, femminile"), ("sohee", "Sohee, femminile"), ("ryan", "Ryan, maschile"), ("aiden", "Aiden, maschile"), ("eric", "Eric, maschile"), ("dylan", "Dylan, maschile"), ("uncle_fu", "Zio Fu, maschile anziano")],
        lingue: &["zh", "en", "ja", "ko", "de", "fr", "ru", "pt", "es", "it"],
        nota: "Parla italiano e altre nove lingue. Più pesante; le sue nove voci sono nate in altre lingue, quindi può restare un accento.",
    },
    Famiglia {
        id: "stable-audio-sfx", tipo: "suoni", nome: "Stable Audio", famiglia: "stable_audio", file: "Stable-Audio-3-Small-SFX-GGUF/stable-audio-3-small-sfx-q8_0.gguf",
        titolo: "Stable Audio 3 Small SFX", gb: 1.68, licenza: "Stability AI Community", massimo: 120.0, altro: &[],
        voce: "", voci: &[],
        lingue: &[],
        nota: "Leggero e svelto. Per usarlo in lavori commerciali bisogna registrarsi da Stability AI e citarla.",
    },
    Famiglia {
        id: "moss-soundeffect", tipo: "suoni", nome: "MOSS", famiglia: "moss_soundeffect", file: "MOSS-SoundEffect-v2-GGUF/moss-soundeffect-v2-q8_0.gguf",
        titolo: "MOSS SoundEffect 2", gb: 4.0, licenza: "Apache 2.0", massimo: 30.0, altro: &[],
        voce: "", voci: &[],
        lingue: &[],
        nota: "Più pesante, ma libero anche per i lavori commerciali.",
    },
    Famiglia {
        id: "ace-step", tipo: "musica", nome: "ACE-Step", famiglia: "ace_step", file: "ACE-Step1.5-GGUF/turbo/ace-step-1.5-turbo-q8_0.gguf",
        titolo: "ACE-Step 1.5 Turbo", gb: 6.19, licenza: "MIT", massimo: 600.0, altro: &["--task-route", "text2music", "--lyrics", "[Instrumental]"],
        voce: "", voci: &[],
        lingue: &[],
        nota: "Brani interi in ogni genere. Libero anche per i lavori commerciali.",
    },
    Famiglia {
        id: "stable-audio-music", tipo: "musica", nome: "Stable Audio", famiglia: "stable_audio", file: "Stable-Audio-3-Small-Music-GGUF/stable-audio-3-small-music-q8_0.gguf",
        titolo: "Stable Audio 3 Small Music", gb: 1.68, licenza: "Stability AI Community", massimo: 120.0, altro: &[],
        voce: "", voci: &[],
        lingue: &[],
        nota: "Per i computer con poca memoria. Per usarlo in lavori commerciali bisogna registrarsi da Stability AI e citarla.",
    },
];
pub fn famiglia(id: &str) -> Option<&'static Famiglia> {
    FAMIGLIE.iter().find(|f| f.id == id)
}

pub fn di_file(file: &str) -> Option<&'static Famiglia> {
    FAMIGLIE.iter().find(|f| f.file == file)
}

#[derive(Default)]
pub struct Richiesta<'a> {
    pub testo: &'a str,
    pub durata: f64,
    pub voce: &'a str,
    pub lingua: &'a str,
}

/// Il comando di audio.cpp. `best` sceglie da solo la scheda grafica, se c'è.
pub fn argomenti(fam: &Famiglia, pesi: &str, uscita: &str, r: &Richiesta) -> Vec<String> {
    let compito = if fam.tipo == "voci" { "tts" } else { "gen" };
    let mut c: Vec<String> = ["--task", compito, "--family", fam.famiglia, "--model", pesi, "--backend", "best", "--text", r.testo].map(String::from).into();
    if fam.tipo == "voci" {
        c.extend(["--language", r.lingua, fam.voce, r.voce].map(String::from));
    } else {
        c.extend(["--duration-seconds".into(), format!("{:.1}", r.durata.max(1.0).min(fam.massimo))]);
        c.extend(fam.altro.iter().map(|x| x.to_string()));
    }
    c.extend(["--out".into(), uscita.into()]);
    c
}
