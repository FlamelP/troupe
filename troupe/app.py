"""Interfaccia web di Troupe.

Uso:
    python app.py          # apre http://localhost:8765 nel browser
"""

import base64
import copy
import json
import os
import re
import shutil
import socket
import threading
import time
import traceback
import uuid
import webbrowser
import zipfile
from concurrent.futures import ThreadPoolExecutor
from contextlib import asynccontextmanager
from pathlib import Path

import uvicorn
from fastapi import FastAPI, HTTPException
from fastapi.responses import FileResponse, PlainTextResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel

import audio
import consumi
import fermate
import flussi
import modelli as archivio
import ritocchi
import studio
import fornitori
import istruzioni
import tempi
import testo_locale
from motori import MOTORI, Motore

QUI = Path(__file__).parent
OUTPUT = QUI / "output"
FILE_ENV = QUI / ".env"
PORTA = int(os.getenv("TROUPE_PORTA") or 8765)


@asynccontextmanager
async def vita(_app):
    yield
    archivio.spegni_tutto()  # il modello locale occupa gigabyte di memoria: si chiude insieme a Troupe


app = FastAPI(title="Troupe", lifespan=vita)

# ---------------------------------------------------------------------------
# Lavori in background: gli agenti e il motore video impiegano minuti, la pagina chiede a che punto sono.
# ---------------------------------------------------------------------------

lavori: dict[str, dict] = {}
freni: dict[str, fermate.Freno] = {}  # lavoro -> come fermarlo
andamenti: dict[str, tempi.Andamento] = {}  # lavoro -> a che punto è e quanto manca
occupati: dict[str, str] = {}  # progetto -> lavoro in corso
blocco = threading.Lock()


def avvia_lavoro(tipo: str, progetto: str | None, funzione) -> dict:
    lavoro = {"id": uuid.uuid4().hex[:8], "tipo": tipo, "progetto": progetto, "stato": "in_corso",
              "log": [], "agente": None, "ferma": False, "errore": None}
    with blocco:
        if progetto and progetto in occupati:
            raise HTTPException(409, "La troupe sta già lavorando su questo progetto.")
        if progetto:
            occupati[progetto] = lavoro["id"]
    lavori[lavoro["id"]] = lavoro
    freno = freni[lavoro["id"]] = fermate.Freno()
    andamento = andamenti[lavoro["id"]] = tempi.Andamento(OUTPUT / ".tempi.json")

    def esegui():
        studio.usa_log(lavoro["log"].append)
        studio.usa_progetto(lavoro["progetto"])
        tempi.usa(andamento)
        fermate.usa(freno)
        try:
            funzione(lavoro)
            tempi.chiudi()
            lavoro["stato"] = "finito"
        except fermate.Interrotto:
            lavoro["stato"] = "fermato"
        except Exception as e:
            traceback.print_exc()
            lavoro["stato"] = "errore"
            lavoro["errore"] = str(e) or type(e).__name__
        finally:
            freni.pop(lavoro["id"], None)
            with blocco:
                occupati.pop(lavoro["progetto"], None)

    threading.Thread(target=esegui, daemon=True).start()
    return lavoro


def rimontando(bibbia: dict, c: Path, funzione):
    """Se il lavoro viene fermato, il film si rimonta comunque con quello che era già arrivato."""
    try:
        return funzione()
    except fermate.Interrotto:
        if (c / "film.mp4").exists() and shutil.which("ffmpeg"):
            studio.rimonta(bibbia, c)
        raise


def cartella(progetto: str) -> Path:
    percorso = (OUTPUT / progetto).resolve()
    if percorso.parent != OUTPUT.resolve() or not (percorso / "bibbia.json").exists():
        raise HTTPException(404, "Progetto non trovato.")
    return percorso


def carica(progetto: str) -> dict:
    return json.loads((cartella(progetto) / "bibbia.json").read_text())


def libero(progetto: str) -> None:
    if progetto in occupati:
        raise HTTPException(409, "La troupe sta lavorando su questo progetto: riprova quando ha finito.")


def cartella_libera(titolo: str) -> Path:
    base = studio.nome_cartella(titolo)
    nome, n = base, 2
    while (OUTPUT / nome).exists():
        nome, n = f"{base}-{n}", n + 1
    return OUTPUT / nome


# ---------------------------------------------------------------------------
# Impostazioni (chiavi e modelli), salvate nel file .env
# ---------------------------------------------------------------------------

# (gruppo, variabile, etichetta, segreta, aiuto). Quasi tutto si sceglie da elenchi: il testo libero
# resta solo per le chiavi e per i crediti, che nessuna API ci dice.
IMPOSTAZIONI = [
    ("Agenti", "TROUPE_PROVIDER", "Quale AI usa la troupe", False, "Claude e OpenAI vogliono la loro chiave; un modello locale gira sul tuo computer, gratis."),
    *[("Agenti", variabile, f"Chiave {nome}", True, dove) for nome, variabile, _, dove, _ in fornitori.API.values()],
    *[("Agenti", fornitori.variabile_modello(f), f"Modello {fornitori.NOMI[f]}", False, "") for f in (*fornitori.API, *fornitori.ABBONAMENTI)],
    ("Agenti", "TROUPE_LOCALE_DOVE", "Dove sta il modello", False, "Dalla pagina Modelli ne scarichi quanti ne vuoi, senza altri programmi."),
    ("Agenti", "TROUPE_LOCALE_URL", "Indirizzo del modello locale", False,
     "Vuoto = Ollama su questo computer (http://localhost:11434). LM Studio: http://localhost:1234. Va bene ogni server compatibile con OpenAI. Se lo cambi, salva per vedere i suoi modelli."),
    ("Agenti", "TROUPE_LOCALE_MODELLO", "Modello locale", False, "I modelli che hai già scaricato. Se guarda anche le immagini, controlla tavole e clip."),
    ("Agenti", "TROUPE_LOCALE_CONTESTO", "Memoria di lavoro", False,
     "Quanto testo tiene a mente il modello, in token. Un film ne chiede circa 20.000: di più occupa più memoria del computer. "
     "Con LM Studio e gli altri impostala anche lì, uguale."),
    ("Agenti", "TROUPE_LOCALE_CHIAVE", "Chiave del server locale", True, "Quasi sempre non serve: solo se il tuo server la chiede."),
    ("Video", "TROUPE_MOTORE_VIDEO", "Chi gira le clip", False, "Un servizio a pagamento oppure il tuo computer."),
    ("Video", "TROUPE_MOTORE_IMMAGINI", "Chi disegna lo storyboard", False,
     "Può essere diverso: per esempio le tavole gratis sul tuo computer e le clip su Higgsfield."),
    *[("Video", variabile, etichetta, True, aiuto) for m in MOTORI.values() for variabile, etichetta, aiuto in m.chiavi],
    *[("Video", variabile, etichetta, False, aiuto) for m in MOTORI.values() for variabile, etichetta, aiuto in m.opzioni],
    ("Video", "TROUPE_MODELLO_VIDEO", "Modello video", False, "L'elenco arriva dal motore, con durate e formati che ogni modello accetta."),
    ("Video", "TROUPE_MODELLO_IMMAGINI", "Modello per lo storyboard", False, "Le tavole dello storyboard: costano molto meno dei video."),
    ("Video", "TROUPE_PARTI_DA_STORYBOARD", "Parti dallo storyboard", False,
     "Se il modello lo permette, ogni clip parte dalla sua tavola: i personaggi restano più uguali."),
    ("Video", "TROUPE_QUALITA_VIDEO", "Qualità delle clip", False,
     "Per i modelli che la offrono (Kling): pro e 4k si vedono meglio, ma Higgsfield li dà solo coi piani Pro e Ultimate. "
     "Se il tuo piano non li ha, Troupe gira in qualità base."),
    ("Video", "TROUPE_AUDIO", "Audio", False,
     "A parte: clip mute, con le voci e i suoni scelti in Modelli mixati al montaggio. "
     "Dal modello video: voci e suoni li inventa il modello insieme al video, se li sa fare."),
    *[("Audio", audio.variabili(ruolo)[n], f"{etichetta} {audio.MESTIERE[ruolo]}", False, "") for ruolo in audio.RUOLI for n, etichetta in enumerate(("Chi fa", "Modello per"))],
    ("Audio", *audio.ElevenLabs.chiave, True, "La crei sul sito di ElevenLabs."),
    ("Video", "TROUPE_MODELLO_LABIALE", "Modello per il labiale", False,
     "Con l'audio a parte, le inquadrature con una battuta si girano con questo modello: riceve la voce e muove la bocca a tempo. "
     "Costa più di una clip muta."),
    ("Budget", "TROUPE_BUDGET_MENSILE", "Budget mensile per gli agenti", False,
     "Quanto vuoi spendere al mese in token di Claude o OpenAI. La percentuale in alto si calcola su questo."),
    ("Budget", "TROUPE_CREDITI_PER_SECONDO", "Crediti per secondo di video", False, "Li trovi sul sito del motore, accanto al modello. Servono solo per la stima prima di girare."),
    ("Budget", "TROUPE_RITENTATIVI_TAVOLE", "Rigenerazioni delle tavole", False,
     "Quante volte rifare una tavola che non mostra l'inizio chiesto dal regista, prima di girare. Una tavola costa molto meno di una clip."),
    ("Budget", "TROUPE_RITENTATIVI", "Rigenerazioni del controllo qualità", False, "Quante volte rifare una clip bocciata."),
]
NUMERICHE = {"TROUPE_CREDITI_PER_SECONDO": float}
# Le impostazioni a scelta chiusa: si accettano solo questi valori.
SCELTE = {
    "TROUPE_PROVIDER": ("", *studio.NOMI_FORNITORI),
    "TROUPE_LOCALE_DOVE": ("", "troupe", "server"),
    "TROUPE_LOCALE_CONTESTO": ("", "16384", "32768", "65536", "131072"),
    "TROUPE_MOTORE_VIDEO": tuple(MOTORI),
    "TROUPE_MOTORE_IMMAGINI": ("", *MOTORI),
    "TROUPE_LOCALE_RISOLUZIONE": ("", *MOTORI["troupe"].AREE),
    "TROUPE_PARTI_DA_STORYBOARD": ("si", "no"),
    "TROUPE_QUALITA_VIDEO": ("std", "pro", "4k"),
    "TROUPE_AUDIO": ("a-parte", "modello"),
    **{audio.variabili(ruolo)[0]: ("", audio.NESSUNO, *audio.SERVIZI) for ruolo in audio.RUOLI},
    "TROUPE_RITENTATIVI": ("0", "1", "2", "3"),
    "TROUPE_RITENTATIVI_TAVOLE": ("0", "1", "2", "3"),
    "TROUPE_BUDGET_MENSILE": ("", "5", "10", "20", "50", "100", "200", "500"),
}
# Nomi delle prime versioni, letti se il nome nuovo non c'è.
VECCHI_NOMI = {"TROUPE_MODELLO_VIDEO": "HIGGSFIELD_VIDEO_MODEL", "TROUPE_MODELLO_IMMAGINI": "HIGGSFIELD_IMAGE_MODEL",
               "TROUPE_CREDITI_PER_SECONDO": "HIGGSFIELD_CREDITI_PER_SECONDO"}
