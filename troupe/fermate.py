"""Fermare un lavoro a metà. Chi lavora chiama `controlla` nei punti in cui può smettere senza lasciare niente di rotto;
quello che gira sul computer si spegne subito, quello già chiesto a un servizio si aspetta: è già pagato."""

import contextlib
import subprocess
import threading


class Interrotto(BaseException):
    """L'ha chiesto l'utente. Non è un Exception: chi raccoglie gli errori per riprovare non deve trattenerla."""


class Freno:
    def __init__(self):
        self.tirato = threading.Event()
        self._spegni = None
        self._blocco = threading.Lock()

    def tira(self) -> None:
        with self._blocco:
            self.tirato.set()
            if self._spegni:
                self._spegni()


_locale = threading.local()


def usa(freno: Freno | None) -> None:
    """Il freno di questo thread."""
    _locale.freno = freno


def richiesta() -> bool:
    freno = getattr(_locale, "freno", None)
    return bool(freno and freno.tirato.is_set())


def controlla() -> None:
    if richiesta():
        raise Interrotto


@contextlib.contextmanager
def spegnendo(funzione):
    """Dentro questo blocco, fermare vuol dire chiamare `funzione`: l'errore che ne segue non è un errore."""
    freno = getattr(_locale, "freno", None)
    if not freno:
        yield
        return
    with freno._blocco:
        controlla()
        freno._spegni = funzione
    try:
        yield
    except Exception:
        controlla()
        raise
    finally:
        with freno._blocco:
            freno._spegni = None


def esegui(comando: list[str], ingresso: str, attesa: float, **opzioni) -> subprocess.CompletedProcess:
    """Come subprocess.run, ma si può fermare."""
    with subprocess.Popen(comando, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding="utf-8", **opzioni) as p:
        try:
            with spegnendo(p.kill):
                uscita, errori = p.communicate(ingresso, timeout=attesa)
        except BaseException:
            p.kill()
            raise
    if p.returncode:
        controlla()
    return subprocess.CompletedProcess(comando, p.returncode, uscita, errori)
