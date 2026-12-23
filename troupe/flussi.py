"""I flussi di ComfyUI: un file JSON esportato con «File → Export (API)» e messo in troupe/flussi.

Un flusso è un modello già pronto per il computer di chi l'ha esportato: pesi, passi, misure e lunghezza sono i suoi.
Troupe cambia solo prompt, seme, formato, durata e immagini, e non va oltre i pixel e i fotogrammi del flusso:
se lì quel computer ce la fa, ce la fa anche qui.

I punti da cambiare li trova seguendo i collegamenti. Se un flusso è troppo particolare si danno a mano, scrivendo nel
titolo del nodo: troupe:prompt, troupe:partenza (primo fotogramma), troupe:fine (ultimo fotogramma).
"""

import copy
import json
import math
import random
import re
from pathlib import Path

CARTELLA = Path(__file__).parent / "flussi"
FORMATI = ["16:9", "9:16", "1:1", "4:5", "4:3", "3:4", "21:9"]

CAMPI_TESTO = ("text", "prompt", "clip_l", "t5xxl", "clip_g", "string", "value")
NON_TESTO = {"negative", "clip", "vae", "model", "image", "pixels", "samples", "latent", "latent_image", "clip_vision_output",
             "start_image", "end_image", "seed", "noise", "sampler", "sigmas"}
CAMPI_FOTOGRAMMI = ("length", "num_frames", "video_frames", "frames_number")
CAMPI_FPS = ("fps", "frame_rate")
CAMPI_FINE = ("end_image", "last_frame", "last_image")
USCITA_VIDEO = re.compile(r"(save|combine).*(video|webm|webp|animated)|video.*(save|combine)", re.I)


class FlussoNonValido(ValueError):
    pass


def collegamento(valore) -> str | None:
    """Un ingresso collegato è la coppia [nodo, uscita]; tutto il resto è un valore scritto."""
    return valore[0] if isinstance(valore, list) and len(valore) == 2 and isinstance(valore[0], str) else None


def _numero(flusso: dict, nodo: str, campo: str) -> tuple[str, str] | None:
    """Dove sta scritto davvero un numero: nel nodo, o in quello che glielo passa (PrimitiveInt e simili)."""
    for _ in range(5):
        valore = flusso.get(nodo, {}).get("inputs", {}).get(campo)
        if isinstance(valore, (int, float)) and not isinstance(valore, bool):
            return nodo, campo
        if not (nodo := collegamento(valore)):
            return None
        campo = "value"
    return None


def _testo(flusso: dict, nodo: str, visti: set) -> list[tuple[str, str]]:
    """Risale dal campionatore fino al nodo dove è scritto il prompt."""
    if nodo in visti or nodo not in flusso:
        return []
    visti.add(nodo)
    ingressi = flusso[nodo]["inputs"]
    scritti = [(nodo, c) for c in CAMPI_TESTO if isinstance(ingressi.get(c), str)]
    if scritti:
        return scritti
    prima = ("positive", "conditioning", *CAMPI_TESTO)
    for campo in sorted(ingressi, key=lambda c: prima.index(c) if c in prima else len(prima)):
        if campo not in NON_TESTO and (sopra := collegamento(ingressi[campo])) and (trovati := _testo(flusso, sopra, visti)):
            return trovati
    return []


def _carica_immagine(flusso: dict, nodo: str, visti: set) -> str | None:
    if nodo in visti or nodo not in flusso:
        return None
    visti.add(nodo)
    if flusso[nodo]["class_type"] == "LoadImage":
        return nodo
    return next((t for v in flusso[nodo]["inputs"].values()
                 if (sopra := collegamento(v)) and (t := _carica_immagine(flusso, sopra, visti))), None)


def _con_titolo(flusso: dict, nome: str) -> str | None:
    return next((n for n, v in flusso.items() if (v.get("_meta") or {}).get("title", "").strip().lower() == f"troupe:{nome}"), None)