MOTORE_DELLA_CHIAVE = {variabile: m.id for m in MOTORI.values() for variabile, *_ in (*m.chiavi, *m.opzioni)}
INDIRIZZI = ("TROUPE_LOCALE_URL", "TROUPE_COMFYUI_URL")


def scrivi_env(valori: dict[str, str]) -> None:
    """Aggiorna le righe esistenti (anche quelle commentate) e aggiunge le nuove in fondo."""
    righe = FILE_ENV.read_text().splitlines() if FILE_ENV.exists() else []
    for chiave, valore in valori.items():
        nuova = f"{chiave}={valore}"
        for n, riga in enumerate(righe):
            if re.match(rf"^\s*#?\s*{chiave}\s*=", riga):
                righe[n] = nuova
                break
        else:
            righe.append(nuova)
    FILE_ENV.write_text("\n".join(righe) + "\n")
    FILE_ENV.chmod(0o600)


class NuoveImpostazioni(BaseModel):
    valori: dict[str, str] = {}
    cancella: list[str] = []


@app.get("/api/impostazioni")
def leggi_impostazioni():
    campi = []
    for gruppo, chiave, etichetta, segreta, aiuto in IMPOSTAZIONI:
        valore = os.getenv(chiave) or os.getenv(VECCHI_NOMI.get(chiave, ""), "")
        campo = {"gruppo": gruppo, "chiave": chiave, "etichetta": etichetta, "segreta": segreta, "aiuto": aiuto,
                 "motore": MOTORE_DELLA_CHIAVE.get(chiave)}
        if segreta:
            campo.update(impostata=bool(valore), anteprima=f"…{valore[-4:]}" if len(valore) > 8 else "")
        else:
            campo["valore"] = valore
        campi.append(campo)
    return campi


def modello_valido(id_modello: str, motore_id: str, tipo: str) -> bool:
    try:
        return any(m["id"] == id_modello for m in MOTORI[motore_id].catalogo()[tipo])
    except Exception:
        return True  # catalogo irraggiungibile: non blocchiamo il salvataggio


class NuoveIstruzioni(BaseModel):
    testo: str = ""


@app.get("/api/istruzioni")
def leggi_istruzioni():
    return istruzioni.elenco()


@app.put("/api/istruzioni/{chiave}")
def salva_istruzioni(chiave: str, corpo: NuoveIstruzioni):
    try:
        return istruzioni.salva(chiave, corpo.testo)
    except KeyError:
        raise HTTPException(404, "Questo agente non c'è.")
    except ValueError as e:
        raise HTTPException(400, str(e))


@app.put("/api/impostazioni")
def salva_impostazioni(corpo: NuoveImpostazioni):
    ammesse = {c[1]: c for c in IMPOSTAZIONI}
    motore_id = corpo.valori.get("TROUPE_MOTORE_VIDEO") or studio.MOTORE_VIDEO
    motore_immagini = corpo.valori.get("TROUPE_MOTORE_IMMAGINI", studio.MOTORE_IMMAGINI) or motore_id
    # senza audio a parte il labiale non si usa: il valore resta lì, ma non deve bloccare il salvataggio
    motori_modelli = {"TROUPE_MODELLO_VIDEO": (motore_id, "video"), "TROUPE_MODELLO_IMMAGINI": (motore_immagini, "immagini"),
                      **({"TROUPE_MODELLO_LABIALE": (motore_id, "video")} if motore_id in MOTORI and MOTORI[motore_id].audio else {})}
    da_scrivere = {}
    for chiave, valore in corpo.valori.items():
        if chiave not in ammesse:
            continue
        valore = valore.strip().replace("\n", "")
        etichetta = ammesse[chiave][2]
        if ammesse[chiave][3] and not valore:
            continue  # chiave segreta lasciata vuota: resta quella di prima
        if chiave in SCELTE and valore not in SCELTE[chiave]:
            raise HTTPException(400, f"«{etichetta}»: scegli una delle voci dell'elenco.")
        if chiave in motori_modelli and valore not in ("", "no"):
            quale, tipo = motori_modelli[chiave]
            if quale in MOTORI and not modello_valido(valore, quale, tipo):
                raise HTTPException(400, f"«{etichetta}»: il modello non è nel catalogo di {MOTORI[quale].nome}.")
        if valore and chiave in INDIRIZZI and not re.match(r"https?://[^\s/]+", valore):
            raise HTTPException(400, f"«{etichetta}» deve cominciare con http://")
        if valore and chiave in NUMERICHE:
            try:
                if NUMERICHE[chiave](valore) < 0:
                    raise ValueError
            except ValueError:
                raise HTTPException(400, f"«{etichetta}» deve essere un numero positivo.")
        da_scrivere[chiave] = valore
    for chiave in corpo.cancella:
        if chiave in ammesse:
            da_scrivere[chiave] = ""
    scrivi_env(da_scrivere)
    for chiave, valore in da_scrivere.items():
        if valore:
            os.environ[chiave] = valore
        else:
            os.environ.pop(chiave, None)
    studio.ricarica_impostazioni()
    return leggi_impostazioni()


@app.get("/api/consumi")
def leggi_consumi():
    budget = float(os.getenv("TROUPE_BUDGET_MENSILE") or 0) or None
    riepilogo = consumi.riepilogo(budget)
    titoli = {p["id"]: p["titolo"] for p in elenco_progetti()}
    for voce in riepilogo["per_film"]:
        voce["titolo"] = titoli.get(voce["progetto"]) or ("Prima del titolo: domande e brief" if not voce["progetto"] else voce["progetto"])
    adesso, chi = modello_adesso("scrittura"), studio.fornitore_attivo()
    riepilogo["modello"] = {**adesso, "prezzo": consumi.prezzo(fornitori.modello(chi)) if adesso["accesso"] == "api" else None} if adesso else None
    return riepilogo


@app.get("/api/motori")
def motori():
    return [{"id": m.id, "nome": m.nome, "descrizione": m.descrizione, "manuale": m.manuale,
             "con_chiavi": bool(m.chiavi), "accesso": hasattr(m, "accedi"), "audio": m.audio, "flussi": m.id == "comfyui", "stima": type(m).stima_crediti is not Motore.stima_crediti, **m.stato()}
            for m in MOTORI.values()]


@app.post("/api/motori/{motore_id}/accedi")
def accedi_motore(motore_id: str):
    """Apre nel browser la pagina di accesso del motore (per l'abbonamento Higgsfield)."""
    if motore_id in fornitori.ABBONAMENTI:
        con_errori_chiari(fornitori.accedi, motore_id)
        return {"ok": True}
    motore = MOTORI.get(motore_id)
    if not motore or not hasattr(motore, "accedi"):
        raise HTTPException(404, "Questo motore non ha un accesso da browser.")
    motore.accedi()
    return {"ok": True}


