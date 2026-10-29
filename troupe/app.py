"""Interfaccia web di Troupe.

Uso:
    python app.py          # apre http://localhost:8765 nel browser
"""

import json
import threading
import traceback
import uuid
import webbrowser
from pathlib import Path

import uvicorn
from fastapi import FastAPI, HTTPException
from fastapi.responses import FileResponse
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel

import studio

QUI = Path(__file__).parent
OUTPUT = QUI / "output"
PORTA = 8765

app = FastAPI(title="Troupe")

# ---------------------------------------------------------------------------
# Lavori in background: gli agenti e Higgsfield impiegano minuti, la pagina chiede a che punto sono.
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


def cartella_libera(titolo: str) -> Path:
    base = studio.nome_cartella(titolo)
    nome, n = base, 2
    while (OUTPUT / nome).exists():
        nome, n = f"{base}-{n}", n + 1
    return OUTPUT / nome


# ---------------------------------------------------------------------------
# API
# ---------------------------------------------------------------------------


class Idea(BaseModel):
    idea: str


class NuovoProgetto(BaseModel):
    idea: str
    risposte: list[tuple[str, str]] = []


class Modifica(BaseModel):
    agente: int
    nota: str


class Prompt(BaseModel):
    prompt: str


@app.get("/api/stato")
def stato():
    agenti = [{"nome": "Produttore"}] + [{"nome": a["nome"]} for a in studio.AGENTI]
    return {**studio.configurazione(), "agenti": agenti}


@app.get("/api/progetti")
def elenco_progetti():
    progetti = []
    for bibbia_file in sorted(OUTPUT.glob("*/bibbia.json"), key=lambda p: p.stat().st_mtime, reverse=True):
        brief = json.loads(bibbia_file.read_text()).get("brief", {})
        progetti.append({"id": bibbia_file.parent.name, "titolo": brief.get("titolo", bibbia_file.parent.name),
                         "logline": brief.get("logline", ""), "film": (bibbia_file.parent / "film.mp4").exists(),
                         "in_lavorazione": bibbia_file.parent.name in occupati})
    return progetti


@app.get("/api/progetti/{progetto}")
def dettaglio_progetto(progetto: str):
    c = cartella(progetto)
    qc = c / "controllo_qualita.json"
    return {
        "id": progetto,
        "bibbia": carica(progetto),
        "file": sorted(f.name for f in c.iterdir() if f.suffix in (".mp4", ".jpg", ".md")),
        "controllo_qualita": json.loads(qc.read_text()) if qc.exists() else [],
        "budget": studio.stima_budget(carica(progetto)),
        "lavoro": occupati.get(progetto),
    }


@app.post("/api/domande")
def domande(corpo: Idea):
    if not corpo.idea.strip():
        raise HTTPException(400, "Scrivi prima la tua idea.")
    return {"domande": studio.domande_produttore(corpo.idea)}


@app.post("/api/progetti")
def crea_progetto(corpo: NuovoProgetto):
    def lavoro_troupe(lavoro):
        lavoro["agente"] = 0
        studio.log("🎩 Il produttore scrive il brief...")
        bibbia = {"idea": corpo.idea, "brief": studio.brief_produttore(corpo.idea, corpo.risposte)}
        c = cartella_libera(bibbia["brief"].get("titolo", "progetto"))
        lavoro["progetto"] = c.name
        with blocco:
            occupati[c.name] = lavoro["id"]
        studio.lavora_troupe(bibbia, on_agente=lambda n: lavoro.update(agente=n + 1))
        studio.salva(bibbia, c)

    return avvia_lavoro("troupe", None, lavoro_troupe)


@app.post("/api/progetti/{progetto}/modifica")
def modifica(progetto: str, corpo: Modifica):
    if not 0 <= corpo.agente < len(studio.AGENTI) or not corpo.nota.strip():
        raise HTTPException(400, "Scegli un agente e scrivi cosa cambiare.")
    bibbia, c = carica(progetto), cartella(progetto)

    def lavoro_modifica(lavoro):
        studio.lavora_troupe(bibbia, corpo.agente, corpo.nota, on_agente=lambda n: lavoro.update(agente=n + 1))
        studio.salva(bibbia, c)

    return avvia_lavoro("troupe", progetto, lavoro_modifica)


@app.put("/api/progetti/{progetto}/prompt/{numero}")
def modifica_prompt(progetto: str, numero: int, corpo: Prompt):
    """Ritocco a mano di un singolo prompt, senza scomodare la troupe."""
    if progetto in occupati:
        raise HTTPException(409, "La troupe sta lavorando su questo progetto: riprova tra poco.")
    bibbia = carica(progetto)
    for i in bibbia["prompt"]["inquadrature"]:
        if i["numero"] == numero:
            i["prompt"] = corpo.prompt
            studio.salva(bibbia, cartella(progetto))
            return i
    raise HTTPException(404, "Inquadratura non trovata.")


def richiedi_higgsfield(serve_modello_video: bool):
    if not studio.higgsfield_configurato():
        raise HTTPException(400, "Higgsfield non è configurato: aggiungi HF_KEY nel file .env e riavvia.")
    if serve_modello_video and not studio.HF_MODELLO_VIDEO:
        raise HTTPException(400, "Manca HIGGSFIELD_VIDEO_MODEL nel file .env: copia lì il modello video scelto e riavvia.")


@app.post("/api/progetti/{progetto}/storyboard")
def storyboard(progetto: str):
    richiedi_higgsfield(False)
    bibbia, c = carica(progetto), cartella(progetto)
    return avvia_lavoro("storyboard", progetto, lambda _: studio.genera_storyboard(bibbia, c))


@app.post("/api/progetti/{progetto}/genera")
def genera(progetto: str):
    richiedi_higgsfield(True)
    bibbia, c = carica(progetto), cartella(progetto)
    return avvia_lavoro("video", progetto, lambda _: studio.genera_video(bibbia, c))


@app.get("/api/lavori/{lavoro_id}")
def stato_lavoro(lavoro_id: str):
    if lavoro_id not in lavori:
        raise HTTPException(404, "Lavoro non trovato.")
    return lavori[lavoro_id]


@app.get("/media/{progetto}/{nome}")
def media(progetto: str, nome: str):
    file = cartella(progetto) / Path(nome).name
    if not file.exists():
        raise HTTPException(404)
    return FileResponse(file)


app.mount("/", StaticFiles(directory=QUI / "web", html=True), name="web")


if __name__ == "__main__":
    OUTPUT.mkdir(exist_ok=True)
    threading.Timer(1.0, lambda: webbrowser.open(f"http://localhost:{PORTA}")).start()
    uvicorn.run(app, host="127.0.0.1", port=PORTA, log_level="warning")
