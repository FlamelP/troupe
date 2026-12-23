//! Le famiglie di modelli per immagini e video che Troupe sa far girare da sola, con stable-diffusion.cpp.
//!
//! Un modello visivo non è un file solo: accanto ai pesi servono chi legge il prompt e chi trasforma i numeri in pixel.
//! Qui c'è scritto quali pezzi vanno insieme e con quali parametri. Entrano solo le famiglie documentate da
//! stable-diffusion.cpp: https://github.com/leejet/stable-diffusion.cpp/tree/master/docs/models
//! Per aggiungerne una basta una voce in FAMIGLIE.

use regex_lite::Regex;

use crate::rx;

pub struct Pezzo {
    pub opzione: &'static str,
    pub repo: &'static str,
    pub percorso: &'static str,
    pub gb: f64,
}

pub struct Famiglia {
    pub id: &'static str,
    pub nome: &'static str,
    /// Le parole con cui trovarla su Hugging Face.
    pub cerca: &'static str,
    pub tipo: &'static str,
    /// Sul nome del modello; vince la prima famiglia che combacia.
    pub riconosci: &'static str,
    /// Cosa non deve esserci dopo.
    pub ma_non: &'static str,
    /// I file da saltare.
    pub escludi: &'static str,
    pub pezzi: &'static [Pezzo],
    /// Due modelli in fila: il primo imposta il movimento, il secondo rifinisce. (opzione, questo, l'altro)
    pub gemello: Option<(&'static str, &'static str, &'static str)>,
    pub argomenti: &'static [&'static str],
    pub negativo: &'static str,
    pub coda: &'static str,
    pub passi: i64,
    pub riferimenti: usize,
    pub fps: i64,
    pub durate: &'static [i64],
    pub multiplo: i64,
    /// "può" partire da un'immagine, le "serve", oppure vuoto.
    pub partenza: &'static str,
    pub fine: bool,
    pub audio: bool,
}

pub struct Consigliato {
    pub repo: &'static str,
    pub file: &'static str,
    pub nome: &'static str,
    pub pesi: f64,
    pub nota: &'static str,
}

// Pezzi in comune fra più modelli: si scaricano una volta sola.
const QWEN3_4B: Pezzo = Pezzo { opzione: "--llm", repo: "unsloth/Qwen3-4B-GGUF", percorso: "Qwen3-4B-Q4_K_M.gguf", gb: 2.5 };
const VAE_FLUX2: Pezzo = Pezzo { opzione: "--vae", repo: "Comfy-Org/vae-text-encorder-for-flux-klein-4b", percorso: "split_files/vae/flux2-vae.safetensors", gb: 0.34 };
const UMT5: Pezzo = Pezzo { opzione: "--t5xxl", repo: "city96/umt5-xxl-encoder-gguf", percorso: "umt5-xxl-encoder-Q4_K_M.gguf", gb: 3.66 };
const VAE_WAN22: Pezzo = Pezzo { opzione: "--vae", repo: "Comfy-Org/Wan_2.2_ComfyUI_Repackaged", percorso: "split_files/vae/wan2.2_vae.safetensors", gb: 1.41 };
const VAE_WAN21: Pezzo = Pezzo { opzione: "--vae", repo: "Comfy-Org/Wan_2.2_ComfyUI_Repackaged", percorso: "split_files/vae/wan_2.1_vae.safetensors", gb: 0.25 };

/// Il «cosa non voglio» con cui Wan è stato allenato.
const NEGATIVO_WAN: &str = "色调艳丽，过曝，静态，细节模糊不清，字幕，风格，作品，画作，画面，静止，整体发灰，最差质量，低质量，JPEG压缩残留，丑陋的，残缺的，多余的手指，画得不好的手部，画得不好的脸部，畸形的，毁容的，形态畸形的肢体，手指融合，静止不动的画面，杂乱的背景，三条腿，背景人很多，倒着走";