@app.get("/api/motori/{motore_id}/modelli")
def modelli_motore(motore_id: str, aggiorna: bool = False):
    """Il catalogo non richiede la chiave: si può scegliere il modello prima ancora di collegarsi."""
    if motore_id not in MOTORI:
        raise HTTPException(404, "Motore sconosciuto.")
    try:
        return MOTORI[motore_id].catalogo(forza=aggiorna)
    except Exception as e:
        raise HTTPException(502, f"Non riesco a leggere il catalogo di {MOTORI[motore_id].nome}: {e}")


# --- I modelli scaricati da Troupe ---------------------------------------------


class QualeModello(BaseModel):
    repo: str
    file: str


class IdModello(BaseModel):
    id: str


class ModelloDaUsare(IdModello):
    motore: str = "troupe"
    tipo: str = ""  # serve solo per i modelli di un servizio: quelli scaricati lo sanno da soli


def con_errori_chiari(funzione, *argomenti):
    try:
        return funzione(*argomenti)
    except (ValueError, RuntimeError) as e:
        raise HTTPException(400, str(e)[:1].upper() + str(e)[1:].rstrip(".") + ".")


@app.get("/api/archivio")
def leggi_archivio():
    in_uso = {"scrittura": testo_locale.modello() if studio.fornitore_attivo() == "locale" and testo_locale.dove() == "troupe" else "",
              "immagini": studio.MODELLO_IMMAGINI if studio.motore_immagini().id == "troupe" else "",
              "video": studio.MODELLO_VIDEO if studio.motore().id == "troupe" else "",
              **{ruolo: modello if chi and chi.id == "troupe" else "" for ruolo in audio.RUOLI for chi, modello in [audio.scelto(ruolo)]}}
    return {"modelli": archivio.scaricati(), "scaricamenti": archivio.elenco_scaricamenti(), "in_uso": in_uso, "consigliati": archivio.consigliati(),
            "adesso": {t: modello_adesso(t) for t in in_uso}, "memoria": archivio.memoria(), "libero": archivio.spazio_libero()}


def modello_adesso(tipo: str) -> dict | None:
    """Chi fa oggi questo mestiere, comunque ci si arrivi."""
    if tipo == "scrittura":
        chi = studio.fornitore_attivo()
        if not chi:
            return None
        if chi == "locale":
            voce = archivio.trova(testo_locale.modello()) if testo_locale.dove() == "troupe" else None
            return {"accesso": "locale", "nome": voce["nome"] if voce else testo_locale.modello(), "dove": "sul tuo computer"}
        if chi in fornitori.ABBONAMENTI:
            dati = fornitori.ABBONAMENTI[chi]
            nome = next((n for i, n, _ in dati["modelli"] if i == fornitori.modello(chi)), fornitori.modello(chi))
            return {"accesso": "abbonamento", "nome": f"{dati['nome']} {nome}" if chi == "claude-code" else nome, "dove": f"abbonamento {dati['nome']}"}
        return {"accesso": "api", "nome": fornitori.modello(chi) or "modello da scegliere", "dove": f"{studio.NOMI_FORNITORI[chi]}, API"}
    if tipo in audio.RUOLI:
        servizio, modello = audio.scelto(tipo)
        if not servizio or not servizio.pronto(modello):
            return None
        voci = archivio.scaricati(tipo) if servizio.id == "troupe" else servizio.elenco(tipo)
        nome = next((v["nome"] for v in voci if v["id"] == modello), modello)
        return {"accesso": servizio.accesso, "motore": servizio.id, "nome": nome, "dove": "sul tuo computer" if servizio.id == "troupe" else servizio.nome}
    m, scelto = (studio.motore_immagini(), studio.MODELLO_IMMAGINI) if tipo == "immagini" else (studio.motore(), studio.MODELLO_VIDEO)
    if m.manuale:
        return {"accesso": "abbonamento", "motore": m.id, "nome": "a mano", "dove": "i file li carichi tu"}
    if not scelto:
        return None
    try:
        nome = (m.modello(scelto) or {}).get("nome", scelto)
    except Exception:
        nome = scelto
    return {"accesso": m.accesso, "nome": nome, "dove": "sul tuo computer" if m.id == "troupe" else m.nome}


@app.post("/api/archivio/usa")
def usa_modello(corpo: ModelloDaUsare):
    """Mette al lavoro un modello, scaricato o di un servizio, ciascuno nel suo mestiere, senza toccare gli altri due."""
    tipo = corpo.tipo
    if corpo.motore == "troupe":
        voce = archivio.trova(corpo.id)
        if not voce:
            raise HTTPException(404, "Questo modello non è più sul computer.")
        tipo = voce["tipo"]
    if tipo in audio.RUOLI:
        servizio = audio.SERVIZI.get(corpo.motore)
        if corpo.motore not in ("troupe", audio.NESSUNO) and not (servizio and any(m["id"] == corpo.id for m in servizio.elenco(tipo))):
            raise HTTPException(400, "Questo servizio non ha un modello così.")
        valori = dict(zip(audio.variabili(tipo), (corpo.motore, corpo.id)))
        if tipo != "musica" and corpo.motore != audio.NESSUNO:
            valori["TROUPE_AUDIO"] = "a-parte"  # se no la scelta non si sentirebbe
    elif tipo == "scrittura" and (corpo.motore in fornitori.API or corpo.motore in fornitori.ABBONAMENTI):
        valori = {"TROUPE_PROVIDER": corpo.motore, fornitori.variabile_modello(corpo.motore): corpo.id}
    elif tipo == "scrittura" and corpo.motore == "server":
        valori = {"TROUPE_PROVIDER": "locale", "TROUPE_LOCALE_DOVE": "server", "TROUPE_LOCALE_MODELLO": corpo.id}
    elif tipo == "scrittura":
        valori = {"TROUPE_PROVIDER": "locale", "TROUPE_LOCALE_DOVE": "troupe", "TROUPE_LOCALE_MODELLO": corpo.id}
    elif corpo.motore == "manuale" and tipo in ("immagini", "video"):  # il modello di prima resta scritto, per quando si torna
        valori = {"TROUPE_MOTORE_IMMAGINI": "manuale" if tipo == "immagini" else studio.motore_immagini().id, **({"TROUPE_MOTORE_VIDEO": "manuale"} if tipo == "video" else {})}
    elif tipo == "immagini":
        valori = {"TROUPE_MOTORE_IMMAGINI": corpo.motore, "TROUPE_MODELLO_IMMAGINI": corpo.id}
    elif tipo == "video":  # se le tavole seguivano le clip, restano dov'erano
        valori = {"TROUPE_MOTORE_IMMAGINI": studio.motore_immagini().id, "TROUPE_MOTORE_VIDEO": corpo.motore, "TROUPE_MODELLO_VIDEO": corpo.id}
    else:
        raise HTTPException(400, "Che mestiere deve fare questo modello?")
    salva_impostazioni(NuoveImpostazioni(valori=valori))
    return leggi_archivio()


_elenchi: dict[tuple, tuple[float, list]] = {}


def _modelli_api(fornitore: str) -> list[dict]:
    """L'elenco cambia di rado: per un quarto d'ora vale quello già letto, così cambiare scheda è immediato."""
    quale = (fornitore, os.getenv(fornitori.CHIAVI[fornitore]))
    quando, voci = _elenchi.get(quale, (0, []))
    if time.time() - quando > 900:
        voci = fornitori.elenca_modelli(fornitore)
        _elenchi[quale] = (time.time(), voci)
    return voci


def _servizio(id_: str, nome: str, collegato: bool, leggi, **altro) -> dict:
    voci, errore = [], ""
    try:
        voci = leggi()
    except Exception as e:
        errore = fornitori.errore_chiaro(e) if collegato else ""
    return {"motore": id_, "nome": nome, "collegato": collegato, "errore": errore, "modelli": voci, "testo": "", "saldo": None, "accedi": False, "installa": "", "guida": "", "chiavi": [], "in_uso": "", **altro}


