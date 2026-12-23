"""Le famiglie di modelli per immagini e video che Troupe sa far girare da sola, con stable-diffusion.cpp.

Un modello visivo non è un file solo: accanto ai pesi servono chi legge il prompt e chi trasforma i numeri in pixel.
Qui c'è scritto quali pezzi vanno insieme e con quali parametri. Entrano solo le famiglie documentate da
stable-diffusion.cpp: https://github.com/leejet/stable-diffusion.cpp/tree/master/docs/models
Per aggiungerne una basta una voce in FAMIGLIE.
"""

import re

# Pezzi in comune fra più modelli: si scaricano una volta sola. (opzione, repo, percorso, GB)
QWEN3_4B = ("--llm", "unsloth/Qwen3-4B-GGUF", "Qwen3-4B-Q4_K_M.gguf", 2.5)
VAE_FLUX2 = ("--vae", "Comfy-Org/vae-text-encorder-for-flux-klein-4b", "split_files/vae/flux2-vae.safetensors", 0.34)
UMT5 = ("--t5xxl", "city96/umt5-xxl-encoder-gguf", "umt5-xxl-encoder-Q4_K_M.gguf", 3.66)
VAE_WAN22 = ("--vae", "Comfy-Org/Wan_2.2_ComfyUI_Repackaged", "split_files/vae/wan2.2_vae.safetensors", 1.41)
VAE_WAN21 = ("--vae", "Comfy-Org/Wan_2.2_ComfyUI_Repackaged", "split_files/vae/wan_2.1_vae.safetensors", 0.25)

# Il «cosa non voglio» con cui Wan è stato allenato
NEGATIVO_WAN = ("色调艳丽，过曝，静态，细节模糊不清，字幕，风格，作品，画作，画面，静止，整体发灰，最差质量，低质量，JPEG压缩残留，丑陋的，残缺的，多余的手指，"
                "画得不好的手部，画得不好的脸部，畸形的，毁容的，形态畸形的肢体，手指融合，静止不动的画面，杂乱的背景，三条腿，背景人很多，倒着走")