pub static FAMIGLIE: &[Famiglia] = &[
    Famiglia {
        id: "flux2-klein-4b", nome: "FLUX.2 klein", cerca: "flux 2 klein 4b", tipo: "immagini", riconosci: "(?i)flux[-_.]?2[-_.]klein[-_.]4b", ma_non: "", escludi: "",
        pezzi: &[QWEN3_4B, VAE_FLUX2],
        gemello: None,
        argomenti: &["--cfg-scale", "1", "--sampling-method", "euler"],
        negativo: "", coda: "",
        passi: 4, riferimenti: 4, fps: 0, durate: &[], multiplo: 16, partenza: "", fine: false, audio: false,
    },
    Famiglia {
        id: "flux2-klein-9b", nome: "FLUX.2 klein", cerca: "flux 2 klein 9b", tipo: "immagini", riconosci: "(?i)flux[-_.]?2[-_.]klein[-_.]9b", ma_non: "", escludi: "",
        pezzi: &[Pezzo { opzione: "--llm", repo: "unsloth/Qwen3-8B-GGUF", percorso: "Qwen3-8B-Q4_K_M.gguf", gb: 5.03 }, VAE_FLUX2],
        gemello: None,
        argomenti: &["--cfg-scale", "1", "--sampling-method", "euler"],
        negativo: "", coda: "",
        passi: 4, riferimenti: 4, fps: 0, durate: &[], multiplo: 16, partenza: "", fine: false, audio: false,
    },
    Famiglia {
        id: "z-image-turbo", nome: "Z-Image", cerca: "z image turbo", tipo: "immagini", riconosci: "(?i)z[-_.]?image[-_.]turbo", ma_non: "", escludi: "",
        pezzi: &[QWEN3_4B, Pezzo { opzione: "--vae", repo: "Comfy-Org/z_image_turbo", percorso: "split_files/vae/ae.safetensors", gb: 0.34 }],
        gemello: None,
        argomenti: &["--cfg-scale", "1"],
        negativo: "", coda: "",
        passi: 8, riferimenti: 0, fps: 0, durate: &[], multiplo: 16, partenza: "", fine: false, audio: false,
    },
    Famiglia {
        id: "fastwan-5b", nome: "FastWan", cerca: "fastwan2.2", tipo: "video", riconosci: "(?i)fastwan[-_.]?2[-_.]2[-_.]ti2v[-_.]5b", ma_non: "", escludi: "",
        pezzi: &[UMT5, VAE_WAN22],
        gemello: None,
        argomenti: &["--cfg-scale", "1", "--sampling-method", "lcm", "--sigmas", "1,0.757,0.522,0", "--vae-tiling"],
        negativo: "", coda: "",
        passi: 3, riferimenti: 0, fps: 24, durate: &[2, 3, 4, 5], multiplo: 32, partenza: "può", fine: false, audio: false,
    },
    Famiglia {
        id: "wan22-5b", nome: "Wan 2.2", cerca: "wan2.2 ti2v 5b", tipo: "video", riconosci: "(?i)wan[-_.]?2[-_.]2[-_.]ti2v[-_.]5b", ma_non: "(?i)turbo|lightning|distill|fast", escludi: "",
        pezzi: &[UMT5, VAE_WAN22],
        gemello: None,
        argomenti: &["--cfg-scale", "6", "--sampling-method", "euler", "--flow-shift", "3", "--vae-tiling"],
        negativo: NEGATIVO_WAN, coda: "",
        passi: 20, riferimenti: 0, fps: 24, durate: &[2, 3, 4, 5], multiplo: 32, partenza: "può", fine: false, audio: false,
    },
    Famiglia {
        id: "anisora-32", nome: "AniSora", cerca: "anisora", tipo: "video", riconosci: "(?i)anisora[-_.]?v?3[-_.]2", ma_non: "", escludi: "",
        pezzi: &[UMT5, VAE_WAN21],
        gemello: Some(("--high-noise-diffusion-model", "Low", "High")),
        argomenti: &["--cfg-scale", "1", "--sampling-method", "euler", "--moe-boundary", "0.9", "--flow-shift", "5", "--vae-tiling"],
        negativo: "", coda: " aesthetic score: 5.0. motion score: 3.0. There is no text in the video.",
        passi: 8, riferimenti: 0, fps: 16, durate: &[2, 3, 4, 5], multiplo: 16, partenza: "serve", fine: false, audio: false,
    },
    Famiglia {
        id: "wan22-i2v-14b", nome: "Wan 2.2", cerca: "wan2.2 i2v 14b", tipo: "video", riconosci: "(?i)wan[-_.]?2[-_.]2[-_.]i2v[-_.]a?14b", ma_non: "(?i)turbo|lightning|distill|fast", escludi: "",
        pezzi: &[UMT5, VAE_WAN21],
        gemello: Some(("--high-noise-diffusion-model", "Low", "High")),
        argomenti: &["--cfg-scale", "3.5", "--sampling-method", "euler", "--high-noise-steps", "8", "--flow-shift", "3", "--vae-tiling"],
        negativo: NEGATIVO_WAN, coda: "",
        passi: 10, riferimenti: 0, fps: 16, durate: &[2, 3, 4, 5], multiplo: 16, partenza: "serve", fine: true, audio: false,
    },
    Famiglia {
        id: "ltx-25", nome: "LTX", cerca: "ltx 2.5", tipo: "video", riconosci: "(?i)ltx[-_.]?v?2[-_.]5", ma_non: "(?i)distill|eros", escludi: "(?i)distill",
        pezzi: &[Pezzo { opzione: "--llm", repo: "Rootport/Nz-Gemma4-12B-LTX25", percorso: "TextEncoder/LTX-2.5-gemma4-12b-text-encoder-Q4_K_M.gguf", gb: 9.23 }, Pezzo { opzione: "--vae", repo: "unsloth/LTX-2.5-GGUF", percorso: "vae/ltx-2.5-video-vae-conv-bf16.safetensors", gb: 1.5 }, Pezzo { opzione: "--audio-vae", repo: "unsloth/LTX-2.5-GGUF", percorso: "vae/ltx-2.5-audio-vae-bf16.safetensors", gb: 0.4 }],
        gemello: None,
        argomenti: &["--cfg-scale", "3", "--sampling-method", "euler", "--vae-tiling"],
        negativo: "worst quality, low quality, blurry, distorted, artifacts", coda: "",
        passi: 20, riferimenti: 0, fps: 24, durate: &[2, 3, 4, 5], multiplo: 32, partenza: "può", fine: true, audio: true,
    },
];

