"""Modelli di scrittura sul tuo computer (o su un altro della tua rete): niente chiave, niente costi a consumo.

Il modello può averlo scaricato Troupe (vedi modelli.py) oppure stare in un altro programma.
In quel caso vanno bene tutti i server compatibili con l'API di OpenAI: Ollama, LM Studio, llama.cpp, vLLM, Jan...
Ollama lo riconosciamo e gli parliamo con la sua API: solo così si può decidere quanto testo tiene a mente.
Di fabbrica ne tiene poco e taglia il resto senza dirlo, e la bibbia di un film non ci sta.
"""

import json
import os
import urllib.error
import urllib.request

import fermate
import modelli

INDIRIZZO = "http://localhost:11434"
CONTESTO = 32768
ATTESA = 60 * 60  # un modello grande su un computer piccolo può metterci molto


class SenzaVista(RuntimeError):
    """Il modello legge solo testo: chi gli passa immagini decide se farne a meno."""


def dove() -> str:
    """"troupe": un modello scaricato dalla pagina Modelli; "server": Ollama, LM Studio o un altro programma."""
    return os.getenv("TROUPE_LOCALE_DOVE") or "troupe"


def indirizzo() -> str:
    """L'indirizzo base, senza /v1: lo accettiamo scritto in tutti e due i modi."""
    url = (os.getenv("TROUPE_LOCALE_URL") or INDIRIZZO).strip().rstrip("/")
    return url.removesuffix("/v1")


def modello() -> str:
    return os.getenv("TROUPE_LOCALE_MODELLO") or ""


def contesto() -> int:
    return int(os.getenv("TROUPE_LOCALE_CONTESTO") or CONTESTO)


def _chiama(percorso: str, corpo: dict | None = None, attesa: float = 10, base: str = "") -> dict:
    intestazioni = {"Content-Type": "application/json"}
    if chiave := os.getenv("TROUPE_LOCALE_CHIAVE"):
        intestazioni["Authorization"] = f"Bearer {chiave}"
    richiesta = urllib.request.Request((base or indirizzo()) + percorso, json.dumps(corpo).encode() if corpo is not None else None, intestazioni)
    try:
        with urllib.request.urlopen(richiesta, timeout=attesa) as risposta:
            return json.loads(risposta.read())
    except urllib.error.HTTPError as e:
        raise RuntimeError(f"il modello locale ha risposto {e.code}: {e.read().decode(errors='replace')[:400]}") from e
    except (urllib.error.URLError, TimeoutError, ConnectionError) as e:
        if base:
            raise RuntimeError("il modello si è spento a metà lavoro, forse la memoria non bastava: prova una versione più leggera") from e
        raise RuntimeError(f"il modello locale non risponde su {indirizzo()}: apri Ollama, LM Studio o il programma che usi "
                           f"({getattr(e, 'reason', e)})") from e


def e_ollama() -> bool:
    try:
        # anche altri server rispondono a /api/version: Ollama si riconosce dal suo elenco di modelli
        return "models" in _chiama("/api/tags", attesa=5)
    except (RuntimeError, ValueError):
        return False


def elenca_modelli(dove_cercare: str = "") -> list[dict]:
    """I modelli già scaricati."""
    if (dove_cercare or dove()) == "troupe":
        return [{"id": m["id"], "nome": m["nome"], "nota": f"{m['byte'] / 1e9:.1f} GB"} for m in modelli.scaricati("scrittura")]
    if e_ollama():
        voci = _chiama("/api/tags")["models"]
        return [{"id": m["name"], "nome": m["name"], "nota": f"{m['size'] / 1e9:.1f} GB" if m.get("size") else ""} for m in voci]
    return [{"id": m["id"], "nome": m["id"], "nota": ""} for m in _chiama("/v1/models").get("data", [])]


def chiedi(sistema: str, messaggio: str, foto: list[tuple[str, str]] = ()) -> tuple[str, int, int]:
    """`foto`: coppie (tipo, base64). Restituisce il testo e i token letti e scritti."""
    # Un token vale 3-4 caratteri: qui stiamo prudenti, e lasciamo posto alla risposta.
    servono = (len(sistema) + len(messaggio)) // 3 + 4096
    if servono > contesto():
        raise RuntimeError(f"il lavoro della troupe non sta nella memoria del modello locale (servono circa {servono} token, "
                           f"ne ha {contesto()}): alza «Memoria di lavoro» in Impostazioni")
    if dove() == "troupe":
        voce = modelli.trova(modello())
        if foto and voce and not voce["vede"]:
            raise SenzaVista(f"{voce['nome']} non guarda le immagini")
        with modelli.in_scrittura(), fermate.spegnendo(modelli.smetti_di_scrivere):
            return _compatibile(sistema, messaggio, foto, modelli.accendi(modello(), contesto()))
    return _ollama(sistema, messaggio, foto) if e_ollama() else _compatibile(sistema, messaggio, foto)


def _ollama(sistema: str, messaggio: str, foto) -> tuple[str, int, int]:
    capacita = _chiama("/api/show", {"model": modello()}).get("capabilities") or []
    if foto and "vision" not in capacita:
        raise SenzaVista(f"{modello()} non guarda le immagini")
    corpo = {"model": modello(), "stream": False, "format": "json", "options": {"num_ctx": contesto()},
             "messages": [{"role": "system", "content": sistema},
                          {"role": "user", "content": messaggio, **({"images": [dati for _, dati in foto]} if foto else {})}]}
    if "thinking" in capacita:
        corpo["think"] = False  # il ragionamento ad alta voce riempie la memoria e rallenta di molto
    risposta = _chiama("/api/chat", corpo, ATTESA)
    if risposta.get("done_reason") == "length":
        raise RuntimeError("il modello locale ha finito lo spazio a metà risposta: alza «Memoria di lavoro» in Impostazioni")
    return risposta["message"]["content"], risposta.get("prompt_eval_count", 0), risposta.get("eval_count", 0)


def _compatibile(sistema: str, messaggio: str, foto, nostro: str = "") -> tuple[str, int, int]:
    contenuto = messaggio
    if foto:
        contenuto = [{"type": "image_url", "image_url": {"url": f"data:{t};base64,{dati}"}} for t, dati in foto]
        contenuto.append({"type": "text", "text": messaggio})
    corpo = {"model": modello(), "stream": False,
             "messages": [{"role": "system", "content": sistema}, {"role": "user", "content": contenuto}]}
    if nostro:  # llama.cpp obbliga il modello a scrivere JSON; altri server rifiutano la richiesta
        corpo["response_format"] = {"type": "json_object"}
    try:
        risposta = _chiama("/v1/chat/completions", corpo, ATTESA, nostro)
    except RuntimeError as e:
        # non c'è un modo comune per chiedere se un modello vede: lo dice l'errore
        if foto and any(p in str(e).lower() for p in ("image", "vision", "multimodal", "mmproj")):
            raise SenzaVista(f"{modello()} non guarda le immagini") from e
        raise
    if risposta.get("error") or not risposta.get("choices"):
        raise RuntimeError(f"il modello locale non ha risposto: {risposta.get('error') or risposta}")
    scelta = risposta["choices"][0]
    if scelta.get("finish_reason") == "length":
        raise RuntimeError("il modello locale ha finito lo spazio a metà risposta: alza «Memoria di lavoro» in Impostazioni" if nostro
                           else "il modello locale ha finito lo spazio a metà risposta: aumenta il contesto nel programma che lo fa girare")
    uso = risposta.get("usage") or {}
    return scelta["message"].get("content") or "", uso.get("prompt_tokens", 0), uso.get("completion_tokens", 0)