@app.get("/api/archivio/servizi")
def modelli_dei_servizi(tipo: str, accesso: str):
    """I modelli che non scarica Troupe: quelli dei servizi (abbonamento o API) e dei programmi già sul computer."""
    if tipo not in ("scrittura", "immagini", "video", *audio.RUOLI) or accesso not in ("locale", "abbonamento", "api"):
        raise HTTPException(400, "Tipo di modello o di accesso sconosciuto.")
    chiave = lambda variabile, etichetta, aiuto: {"variabile": variabile, "etichetta": etichetta, "aiuto": aiuto, "impostata": bool(os.getenv(variabile))}
    if tipo == "scrittura":
        attivo = studio.fornitore_attivo()
        if accesso == "api":
            def servizio(f: str) -> dict:
                nome, variabile, _, dove, offre = fornitori.API[f]
                c_e = bool(os.getenv(variabile))
                return _servizio(f, nome, c_e, lambda: _modelli_api(f) if c_e else [], chiavi=[chiave(variabile, f"Chiave {nome}", "")], guida=dove, testo=offre,
                                 in_uso=fornitori.modello(f) if attivo == f else "")

            with ThreadPoolExecutor(6) as insieme:
                return list(insieme.map(servizio, fornitori.API))
        if accesso == "abbonamento":
            stati = fornitori.stati_abbonamenti()
            return [_servizio(f, d["nome"], stati[f]["collegato"], lambda d=d: [{"id": i, "nome": n, "nota": nota} for i, n, nota in d["modelli"]], testo=d["spiega"], guida=d["guida"],
                              accedi=stati[f]["installato"], installa="" if stati[f]["installato"] else d["tramite"], in_uso=fornitori.modello(f) if attivo == f else "")
                    for f, d in fornitori.ABBONAMENTI.items()]
        if accesso == "locale":
            altri = _servizio("server", "Ollama o un altro programma", True, lambda: testo_locale.elenca_modelli("server"),
                              in_uso=testo_locale.modello() if attivo == "locale" and testo_locale.dove() == "server" else "")
            return [altri] if altri["modelli"] else []
    if tipo in audio.RUOLI:
        chi, in_uso = audio.scelto(tipo)
        elenco = []
        for s in audio.SERVIZI.values():
            if s.accesso != accesso or not s.elenco(tipo):
                continue
            stato = MOTORI[s.id].stato() if accesso == "abbonamento" else {"collegato": s.pronto("")}
            elenco.append(_servizio(s.id, s.nome, bool(stato["collegato"]), lambda s=s: s.elenco(tipo), saldo=stato.get("saldo"), accedi=accesso == "abbonamento", guida=s.guida,
                                    chiavi=[chiave(*s.chiave, "")] if s.chiave else [], in_uso=in_uso if chi is s else ""))
        return elenco
    scelto, in_uso = (studio.motore_immagini(), studio.MODELLO_IMMAGINI) if tipo == "immagini" else (studio.motore(), studio.MODELLO_VIDEO)
    servizi = []
    for m in MOTORI.values():
        if m.id == "troupe" or m.manuale or m.accesso != accesso:
            continue
        stato = m.stato() if not m.chiavi else {"collegato": m.configurato()}
        if accesso == "locale" and not stato["collegato"]:
            continue
        servizi.append(_servizio(m.id, m.nome, bool(stato["collegato"]), lambda m=m: m.catalogo()[tipo], testo=stato.get("testo", ""), saldo=stato.get("saldo"),
                                 accedi=hasattr(m, "accedi"), chiavi=[chiave(*c) for c in m.chiavi], in_uso=in_uso if scelto.id == m.id else ""))
    return servizi


@app.get("/api/archivio/cerca")
def cerca_modelli(q: str = "", tipo: str = "scrittura"):
    return con_errori_chiari(archivio.cerca, q.strip(), tipo)


@app.get("/api/archivio/versioni")
def versioni_modello(repo: str):
    return con_errori_chiari(archivio.versioni, repo)


@app.post("/api/archivio/scarica")
def scarica_modello(corpo: QualeModello):
    return con_errori_chiari(archivio.scarica, corpo.repo, corpo.file)


@app.post("/api/archivio/ferma")
def ferma_modello(corpo: IdModello):
    archivio.ferma(corpo.id)
    return {"ok": True}


@app.post("/api/archivio/anticipa")
def anticipa_modello(corpo: IdModello):
    archivio.anticipa(corpo.id)
    return {"ok": True}


@app.post("/api/archivio/butta")
def butta_modello(corpo: IdModello):
    archivio.butta(corpo.id)
    return {"ok": True}


@app.post("/api/archivio/elimina")
def elimina_modello(corpo: IdModello):
    archivio.elimina(corpo.id)
    orfane = [c for c in ("TROUPE_LOCALE_MODELLO", "TROUPE_MODELLO_IMMAGINI", "TROUPE_MODELLO_VIDEO", *(audio.variabili(r)[1] for r in audio.RUOLI)) if os.getenv(c) == corpo.id]
    if orfane:
        salva_impostazioni(NuoveImpostazioni(cancella=orfane))
    return leggi_archivio()


class Flusso(BaseModel):
    nome: str
    contenuto: str


@app.post("/api/flussi")
def aggiungi_flusso(corpo: Flusso):
    """Un modello locale in più: il flusso esportato da ComfyUI."""
    try:
        return flussi.aggiungi(corpo.nome, corpo.contenuto)
    except flussi.FlussoNonValido as e:
        raise HTTPException(400, f"«{corpo.nome}»: {e}.")


@app.delete("/api/flussi/{nome}")
def togli_flusso(nome: str):
    flussi.togli(nome)
    return {"ok": True}


# ---------------------------------------------------------------------------
# Progetti
# ---------------------------------------------------------------------------


class MaterialeInfo(BaseModel):
    """Descrizione di un materiale prima del caricamento, per far domande sensate al produttore."""
    nome: str
    uso: str = "documento"
    nota: str = ""
    testo: str | None = None


class Materiale(BaseModel):
    nome: str
    dati: str  # base64
    uso: str = "documento"
    nota: str = ""
    personaggio: str = ""  # di chi è la foto, quando si carica dalla sua scheda


class Domande(BaseModel):
    idea: str
    impostazioni: dict = {}
    materiali: list[MaterialeInfo] = []


class NuovoProgetto(BaseModel):
    idea: str
    risposte: list[tuple[str, str]] = []
    impostazioni: dict = {}
    materiali: list[Materiale] = []


class Modifica(BaseModel):
    agente: int
    nota: str


class Ritocco(BaseModel):
    dove: str
    valore: str
    prima: str | None = None


class Ritocchi(BaseModel):
    ritocchi: list[Ritocco]


class DaAggiungere(BaseModel):
    cosa: str
    dati: dict = {}


class DaTogliere(BaseModel):
    cosa: str
    quale: int | str


class NotaMateriale(BaseModel):
    nota: str


class Rinomina(BaseModel):
    titolo: str


class Scelta(BaseModel):
    numeri: list[int] | None = None


class NuoviMateriali(BaseModel):
    materiali: list[Materiale]


class Importa(BaseModel):
    nome: str
    dati: str  # zip in base64


def salva_materiali(c: Path, materiali: list[Materiale]) -> list[dict]:
    voci = []
    for m in materiali:
        try:
            dati = base64.b64decode(m.dati.split(",", 1)[-1])
        except ValueError:
            raise HTTPException(400, f"Il file {m.nome} non è leggibile.")
        voci.append(studio.aggiungi_materiale(c, m.nome, dati, m.uso, m.nota, m.personaggio))
    return voci


@app.get("/api/stato")
def stato():
    agenti = [{"nome": "Produttore"}] + [{"nome": a["nome"]} for a in studio.AGENTI]
    return {**studio.configurazione(), "agenti": agenti, "usi_materiale": studio.USI_MATERIALE}


def solo_del_film(bibbia: dict, nomi: list[str]) -> list[str]:
    """Le tavole e le clip delle inquadrature tolte restano su disco, per annullare, ma non fanno più parte del film."""
    numeri = {i["numero"] for i in bibbia.get("prompt", {}).get("inquadrature", [])}
    return [n for n in nomi if not (m := re.match(r"(?:storyboard|clip|voce|suono|registrata)_(?:[a-z]+_)?(\d+)\.", n)) or int(m[1]) in numeri]


@app.get("/api/progetti")
def elenco_progetti():
    progetti = []
    for bibbia_file in sorted(OUTPUT.glob("*/bibbia.json"), key=lambda p: p.stat().st_mtime, reverse=True):
        c = bibbia_file.parent
        bibbia = json.loads(bibbia_file.read_text())
        brief = bibbia.get("brief", {})
        tavole, clip = ([c / n for n in solo_del_film(bibbia, sorted(f.name for f in c.glob(quali)))] for quali in ("storyboard_*.jpg", "clip_*.mp4"))
        superati = studio.superati(bibbia, c)  # fatte col prompt vecchio: contano come da rifare
        progetti.append({"id": c.name, "titolo": brief.get("titolo", c.name), "logline": brief.get("logline", ""),
                         "film": (c / "film.mp4").exists() and not any(n.startswith("clip_") for n in superati),
                         "superati": superati, "in_lavorazione": c.name in occupati,
                         "copertina": tavole[0].name if tavole else None, "immagini": [t.name for t in tavole],
                         "modificato": bibbia_file.stat().st_mtime,
                         # per mostrare in elenco a che fase è il film
                         "completo": studio.primo_mancante(bibbia) is None,
                         "inquadrature": len(bibbia.get("prompt", {}).get("inquadrature", [])),
                         "tavole": sum(t.name not in superati for t in tavole),
                         "clip": sum(f.name not in superati for f in clip)})
    return progetti