pub static CONSIGLIATI: &[Consigliato] = &[
    Consigliato { repo: "leejet/FLUX.2-klein-4B-GGUF", file: "flux-2-klein-4b-Q4_0.gguf", nome: "FLUX.2 klein 4B", pesi: 2.46, nota: "Il più adatto alle tavole: copia volti e costumi dalle foto di riferimento, così i personaggi restano gli stessi." },
    Consigliato { repo: "leejet/Z-Image-Turbo-GGUF", file: "z_image_turbo-Q4_K.gguf", nome: "Z-Image Turbo", pesi: 3.86, nota: "Specializzato nel fotorealismo. Parte solo dal testo: non guarda le foto di riferimento." },
    Consigliato { repo: "Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF", file: "FastWan2.2-TI2V-5B-q6_k.gguf", nome: "FastWan 2.2 5B", pesi: 4.21, nota: "Da provare per primo: finisce in 3 passi invece di 20. Clip fino a 5 secondi, parte dalla tavola. Senza audio." },
    Consigliato { repo: "QuantStack/Wan2.2-TI2V-5B-GGUF", file: "Wan2.2-TI2V-5B-Q4_K_M.gguf", nome: "Wan 2.2 5B", pesi: 3.43, nota: "La versione completa: molto più lenta, segue meglio il prompt. Clip fino a 5 secondi, parte dalla tavola. Senza audio." },
    Consigliato { repo: "youcef079/Index-Anisora-V3.2-GGUF", file: "Low/Index-Anisora-V3.2-Low-Q4_0.gguf", nome: "AniSora 3.2", pesi: 18.06, nota: "Fatto per gli anime, allenato da Bilibili sui movimenti ampi: il più indicato qui per i combattimenti. Vuole una scheda grafica potente e parte sempre dalla tavola. Senza audio." },
    Consigliato { repo: "QuantStack/Wan2.2-I2V-A14B-GGUF", file: "LowNoise/Wan2.2-I2V-A14B-LowNoise-Q4_K_S.gguf", nome: "Wan 2.2 14B", pesi: 17.5, nota: "Il più curato, per computer con una scheda grafica potente. Ha sempre bisogno della tavola. Senza audio." },
    Consigliato { repo: "unsloth/LTX-2.5-GGUF", file: "ltx-2.5-22b-dev-Q4_K_M.gguf", nome: "LTX-2.5", pesi: 13.58, nota: "L'unico qui che fa anche voci e suoni, insieme alla clip. Fino a 5 secondi, parte dalla tavola. Vuole una scheda grafica potente. Gratis per chi fattura meno di 10 milioni di dollari l'anno." },
];
pub fn trova(schema: &str, testo: &str) -> bool {
    !schema.is_empty() && Regex::new(schema).is_ok_and(|r| r.is_match(testo))
}