def analizza(flusso: dict) -> dict:
    """Dove mettere le mani: prompt, semi, misure, fotogrammi, immagini. Solleva FlussoNonValido se non si può usare."""
    if isinstance(flusso, dict) and "nodes" in flusso and "links" in flusso:
        raise FlussoNonValido("è il salvataggio normale di ComfyUI: serve quello per i programmi, da «File → Export (API)»")
    if not isinstance(flusso, dict) or not flusso or not all(
            isinstance(v, dict) and isinstance(v.get("inputs"), dict) and v.get("class_type") for v in flusso.values()):
        raise FlussoNonValido("non è un flusso di ComfyUI in formato API")

    video = any(USCITA_VIDEO.search(v["class_type"]) for v in flusso.values())
    if not video and not any(re.search(r"SaveImage|PreviewImage", v["class_type"]) for v in flusso.values()):
        raise FlussoNonValido("manca un nodo che salva il risultato (Save Image o Save Video)")

    if nodo := _con_titolo(flusso, "prompt"):
        prompt = [(nodo, c) for c in CAMPI_TESTO if isinstance(flusso[nodo]["inputs"].get(c), str)]
    else:
        prompt = []
        for campo in ("positive", "conditioning"):  # KSampler e CFGGuider; BasicGuider
            for v in flusso.values():
                if not prompt and re.search(r"sampler|guider", v["class_type"], re.I) and (sopra := collegamento(v["inputs"].get(campo))):
                    prompt = _testo(flusso, sopra, set())
    if not prompt:
        raise FlussoNonValido("non trovo il nodo del prompt: in ComfyUI dai a quel nodo il titolo «troupe:prompt» ed esporta di nuovo")

    semi = {p for n, v in flusso.items() for c in ("seed", "noise_seed") if c in v["inputs"] and (p := _numero(flusso, n, c))}

    # Le misure sono quelle dell'immagine vuota da cui si parte; i nodi che ripetono gli stessi numeri vanno cambiati insieme.
    misure, base = [], None
    for n, v in flusso.items():
        if "width" in v["inputs"] and "height" in v["inputs"]:
            if (l := _numero(flusso, n, "width")) and (a := _numero(flusso, n, "height")):
                valori = tuple(int(flusso[x]["inputs"][c]) for x, c in (l, a))
                if not base and (re.search("latent", v["class_type"], re.I) or {"batch_size", *CAMPI_FOTOGRAMMI} & v["inputs"].keys()):
                    base = valori
                misure.append((l, a, valori))
    misure = [(l, a) for l, a, valori in misure if valori == base]

    lunghezze = [(p, int(flusso[p[0]]["inputs"][p[1]])) for n, v in flusso.items() for c in CAMPI_FOTOGRAMMI
                 if c in v["inputs"] and (p := _numero(flusso, n, c))] if video else []
    fotogrammi = max((n for _, n in lunghezze), default=0)
    fps = next((float(flusso[p[0]]["inputs"][p[1]]) for n, v in sorted(flusso.items(), key=lambda x: "video" not in x[1]["class_type"].lower())
                for c in CAMPI_FPS if c in v["inputs"] and (p := _numero(flusso, n, c))), 24.0)

    carica = [n for n, v in flusso.items() if v["class_type"] == "LoadImage"]
    fine = _con_titolo(flusso, "fine") or next(
        (t for v in flusso.values() for c in CAMPI_FINE if (sopra := collegamento(v["inputs"].get(c)))
         and (t := _carica_immagine(flusso, sopra, set()))), None)
    altre = [n for n in carica if n != fine]
    partenza = _con_titolo(flusso, "partenza") or (altre[0] if video and altre else None)
    return {"tipo": "video" if video else "immagini", "prompt": prompt, "semi": sorted(semi), "misure": misure, "base": base,
            "fotogrammi": [p for p, n in lunghezze if n == fotogrammi], "massimo": fotogrammi, "fps": fps or 24.0,
            "partenza": partenza, "fine": fine if video else None,
            "riferimenti": [n for n in altre if n != partenza]}


