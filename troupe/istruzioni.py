"""Le istruzioni degli agenti: quelle di Troupe e quelle riscritte da chi la usa.

Si cambia solo il testo che dice come lavorare. Il formato della risposta lo aggiunge sempre Troupe:
è quello che le permette di leggere il lavoro di ognuno e passarlo a chi viene dopo.
"""

import json
import threading
from pathlib import Path

FILE = Path(__file__).with_name("istruzioni.json")
LUNGHEZZA_MASSIMA = 20_000
_scrittura = threading.Lock()
_voci: dict[str, dict] = {}


def registra(chiave: str, gruppo: str, nome: str, testo: str, fisso: str = "") -> None:
    _voci[chiave] = {"chiave": chiave, "gruppo": gruppo, "nome": nome, "originale": testo.strip(), "fisso": fisso.strip()}


def _mie() -> dict[str, str]:
    try:
        lette = json.loads(FILE.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    return {k: v for k, v in lette.items() if isinstance(v, str) and v.strip()} if isinstance(lette, dict) else {}


def testo(chiave: str) -> str:
    """Solo come lavorare, senza il formato."""
    return _mie().get(chiave) or _voci[chiave]["originale"]


def fisso(chiave: str) -> str:
    return _voci[chiave]["fisso"]


def completa(chiave: str) -> str:
    """Quello che riceve il modello."""
    return "\n".join(t for t in (testo(chiave), _voci[chiave]["fisso"]) if t)


def elenco() -> list[dict]:
    mie = _mie()
    return [{**v, "testo": mie.get(k) or v["originale"], "cambiata": k in mie} for k, v in _voci.items()]


def salva(chiave: str, nuovo: str) -> dict:
    """Un testo vuoto, o uguale all'originale, rimette le istruzioni di Troupe."""
    if chiave not in _voci:
        raise KeyError(chiave)
    nuovo = nuovo.replace("\r\n", "\n").strip()
    if len(nuovo) > LUNGHEZZA_MASSIMA:
        raise ValueError(f"Le istruzioni sono troppo lunghe: al massimo {LUNGHEZZA_MASSIMA} caratteri.")
    with _scrittura:
        mie = _mie()
        mie.pop(chiave, None)
        if nuovo and nuovo != _voci[chiave]["originale"]:
            mie[chiave] = nuovo
        provvisorio = FILE.with_suffix(".tmp")
        provvisorio.write_text(json.dumps(mie, ensure_ascii=False, indent=2), encoding="utf-8")
        provvisorio.replace(FILE)
    return next(v for v in elenco() if v["chiave"] == chiave)
