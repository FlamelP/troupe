"""I modelli per voci, suoni e musica che girano sul computer, con il motore audio.cpp.

Stanno tutti nello stesso posto su Hugging Face, già nel formato giusto: qui c'è scritto quali sono e come si comandano.
"""

REPO = "audio-cpp/audio.cpp-gguf"
RUOLI = ("voci", "suoni", "musica")

_supertonic = [*((f"F{n}", f"Voce femminile {n}") for n in range(1, 6)), *((f"M{n}", f"Voce maschile {n}") for n in range(1, 6))]
_qwen = [("serena", "Serena, femminile"), ("vivian", "Vivian, femminile"), ("ono_anna", "Anna, femminile"), ("sohee", "Sohee, femminile"),
         ("ryan", "Ryan, maschile"), ("aiden", "Aiden, maschile"), ("eric", "Eric, maschile"), ("dylan", "Dylan, maschile"), ("uncle_fu", "Zio Fu, maschile anziano")]

# «voce» è l'opzione con cui il modello riceve la voce scelta; «massimo» i secondi che sa fare in una volta.
FAMIGLIE = [
    {"id": "supertonic", "tipo": "voci", "nome": "Supertonic", "famiglia": "supertonic", "file": "Supertonic-3-GGUF/supertonic-3-q8_0.gguf",
     "titolo": "Supertonic 3", "gb": 0.45, "licenza": "OpenRAIL, con limiti d'uso", "voce": "--voice-id", "voci": _supertonic,
     "lingue": "en ko ja ar bg cs da de el es et fi fr hi hr hu id it lt lv nl pl pt ro ru sk sl sv tr uk vi".split(),
     "nota": "Parla italiano e altre 30 lingue, con dieci voci. Leggero: va su qualunque computer."},
    {"id": "qwen3-tts", "tipo": "voci", "nome": "Qwen", "famiglia": "qwen3_tts", "file": "Qwen3-TTS-12Hz-1.7B-CustomVoice-GGUF/qwen3-tts-12hz-1.7b-customvoice-q8_0.gguf",
     "titolo": "Qwen3 TTS 1.7B", "gb": 2.82, "licenza": "Apache 2.0", "voce": "--speaker", "voci": _qwen, "lingue": "zh en ja ko de fr ru pt es it".split(),
     "nota": "Parla italiano e altre nove lingue. Più pesante; le sue nove voci sono nate in altre lingue, quindi può restare un accento."},
    {"id": "stable-audio-sfx", "tipo": "suoni", "nome": "Stable Audio", "famiglia": "stable_audio", "file": "Stable-Audio-3-Small-SFX-GGUF/stable-audio-3-small-sfx-q8_0.gguf",
     "titolo": "Stable Audio 3 Small SFX", "gb": 1.68, "licenza": "Stability AI Community", "massimo": 120,
     "nota": "Leggero e svelto. Per usarlo in lavori commerciali bisogna registrarsi da Stability AI e citarla."},
    {"id": "moss-soundeffect", "tipo": "suoni", "nome": "MOSS", "famiglia": "moss_soundeffect", "file": "MOSS-SoundEffect-v2-GGUF/moss-soundeffect-v2-q8_0.gguf",
     "titolo": "MOSS SoundEffect 2", "gb": 4.0, "licenza": "Apache 2.0", "massimo": 30,
     "nota": "Più pesante, ma libero anche per i lavori commerciali."},
    {"id": "ace-step", "tipo": "musica", "nome": "ACE-Step", "famiglia": "ace_step", "file": "ACE-Step1.5-GGUF/turbo/ace-step-1.5-turbo-q8_0.gguf",
     "titolo": "ACE-Step 1.5 Turbo", "gb": 6.19, "licenza": "MIT", "massimo": 600, "altro": ["--task-route", "text2music", "--lyrics", "[Instrumental]"],
     "nota": "Brani interi in ogni genere. Libero anche per i lavori commerciali."},
    {"id": "stable-audio-music", "tipo": "musica", "nome": "Stable Audio", "famiglia": "stable_audio", "file": "Stable-Audio-3-Small-Music-GGUF/stable-audio-3-small-music-q8_0.gguf",
     "titolo": "Stable Audio 3 Small Music", "gb": 1.68, "licenza": "Stability AI Community", "massimo": 120,
     "nota": "Per i computer con poca memoria. Per usarlo in lavori commerciali bisogna registrarsi da Stability AI e citarla."},
]


def famiglia(id_: str) -> dict:
    return next(f for f in FAMIGLIE if f["id"] == id_)


def di_file(file: str) -> dict | None:
    return next((f for f in FAMIGLIE if f["file"] == file), None)


def argomenti(fam: dict, pesi: str, uscita: str, testo: str, durata: float = 0, voce: str = "", lingua: str = "") -> list[str]:
    """Il comando di audio.cpp. `best` sceglie da solo la scheda grafica, se c'è."""
    comando = ["--task", "tts" if fam["tipo"] == "voci" else "gen", "--family", fam["famiglia"], "--model", pesi, "--backend", "best", "--text", testo]
    if fam["tipo"] == "voci":
        comando += ["--language", lingua, fam["voce"], voce]
    else:
        comando += ["--duration-seconds", f"{min(max(durata, 1), fam['massimo']):.1f}", *fam.get("altro", [])]
    return [*comando, "--out", uscita]