@app.get("/api/progetti/{progetto}")
def dettaglio_progetto(progetto: str):
    c = cartella(progetto)
    bibbia = carica(progetto)
    qc, qt = c / "controllo_qualita.json", c / "controllo_tavole.json"
    materiali = []
    for voce in bibbia.get("materiali", []):
        anteprima = c / "materiali" / ".ai" / f"{Path(voce['file']).stem}.jpg"
        materiali.append({**{k: v for k, v in voce.items() if k != "testo"}, "ha_testo": bool(voce.get("testo")),
                          "personaggi": studio.personaggi_della_foto(bibbia, voce),
                          "anteprima": f"materiali/.ai/{anteprima.name}" if anteprima.exists() else
                          (f"materiali/{voce['file']}" if voce["tipo"] == "immagine" else None)})
    return {
        "id": progetto,
        "bibbia": bibbia,
        "materiali": materiali,
        "file": solo_del_film(bibbia, sorted(f.name for f in c.iterdir() if f.suffix in (".mp4", ".jpg", ".md", ".mp3"))),
        "superati": studio.superati(bibbia, c),
        "controllo_qualita": json.loads(qc.read_text()) if qc.exists() else [],
        "controllo_tavole": json.loads(qt.read_text()) if qt.exists() else [],
        "doppiaggi": [{"codice": codice, "nome": audio.LINGUE[codice], "pronto": (c / f"film_{codice}.mp4").exists(), "vecchio": studio.doppiaggio_vecchio(bibbia, codice)}
                      for codice in bibbia.get("doppiaggi", {})],
        "budget": studio.stima_budget(bibbia),
        "lavoro": occupati.get(progetto),
        "da_completare": studio.primo_mancante(bibbia),
    }


@app.post("/api/domande")
def domande(corpo: Domande):
    if not corpo.idea.strip():
        raise HTTPException(400, "Scrivi prima la tua idea.")
    materiali = [{"file": m.nome, "uso": m.uso, "nota": m.nota, "tipo": "testo" if m.testo else "immagine",
                  "testo": m.testo} for m in corpo.materiali]
    studio.usa_progetto(None)  # il film non esiste ancora
    try:
        return {"domande": studio.domande_produttore(corpo.idea, corpo.impostazioni, materiali)}
    except RuntimeError as e:
        raise HTTPException(400, str(e))


@app.post("/api/progetti")
def crea_progetto(corpo: NuovoProgetto):
    if not corpo.idea.strip():
        raise HTTPException(400, "Scrivi prima la tua idea.")
    # I materiali vanno salvati subito; la cartella prende il nome del film quando il produttore sceglie il titolo.
    provvisoria = OUTPUT / f".nuovo-{uuid.uuid4().hex[:8]}"
    provvisoria.mkdir(parents=True)
    voci = salva_materiali(provvisoria, corpo.materiali)

    def lavoro_troupe(lavoro):
        try:
            lavoro["agente"] = 0
            studio.log("🎩 Il produttore scrive il brief...")
            tempi.fa("Il produttore scrive il brief")
            brief = studio.brief_produttore(corpo.idea, corpo.risposte, corpo.impostazioni, voci)
            bibbia = {"idea": corpo.idea, "impostazioni": corpo.impostazioni, "materiali": voci, "brief": brief}
            with blocco:
                c = cartella_libera(brief.get("titolo", "progetto"))
                provvisoria.rename(c)
                lavoro["progetto"] = c.name
                occupati[c.name] = lavoro["id"]
            studio.usa_progetto(c.name)
            # Salvato a ogni passo: se un agente fallisce, il lavoro fatto non va perso e si può riprendere.
            studio.lavora_troupe(bibbia, on_agente=lambda n: (lavoro.update(agente=n + 1), studio.salva(bibbia, c)), cartella=c)
            studio.salva(bibbia, c)
        finally:
            shutil.rmtree(provvisoria, ignore_errors=True)

    return avvia_lavoro("troupe", None, lavoro_troupe)


@app.post("/api/progetti/{progetto}/modifica")
def modifica(progetto: str, corpo: Modifica):
    # agente -1: decide il produttore a chi affidare la modifica
    if not -1 <= corpo.agente < len(studio.AGENTI) or not corpo.nota.strip():
        raise HTTPException(400, "Scegli un agente e scrivi cosa cambiare.")
    bibbia, c = carica(progetto), cartella(progetto)

    def lavoro_modifica(lavoro):
        lavoro["tutto_o_niente"] = True  # si salva alla fine: fermarlo lascia il film com'era
        prima = copy.deepcopy(bibbia)
        versione = studio.salva_versione(bibbia, c)
        da, motivo = corpo.agente, ""
        if da < 0:
            lavoro["agente"] = 0
            studio.log("🎩 Il produttore legge la richiesta…")
            tempi.fa("Il produttore decide a chi affidare la richiesta")
            da, motivo = studio.scegli_agente(corpo.nota, bibbia)
            studio.log(f"🎩 La affida a: {studio.AGENTI[da]['nome']}. {motivo}")
        studio.lavora_troupe(bibbia, da, corpo.nota, on_agente=lambda n: lavoro.update(agente=n + 1), cartella=c)
        # Cosa è cambiato davvero: la pagina lo evidenzia e permette di annullare.
        bibbia["ultima_modifica"] = {"quando": time.time(), "richiesta": corpo.nota, "affidata_a": studio.AGENTI[da]["nome"],
                                     "motivo": motivo, "versione": versione, **studio.confronta(prima, bibbia)}
        ritocchi.riportato(bibbia, [a["chiave"] for a in studio.AGENTI[da:]])
        studio.salva(bibbia, c)

    return avvia_lavoro("troupe", progetto, lavoro_modifica)


# --- Modifiche a mano ----------------------------------------------------------


def a_mano(progetto: str, funzione) -> dict:
    """Applica un ritocco e tiene da parte com'era prima, per annullarlo."""
    libero(progetto)
    c, bibbia = cartella(progetto), carica(progetto)
    prima = copy.deepcopy(bibbia)
    try:
        cosa = funzione(bibbia)
    except ritocchi.Rifiuto as e:
        raise HTTPException(400, str(e))
    if bibbia != prima:
        bibbia["ultima_modifica"] = {"quando": time.time(), "richiesta": cosa, "a_mano": True, "affidata_a": "te", "versione": studio.salva_versione(prima, c),
                                     "cambiati": [], "scene": [], "battute": [], "battute_tolte": 0, "copione_cambiato": False}
        studio.salva(bibbia, c)
        rimonta_se_serve(progetto, prima, bibbia, c)
    return dettaglio_progetto(progetto)


def rimonta_se_serve(progetto: str, prima: dict, dopo: dict, c: Path) -> None:
    """Se ora il film è fatto di altre clip si rimonta in sottofondo. Non costa niente."""
    clip = lambda b: studio.clip_girate(b, c) if b.get("prompt") else []
    if clip(prima) != clip(dopo) and shutil.which("ffmpeg"):
        in_montaggio(progetto, dopo, c)


@app.put("/api/progetti/{progetto}/testi")
def ritocca(progetto: str, corpo: Ritocchi):
    def tutti(bibbia):
        cose = [ritocchi.cambia(bibbia, r.dove, r.valore, r.prima) for r in corpo.ritocchi]
        return " e ".join([cose[0], *map(ritocchi.minuscola, cose[1:])]) if cose else ""
    return a_mano(progetto, tutti)


@app.post("/api/progetti/{progetto}/parti")
def aggiungi_parte(progetto: str, corpo: DaAggiungere):
    """Una battuta, una scena, un personaggio, un costume o un'inquadratura in più, scritti dal cliente."""
    dati = corpo.dati
    if corpo.cosa == "inquadratura":
        # mai un numero già usato: porterebbe con sé la tavola e la clip di quella tolta
        usati = [int(m[1]) for f in cartella(progetto).iterdir() if (m := re.match(r"(?:storyboard|clip|voce|suono|registrata)_(\d+)\.", f.name))]
        numeri = [i["numero"] for i in carica(progetto).get("prompt", {}).get("inquadrature", [])]
        dati = {**dati, "numero": max([0, *usati, *numeri]) + 1}
    return a_mano(progetto, lambda b: ritocchi.aggiungi(b, corpo.cosa, dati))


@app.post("/api/progetti/{progetto}/parti/togli")
def togli_parte(progetto: str, corpo: DaTogliere):
    return a_mano(progetto, lambda b: ritocchi.togli(b, corpo.cosa, corpo.quale))