# cerca: le parole con cui trovarla su Hugging Face. riconosci: sul nome del modello. Vince la prima famiglia che combacia.
FAMIGLIE = [
    {"id": "flux2-klein-4b", "nome": "FLUX.2 klein", "cerca": "flux 2 klein 4b", "tipo": "immagini", "riconosci": r"flux[-_.]?2[-_.]klein[-_.]4b", "pezzi": [QWEN3_4B, VAE_FLUX2],
     "argomenti": ["--cfg-scale", "1", "--sampling-method", "euler"], "passi": 4, "riferimenti": 4},
    {"id": "flux2-klein-9b", "nome": "FLUX.2 klein", "cerca": "flux 2 klein 9b", "tipo": "immagini", "riconosci": r"flux[-_.]?2[-_.]klein[-_.]9b", "pezzi": [
        ("--llm", "unsloth/Qwen3-8B-GGUF", "Qwen3-8B-Q4_K_M.gguf", 5.03), VAE_FLUX2],
     "argomenti": ["--cfg-scale", "1", "--sampling-method", "euler"], "passi": 4, "riferimenti": 4},
    {"id": "z-image-turbo", "nome": "Z-Image", "cerca": "z image turbo", "tipo": "immagini", "riconosci": r"z[-_.]?image[-_.]turbo", "pezzi": [
        QWEN3_4B, ("--vae", "Comfy-Org/z_image_turbo", "split_files/vae/ae.safetensors", 0.34)],
     "argomenti": ["--cfg-scale", "1"], "passi": 8},
    # il preset ufficiale a tre passi: i valori di --sigmas fanno parte del modello
    {"id": "fastwan-5b", "nome": "FastWan", "cerca": "fastwan2.2", "tipo": "video", "riconosci": r"fastwan[-_.]?2[-_.]2[-_.]ti2v[-_.]5b", "pezzi": [UMT5, VAE_WAN22],
     "argomenti": ["--cfg-scale", "1", "--sampling-method", "lcm", "--sigmas", "1,0.757,0.522,0", "--vae-tiling"], "passi": 3,
     "fps": 24, "durate": [2, 3, 4, 5], "multiplo": 32, "partenza": "può"},
    {"id": "wan22-5b", "nome": "Wan 2.2", "cerca": "wan2.2 ti2v 5b", "tipo": "video", "riconosci": r"wan[-_.]?2[-_.]2[-_.]ti2v[-_.]5b(?!.*(turbo|lightning|distill|fast))", "pezzi": [UMT5, VAE_WAN22],
     "argomenti": ["--cfg-scale", "6", "--sampling-method", "euler", "--flow-shift", "3", "--vae-tiling"], "negativo": NEGATIVO_WAN, "passi": 20,
     "fps": 24, "durate": [2, 3, 4, 5], "multiplo": 32, "partenza": "può"},
    # Wan 2.2 14B riallenato sugli anime. Parametri e coda del prompt sono quelli ufficiali:
    # https://github.com/bilibili/Index-anisora/tree/main/anisoraV3.2
    {"id": "anisora-32", "nome": "AniSora", "cerca": "anisora", "tipo": "video", "riconosci": r"anisora[-_.]?v?3[-_.]2", "pezzi": [UMT5, VAE_WAN21],
     "gemello": ("--high-noise-diffusion-model", "Low", "High"),
     "argomenti": ["--cfg-scale", "1", "--sampling-method", "euler", "--moe-boundary", "0.9", "--flow-shift", "5", "--vae-tiling"],
     "coda": " aesthetic score: 5.0. motion score: 3.0. There is no text in the video.",
     "passi": 8, "fps": 16, "durate": [2, 3, 4, 5], "multiplo": 16, "partenza": "serve"},
    # due modelli in fila: il primo imposta il movimento, il secondo rifinisce
    {"id": "wan22-i2v-14b", "nome": "Wan 2.2", "cerca": "wan2.2 i2v 14b", "tipo": "video", "riconosci": r"wan[-_.]?2[-_.]2[-_.]i2v[-_.]a?14b(?!.*(turbo|lightning|distill|fast))", "pezzi": [UMT5, VAE_WAN21],
     "gemello": ("--high-noise-diffusion-model", "Low", "High"),
     "argomenti": ["--cfg-scale", "3.5", "--sampling-method", "euler", "--high-noise-steps", "8", "--flow-shift", "3", "--vae-tiling"],
     "negativo": NEGATIVO_WAN, "passi": 10, "fps": 16, "durate": [2, 3, 4, 5], "multiplo": 16, "partenza": "serve", "fine": True},
    # Fa anche voci e suoni. Solo la versione «dev»: per quella «distilled» stable-diffusion.cpp non dà i parametri della 2.5.
    # Chi legge il prompt è un Gemma ritoccato apposta: quello normale non va bene.
    {"id": "ltx-25", "nome": "LTX", "cerca": "ltx 2.5", "tipo": "video", "riconosci": r"ltx[-_.]?v?2[-_.]5(?!.*(distill|eros))", "escludi": r"distill", "pezzi": [
        ("--llm", "Rootport/Nz-Gemma4-12B-LTX25", "TextEncoder/LTX-2.5-gemma4-12b-text-encoder-Q4_K_M.gguf", 9.23),
        ("--vae", "unsloth/LTX-2.5-GGUF", "vae/ltx-2.5-video-vae-conv-bf16.safetensors", 1.5),
        ("--audio-vae", "unsloth/LTX-2.5-GGUF", "vae/ltx-2.5-audio-vae-bf16.safetensors", 0.4)],
     "argomenti": ["--cfg-scale", "3", "--sampling-method", "euler", "--vae-tiling"], "negativo": "worst quality, low quality, blurry, distorted, artifacts",
     "passi": 20, "fps": 24, "durate": [2, 3, 4, 5], "multiplo": 32, "partenza": "può", "fine": True, "audio": True},
]

