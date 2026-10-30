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
import threading
import time
import traceback
import uuid
import webbrowser
import zipfile
from pathlib import Path

import uvicorn
from fastapi import FastAPI, HTTPException
from fastapi.responses import FileResponse, PlainTextResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel

import consumi
import studio
from motori import MOTORI, Motore

QUI = Path(__file__).parent
OUTPUT = QUI / "output"
FILE_ENV = QUI / ".env"
PORTA = 8765

app = FastAPI(title="Troupe")

# ---------------------------------------------------------------------------
# Lavori in background: gli agenti e il motore video impiegano minuti, la pagina chiede a che punto sono.
# ---------------------------------------------------------------------------

lavori: dict[str, dict] = {}
occupati: dict[str, str] = {}  # progetto -> lavoro in corso
blocco = threading.Lock()


def avvia_lavoro(tipo: str, progetto: str | None, funzione) -> dict:
    lavoro = {"id": uuid.uuid4().hex[:8], "tipo": tipo, "progetto": progetto, "stato": "in_corso",
              "log": [], "agente": None, "errore": None}
    with blocco:
        if progetto and progetto in occupati:
            raise HTTPException(409, "La troupe sta già lavorando su questo progetto.")
        if progetto:
            occupati[progetto] = lavoro["id"]
    lavori[lavoro["id"]] = lavoro

    def esegui():
        studio.usa_log(lavoro["log"].append)
        studio.usa_progetto(lavoro["progetto"])
        try:
            funzione(lavoro)
            lavoro["stato"] = "finito"
        except Exception as e:
            traceback.print_exc()
            lavoro["stato"] = "errore"
            lavoro["errore"] = str(e) or type(e).__name__
        finally:
            with blocco:
                occupati.pop(lavoro["progetto"], None)

    threading.Thread(target=esegui, daemon=True).start()
    return lavoro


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
    ("Agenti", "TROUPE_PROVIDER", "Quale AI usa la troupe", False, "Scegli Claude oppure OpenAI: serve la chiave di quella scelta."),
    ("Agenti", "ANTHROPIC_API_KEY", "Chiave Anthropic (Claude)", True, "Da console.anthropic.com → API Keys."),
    ("Agenti", "OPENAI_API_KEY", "Chiave OpenAI", True, "Da platform.openai.com → API keys."),
    ("Agenti", "TROUPE_CLAUDE_MODEL", "Modello Claude", False, "L'elenco arriva da Anthropic: sono i modelli che la tua chiave può usare."),
    ("Agenti", "TROUPE_OPENAI_MODEL", "Modello OpenAI", False, "L'elenco arriva da OpenAI: sono i modelli di testo che la tua chiave può usare."),
    ("Video", "TROUPE_MOTORE_VIDEO", "Motore video", False, "Il servizio che genera lo storyboard e le clip."),
    *[("Video", variabile, etichetta, True, aiuto) for m in MOTORI.values() for variabile, etichetta, aiuto in m.chiavi],
    ("Video", "TROUPE_MODELLO_VIDEO", "Modello video", False, "L'elenco arriva dal motore, con durate e formati che ogni modello accetta."),
    ("Video", "TROUPE_MODELLO_IMMAGINI", "Modello per lo storyboard", False, "Le tavole dello storyboard: costano molto meno dei video."),
    ("Video", "TROUPE_PARTI_DA_STORYBOARD", "Parti dallo storyboard", False,
     "Se il modello lo permette, ogni clip parte dalla sua tavola: i personaggi restano più uguali."),
    ("Video", "TROUPE_QUALITA_VIDEO", "Qualità delle clip", False,
     "Per i modelli che la offrono (Kling): pro e 4k si vedono meglio, ma Higgsfield li dà solo coi piani Pro e Ultimate. "
     "Se il tuo piano non li ha, Troupe gira in qualità base."),
    ("Video", "TROUPE_AUDIO", "Audio", False,
     "A parte: clip mute, voci ElevenLabs e suoni d'ambiente generati da soli e mixati al montaggio. "
     "Dal modello video: voci e suoni li inventa il modello insieme al video."),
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
    "TROUPE_PROVIDER": ("", *studio.CHIAVI_FORNITORI),
    "TROUPE_MOTORE_VIDEO": tuple(MOTORI),
    "TROUPE_PARTI_DA_STORYBOARD": ("si", "no"),
    "TROUPE_QUALITA_VIDEO": ("std", "pro", "4k"),
    "TROUPE_AUDIO": ("a-parte", "modello"),
    "TROUPE_RITENTATIVI": ("0", "1", "2", "3"),
    "TROUPE_RITENTATIVI_TAVOLE": ("0", "1", "2", "3"),
    "TROUPE_BUDGET_MENSILE": ("", "5", "10", "20", "50", "100", "200", "500"),
}
# Nomi delle prime versioni, letti se il nome nuovo non c'è.
VECCHI_NOMI = {"TROUPE_MODELLO_VIDEO": "HIGGSFIELD_VIDEO_MODEL", "TROUPE_MODELLO_IMMAGINI": "HIGGSFIELD_IMAGE_MODEL",
               "TROUPE_CREDITI_PER_SECONDO": "HIGGSFIELD_CREDITI_PER_SECONDO"}