@app.post("/api/progetti/{progetto}/riporta")
def riporta(progetto: str):
    """La troupe porta nel resto del film quello che il cliente ha cambiato a mano: lavorano solo gli agenti che servono."""
    bibbia, c = carica(progetto), cartella(progetto)
    chi = ritocchi.chi_adegua(bibbia)
    if not chi:
        raise HTTPException(400, "Non c'è niente da riportare: il film è già in pari.")

    def lavoro_riporta(lavoro):
        lavoro["tutto_o_niente"] = True
        prima, versione, nota = copy.deepcopy(bibbia), studio.salva_versione(bibbia, c), ritocchi.richiesta(bibbia)
        cose = ", ".join(ritocchi.minuscola(r["cosa"]) for r in bibbia["da_riportare"])
        studio.lavora_troupe(bibbia, 0, nota, on_agente=lambda n: lavoro.update(agente=n + 1), cartella=c, solo=chi)
        bibbia["ultima_modifica"] = {"quando": time.time(), "richiesta": f"Riporta nel film quello che ho cambiato a mano: {cose}",
                                     "affidata_a": next(a["nome"] for a in studio.AGENTI if a["chiave"] == chi[0]), "motivo": "",
                                     "versione": versione, **studio.confronta(prima, bibbia)}
        ritocchi.riportato(bibbia, chi)
        studio.salva(bibbia, c)

    return avvia_lavoro("troupe", progetto, lavoro_riporta)


@app.post("/api/progetti/{progetto}/annulla")
def annulla_modifica(progetto: str):
    """Torna alla versione salvata prima dell'ultima modifica della troupe."""
    libero(progetto)
    c, bibbia = cartella(progetto), carica(progetto)
    ultima = bibbia.get("ultima_modifica")
    file = c / "versioni" / Path(ultima["versione"]).name if ultima else None
    if not file or not file.exists():
        raise HTTPException(400, "Non c'è una modifica da annullare.")
    prima = json.loads(file.read_text())
    # le foto non fanno parte della modifica: quelle caricate dopo restano, quelle tolte non tornano (il file non c'è più)
    nomi = lambda b: [p["nome"] for p in b.get("sceneggiatura", {}).get("personaggi", [])]
    era = dict(zip(nomi(bibbia), nomi(prima))) if len(nomi(bibbia)) == len(nomi(prima)) else {}
    di = {v["file"]: v["personaggio"] for v in prima.get("materiali", []) if v.get("personaggio")}
    for voce in bibbia.get("materiali", []):
        if chi := di.get(voce["file"]) or era.get(voce.get("personaggio")):
            voce["personaggio"] = chi
    prima["materiali"] = bibbia.get("materiali", [])
    vecchi = {i["numero"]: dict(i) for i in prima.get("prompt", {}).get("inquadrature", [])}
    studio.salva(prima, c)
    # col prompt di prima tornano buone anche la tavola e la clip fatte prima della modifica
    for i in prima.get("prompt", {}).get("inquadrature", []):
        for campo, nome in (("aggiornato_tavola", f"storyboard_{i['numero']:02d}.jpg"), ("aggiornato", f"clip_{i['numero']:02d}.mp4")):
            if not (c / nome).exists() or (c / nome).stat().st_mtime < ultima["quando"]:
                i[campo] = vecchi[i["numero"]].get(campo, 0)
    studio.salva(prima, c)
    rimonta_se_serve(progetto, bibbia, prima, c)
    return dettaglio_progetto(progetto)


@app.post("/api/progetti/{progetto}/riprendi")
def riprendi(progetto: str):
    """Fa ripartire la troupe da dove si era fermata (per esempio dopo un errore o una chiave mancante)."""
    bibbia, c = carica(progetto), cartella(progetto)
    da = studio.primo_mancante(bibbia)
    if da is None:
        raise HTTPException(400, "La troupe ha già finito questo film.")

    def lavoro_ripresa(lavoro):
        studio.lavora_troupe(bibbia, da, on_agente=lambda n: (lavoro.update(agente=n + 1), studio.salva(bibbia, c)), cartella=c)
        studio.salva(bibbia, c)

    return avvia_lavoro("troupe", progetto, lavoro_ripresa)


@app.patch("/api/progetti/{progetto}")
def rinomina(progetto: str, corpo: Rinomina):
    libero(progetto)
    if not corpo.titolo.strip():
        raise HTTPException(400, "Il titolo non può essere vuoto.")
    bibbia = carica(progetto)
    bibbia["brief"]["titolo"] = corpo.titolo.strip()
    studio.salva(bibbia, cartella(progetto))
    return {"id": progetto}


@app.post("/api/progetti/{progetto}/duplica")
def duplica(progetto: str):
    bibbia = carica(progetto)
    titolo = f"{bibbia['brief'].get('titolo', progetto)} (copia)"
    nuova = cartella_libera(titolo)
    shutil.copytree(cartella(progetto), nuova)
    bibbia["brief"]["titolo"] = titolo
    studio.salva(bibbia, nuova)
    return {"id": nuova.name}


@app.delete("/api/progetti/{progetto}")
def elimina(progetto: str):
    """Non cancella davvero: sposta il film nel cestino, output/.cestino."""
    libero(progetto)
    cestino = OUTPUT / ".cestino"
    cestino.mkdir(exist_ok=True)
    cartella(progetto).rename(cestino / f"{progetto}-{time.strftime('%Y%m%d-%H%M%S')}")
    return {"ok": True}


# --- Materiali ---------------------------------------------------------------


@app.post("/api/progetti/{progetto}/materiali")
def aggiungi_materiali(progetto: str, corpo: NuoviMateriali):
    libero(progetto)
    c, bibbia = cartella(progetto), carica(progetto)
    bibbia.setdefault("materiali", []).extend(salva_materiali(c, corpo.materiali))
    for chi in dict.fromkeys(m.personaggio for m in corpo.materiali if m.personaggio):
        if studio.primo_mancante(bibbia) is None:
            ritocchi.da_riportare(bibbia, f"Le foto di {chi}", "casting")
    studio.salva(bibbia, c)
    return dettaglio_progetto(progetto)


@app.patch("/api/progetti/{progetto}/materiali/{nome}")
def annota_materiale(progetto: str, nome: str, corpo: NotaMateriale):
    libero(progetto)
    c, bibbia = cartella(progetto), carica(progetto)
    voce = next((v for v in bibbia.get("materiali", []) if v["file"] == nome), None)
    if not voce:
        raise HTTPException(404, "Materiale non trovato.")
    voce["nota"] = corpo.nota.strip()
    studio.salva(bibbia, c)
    return dettaglio_progetto(progetto)


@app.delete("/api/progetti/{progetto}/materiali/{nome}")
def togli_materiale(progetto: str, nome: str):
    libero(progetto)
    c, bibbia = cartella(progetto), carica(progetto)
    bibbia["materiali"] = [v for v in bibbia.get("materiali", []) if v["file"] != nome]
    for file in (c / "materiali" / Path(nome).name, c / "materiali" / ".ai" / f"{Path(nome).stem}.jpg"):
        file.unlink(missing_ok=True)
    studio.salva(bibbia, c)
    return dettaglio_progetto(progetto)


# --- Motore video ------------------------------------------------------------


def richiedi_motore(serve_modello_video: bool):
    motore = studio.motore() if serve_modello_video else studio.motore_immagini()
    if motore.manuale:
        raise HTTPException(400, "Con il motore «a mano» tavole e clip le generi tu: copia il prompt e carica il file nell'inquadratura.")
    if not motore.configurato():
        raise HTTPException(400, f"{motore.nome} non è collegato. {motore.stato()['testo']}. Lo sistemi in Modelli.")
    if not serve_modello_video and not studio.MODELLO_IMMAGINI:
        raise HTTPException(400, "Manca il modello per lo storyboard: sceglilo in Modelli.")
    if serve_modello_video and not studio.MODELLO_VIDEO:
        raise HTTPException(400, "Manca il modello video: sceglilo in Modelli.")


def richiedi_prompt(bibbia: dict, numeri: list[int] | None) -> None:
    """Un'inquadratura appena aggiunta non ha ancora un prompt: generarla spenderebbe crediti per niente."""
    if vuote := [str(i["numero"]) for i in studio.scelte(bibbia, numeri) if not str(i.get("prompt") or "").strip()]:
        raise HTTPException(400, f"Manca il prompt dell'inquadratura {', '.join(vuote)}: scrivilo o fallo scrivere alla troupe con «Riporta nel film».")


@app.post("/api/progetti/{progetto}/storyboard")
def storyboard(progetto: str, corpo: Scelta = Scelta()):
    richiedi_motore(False)
    bibbia, c = carica(progetto), cartella(progetto)
    richiedi_prompt(bibbia, corpo.numeri)
    return avvia_lavoro("storyboard", progetto, lambda lavoro: lavoro.update(richiesti=len(studio.scelte(bibbia, corpo.numeri)),
                                                         fatti=studio.genera_storyboard(bibbia, c, corpo.numeri)))


class Voce(BaseModel):
    personaggio: str
    voce: str


class Assaggio(Voce):
    lingua: str = ""


class RichiestaMusica(BaseModel):
    richiesta: str = ""


class VolumeMusica(BaseModel):
    volume: str


class Lingua(BaseModel):
    lingua: str


@app.get("/api/voci")
def voci():
    return {"voci": con_errori_chiari(audio.voci), "lingue": audio.LINGUE}


