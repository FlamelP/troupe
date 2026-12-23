"""A che punto è un lavoro, detto in parole semplici, e quanto manca.

Il tempo previsto si impara: ogni tavola, clip o agente finito lascia la sua durata, divisa per modello,
e la volta dopo si parte da lì. La prima volta si guarda a che passo è il modello che genera.
"""

import json
import statistics
import threading
import time
from pathlib import Path

RICORDATE = 5  # le ultime durate di ogni cosa: il computer e i servizi cambiano
_scrittura = threading.Lock()
_locale = threading.local()


def _leggi(file: Path) -> dict:
    try:
        return json.loads(file.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def ricorda(file: Path, chiave: str, secondi: float) -> None:
    with _scrittura:
        tutte = _leggi(file)
        tutte[chiave] = [*tutte.get(chiave, []), round(secondi, 1)][-RICORDATE:]
        file.write_text(json.dumps(tutte, ensure_ascii=False), encoding="utf-8")


FINALE = "|finale"  # quanto dura comporre il risultato, finiti i passi


class Andamento:
    """Un lavoro è fatto di pezzi (tavole, clip, agenti): (nome, chiave con cui se ne ricorda la durata)."""

    def __init__(self, file: Path):
        self.file, self.cosa, self.pezzi, self._gruppo = file, "", [], None
        self._qui, self._passo = -1, None
        self._finale = None  # da quando i passi sono finiti e il modello compone il risultato
        self._solite = {c: statistics.median(d) for c, d in _leggi(file).items() if d}

    def segna(self, quale: int, pezzi: list[tuple[str, str]]) -> None:
        self.chiudi()
        if pezzi != self._gruppo:  # un altro giro di pezzi dentro lo stesso lavoro: dopo le clip, il loro audio
            self._gruppo, self._base = pezzi, len(self.pezzi)
            self.pezzi += [{"nome": n, "chiave": c, "stato": "dopo", "secondi": None} for n, c in pezzi]
        self._qui, self._inizio = self._base + quale - 1, time.time()
        self.pezzi[self._qui]["stato"] = "ora"

    def fa(self, cosa: str) -> None:
        self._composto()
        self.cosa, self._passo = cosa, None

    def passi(self, fatti: int, tutti: int, secondi_l_uno: float) -> None:
        self._passo = (time.time(), (tutti - fatti) * secondi_l_uno)
        self._finale = time.time() if fatti >= tutti else None

    def compone(self, fatti: int, tutti: int, secondi_l_uno: float) -> None:
        """Finiti i passi, il modello compone il risultato a pezzi: da qui il tempo che manca si sa."""
        if self._finale:
            self._passo = (time.time(), (tutti - fatti) * secondi_l_uno)

    def fallito(self) -> None:
        if self._qui >= 0:
            self.pezzi[self._qui]["stato"], self._finale = "fallito", None

    def _composto(self) -> None:
        """Il modello ha consegnato: ora si sa quanto ci mette dopo l'ultimo passo."""
        if self._finale and self._qui >= 0:
            ricorda(self.file, self.pezzi[self._qui]["chiave"] + FINALE, time.time() - self._finale)
        self._finale = None

    def chiudi(self) -> None:
        """Il pezzo di adesso è finito. Uno non riuscito non insegna niente sui tempi."""
        if self._qui < 0:
            return
        pezzo, self._passo = self.pezzi[self._qui], None
        if pezzo["stato"] == "ora":
            pezzo.update(stato="fatto", secondi=time.time() - self._inizio)
            ricorda(self.file, pezzo["chiave"], pezzo["secondi"])
            self._composto()
        self._qui, self._finale = -1, None

    def _solita(self, pezzo: dict) -> float | None:
        fatti = [p["secondi"] for p in self.pezzi if p["stato"] == "fatto"]
        return self._solite.get(pezzo["chiave"]) or (statistics.mean(fatti) if fatti else None)

    def adesso(self) -> dict:
        qui = self._qui
        esito = {"cosa": self.cosa, "passo": [qui - self._base + 1, len(self._gruppo)] if qui >= 0 else None,
                 "pezzi": [{**{k: p[k] for k in ("nome", "stato", "secondi")}, "previsti": self._solita(p) if p["stato"] == "dopo" else None, "quota": None} for p in list(self.pezzi)],
                 "mancano": None, "almeno": False, "quota": None, "finale": bool(self._finale)}
        if qui < 0:
            return esito
        pezzo, passato, passo = self.pezzi[qui], time.time() - self._inizio, self._passo
        solita = self._solita(pezzo)
        finale = 0 if self._finale and passo and passo[0] > self._finale else self._solite.get(pezzo["chiave"] + FINALE, 0)
        dai_passi = max(0.0, passo[1] + finale - (time.time() - passo[0])) if passo else None
        resta = max(solita - passato, dai_passi or 0) if solita is not None else dai_passi
        # la prima volta non si sa quanto durano controllo, ritocchi e nuovi tentativi: è il minimo
        esito["almeno"] = solita is None and bool(resta)
        # finiti i passi non si sa ancora quanto ci mette a comporre: la barra non dice di essere arrivata
        questa = min(0.95 if self._finale else 0.99, passato / max(1.0, passato + resta)) if resta is not None else 0.0
        esito["pezzi"][qui].update(quota=round(questa, 3), previsti=resta or None)
        dopo = [self._solita(p) or passato + (resta or 0) for p in self.pezzi[qui + 1:]]
        if not resta and (solita is None or not dopo):  # non si sa ancora, o ci mette più del solito: niente numeri inventati sul tempo
            esito["quota"] = round((qui + questa) / len(self.pezzi), 3)
            return esito
        prima = sum(p["secondi"] or 0 for p in self.pezzi[:qui])
        esito["mancano"] = round(resta + sum(dopo))
        esito["quota"] = round(min(0.99, (prima + passato) / max(1.0, prima + passato + resta + sum(dopo))), 3)
        return esito


def usa(andamento: Andamento | None) -> None:
    _locale.andamento = andamento


def _chiama(nome: str, *argomenti) -> None:
    if andamento := getattr(_locale, "andamento", None):
        getattr(andamento, nome)(*argomenti)


def segna(quale: int, pezzi: list[tuple[str, str]]) -> None:
    _chiama("segna", quale, pezzi)


def fa(cosa: str) -> None:
    _chiama("fa", cosa)


def passi(fatti: int, tutti: int, secondi_l_uno: float) -> None:
    _chiama("passi", fatti, tutti, secondi_l_uno)


def compone(fatti: int, tutti: int, secondi_l_uno: float) -> None:
    _chiama("compone", fatti, tutti, secondi_l_uno)


def fallito() -> None:
    _chiama("fallito")


def chiudi() -> None:
    _chiama("chiudi")