def durate(punti: dict) -> list[int]:
    massima = round((punti["massimo"] - 1) / punti["fps"]) if punti["massimo"] else 0
    return list(range(min(2, massima), massima + 1)) if massima > 0 else []


def misure_per(base: tuple[int, int], formato: str) -> tuple[int, int]:
    """Lo stesso numero di pixel del flusso, nel formato del film. I modelli vogliono multipli di 32."""
    larghezza, altezza = (float(x) for x in formato.split(":"))
    lato = math.sqrt(base[0] * base[1] / (larghezza * altezza))
    return tuple(max(64, int(lato * x / 32 + 0.5) * 32) for x in (larghezza, altezza))


def prepara(flusso: dict, prompt: str, formato: str, durata: int | None = None, partenza: str | None = None,
            fine: str | None = None, riferimenti: list[str] = ()) -> dict:
    """Il flusso pronto da mandare. Le immagini sono i nomi dei file già caricati su ComfyUI."""
    punti, f = analizza(flusso), copy.deepcopy(flusso)

    def scrivi(punto, valore):
        f[punto[0]]["inputs"][punto[1]] = valore

    for punto in punti["prompt"]:
        scrivi(punto, prompt)
    for punto in punti["semi"]:
        scrivi(punto, random.randrange(2**32))
    if punti["misure"]:
        larghezza, altezza = misure_per(punti["base"], formato)
        for l, a in punti["misure"]:
            scrivi(l, larghezza)
            scrivi(a, altezza)
    if durata and punti["fotogrammi"]:
        # Wan vuole 4n+1 fotogrammi, LTX 8n+1: 8n+1 va bene a tutti e due
        for punto in punti["fotogrammi"]:
            scrivi(punto, min(punti["massimo"], round(durata * punti["fps"] / 8) * 8 + 1))
    if partenza and punti["partenza"]:
        f[punti["partenza"]]["inputs"]["image"] = partenza
    if punti["fine"]:
        if fine:
            f[punti["fine"]]["inputs"]["image"] = fine
        else:  # nessuna tavola dopo: si stacca l'ultimo fotogramma, che è facoltativo
            for v in f.values():
                for campo in [c for c in CAMPI_FINE if collegamento(v["inputs"].get(c))]:
                    del v["inputs"][campo]
    for n, nodo in enumerate(punti["riferimenti"]):
        if riferimenti:
            f[nodo]["inputs"]["image"] = riferimenti[min(n, len(riferimenti) - 1)]
    return f


def percorso(nome: str) -> Path:
    return CARTELLA / f"{nome}.json"


def leggi(nome: str) -> dict:
    return json.loads(percorso(nome).read_text(encoding="utf-8"))


def elenco() -> list[dict]:
    """Tutti i flussi della cartella: quelli che non si possono usare hanno il motivo in `errore`."""
    voci = []
    for file in sorted(CARTELLA.glob("*.json")):
        try:
            voci.append({"nome": file.stem, "punti": analizza(leggi(file.stem)), "errore": ""})
        except ValueError as e:  # anche un JSON rotto
            voci.append({"nome": file.stem, "punti": None, "errore": str(e) if isinstance(e, FlussoNonValido) else "non è un file JSON valido"})
    return voci


def aggiungi(nome: str, contenuto: str) -> dict:
    """Salva un flusso, se si può usare. Con lo stesso nome sostituisce il vecchio."""
    try:
        flusso = json.loads(contenuto)
    except ValueError:
        raise FlussoNonValido("non è un file JSON valido")
    punti = analizza(flusso)
    pulito = re.sub(r"[^\w .()+-]+", "-", Path(nome).stem).strip(" .-") or "flusso"
    CARTELLA.mkdir(exist_ok=True)
    percorso(pulito).write_text(json.dumps(flusso, ensure_ascii=False, indent=1), encoding="utf-8")
    return {"nome": pulito, "tipo": punti["tipo"]}


def togli(nome: str) -> None:
    percorso(Path(nome).name).unlink(missing_ok=True)