@app.put("/api/progetti/{progetto}/voci")
def scegli_voce(progetto: str, corpo: Voce):
    """La voce di un personaggio. Le battute già fatte con la voce vecchia si rifanno con «Rifai l'audio»."""
    libero(progetto)
    bibbia, c = carica(progetto), cartella(progetto)
    scelte = bibbia.setdefault("voci", {})
    if corpo.voce:
        scelte[corpo.personaggio] = corpo.voce
    else:
        scelte.pop(corpo.personaggio, None)  # la sceglie la troupe
    studio.salva(bibbia, c)
    return dettaglio_progetto(progetto)


@app.post("/api/progetti/{progetto}/voci/assaggio")
def assaggia_voce(progetto: str, corpo: Assaggio):
    """Come suona una voce mentre dice la prima battuta del personaggio."""
    bibbia = carica(progetto)
    battuta = next((testo for chi, testo in studio.battute_film(bibbia).values() if chi == corpo.personaggio), "Ciao, questa è la voce che stai scegliendo per il tuo film.")
    esito = con_errori_chiari(audio.anteprima, corpo.voce, battuta, studio.codice_film(bibbia), OUTPUT / ".assaggi")
    return {"url": esito if isinstance(esito, str) else f"/assaggi/{esito.name}"}


@app.get("/assaggi/{nome}")
def assaggio(nome: str):
    file = OUTPUT / ".assaggi" / Path(nome).name
    if not file.is_file():
        raise HTTPException(404)
    return FileResponse(file)


def richiedi_audio(ruolo: str) -> None:
    if not audio.attivo(ruolo):
        raise HTTPException(400, f"Nessuno fa {audio.MESTIERE[ruolo]}: scegli un modello in Modelli, alla voce Audio.")
    if not shutil.which("ffmpeg"):
        raise HTTPException(400, "Per l'audio serve ffmpeg: installalo e riprova.")


@app.post("/api/progetti/{progetto}/audio")
def rifai_audio(progetto: str, corpo: Scelta = Scelta()):
    """Rifà voci e suoni (costano pochissimo) e rimonta il film, senza rigirare le clip."""
    if not studio.audio_a_parte():
        raise HTTPException(400, "Nessuno fa voci e suoni: scegli un modello in Modelli, alla voce Audio, e tieni «A parte» nelle Impostazioni.")
    bibbia, c = carica(progetto), cartella(progetto)

    def lavoro_audio(lavoro):
        lavoro.update(richiesti=len(studio.scelte(bibbia, corpo.numeri)), fatti=rimontando(bibbia, c, lambda: studio.genera_audio(bibbia, c, corpo.numeri)))
        studio.rimonta(bibbia, c)

    return avvia_lavoro("audio", progetto, lavoro_audio)


@app.delete("/api/progetti/{progetto}/registrata/{numero}")
def togli_registrazione(progetto: str, numero: int):
    """Via la voce registrata: torna quella generata, se c'è."""
    libero(progetto)
    c, bibbia = cartella(progetto), carica(progetto)
    studio.registrata(c, numero).unlink(missing_ok=True)
    return in_montaggio(progetto, bibbia, c)


def in_montaggio(progetto: str, bibbia: dict, c: Path) -> dict:
    """Rimonta in sottofondo, solo se un film c'è già."""
    return avvia_lavoro("montaggio", progetto, lambda lavoro: studio.rimonta(bibbia, c) if (c / "film.mp4").exists() else None)


@app.post("/api/progetti/{progetto}/musica")
def fai_musica(progetto: str, corpo: RichiestaMusica):
    richiedi_audio("musica")
    bibbia, c = carica(progetto), cartella(progetto)

    def lavoro_musica(lavoro):
        fatta = studio.genera_musica(bibbia, c, corpo.richiesta)
        lavoro.update(richiesti=1, fatti=int(fatta))
        if fatta and (c / "film.mp4").exists():
            studio.rimonta(bibbia, c)

    return avvia_lavoro("musica", progetto, lavoro_musica)


@app.put("/api/progetti/{progetto}/musica")
def volume_musica(progetto: str, corpo: VolumeMusica):
    if corpo.volume not in studio.VOLUMI:
        raise HTTPException(400, "Il volume può essere basso, medio o alto.")
    libero(progetto)
    bibbia, c = carica(progetto), cartella(progetto)
    bibbia.setdefault("musica", {})["volume"] = corpo.volume
    studio.salva(bibbia, c)
    return in_montaggio(progetto, bibbia, c)


@app.delete("/api/progetti/{progetto}/musica")
def togli_musica(progetto: str):
    libero(progetto)
    bibbia, c = carica(progetto), cartella(progetto)
    (c / "musica.mp3").unlink(missing_ok=True)
    bibbia.pop("musica", None)
    studio.salva(bibbia, c)
    return in_montaggio(progetto, bibbia, c)


@app.post("/api/progetti/{progetto}/doppiaggio")
def doppia(progetto: str, corpo: Lingua):
    richiedi_audio("voci")
    bibbia, c = carica(progetto), cartella(progetto)
    if corpo.lingua not in audio.LINGUE or corpo.lingua == studio.codice_film(bibbia):
        raise HTTPException(400, "Scegli una lingua diversa da quella del film.")
    if not studio.battute_film(bibbia):
        raise HTTPException(400, "In questo film non parla nessuno: non c'è niente da doppiare.")
    if not (c / "film.mp4").exists():
        raise HTTPException(400, "Prima monta il film: il doppiaggio rifà le voci su quello.")
    servizio, modello = audio.scelto("voci")
    if not servizio.parla(modello, corpo.lingua):
        raise HTTPException(400, f"Il modello delle voci non parla {audio.LINGUE[corpo.lingua]}: scegline un altro in Modelli.")
    return avvia_lavoro("doppiaggio", progetto, lambda lavoro: lavoro.update(richiesti=len(studio.battute_film(bibbia)), fatti=studio.doppia(bibbia, c, corpo.lingua)))


@app.delete("/api/progetti/{progetto}/doppiaggio/{lingua}")
def togli_doppiaggio(progetto: str, lingua: str):
    libero(progetto)
    bibbia, c = carica(progetto), cartella(progetto)
    if lingua not in audio.LINGUE:
        raise HTTPException(404, "Doppiaggio non trovato.")
    for file in (c / f"film_{lingua}.mp4", *c.glob(f"voce_{lingua}_*.mp3")):
        file.unlink(missing_ok=True)
    bibbia.get("doppiaggi", {}).pop(lingua, None)
    studio.salva(bibbia, c)
    return dettaglio_progetto(progetto)


@app.post("/api/progetti/{progetto}/genera")
def genera(progetto: str, corpo: Scelta = Scelta()):
    richiedi_motore(True)
    bibbia, c = carica(progetto), cartella(progetto)
    richiedi_prompt(bibbia, corpo.numeri)
    return avvia_lavoro("video", progetto, lambda lavoro: lavoro.update(richiesti=len(studio.scelte(bibbia, corpo.numeri)),
                                                         fatti=rimontando(bibbia, c, lambda: studio.genera_video(bibbia, c, corpo.numeri))))


@app.post("/api/progetti/{progetto}/stima")
def stima(progetto: str, corpo: Scelta = Scelta()):
    """Clip, secondi e crediti prima di girare; col motore giusto la stima è esatta e c'è anche il saldo."""
    return studio.stima_esatta(carica(progetto), corpo.numeri)


class FileCaricato(BaseModel):
    nome: str
    dati: str  # base64


@app.post("/api/progetti/{progetto}/carica/{tipo}/{numero}")
def carica_file(progetto: str, tipo: str, numero: int, corpo: FileCaricato):
    """Un file fatto altrove: una tavola, una clip o una battuta recitata da te per un'inquadratura, oppure la musica del film (numero 0)."""
    libero(progetto)
    c, bibbia = cartella(progetto), carica(progetto)
    numeri = [i["numero"] for i in bibbia.get("prompt", {}).get("inquadrature", [])]
    estensione = Path(corpo.nome).suffix.lower()
    suoni = (".mp3", ".wav", ".m4a", ".aac", ".ogg", ".flac", ".webm")
    ammesse = {"tavola": (".jpg", ".jpeg", ".png", ".webp"), "clip": (".mp4", ".mov", ".m4v", ".webm"), "voce": suoni, "musica": suoni}
    if tipo not in ammesse or (numero not in numeri and tipo != "musica"):
        raise HTTPException(404, "Inquadratura non trovata.")
    if estensione not in ammesse[tipo]:
        raise HTTPException(400, f"Qui servono file {', '.join(ammesse[tipo])}.")
    dati = base64.b64decode(corpo.dati.split(",", 1)[-1])
    if tipo in ("voce", "musica"):
        arrivato = c / f".caricato{estensione}"
        try:
            arrivato.write_bytes(dati)
            con_errori_chiari(audio.in_mp3, arrivato, studio.registrata(c, numero) if tipo == "voce" else c / "musica.mp3")
        finally:
            arrivato.unlink(missing_ok=True)
        if tipo == "musica":
            bibbia["musica"] = {"volume": bibbia.get("musica", {}).get("volume", "media"), "caricata": corpo.nome}
            studio.salva(bibbia, c)
        if (c / "film.mp4").exists():
            studio.rimonta(bibbia, c)
        return dettaglio_progetto(progetto)
    (c / (f"storyboard_{numero:02d}.jpg" if tipo == "tavola" else f"clip_{numero:02d}.mp4")).write_bytes(dati)
    # Con tutte le clip pronte il film si rimonta da solo.
    if tipo == "clip" and len(studio.clip_girate(bibbia, c)) == len(numeri) and shutil.which("ffmpeg"):
        studio.rimonta(bibbia, c)
    return dettaglio_progetto(progetto)


