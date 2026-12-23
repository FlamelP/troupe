"""Quanto spendono gli agenti: i token di ogni chiamata, il modello, il film, e la spesa stimata col listino.

Le API di Claude e OpenAI si pagano a consumo e non dicono "quanto resta": il conto lo teniamo noi,
riga per riga, in output/.consumi.jsonl. La spesa è una stima fatta con prezzi.json.
"""

import json
import threading
import time
from collections import defaultdict
from pathlib import Path

QUI = Path(__file__).parent
FILE = QUI / "output" / ".consumi.jsonl"
_scrittura = threading.Lock()


def listino() -> dict:
    return json.loads((QUI / "prezzi.json").read_text())


def prezzo(modello: str) -> tuple[float, float] | None:
    """Dollari per milione di token (ingresso, uscita). Accetta anche le versioni datate (gpt-5-2025-08-07)."""
    prezzi = listino()["dollari_per_milione"]
    if modello in prezzi:
        return tuple(prezzi[modello])
    simili = [nome for nome in prezzi if modello.startswith(nome + "-")]
    return tuple(prezzi[max(simili, key=len)]) if simili else None


def registra(fornitore: str, modello: str, entrata: int, uscita: int, progetto: str | None) -> None:
    p = (0, 0) if fornitore in ("locale", "claude-code", "codex") else prezzo(modello)  # sul tuo computer e con un abbonamento non si paga a token
    riga = {"quando": time.time(), "mese": time.strftime("%Y-%m"), "fornitore": fornitore, "modello": modello,
            "entrata": entrata, "uscita": uscita, "progetto": progetto,
            "dollari": round((entrata * p[0] + uscita * p[1]) / 1_000_000, 6) if p else None}
    FILE.parent.mkdir(exist_ok=True)
    with _scrittura, FILE.open("a") as f:
        f.write(json.dumps(riga) + "\n")


def righe() -> list[dict]:
    if not FILE.exists():
        return []
    return [json.loads(r) for r in FILE.read_text().splitlines() if r.strip()]


def riepilogo(budget: float | None) -> dict:
    mese = time.strftime("%Y-%m")
    tutte = righe()
    di_questo_mese = [r for r in tutte if r["mese"] == mese]
    spesa = sum(r["dollari"] or 0 for r in di_questo_mese)

    per_mese = defaultdict(float)
    for r in tutte:
        per_mese[r["mese"]] += r["dollari"] or 0
    per_film = defaultdict(lambda: {"dollari": 0.0, "token": 0})
    for r in di_questo_mese:
        voce = per_film[r["progetto"] or ""]
        voce["dollari"] += r["dollari"] or 0
        voce["token"] += r["entrata"] + r["uscita"]

    return {
        "mese": mese,
        "dollari": round(spesa, 4),
        "budget": budget,
        "percentuale": round(spesa / budget * 100, 1) if budget else None,
        "token_entrata": sum(r["entrata"] for r in di_questo_mese),
        "token_uscita": sum(r["uscita"] for r in di_questo_mese),
        "chiamate": len(di_questo_mese),
        # se un modello non è nel listino la stima è per difetto: lo diciamo
        "senza_prezzo": sorted({r["modello"] for r in di_questo_mese if r["dollari"] is None}),
        "per_film": sorted(({"progetto": k, **v} for k, v in per_film.items()), key=lambda x: -x["dollari"]),
        "per_mese": [{"mese": m, "dollari": round(d, 4)} for m, d in sorted(per_mese.items())[-6:]],
        "listino": {"aggiornato": listino()["aggiornati"], "fonti": listino()["fonti"]},
    }