MOTORE_DELLA_CHIAVE = {variabile: m.id for m in MOTORI.values() for variabile, *_ in m.chiavi}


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


@app.put("/api/impostazioni")
def salva_impostazioni(corpo: NuoveImpostazioni):
    ammesse = {c[1]: c for c in IMPOSTAZIONI}
    motore_id = corpo.valori.get("TROUPE_MOTORE_VIDEO") or studio.MOTORE_VIDEO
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
        if chiave in ("TROUPE_MODELLO_VIDEO", "TROUPE_MODELLO_IMMAGINI", "TROUPE_MODELLO_LABIALE") and valore not in ("", "no") \
                and motore_id in MOTORI and not modello_valido(valore, motore_id, "immagini" if chiave == "TROUPE_MODELLO_IMMAGINI" else "video"):
            raise HTTPException(400, f"«{etichetta}»: il modello non è nel catalogo di {MOTORI[motore_id].nome}.")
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


@app.get("/api/modelli/{fornitore}")
def modelli(fornitore: str):
    if fornitore not in studio.CHIAVI_FORNITORI:
        raise HTTPException(404, "Fornitore sconosciuto.")
    if not os.getenv(studio.CHIAVI_FORNITORI[fornitore]):
        raise HTTPException(400, "Inserisci e salva prima la chiave: poi l'elenco dei modelli arriva da solo.")
    try:
        return {"modelli": [{**m, "prezzo": consumi.prezzo(m["id"])} for m in studio.elenca_modelli(fornitore)],
                "predefinito": {"anthropic": "claude-opus-5-5", "openai": "gpt-5"}[fornitore]}
    except Exception as e:
        raise HTTPException(502, f"{studio.NOMI_FORNITORI[fornitore]} non ha risposto: {e}. Controlla la chiave.")


@app.get("/api/consumi")
def leggi_consumi():
    budget = float(os.getenv("TROUPE_BUDGET_MENSILE") or 0) or None
    riepilogo = consumi.riepilogo(budget)
    titoli = {p["id"]: p["titolo"] for p in elenco_progetti()}
    for voce in riepilogo["per_film"]:
        voce["titolo"] = titoli.get(voce["progetto"]) or ("Prima del titolo: domande e brief" if not voce["progetto"] else voce["progetto"])
    modello = studio.CLAUDE_MODEL if studio.fornitore_attivo() == "anthropic" else studio.OPENAI_MODEL
    riepilogo["modello"] = {"id": modello, "prezzo": consumi.prezzo(modello)} if studio.fornitore_attivo() else None
    return riepilogo


@app.get("/api/motori")
def motori():
    return [{"id": m.id, "nome": m.nome, "descrizione": m.descrizione, "manuale": m.manuale,
             "con_chiavi": bool(m.chiavi), "stima": type(m).stima_crediti is not Motore.stima_crediti, **m.stato()}
            for m in MOTORI.values()]