pub fn riconosci(nome: &str) -> Option<&'static Famiglia> {
    if rx!(r"(?i)encoder|qwen|upsampl|[-_.](te|pup|vae|lora)[-_.]").is_match(nome) {
        return None; // pezzi sciolti, non modelli completi
    }
    FAMIGLIE.iter().find(|f| Regex::new(f.riconosci).ok().and_then(|r| r.find(nome)).is_some_and(|m| !trova(f.ma_non, &nome[m.end()..])))
}

pub fn famiglia(id: &str) -> Option<&'static Famiglia> {
    FAMIGLIE.iter().find(|f| f.id == id)
}

/// «16:9» → (16, 9).
pub fn lati(formato: &str) -> (f64, f64) {
    let (l, a) = formato.split_once(':').unwrap_or(("16", "9"));
    (l.trim().parse().unwrap_or(16.0), a.trim().parse().unwrap_or(9.0))
}

/// Larghezza e altezza con quel formato e circa quell'area, nei multipli che il modello accetta.
pub fn misure(formato: &str, area: i64, multiplo: i64) -> (i64, i64) {
    let (l, a) = lati(formato);
    let lato = (area as f64 / (l * a)).sqrt();
    let m = |v: f64| multiplo.max((v * lato / multiplo as f64).round_ties_even() as i64 * multiplo);
    (m(l), m(a))
}

/// Per stable-diffusion.cpp le parentesi cambiano il peso delle parole: qui sono solo punteggiatura.
pub fn pulisci(prompt: &str) -> String {
    let senza = rx!(r"\s*[(\[]([^()\[\]]*)[)\]]").replace_all(prompt, ", ${1},").replace(['(', ')', '[', ']'], "");
    rx!(r",[\s,]*([,.;:])").replace_all(&senza, "${1}").trim().into()
}

#[derive(Default)]
pub struct Richiesta<'a> {
    pub prompt: &'a str,
    pub dimensioni: (i64, i64),
    pub secondi: i64,
    pub partenza: String,
    pub fine: String,
    pub riferimenti: Vec<String>,
}

/// `pezzi`: opzione e file, per esempio `--vae` e «…/ae.safetensors».
pub fn argomenti(fam: &Famiglia, pezzi: &[(String, String)], r: &Richiesta, uscita: &str, seme: u64) -> Vec<String> {
    let mut c: Vec<String> = pezzi.iter().flat_map(|(o, f)| [o.clone(), f.clone()]).collect();
    let mut metti = |v: &[&str]| c.extend(v.iter().map(|x| x.to_string()));
    metti(&["-p", &(pulisci(r.prompt) + fam.coda), "-W", &r.dimensioni.0.to_string(), "-H", &r.dimensioni.1.to_string()]);
    metti(&["--steps", &fam.passi.to_string(), "-s", &seme.to_string()]);
    metti(fam.argomenti);
    if !fam.negativo.is_empty() {
        metti(&["-n", fam.negativo]);
    }
    if fam.tipo == "video" {
        metti(&["-M", "vid_gen", "--fps", &fam.fps.to_string(), "--video-frames", &(r.secondi * fam.fps + 1).to_string()]);
    }
    if !r.partenza.is_empty() {
        metti(&["-i", &r.partenza]);
    }
    if !r.fine.is_empty() && fam.fine {
        metti(&["--end-img", &r.fine]);
    }
    for foto in r.riferimenti.iter().take(fam.riferimenti) {
        metti(&["-r", foto]);
    }
    metti(&["-o", uscita]);
    c
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn riconosce() {
        let r = |n| riconosci(n).map(|f| f.id);
        assert_eq!(r("FLUX.2-klein-4B-GGUF"), Some("flux2-klein-4b"));
        assert_eq!(r("Wan2.2-TI2V-5B-GGUF"), Some("wan22-5b"));
        assert_eq!(r("Wan2.2-TI2V-5B-Turbo-GGUF"), None);
        assert_eq!(r("FastWan2.2-TI2V-5B-FullAttn-GGUF"), Some("fastwan-5b"));
        assert_eq!(r("LTX-2.5-GGUF"), Some("ltx-25"));
        assert_eq!(r("LTX-2.5-distilled"), None);
        assert_eq!(r("umt5-xxl-encoder-gguf"), None);
    }

    #[test]
    fn misure_e_prompt() {
        assert_eq!(misure("16:9", 832 * 480, 32), (832, 480));
        assert_eq!(misure("9:16", 1024 * 1024, 16), (768, 1360));
        assert_eq!(pulisci("a man (tall), [old] walks (fast)."), "a man, tall, old, walks, fast.");
    }
}