CONSIGLIATI = [
    {"repo": "leejet/FLUX.2-klein-4B-GGUF", "file": "flux-2-klein-4b-Q4_0.gguf", "nome": "FLUX.2 klein 4B", "pesi": 2.46,
     "nota": "Il più adatto alle tavole: copia volti e costumi dalle foto di riferimento, così i personaggi restano gli stessi."},
    {"repo": "leejet/Z-Image-Turbo-GGUF", "file": "z_image_turbo-Q4_K.gguf", "nome": "Z-Image Turbo", "pesi": 3.86,
     "nota": "Specializzato nel fotorealismo. Parte solo dal testo: non guarda le foto di riferimento."},
    {"repo": "Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF", "file": "FastWan2.2-TI2V-5B-q6_k.gguf", "nome": "FastWan 2.2 5B", "pesi": 4.21,
     "nota": "Da provare per primo: finisce in 3 passi invece di 20. Clip fino a 5 secondi, parte dalla tavola. Senza audio."},
    {"repo": "QuantStack/Wan2.2-TI2V-5B-GGUF", "file": "Wan2.2-TI2V-5B-Q4_K_M.gguf", "nome": "Wan 2.2 5B", "pesi": 3.43,
     "nota": "La versione completa: molto più lenta, segue meglio il prompt. Clip fino a 5 secondi, parte dalla tavola. Senza audio."},
    {"repo": "youcef079/Index-Anisora-V3.2-GGUF", "file": "Low/Index-Anisora-V3.2-Low-Q4_0.gguf", "nome": "AniSora 3.2", "pesi": 18.06,
     "nota": "Fatto per gli anime, allenato da Bilibili sui movimenti ampi: il più indicato qui per i combattimenti. Vuole una scheda grafica potente e parte sempre dalla tavola. Senza audio."},
    {"repo": "QuantStack/Wan2.2-I2V-A14B-GGUF", "file": "LowNoise/Wan2.2-I2V-A14B-LowNoise-Q4_K_S.gguf", "nome": "Wan 2.2 14B", "pesi": 17.5,
     "nota": "Il più curato, per computer con una scheda grafica potente. Ha sempre bisogno della tavola. Senza audio."},
    {"repo": "unsloth/LTX-2.5-GGUF", "file": "ltx-2.5-22b-dev-Q4_K_M.gguf", "nome": "LTX-2.5", "pesi": 13.58,
     "nota": "L'unico qui che fa anche voci e suoni, insieme alla clip. Fino a 5 secondi, parte dalla tavola. Vuole una scheda grafica potente. Gratis per chi fattura meno di 10 milioni di dollari l'anno."},
]


def riconosci(nome: str) -> dict | None:
    if re.search(r"encoder|qwen|upsampl|[-_.](te|pup|vae|lora)[-_.]", nome, re.I):
        return None  # pezzi sciolti, non modelli completi
    return next((f for f in FAMIGLIE if re.search(f["riconosci"], nome, re.I)), None)


def famiglia(id_famiglia: str) -> dict:
    return next(f for f in FAMIGLIE if f["id"] == id_famiglia)


def misure(formato: str, area: int, multiplo: int = 16) -> tuple[int, int]:
    """Larghezza e altezza con quel formato e circa quell'area, nei multipli che il modello accetta."""
    larghezza, altezza = (float(x) for x in formato.split(":"))
    lato = (area / (larghezza * altezza)) ** 0.5
    return tuple(max(multiplo, round(v * lato / multiplo) * multiplo) for v in (larghezza, altezza))


def pulisci(prompt: str) -> str:
    """Per stable-diffusion.cpp le parentesi cambiano il peso delle parole: qui sono solo punteggiatura."""
    senza = re.sub(r"\s*[(\[]([^()\[\]]*)[)\]]", r", \1,", prompt)
    return re.sub(r",\s*([,.;:])", r"\1", re.sub(r"[()\[\]]", "", senza)).strip()


def argomenti(fam: dict, pezzi: dict[str, str], prompt: str, dimensioni: tuple[int, int], uscita: str, seme: int, secondi: int = 0,
              partenza: str = "", fine: str = "", riferimenti: list[str] = ()) -> list[str]:
    """`pezzi`: opzione -> file, per esempio {"--vae": "…/ae.safetensors"}."""
    comando = [x for coppia in pezzi.items() for x in coppia]
    comando += ["-p", pulisci(prompt) + fam.get("coda", ""), "-W", str(dimensioni[0]), "-H", str(dimensioni[1]), "--steps", str(fam["passi"]), "-s", str(seme), *fam["argomenti"]]
    if fam.get("negativo"):
        comando += ["-n", fam["negativo"]]
    if fam["tipo"] == "video":
        comando += ["-M", "vid_gen", "--fps", str(fam["fps"]), "--video-frames", str(secondi * fam["fps"] + 1)]
    if partenza:
        comando += ["-i", partenza]
    if fine and fam.get("fine"):
        comando += ["--end-img", fine]
    for foto in list(riferimenti)[:fam.get("riferimenti", 0)]:
        comando += ["-r", foto]
    return [*comando, "-o", uscita]