@app.post("/api/motori/{motore_id}/accedi")
def accedi_motore(motore_id: str):
    """Apre nel browser la pagina di accesso del motore (per l'abbonamento Higgsfield)."""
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


class Prompt(BaseModel):
    prompt: str
    primo_fotogramma: str | None = None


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
        voci.append(studio.aggiungi_materiale(c, m.nome, dati, m.uso, m.nota))
    return voci


@app.get("/api/stato")
def stato():
    agenti = [{"nome": "Produttore"}] + [{"nome": a["nome"]} for a in studio.AGENTI]
    return {**studio.configurazione(), "agenti": agenti, "usi_materiale": studio.USI_MATERIALE}


@app.get("/api/progetti")
def elenco_progetti():
    progetti = []
    for bibbia_file in sorted(OUTPUT.glob("*/bibbia.json"), key=lambda p: p.stat().st_mtime, reverse=True):
        c = bibbia_file.parent
        bibbia = json.loads(bibbia_file.read_text())
        brief = bibbia.get("brief", {})
        copertina = next(iter(sorted(c.glob("storyboard_*.jpg"))), None)
        progetti.append({"id": c.name, "titolo": brief.get("titolo", c.name), "logline": brief.get("logline", ""),
                         "film": (c / "film.mp4").exists(), "in_lavorazione": c.name in occupati,
                         "copertina": copertina.name if copertina else None,
                         "modificato": bibbia_file.stat().st_mtime,
                         # per mostrare in elenco a che fase è il film
                         "completo": studio.primo_mancante(bibbia) is None,
                         "inquadrature": len(bibbia.get("prompt", {}).get("inquadrature", [])),
                         "tavole": len(list(c.glob("storyboard_*.jpg"))),
                         "clip": len(list(c.glob("clip_*.mp4")))})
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
                          "anteprima": f"materiali/.ai/{anteprima.name}" if anteprima.exists() else
                          (f"materiali/{voce['file']}" if voce["tipo"] == "immagine" else None)})
    return {
        "id": progetto,
        "bibbia": bibbia,
        "materiali": materiali,
        "file": sorted(f.name for f in c.iterdir() if f.suffix in (".mp4", ".jpg", ".md", ".mp3")),
        "superati": studio.superati(bibbia, c),
        "controllo_qualita": json.loads(qc.read_text()) if qc.exists() else [],
        "controllo_tavole": json.loads(qt.read_text()) if qt.exists() else [],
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
        prima = copy.deepcopy(bibbia)
        versione = studio.salva_versione(bibbia, c)
        da, motivo = corpo.agente, ""
        if da < 0:
            lavoro["agente"] = 0
            studio.log("🎩 Il produttore legge la richiesta…")
            da, motivo = studio.scegli_agente(corpo.nota, bibbia)
            studio.log(f"🎩 La affida a: {studio.AGENTI[da]['nome']}. {motivo}")
        studio.lavora_troupe(bibbia, da, corpo.nota, on_agente=lambda n: lavoro.update(agente=n + 1), cartella=c)
        # Cosa è cambiato davvero: la pagina lo evidenzia e permette di annullare.
        bibbia["ultima_modifica"] = {"quando": time.time(), "richiesta": corpo.nota, "affidata_a": studio.AGENTI[da]["nome"],
                                     "motivo": motivo, "versione": versione, **studio.confronta(prima, bibbia)}
        studio.salva(bibbia, c)

    return avvia_lavoro("troupe", progetto, lavoro_modifica)


@app.post("/api/progetti/{progetto}/annulla")
def annulla_modifica(progetto: str):
    """Torna alla versione salvata prima dell'ultima modifica della troupe."""
    libero(progetto)
    c, bibbia = cartella(progetto), carica(progetto)
    ultima = bibbia.get("ultima_modifica")
    file = c / "versioni" / Path(ultima["versione"]).name if ultima else None
    if not file or not file.exists():
        raise HTTPException(400, "Non c'è una modifica da annullare.")
    studio.salva(json.loads(file.read_text()), c)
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


@app.put("/api/progetti/{progetto}/prompt/{numero}")
def modifica_prompt(progetto: str, numero: int, corpo: Prompt):
    """Ritocco a mano di un singolo prompt, senza scomodare la troupe."""
    libero(progetto)
    bibbia = carica(progetto)
    for i in bibbia["prompt"]["inquadrature"]:
        if i["numero"] == numero:
            i["prompt"] = corpo.prompt
            if corpo.primo_fotogramma is not None:
                i["primo_fotogramma"] = corpo.primo_fotogramma
            studio.salva(bibbia, cartella(progetto))
            return i
    raise HTTPException(404, "Inquadratura non trovata.")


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
    nome = studio.motore().nome
    if studio.motore().manuale:
        raise HTTPException(400, "Con il motore «a mano» tavole e clip le generi tu: copia il prompt e carica il file nell'inquadratura.")
    if not studio.video_collegato():
        raise HTTPException(400, f"{nome} non è collegato: aggiungi la chiave in Impostazioni.")
    if not serve_modello_video and not studio.MODELLO_IMMAGINI:
        raise HTTPException(400, "Manca il modello per lo storyboard: sceglilo in Impostazioni.")
    if serve_modello_video and not studio.MODELLO_VIDEO:
        raise HTTPException(400, "Manca il modello video: sceglilo in Impostazioni.")


@app.post("/api/progetti/{progetto}/storyboard")
def storyboard(progetto: str, corpo: Scelta = Scelta()):
    richiedi_motore(False)
    bibbia, c = carica(progetto), cartella(progetto)
    return avvia_lavoro("storyboard", progetto, lambda lavoro: lavoro.update(richiesti=len(studio.scelte(bibbia, corpo.numeri)),
                                                         fatti=studio.genera_storyboard(bibbia, c, corpo.numeri)))


class Voce(BaseModel):
    personaggio: str
    voce: str


@app.get("/api/voci")
def voci():
    try:
        return {"voci": studio.motore().voci()}
    except Exception as e:
        raise HTTPException(502, f"Non riesco a leggere le voci: {e}")


@app.put("/api/progetti/{progetto}/voci")
def scegli_voce(progetto: str, corpo: Voce):
    """La voce di un personaggio. Le battute già fatte con la voce vecchia si rifanno con «Rifai l'audio»."""
    libero(progetto)
    bibbia, c = carica(progetto), cartella(progetto)
    bibbia.setdefault("voci", {})[corpo.personaggio] = corpo.voce
    studio.salva(bibbia, c)
    return dettaglio_progetto(progetto)


@app.post("/api/progetti/{progetto}/audio")
def rifai_audio(progetto: str, corpo: Scelta = Scelta()):
    """Rifà voci e suoni (costano pochissimo) e rimonta il film, senza rigirare le clip."""
    if not studio.audio_a_parte():
        raise HTTPException(400, "L'audio a parte è spento, oppure il motore video non sa fare voci e suoni.")
    bibbia, c = carica(progetto), cartella(progetto)

    def lavoro_audio(lavoro):
        lavoro.update(richiesti=len(studio.scelte(bibbia, corpo.numeri)), fatti=studio.genera_audio(bibbia, c, corpo.numeri))
        tutte = [c / f"clip_{i['numero']:02d}.mp4" for i in bibbia["prompt"]["inquadrature"]]
        studio.monta([f for f in tutte if f.exists()], c)

    return avvia_lavoro("audio", progetto, lavoro_audio)


@app.post("/api/progetti/{progetto}/genera")
def genera(progetto: str, corpo: Scelta = Scelta()):
    richiedi_motore(True)
    bibbia, c = carica(progetto), cartella(progetto)
    return avvia_lavoro("video", progetto, lambda lavoro: lavoro.update(richiesti=len(studio.scelte(bibbia, corpo.numeri)),
                                                         fatti=studio.genera_video(bibbia, c, corpo.numeri)))


@app.post("/api/progetti/{progetto}/stima")
def stima(progetto: str, corpo: Scelta = Scelta()):
    """Clip, secondi e crediti prima di girare; col motore giusto la stima è esatta e c'è anche il saldo."""
    return studio.stima_esatta(carica(progetto), corpo.numeri)


class FileCaricato(BaseModel):
    nome: str
    dati: str  # base64


@app.post("/api/progetti/{progetto}/carica/{tipo}/{numero}")
def carica_file(progetto: str, tipo: str, numero: int, corpo: FileCaricato):
    """Una tavola o una clip fatta altrove (sul sito di Higgsfield, in ChatGPT...) per un'inquadratura."""
    libero(progetto)
    c, bibbia = cartella(progetto), carica(progetto)
    numeri = [i["numero"] for i in bibbia.get("prompt", {}).get("inquadrature", [])]
    estensione = Path(corpo.nome).suffix.lower()
    ammesse = {"tavola": (".jpg", ".jpeg", ".png", ".webp"), "clip": (".mp4", ".mov", ".m4v", ".webm")}
    if tipo not in ammesse or numero not in numeri:
        raise HTTPException(404, "Inquadratura non trovata.")
    if estensione not in ammesse[tipo]:
        raise HTTPException(400, f"Per una {tipo} servono file {', '.join(ammesse[tipo])}.")
    file = c / (f"storyboard_{numero:02d}.jpg" if tipo == "tavola" else f"clip_{numero:02d}.mp4")
    file.write_bytes(base64.b64decode(corpo.dati.split(",", 1)[-1]))
    if tipo == "clip":
        # Con tutte le clip pronte il film si rimonta da solo.
        tutte = [c / f"clip_{n:02d}.mp4" for n in numeri]
        if all(f.exists() for f in tutte) and shutil.which("ffmpeg"):
            studio.monta(tutte, c)
    return dettaglio_progetto(progetto)


@app.get("/api/lavori/{lavoro_id}")
def stato_lavoro(lavoro_id: str):
    if lavoro_id not in lavori:
        raise HTTPException(404, "Lavoro non trovato.")
    return lavori[lavoro_id]


# --- Esportazioni e importazione ---------------------------------------------


def tempo_srt(secondi: float) -> str:
    ms = int(round(secondi * 1000))
    return f"{ms // 3_600_000:02d}:{ms // 60_000 % 60:02d}:{ms // 1000 % 60:02d},{ms % 1000:03d}"


def sottotitoli(bibbia: dict) -> str:
    """Una battuta per inquadratura, con i tempi presi dalle durate della regia."""
    blocchi, inizio = [], 0.0
    for i in bibbia["regia"]["inquadrature"]:
        durata = float(i.get("durata_secondi") or 0)
        if i.get("battuta"):
            blocchi.append(f"{len(blocchi) + 1}\n{tempo_srt(inizio + 0.3)} --> {tempo_srt(inizio + durata - 0.2)}\n{i['battuta']}\n")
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
def esporta(progetto: str, tipo: str):
    c, bibbia = cartella(progetto), carica(progetto)
    base = studio.nome_cartella(bibbia["brief"].get("titolo", progetto))
    allegato = lambda nome: {"Content-Disposition": f'attachment; filename="{nome}"'}

    if tipo == "film":
        if not (c / "film.mp4").exists():
            raise HTTPException(404, "Il film non è ancora stato montato.")
        return FileResponse(c / "film.mp4", filename=f"{base}.mp4")
    if tipo == "script":
        return FileResponse(c / "script.md", filename=f"{base}-script.md")
    if tipo == "prompt":
        return PlainTextResponse(elenco_prompt(bibbia), headers=allegato(f"{base}-prompt.txt"))
    if tipo == "srt":
        return PlainTextResponse(sottotitoli(bibbia), headers=allegato(f"{base}.srt"))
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


app.mount("/", StaticFiles(directory=QUI / "web", html=True), name="web")


if __name__ == "__main__":
    OUTPUT.mkdir(exist_ok=True)
    threading.Timer(1.0, lambda: webbrowser.open(f"http://localhost:{PORTA}")).start()
    uvicorn.run(app, host="127.0.0.1", port=PORTA, log_level="warning")