def titolo_film(progetto: str | None) -> str:
    try:
        return json.loads((OUTPUT / progetto / "bibbia.json").read_text())["brief"]["titolo"] if progetto else ""
    except (OSError, ValueError, KeyError):
        return ""


@app.get("/api/lavori")
def lavori_in_corso():
    """Tutto quello che si sta facendo adesso: i film e i modelli che arrivano."""
    return {"film": [{**{k: l[k] for k in ("id", "tipo", "progetto", "ferma")}, "titolo": titolo_film(l["progetto"]), "adesso": andamenti[l["id"]].adesso()}
                     for l in list(lavori.values()) if l["stato"] == "in_corso"],
            "modelli": [{k: s.get(k) for k in ("id", "nome", "stato", "fase", "fatti", "byte", "ferma", "cede", "errore")}
                        for s in archivio.elenco_scaricamenti() if s["stato"] in ("in_corso", "in_coda")]}


@app.post("/api/lavori/{lavoro_id}/ferma")
def ferma_lavoro(lavoro_id: str):
    """Quello che è già pronto resta; il montaggio dura pochi secondi e si lascia finire."""
    if freno := freni.get(lavoro_id):
        lavori[lavoro_id]["ferma"] = True
        freno.tira()
    return {"ok": True}


@app.get("/api/lavori/{lavoro_id}")
def stato_lavoro(lavoro_id: str):
    if lavoro_id not in lavori:
        raise HTTPException(404, "Lavoro non trovato.")
    return {**lavori[lavoro_id], "adesso": andamenti[lavoro_id].adesso()}


# --- Esportazioni e importazione ---------------------------------------------


def tempo_srt(secondi: float) -> str:
    ms = int(round(secondi * 1000))
    return f"{ms // 3_600_000:02d}:{ms // 60_000 % 60:02d}:{ms // 1000 % 60:02d},{ms % 1000:03d}"


def sottotitoli(bibbia: dict, lingua: str = "") -> str:
    """Una battuta per inquadratura, con i tempi presi dalle durate della regia."""
    tradotte = bibbia.get("doppiaggi", {}).get(lingua, {}).get("battute", {})
    blocchi, inizio = [], 0.0
    for i in bibbia["regia"]["inquadrature"]:
        durata = float(i.get("durata_secondi") or 0)
        if i.get("battuta"):
            blocchi.append(f"{len(blocchi) + 1}\n{tempo_srt(inizio + 0.3)} --> {tempo_srt(inizio + durata - 0.2)}\n{tradotte.get(str(i['numero']), {}).get('testo') or i['battuta']}\n")
        inizio += durata
    return "\n".join(blocchi)


def elenco_prompt(bibbia: dict) -> str:
    formato = bibbia["brief"].get("formato", "16:9")
    righe = [f"{bibbia['brief'].get('titolo', '')} — prompt per {studio.motore().nome} ({formato})", ""]
    for i in bibbia["prompt"]["inquadrature"]:
        righe += [f"#{i['numero']} · {i['durata_secondi']}s", i["prompt"], ""]
    return "\n".join(righe)


def comprimi(c: Path, file: list[Path], nome: str) -> Path:
    uscita = OUTPUT / ".esportazioni" / nome
    uscita.parent.mkdir(exist_ok=True)
    with zipfile.ZipFile(uscita, "w", zipfile.ZIP_DEFLATED) as z:
        for f in file:
            z.write(f, f.relative_to(c))
    return uscita


@app.get("/api/progetti/{progetto}/esporta/{tipo}")
def esporta(progetto: str, tipo: str, lingua: str = ""):
    c, bibbia = cartella(progetto), carica(progetto)
    base = studio.nome_cartella(bibbia["brief"].get("titolo", progetto))
    if lingua:
        if lingua not in bibbia.get("doppiaggi", {}):
            raise HTTPException(404, "In questa lingua il film non c'è ancora.")
        base += f"-{audio.LINGUE[lingua]}"
    allegato = lambda nome: {"Content-Disposition": f'attachment; filename="{nome}"'}

    if tipo == "film":
        film = c / (f"film_{lingua}.mp4" if lingua else "film.mp4")
        if not film.exists():
            raise HTTPException(404, "Il film non è ancora stato montato.")
        return FileResponse(film, filename=f"{base}.mp4")
    if tipo == "script":
        return FileResponse(c / "script.md", filename=f"{base}-script.md")
    if tipo == "prompt":
        return PlainTextResponse(elenco_prompt(bibbia), headers=allegato(f"{base}-prompt.txt"))
    if tipo == "srt":
        return PlainTextResponse(sottotitoli(bibbia, lingua), headers=allegato(f"{base}.srt"))
    if tipo == "media":
        file = sorted(c.glob("clip_*.mp4")) + sorted(c.glob("storyboard_*.jpg")) + sorted(c.glob("film.mp4"))
        if not file:
            raise HTTPException(404, "Non ci sono ancora clip o storyboard da esportare.")
        return FileResponse(comprimi(c, file, f"{base}-media.zip"), filename=f"{base}-media.zip")
    if tipo == "pacchetto":
        file = [f for f in c.rglob("*") if f.is_file() and ".ai" not in f.parts]
        return FileResponse(comprimi(c, file, f"{base}.troupe.zip"), filename=f"{base}.troupe.zip")
    raise HTTPException(404, "Esportazione sconosciuta.")


@app.post("/api/importa")
def importa(corpo: Importa):
    """Riapre un pacchetto .troupe.zip esportato da Troupe (anche da un altro computer)."""
    archivio = OUTPUT / ".esportazioni" / f"importa-{uuid.uuid4().hex[:8]}.zip"
    archivio.parent.mkdir(parents=True, exist_ok=True)
    archivio.write_bytes(base64.b64decode(corpo.dati.split(",", 1)[-1]))
    try:
        with zipfile.ZipFile(archivio) as z:
            nomi = z.namelist()
            bibbie = sorted((n for n in nomi if n.endswith("bibbia.json")), key=len)
            if not bibbie:
                raise HTTPException(400, "Questo zip non contiene un progetto di Troupe.")
            radice = bibbie[0][: -len("bibbia.json")]
            bibbia = json.loads(z.read(bibbie[0]))
            destinazione = cartella_libera(bibbia.get("brief", {}).get("titolo", Path(corpo.nome).stem))
            for nome in nomi:
                if not nome.startswith(radice) or nome.endswith("/"):
                    continue
                file = (destinazione / nome[len(radice):]).resolve()
                if destinazione.resolve() not in file.parents:
                    continue  # percorsi che escono dalla cartella: ignorati
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(z.read(nome))
    except zipfile.BadZipFile:
        raise HTTPException(400, "Il file non è uno zip valido.")
    finally:
        archivio.unlink(missing_ok=True)
    return {"id": destinazione.name}


@app.get("/media/{progetto}/{percorso:path}")
def media(progetto: str, percorso: str):
    c = cartella(progetto)
    file = (c / percorso).resolve()
    if c not in file.parents or not file.is_file():
        raise HTTPException(404)
    return FileResponse(file)


class Pagine(StaticFiles):
    """Il browser chiede ogni volta se la pagina è cambiata: dopo un aggiornamento non deve restare quella vecchia."""

    async def get_response(self, path, scope):
        risposta = await super().get_response(path, scope)
        risposta.headers["Cache-Control"] = "no-cache"
        return risposta


app.mount("/", Pagine(directory=QUI / "web", html=True), name="web")


def porta_libera(prima: int) -> int:
    """La porta di sempre o, se la usa già un altro programma, una delle successive."""
    for porta in range(prima, prima + 20):
        with socket.socket() as prova:
            if prova.connect_ex(("127.0.0.1", porta)) != 0:
                return porta
    return prima


if __name__ == "__main__":
    OUTPUT.mkdir(exist_ok=True)
    porta = porta_libera(PORTA)
    print(f"Troupe è su http://localhost:{porta}", flush=True)
    threading.Timer(1.0, lambda: webbrowser.open(f"http://localhost:{porta}")).start()
    uvicorn.run(app, host="127.0.0.1", port=porta, log_level="warning")
