"""Motori di generazione video e immagini.

Troupe non parla direttamente con Higgsfield: parla con un "motore". Oggi ce ne sono cinque:
- Higgsfield · API: chiave API e credito prepagato in dollari;
- Higgsfield · abbonamento: il programma ufficiale `higgsfield` collegato al tuo account, crediti del piano;
- Troupe: modelli gratuiti scaricati dalla pagina Modelli, girano sul tuo computer senza altri programmi;
- ComfyUI: modelli gratuiti che girano sul tuo computer, uno per ogni flusso in troupe/flussi;
- A mano: Troupe ti dà i prompt, tu generi dove vuoi e ricarichi le clip.
Per aggiungerne un altro (Runway, Luma, fal.ai...) basta scrivere una classe qui sotto e registrarla in MOTORI.

Ogni motore sa:
- se è pronto (`configurato`) e cosa mostrare all'utente (`stato`: collegamento, piano, crediti);
- quali modelli offre (`catalogo`), con durate e formati ammessi;
- quanto costerebbe una clip (`stima_crediti`, se il motore lo sa dire);
- generare una clip (`genera_video`) e un'immagine di storyboard (`genera_immagine`).
"""

import contextlib
import json
import os
import re
import shutil
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import fermate
import flussi
import modelli
import visivi

CACHE = Path(__file__).parent / "cache"
DURATA_CACHE = 24 * 3600  # il catalogo si rilegge una volta al giorno, o quando premi Aggiorna


def scarica_file(url: str, file: Path) -> None:
    urllib.request.urlretrieve(url, file)


def rapporto(formato: str) -> float:
    larghezza, altezza = (float(x) for x in formato.split(":"))
    return larghezza / altezza


def piu_vicino(valore, ammessi: list, distanza=lambda a, b: abs(a - b)):
    """Il valore ammesso più vicino a quello chiesto (durate, formati)."""
    return min(ammessi, key=lambda a: distanza(a, valore)) if ammessi else valore


def durate_ammesse(campo: dict) -> list[int]:
    """Le durate possibili: un elenco fisso (5, 10) oppure un intervallo (da 3 a 15 secondi)."""
    if campo.get("enum"):
        return sorted(int(float(v)) for v in campo["enum"] if str(v).replace(".", "", 1).isdigit())
    if "minimum" in campo and "maximum" in campo:
        return list(range(int(campo["minimum"]), int(campo["maximum"]) + 1))
    return []


def limiti_riferimenti(regole: list[dict]) -> dict:
    """Dalle regole del modello: quante foto di riferimento accetta e come convivono con la tavola di partenza.
    "condivisi": la tavola conta nel massimo; "esclusivi": o la tavola o le foto."""
    massimo, convivenza = None, "insieme"
    for regola in regole:
        cel = regola.get("cel", "")
        trovato = re.search(r"size\(params\.image_references\)[^<]*?<=\s*(\d+)", cel)
        if trovato and "video_references" not in cel.split("<=")[0]:
            massimo = int(trovato.group(1))
            if "start_image" in cel.split("<=")[0]:
                convivenza = "condivisi"
        if "start_image == null" in cel and "image_references" in cel and re.search(r"cannot be (combined|mixed)", regola.get("message", "")):
            convivenza = "esclusivi"
    return {"max_riferimenti": massimo, "con_partenza": convivenza}


def scegli_modo(modi: list[str], partenza: bool, riferimenti: bool) -> str | None:
    """Per i modelli con più modalità (Kling 4.0, Seedance 2.5): quella adatta a cosa gli passiamo."""
    preferenze = (["image-to-video", "i2v"] if partenza and not riferimenti else
                  ["reference-to-video", "omni_reference", "image-to-video"] if riferimenti or partenza else
                  ["text-to-video", "t2v"])
    return next((m for m in preferenze if m in modi), None)


class Motore:
    id = ""
    nome = ""
    descrizione = ""
    # (variabile d'ambiente, etichetta, aiuto)
    chiavi: list[tuple[str, str, str]] = []
    opzioni: list[tuple[str, str, str]] = []  # come le chiavi, ma non segrete (un indirizzo)
    accesso = "locale"  # come ci si arriva: "locale", "abbonamento" o "api"
    manuale = False  # True: le clip le genera l'utente e le ricarica in Troupe
    audio = False  # True: sa fare anche voci e suoni, per l'audio a parte

    def voci(self) -> list[dict]:
        return []

    def genera_voce(self, testo: str, voce: str, file: Path, log=print) -> bool:
        return False

    def genera_suono(self, prompt: str, durata: float, file: Path, log=print) -> bool:
        return False

    def configurato(self) -> bool:
        return all(os.getenv(variabile) for variabile, *_ in self.chiavi)

    def stato(self) -> dict:
        """Cosa mostrare in Impostazioni: collegato o no, con una frase e (se si sa) il saldo crediti."""
        pronto = self.configurato()
        return {"collegato": pronto, "testo": "Chiave presente" if pronto else "Manca la chiave", "saldo": None}

    def stima_crediti(self, id_modello: str, formato: str, durata: int) -> float | None:
        """Crediti di una clip, se il motore sa stimarli; altrimenti None (si usa la stima a mano)."""
        return None

    def catalogo(self, forza: bool = False) -> dict:
        """{"video": [...], "immagini": [...]}; ogni voce: id, nome, durate, formati, da_immagine."""
        raise NotImplementedError

    def modello(self, id_modello: str) -> dict | None:
        try:
            catalogo = self.catalogo()
        except Exception:
            return None
        return next((m for m in catalogo["video"] + catalogo["immagini"] if m["id"] == id_modello), None)

    def genera_video(self, id_modello: str, prompt: str, formato: str, durata: int, file: Path,
                     immagine: Path | None = None, log=print, riferimenti: list[Path] = (), fine: Path | None = None,
                     muto: bool = False, qualita: str = "", voce: Path | None = None) -> bool:
        """`immagine`: la tavola come primo fotogramma; `fine`: l'ultimo fotogramma (la tavola dopo);
        `riferimenti`: foto di personaggi e prodotto; `muto`: senza audio (lo facciamo a parte);
        `qualita`: std, pro o 4k, per i modelli che la offrono; `voce`: la battuta già registrata,
        per i modelli che muovono la bocca a tempo (labiale)."""
        raise NotImplementedError

    def genera_immagine(self, id_modello: str, prompt: str, formato: str, file: Path, log=print,
                        riferimenti: list[Path] = ()) -> bool:
        raise NotImplementedError


# ---------------------------------------------------------------------------
# Higgsfield
# ---------------------------------------------------------------------------


class Higgsfield(Motore):
    id = "higgsfield"
    accesso = "api"
    nome = "Higgsfield, API"
    descrizione = "Con la chiave API e il credito prepagato in dollari della console di Higgsfield."
    chiavi = [("HF_KEY", "Chiave Higgsfield", "Nel formato chiave:segreto, dalla sezione API di console.higgsfield.ai.")]
    DOCS = "https://docs.higgsfield.ai/docs/models/"

    def configurato(self) -> bool:
        return bool(os.getenv("HF_KEY") or (os.getenv("HF_API_KEY") and os.getenv("HF_API_SECRET")))

    # --- Catalogo ------------------------------------------------------------
    # Higgsfield non ha una chiamata "elenca modelli", ma la sua documentazione ufficiale è pubblicata
    # anche in un formato leggibile dai programmi: ogni modello ha una pagina con l'identificativo
    # e lo schema JSON dei parametri. Da lì ricaviamo il catalogo.

    @staticmethod
    def _leggi(url: str) -> str:
        richiesta = urllib.request.Request(url, headers={"User-Agent": "Troupe"})
        with urllib.request.urlopen(richiesta, timeout=20) as risposta:
            return risposta.read().decode("utf-8")

    def _famiglie(self, indice: str) -> list[str]:
        testo = self._leggi(self.DOCS + indice)
        return sorted(set(re.findall(r"\((https://docs\.higgsfield\.ai/docs/models/[a-z0-9.-]+\.md)\)", testo)))

    def _flussi(self, url_famiglia: str) -> list[tuple[str, str, str, str]]:
        testo = self._leggi(url_famiglia)
        famiglia = re.search(r"^# (.+?) API\s*$", testo, re.M)
        famiglia = famiglia.group(1) if famiglia else url_famiglia.rsplit("/", 1)[-1][:-3]
        righe = re.findall(r"\| \[([^\]]+)\]\((https://[^)]+\.md)\) \| `POST /([^`]+)` \|", testo)
        return [(famiglia, nome, url, id_flusso) for nome, url, id_flusso in righe]

    def _schema(self, url_flusso: str) -> dict:
        testo = self._leggi(url_flusso)
        blocco = re.search(r"> ```json[^\n]*\n(.*?)\n> ```", testo, re.S)
        if not blocco:
            return {}
        return json.loads("\n".join(riga[2:] if riga.startswith("> ") else riga.lstrip(">") for riga in blocco.group(1).splitlines()))

    def _costruisci(self) -> dict:
        flussi = []
        with ThreadPoolExecutor(8) as gruppo:
            for tipo, indice in (("video", "video-generation.md"), ("immagini", "image-generation.md")):
                for elenco in gruppo.map(self._flussi, self._famiglie(indice)):
                    flussi += [(tipo, *f) for f in elenco]
            schemi = list(gruppo.map(lambda f: self._schema(f[3]), flussi))

        tutti = {}
        for (tipo, famiglia, nome, _url, id_flusso), schema in zip(flussi, schemi):
            proprieta = schema.get("properties", {})
            richiesti = set(schema.get("required", []))
            tutti[id_flusso] = {
                "id": id_flusso, "tipo": tipo, "nome": f"{famiglia} · {nome}",
                "solo_testo": richiesti <= {"prompt"},
                "campo_immagine": next((c for c in sorted(richiesti) if "image" in c and "video" not in c), None),
                "durate": durate_ammesse(proprieta.get("duration", {})),
                "formati": proprieta.get("aspect_ratio", {}).get("enum") or [],
            }

        def voce(m):
            # Il gemello "da immagine" dello stesso modello: serve per partire dallo storyboard.
            gemello = tutti.get(m["id"].replace("text-to-video", "image-to-video"))
            da_immagine = gemello if gemello and gemello is not m and gemello["campo_immagine"] else None
            return {"id": m["id"], "nome": m["nome"], "durate": m["durate"], "formati": m["formati"],
                    "da_immagine": da_immagine["id"] if da_immagine else None,
                    "campo_immagine": da_immagine["campo_immagine"] if da_immagine else None}

        # In Troupe si parte sempre da un prompt: teniamo i modelli che funzionano col solo testo.
        scelti = lambda tipo: sorted((voce(m) for m in tutti.values() if m["tipo"] == tipo and m["solo_testo"]), key=lambda m: m["nome"])
        return {"video": scelti("video"), "immagini": scelti("immagini"), "aggiornato": time.time()}

    def catalogo(self, forza: bool = False) -> dict:
        file = CACHE / f"{self.id}.json"
        if not forza and file.exists() and time.time() - file.stat().st_mtime < DURATA_CACHE:
            return json.loads(file.read_text())
        catalogo = self._costruisci()
        if not catalogo["video"]:
            raise RuntimeError("la documentazione di Higgsfield non ha restituito modelli")
        CACHE.mkdir(exist_ok=True)
        file.write_text(json.dumps(catalogo, ensure_ascii=False, indent=1))
        return catalogo

    # --- Generazione ---------------------------------------------------------

    @staticmethod
    def _trova_url(risultato, estensioni: str, chiavi: tuple[str, ...]) -> str | None:
        """La forma della risposta cambia tra modelli: cerchiamo il primo URL del tipo giusto."""
        if isinstance(risultato, dict):
            for chiave in chiavi:
                if chiave in risultato:
                    trovato = Higgsfield._trova_url(risultato[chiave], estensioni, chiavi)
                    if trovato:
                        return trovato
            valori = risultato.values()
        elif isinstance(risultato, list):
            valori = risultato
        else:
            return risultato if isinstance(risultato, str) and re.search(rf"\.({estensioni})(\?|$)", risultato) else None
        for v in valori:
            trovato = Higgsfield._trova_url(v, estensioni, chiavi)
            if trovato:
                return trovato
        if isinstance(risultato, dict) and isinstance(risultato.get("url"), str):
            return risultato["url"]
        return None

    def _chiama(self, endpoint: str, argomenti: dict, file: Path, estensioni: str, chiavi: tuple[str, ...], log) -> bool:
        import higgsfield_client

        risultato = higgsfield_client.subscribe(
            endpoint, arguments=argomenti, on_queue_update=lambda stato: log(f"   … {type(stato).__name__}"))
        url = self._trova_url(risultato, estensioni, chiavi)
        if not url:
            risposta = file.with_name(f"risposta_{file.stem}.json")
            risposta.write_text(json.dumps(risultato, indent=2, default=str))
            log(f"   ⚠️  Non trovo l'URL nella risposta: salvata in {risposta.name}")
            return False
        scarica_file(url, file)
        return True

    @staticmethod
    def _adatta(info: dict | None, argomenti: dict, formato: str, durata: int | None, log) -> None:
        """Porta formato e durata ai valori che il modello accetta davvero."""
        if not info:
            argomenti["aspect_ratio"] = formato
            if durata:
                argomenti["duration"] = durata
            return
        if info["formati"]:
            scelto = piu_vicino(formato, info["formati"], lambda a, b: abs(rapporto(a) - rapporto(b)))
            if scelto != formato:
                log(f"   ℹ️  Il modello non fa il {formato}: uso il {scelto}")
            argomenti["aspect_ratio"] = scelto
        if durata and info["durate"]:
            argomenti["duration"] = piu_vicino(durata, info["durate"])

    def genera_video(self, id_modello, prompt, formato, durata, file, immagine=None, log=print, riferimenti=(), fine=None,
                     muto=False, qualita="", voce=None) -> bool:
        info = self.modello(id_modello)
        endpoint, argomenti = id_modello, {"prompt": prompt}
        if immagine and info and info["da_immagine"]:
            import higgsfield_client

            log("   🖼️  Parto dallo storyboard come primo fotogramma")
            endpoint = info["da_immagine"]
            argomenti[info["campo_immagine"]] = higgsfield_client.upload_file(str(immagine))
        self._adatta(info, argomenti, formato, durata, log)
        return self._chiama(endpoint, argomenti, file, "mp4|mov|webm", ("video", "videos"), log)

    def genera_immagine(self, id_modello, prompt, formato, file, log=print, riferimenti=()) -> bool:
        argomenti = {"prompt": prompt}
        self._adatta(self.modello(id_modello), argomenti, formato, None, log)
        return self._chiama(id_modello, argomenti, file, "jpe?g|png|webp", ("images", "image"), log)


# ---------------------------------------------------------------------------
# Higgsfield con l'abbonamento: il programma ufficiale `higgsfield` (npm i -g @higgsfield/cli)
# ---------------------------------------------------------------------------


class HiggsfieldAbbonamento(Motore):
    audio = True
    id = "higgsfield-abbonamento"
    accesso = "abbonamento"
    nome = "Higgsfield, abbonamento"
    descrizione = "Con il tuo account e i crediti del piano, tramite il programma ufficiale di Higgsfield."
    _stato_cache: tuple[float, dict] | None = None
    _costi: dict = {}

    @staticmethod
    def programma() -> str | None:
        return shutil.which("higgsfield")

    def _esegui(self, *argomenti: str, attesa: int = 120) -> dict | list:
        """Lancia `higgsfield ... --json` e restituisce il JSON; in caso di errore, il messaggio del programma."""
        uscita = subprocess.run([self.programma() or "higgsfield", *argomenti, "--json"],
                                capture_output=True, text=True, timeout=attesa)
        testo = uscita.stdout.strip()
        if uscita.returncode != 0 or not testo:
            messaggio = (uscita.stderr or uscita.stdout).strip().splitlines()
            raise RuntimeError(next((r.removeprefix("Error: ") for r in messaggio if r.startswith("Error")), " ".join(messaggio)[:300]))
        return json.loads(testo)

    def stato(self) -> dict:
        if not self.programma():
            return {"collegato": False, "saldo": None,
                    "testo": "Il programma di Higgsfield non è installato: npm install -g @higgsfield/cli"}
        if self._stato_cache and time.time() - self._stato_cache[0] < 60:
            return self._stato_cache[1]
        try:
            conto = self._esegui("account", "status", attesa=30)
            stato = {"collegato": True, "saldo": conto.get("credits"),
                     "testo": f"Collegato, piano {conto.get('subscription_plan_type') or '?'}"}
        except Exception as e:
            stato = {"collegato": False, "saldo": None, "testo": f"Non collegato: {e}"}
        HiggsfieldAbbonamento._stato_cache = (time.time(), stato)
        return stato

    def configurato(self) -> bool:
        return self.stato()["collegato"]

    def accedi(self) -> None:
        """Apre il browser sulla pagina di accesso di Higgsfield; il resto lo fa l'utente."""
        subprocess.Popen([self.programma() or "higgsfield", "auth", "login"],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        HiggsfieldAbbonamento._stato_cache = None

    # --- Catalogo: lo chiede direttamente al programma, con i parametri di ogni modello ---------

    def _costruisci(self) -> dict:
        elenchi = {tipo: self._esegui("model", "list", f"--{tipo}") for tipo in ("video", "image")}

        def dettagli(job):
            try:
                return self._esegui("model", "get", job, attesa=60)
            except Exception:
                return None

        catalogo = {"aggiornato": time.time()}
        with ThreadPoolExecutor(8) as gruppo:
            for tipo, chiave in (("video", "video"), ("image", "immagini")):
                voci = []
                for modello in gruppo.map(dettagli, [m["job_type"] for m in elenchi[tipo]]):
                    if not modello:
                        continue
                    parametri = {p["name"]: p for p in modello.get("params", [])}
                    richiesti = {n for n, p in parametri.items() if p.get("required")}
                    # In Troupe si parte da un prompt: niente upscaler, editor o modelli che vogliono per forza un file.
                    if "prompt" not in parametri or not richiesti <= {"prompt"}:
                        continue
                    # Chi non ha né formato né durata è uno strumento di modifica (Genjutsu, rimuovi sfondo...).
                    if "aspect_ratio" not in parametri and (tipo == "image" or "duration" not in parametri):
                        continue
                    voci.append({
                        "id": modello["job_type"], "nome": modello.get("display_name") or modello["job_type"],
                        "durate": durate_ammesse(parametri.get("duration", {})),
                        "formati": [f for f in parametri.get("aspect_ratio", {}).get("enum") or [] if re.match(r"^\d+:\d+$", f)],
                        "da_immagine": modello["job_type"] if "start_image" in parametri else None,
                        "campo_immagine": "start_image" if "start_image" in parametri else None,
                        "fine": "end_image" in parametri,  # sa anche finire su un'immagine data
                        # come si spegne il suono del modello, quando l'audio lo facciamo a parte
                        "suono": next((n for n in ("sound", "generate_audio") if n in parametri), None),
                        "riferimenti": "image_references" in parametri,
                        "voce": "audio_references" in parametri,  # sa muovere la bocca su un audio dato
                        "modi": parametri.get("mode", {}).get("enum") or [],
                        "qualita": parametri.get("quality", {}).get("enum") or [],  # GPT Image: low...max
                        **limiti_riferimenti(modello.get("rules", [])),
                    })
                catalogo[chiave] = sorted(voci, key=lambda m: m["nome"])
        return catalogo

    def catalogo(self, forza: bool = False) -> dict:
        file = CACHE / f"{self.id}.json"
        if not forza and file.exists() and time.time() - file.stat().st_mtime < DURATA_CACHE:
            return json.loads(file.read_text())
        if not self.programma():
            raise RuntimeError("il programma di Higgsfield non è installato")
        catalogo = self._costruisci()
        CACHE.mkdir(exist_ok=True)
        file.write_text(json.dumps(catalogo, ensure_ascii=False, indent=1))
        return catalogo

    # --- Generazione ---------------------------------------------------------------------

    def _parametri(self, info: dict | None, formato: str, durata: int | None, log) -> list[str]:
        argomenti = []
        if info and info["formati"]:
            scelto = piu_vicino(formato, info["formati"], lambda a, b: abs(rapporto(a) - rapporto(b)))
            if scelto != formato:
                log(f"   ℹ️  Il modello non fa il {formato}: uso il {scelto}")
            argomenti += ["--aspect_ratio", scelto]
        if durata:
            argomenti += ["--duration", str(piu_vicino(durata, info["durate"]) if info and info["durate"] else durata)]
        elif info and "high" in (info.get("qualita") or []):
            # le tavole di GPT Image partono in qualità bassa: in alta seguono la composizione e restano economiche
            argomenti += ["--quality", "high"]
        return argomenti

    def stima_crediti(self, id_modello, formato, durata) -> float | None:
        chiave = (id_modello, formato, durata)
        if chiave not in self._costi:
            try:
                argomenti = self._parametri(self.modello(id_modello), formato, durata, lambda _: None)
                self._costi[chiave] = self._esegui("generate", "cost", id_modello, "--prompt", "stima", *argomenti, attesa=30).get("credits")
            except Exception:
                return None
        return self._costi[chiave]

    # Stati finali senza risultato, con la spiegazione per l'utente.
    SPIEGAZIONI = {
        "ip_detected": "Higgsfield l'ha bloccata per possibile violazione di diritti d'autore (personaggi, marchi o volti famosi "
                       "nel prompt o nelle foto di riferimento). Togli quei riferimenti e riprova.",
        "nsfw": "Higgsfield l'ha bloccata come contenuto non adatto. Riformula il prompt.",
    }

    @staticmethod
    def _cerca(dato, chiave: str) -> list:
        """Tutti i valori di `chiave` in una risposta JSON annidata (lavori singoli o gruppi di lavori)."""
        if isinstance(dato, dict):
            trovati = [dato[chiave]] if dato.get(chiave) else []
            return trovati + [v for valore in dato.values() for v in HiggsfieldAbbonamento._cerca(valore, chiave)]
        if isinstance(dato, list):
            return [v for voce in dato for v in HiggsfieldAbbonamento._cerca(voce, chiave)]
        return []

    def _genera(self, id_modello: str, argomenti: list[str], file: Path, log, attesa_max: int) -> bool:
        # --wait: è il programma di Higgsfield ad aspettare la fine del lavoro e a darci l'indirizzo del risultato.
        log("   … in lavorazione su Higgsfield")
        try:
            risposta = self._esegui("generate", "create", id_modello, *argomenti, "--wait",
                                    "--wait-timeout", f"{attesa_max // 60}m", "--wait-interval", "5s", attesa=attesa_max + 60)
        except subprocess.TimeoutExpired:
            log("   ⚠️  Troppo tempo d'attesa: il lavoro continua su Higgsfield, lo trovi tra le tue generazioni")
            return False
        except RuntimeError as e:
            self._ultimo_errore = str(e)
            # con --wait un lavoro bloccato dai filtri finisce qui: il motivo è nel messaggio
            spiegazione = next((testo for stato, testo in self.SPIEGAZIONI.items() if stato in str(e).lower()), "")
            log(f"   ⚠️  Higgsfield ha rifiutato la richiesta: {e}. {spiegazione}".rstrip())
            return False
        finally:
            HiggsfieldAbbonamento._stato_cache = None  # i crediti sono cambiati
        indirizzi = [u for u in self._cerca(risposta, "result_url") if isinstance(u, str)]
        if indirizzi:
            scarica_file(indirizzi[0], file)
            return True
        stato = next((str(s).lower() for s in self._cerca(risposta, "status")), "sconosciuto")
        log(f"   ⚠️  Nessun risultato (stato «{stato}»). {self.SPIEGAZIONI.get(stato, '')}".rstrip())
        risposta_file = file.with_name(f"risposta_{file.stem}.json")
        risposta_file.write_text(json.dumps(risposta, indent=2, default=str))
        return False

    def genera_video(self, id_modello, prompt, formato, durata, file, immagine=None, log=print, riferimenti=(), fine=None,
                     muto=False, qualita="", voce=None) -> bool:
        info = self.modello(id_modello)
        argomenti = ["--prompt", prompt, *self._parametri(info, formato, durata, log)]
        partenza = immagine if immagine and (not info or info["da_immagine"]) else None
        foto = self._foto_ammesse(info, riferimenti, bool(partenza))
        if partenza:
            log("   🖼️  Parto dallo storyboard come primo fotogramma")
            argomenti += ["--start-image", str(partenza)]
            if fine and info and info.get("fine"):
                log("   🔗 Finisco sulla tavola dell'inquadratura dopo, così le clip si legano")
                argomenti += ["--end-image", str(fine)]
        if foto:
            log(f"   🧑 Passo {len(foto)} foto di riferimento dei personaggi")
            for f in foto:
                argomenti += ["--image-references", str(f)]
        if info and info.get("modi") and (modo := scegli_modo(info["modi"], bool(partenza), bool(foto))):
            argomenti += ["--mode", modo]
        elif info and qualita and qualita in info.get("modi", []) and qualita not in self._qualita_negate:
            argomenti += ["--mode", qualita]  # Kling: std, pro, 4k
        if voce and info and info.get("voce"):
            log("   👄 Passo la voce al modello, così la bocca si muove a tempo")
            argomenti += ["--audio-references", str(voce)]
        if muto and info and info.get("suono"):
            argomenti += [f"--{info['suono']}", "off" if info["suono"] == "sound" else "false"]
        self._ultimo_errore = ""
        if self._genera(id_modello, argomenti, file, log, attesa_max=20 * 60):
            return True
        # pro e 4k sono solo nei piani più alti: ripieghiamo sulla qualità base e non ci riproviamo
        if "--mode" in argomenti and "plan required" in self._ultimo_errore.lower():
            log(f"   ↩️  Riprovo senza scegliere la qualità: forse {qualita} non è nel tuo piano Higgsfield")
            indice = argomenti.index("--mode")
            if self._genera(id_modello, argomenti[:indice] + argomenti[indice + 2:], file, log, attesa_max=20 * 60):
                HiggsfieldAbbonamento._qualita_negate.add(qualita)
                return True
        if "plan required" in self._ultimo_errore.lower():
            log(f"   ℹ️  Il modello {info['nome'] if info else id_modello} non è nel tuo piano Higgsfield: scegline un altro nelle impostazioni")
        return False

    # --- Audio a parte: voci di ElevenLabs e suoni d'ambiente di Mirelo, dentro l'abbonamento ---
    MODELLO_VOCE = "elevenlabs_v4"
    MODELLO_SUONO = "mirelo_text_to_audio"
    _voci: list[dict] | None = None
    _qualita_negate: set[str] = set()
    _ultimo_errore = ""

    def voci(self) -> list[dict]:
        if HiggsfieldAbbonamento._voci is None:
            risposta = self._esegui("voices", "list", attesa=60)
            elenco = risposta if isinstance(risposta, list) else next((v for v in risposta.values() if isinstance(v, list)), [])
            HiggsfieldAbbonamento._voci = [{"id": v["id"], "nome": v["name"], "tipo": v.get("voice_type", "preset")}
                                           for v in elenco if v.get("status", "completed") == "completed"]
        return HiggsfieldAbbonamento._voci

    def genera_voce(self, testo, voce, file, log=print) -> bool:
        tipo = next((v["tipo"] for v in self.voci() if v["id"] == voce), "preset")
        dialogo = json.dumps([{"text": testo, "voice_type": tipo, "voice_id": voce}], ensure_ascii=False)
        return self._genera(self.MODELLO_VOCE, ["--dialogue", dialogo], file, log, attesa_max=3 * 60)

    def genera_suono(self, prompt, durata, file, log=print) -> bool:
        return self._genera(self.MODELLO_SUONO, ["--prompt", prompt, "--duration", str(round(durata, 1))], file, log, attesa_max=3 * 60)

    @staticmethod
    def _foto_ammesse(info: dict | None, riferimenti, con_partenza: bool) -> list:
        """Quante foto dei personaggi il modello accetta davvero, secondo le sue regole."""
        if not riferimenti or not info or not info.get("riferimenti"):
            return []
        if con_partenza and info.get("con_partenza") == "esclusivi":
            return []  # o la tavola o le foto: vince la tavola, che hai approvato
        massimo = info.get("max_riferimenti")
        if massimo is not None and con_partenza and info.get("con_partenza") == "condivisi":
            massimo -= 1
        return list(riferimenti)[:massimo] if massimo is not None else list(riferimenti)

    def genera_immagine(self, id_modello, prompt, formato, file, log=print, riferimenti=()) -> bool:
        info = self.modello(id_modello)
        argomenti = ["--prompt", prompt, *self._parametri(info, formato, None, log)]
        for foto in self._foto_ammesse(info, riferimenti, False):
            argomenti += ["--image-references", str(foto)]
        return self._genera(id_modello, argomenti, file, log, attesa_max=5 * 60)


# ---------------------------------------------------------------------------
# I modelli scaricati da Troupe: nessun altro programma da installare
# ---------------------------------------------------------------------------


class SulComputer(Motore):
    id = "troupe"
    nome = "Il tuo computer"
    descrizione = "I modelli gratuiti che scarichi dalla pagina Modelli. Niente crediti: il tempo dipende dal tuo computer."
    opzioni = [("TROUPE_LOCALE_RISOLUZIONE", "Risoluzione delle clip sul tuo computer",
                "Svelta gira a circa 480p, piena a 720p: più del doppio dei pixel, quindi molto più lenta. Senza una scelta decide Troupe in base alla memoria.")]
    AREE = {"svelta": 832 * 480, "piena": 1280 * 704}
    AREA_TAVOLA = 1024 * 1024

    def configurato(self) -> bool:
        return any(m["tipo"] in ("immagini", "video") for m in modelli.scaricati())

    def stato(self) -> dict:
        quanti = {t: len(modelli.scaricati(t)) for t in ("immagini", "video")}
        frase = " e ".join(f"{n} per {'le immagini' if t == 'immagini' else 'i video'}" for t, n in quanti.items() if n)
        return {"collegato": bool(frase), "saldo": None, "testo": f"Modelli scaricati: {frase}" if frase else "Ancora nessun modello per immagini o video"}

    def catalogo(self, forza: bool = False) -> dict:
        catalogo = {"video": [], "immagini": [], "aggiornato": time.time()}
        for m in modelli.scaricati():
            if m["tipo"] not in catalogo:
                continue
            fam = visivi.famiglia(m["famiglia"])
            catalogo[m["tipo"]].append({
                "id": m["id"], "nome": m["nome"], "durate": fam.get("durate", []), "formati": flussi.FORMATI,
                "da_immagine": m["id"] if fam.get("partenza") else None, "campo_immagine": fam.get("partenza"), "fine": bool(fam.get("fine")),
                "riferimenti": bool(fam.get("riferimenti")), "max_riferimenti": fam.get("riferimenti", 0), "con_partenza": "insieme"})
        return catalogo

    def _area(self) -> int:
        scelta = os.getenv("TROUPE_LOCALE_RISOLUZIONE") or ("piena" if modelli.memoria() > 40 * 10**9 else "svelta")
        return self.AREE.get(scelta, self.AREE["svelta"])

    @staticmethod
    def _genera(id_modello: str, uscita: Path, log, **richiesta) -> bool:
        log("   … in lavorazione sul tuo computer")
        try:
            modelli.genera(id_modello, uscita, log, **richiesta)
            return True
        except RuntimeError as e:
            log(f"   ⚠️  {str(e)[:1].upper()}{str(e)[1:]}")
            return False

    def genera_immagine(self, id_modello, prompt, formato, file, log=print, riferimenti=()) -> bool:
        provvisorio = file.with_name(f"{file.stem}_grezza{file.suffix}")  # quella di prima resta finché la nuova non è pronta
        fatta = self._genera(id_modello, provvisorio, log, prompt=prompt, dimensioni=visivi.misure(formato, self.AREA_TAVOLA),
                             riferimenti=[str(r) for r in riferimenti])
        if fatta:
            provvisorio.replace(file)
        provvisorio.unlink(missing_ok=True)
        return fatta

    def genera_video(self, id_modello, prompt, formato, durata, file, immagine=None, log=print, riferimenti=(), fine=None,
                     muto=False, qualita="", voce=None) -> bool:
        if not shutil.which("ffmpeg"):
            log("   ⚠️  Per girare sul tuo computer serve ffmpeg: installalo e riprova")
            return False
        info = modelli.trova(id_modello)
        fam = visivi.famiglia(info["famiglia"]) if info and info["famiglia"] else None
        if not fam:
            log("   ⚠️  Il modello scelto non è più sul computer: scaricane uno dalla pagina Modelli")
            return False
        if fam["partenza"] == "serve" and not immagine:
            log("   ⚠️  Questo modello parte sempre da un'immagine: fai prima la tavola e tieni acceso «Parti dallo storyboard»")
            return False
        if immagine:
            log("   🖼️  Parto dallo storyboard come primo fotogramma")
        secondi = piu_vicino(durata, fam["durate"])
        if secondi != durata:
            log(f"   ⏱️  Questo modello arriva a {fam['durate'][-1]} secondi: la clip ne dura {secondi} invece di {durata}")
        grezzo = file.with_name(f"{file.stem}_grezzo.avi")
        try:
            if not self._genera(id_modello, grezzo, log, prompt=prompt, dimensioni=visivi.misure(formato, self._area(), fam["multiplo"]), secondi=secondi,
                                partenza=str(immagine or ""), fine=str(fine or "")):
                return False
            pronto = file.with_name(f"{file.stem}_grezzo.mp4")
            subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(grezzo), *(["-c:a", "aac"] if fam.get("audio") and not muto else ["-an"]), "-c:v", "libx264", "-crf", "16", "-pix_fmt", "yuv420p", str(pronto)],
                           check=True, capture_output=True)
            pronto.replace(file)
            return True
        except subprocess.CalledProcessError as e:
            log(f"   ⚠️  Non riesco a salvare il video: {e.stderr.decode(errors='replace')[-200:]}")
            return False
        finally:
            for f in (grezzo, file.with_name(f"{file.stem}_grezzo.mp4")):
                f.unlink(missing_ok=True)


# ---------------------------------------------------------------------------
# ComfyUI: i modelli gratuiti che girano sul computer dell'utente (Windows, Linux, Mac) o su uno della sua rete
# ---------------------------------------------------------------------------


class ComfyUI(Motore):
    id = "comfyui"
    nome = "ComfyUI sul tuo computer"
    descrizione = ("Modelli gratuiti che girano sul tuo computer, senza crediti. Ogni modello è un flusso di ComfyUI: "
                   "provalo lì, esportalo con «File → Export (API)» e aggiungilo qui sotto.")
    opzioni = [("TROUPE_COMFYUI_URL", "Indirizzo di ComfyUI", "Vuoto = http://127.0.0.1:8188. L'app desktop di ComfyUI usa di solito la porta 8000.")]
    PAUSA = 2.0
    _stato_cache: tuple[float, str, dict] | None = None

    @staticmethod
    def indirizzo() -> str:
        return (os.getenv("TROUPE_COMFYUI_URL") or "http://127.0.0.1:8188").strip().rstrip("/")

    def _chiama(self, percorso: str, dati: bytes | None = None, tipo: str = "application/json", attesa: float = 30) -> bytes:
        richiesta = urllib.request.Request(self.indirizzo() + percorso, dati, {"Content-Type": tipo} if dati else {})
        with urllib.request.urlopen(richiesta, timeout=attesa) as risposta:
            return risposta.read()

    def configurato(self) -> bool:
        return self.stato()["collegato"]

    def stato(self) -> dict:
        # la pagina lo chiede spesso: teniamo la risposta qualche secondo
        cache = ComfyUI._stato_cache
        if cache and time.time() - cache[0] < 5 and cache[1] == self.indirizzo():
            return cache[2]
        try:
            sistema = json.loads(self._chiama("/system_stats", attesa=2))
            scheda = next((d.get("name", "") for d in sistema.get("devices", [])), "")
            esito = {"collegato": True, "saldo": None, "testo": "ComfyUI è aperto" + (f" ({scheda})" if scheda else "")}
        except (OSError, ValueError):
            esito = {"collegato": False, "saldo": None, "testo": f"ComfyUI non risponde su {self.indirizzo()}: aprilo e riprova"}
        ComfyUI._stato_cache = (time.time(), self.indirizzo(), esito)
        return esito

    def catalogo(self, forza: bool = False) -> dict:
        catalogo = {"video": [], "immagini": [], "aggiornato": time.time(), "scartati": []}
        for voce in flussi.elenco():
            punti = voce["punti"]
            if not punti:
                catalogo["scartati"].append({"nome": voce["nome"], "errore": voce["errore"]})
                continue
            catalogo[punti["tipo"]].append({
                "id": voce["nome"], "nome": voce["nome"], "durate": flussi.durate(punti),
                "formati": flussi.FORMATI if punti["misure"] else [],
                "da_immagine": voce["nome"] if punti["partenza"] else None, "campo_immagine": punti["partenza"],
                "fine": bool(punti["fine"]), "riferimenti": bool(punti["riferimenti"]),
                "max_riferimenti": len(punti["riferimenti"]), "con_partenza": "insieme",
            })
        return catalogo

    def _carica(self, immagine: Path) -> str:
        """Manda un'immagine a ComfyUI e restituisce il nome con cui il flusso la ritrova."""
        confine = uuid.uuid4().hex
        # un nome nuovo ogni volta: storyboard_01.jpg di due film diversi non devono confondersi
        nome = f"troupe-{confine[:12]}{immagine.suffix}"
        corpo = (f'--{confine}\r\nContent-Disposition: form-data; name="image"; filename="{nome}"\r\n'
                 "Content-Type: application/octet-stream\r\n\r\n").encode() + immagine.read_bytes() + f"\r\n--{confine}--\r\n".encode()
        risposta = json.loads(self._chiama("/upload/image", corpo, f"multipart/form-data; boundary={confine}", attesa=60))
        return "/".join(p for p in (risposta.get("subfolder"), risposta["name"]) if p)

    @staticmethod
    def _spiega(errore: urllib.error.HTTPError) -> str:
        """ComfyUI dice nodo per nodo cosa non va: di solito manca il file di un modello o un nodo aggiuntivo."""
        testo = errore.read().decode(errors="replace")
        try:
            risposta = json.loads(testo)
            motivi = [f"{n.get('class_type', '')}: {e.get('message', '')} {e.get('details', '')}".strip()
                      for n in (risposta.get("node_errors") or {}).values() for e in n.get("errors", [])]
            generale = risposta.get("error") or ""
            return "; ".join(motivi) or (generale.get("message", "") if isinstance(generale, dict) else str(generale)) or testo[:300]
        except (ValueError, AttributeError):
            return testo[:300]

    def _genera(self, flusso: dict, file: Path, log) -> bool:
        lavoro = json.loads(self._chiama("/prompt", json.dumps({"prompt": flusso, "client_id": uuid.uuid4().hex}).encode()))["prompt_id"]
        log("   … in lavorazione su ComfyUI, sul tuo computer")
        assente = 0
        while True:  # nessun limite di tempo: dura quanto serve, e «Ferma» lo interrompe
            time.sleep(self.PAUSA)
            if fermate.richiesta():
                self._ritira(lavoro)
                raise fermate.Interrotto
            try:
                esito = json.loads(self._chiama(f"/history/{lavoro}")).get(lavoro)
                coda = {} if esito else json.loads(self._chiama("/queue"))
            except OSError:
                assente += 1  # sotto sforzo può non rispondere per un po'
                if assente >= 30:
                    log("   ⚠️  ComfyUI non risponde più: forse si è chiuso perché la memoria non bastava")
                    return False
                continue
            if not esito:
                in_coda = any(voce[1] == lavoro for elenco in coda.values() for voce in elenco)
                assente = 0 if in_coda else assente + 1
                if assente >= 5:
                    log("   ⚠️  ComfyUI ha perso il lavoro: è stato annullato o riavviato")
                    return False
                continue
            stato = esito.get("status") or {}
            if stato.get("status_str") == "error":
                motivo = next((m[1].get("exception_message", "") for m in stato.get("messages", []) if m[0] == "execution_error"), "")
                log(f"   ⚠️  ComfyUI si è fermato: {motivo.strip() or 'lavoro interrotto'}")
                return False
            return self._scarica(esito.get("outputs") or {}, file, log)

    def _ritira(self, lavoro: str) -> None:
        """Toglie il lavoro dalla coda; se è già partito lo ferma, senza toccare quelli degli altri."""
        with contextlib.suppress(OSError, ValueError, RuntimeError):
            in_corso = any(voce[1] == lavoro for voce in json.loads(self._chiama("/queue")).get("queue_running", []))
            indirizzo, corpo = ("/interrupt", {"prompt_id": lavoro}) if in_corso else ("/queue", {"delete": [lavoro]})
            self._chiama(indirizzo, json.dumps(corpo).encode())

    def _scarica(self, uscite: dict, file: Path, log) -> bool:
        trovati = [f for nodo in uscite.values() for valore in nodo.values() if isinstance(valore, list)
                   for f in valore if isinstance(f, dict) and f.get("filename")]
        video = file.suffix == ".mp4"
        adatti = [f for f in trovati if (Path(f["filename"]).suffix.lower() in (".mp4", ".webm", ".mov", ".mkv", ".webp", ".gif")) == video]
        if not adatti:
            log("   ⚠️  Il flusso ha finito senza salvare " + ("un video" if video else "un'immagine"))
            return False
        scelto = next((f for f in adatti if f.get("type") == "output"), adatti[0])  # prima i salvati, poi le anteprime
        indirizzo = "/view?" + urllib.parse.urlencode({k: scelto.get(k, "") for k in ("filename", "subfolder", "type")})
        dati = self._chiama(indirizzo, attesa=300)
        estensione = Path(scelto["filename"]).suffix.lower()
        if not video or estensione == ".mp4":
            file.write_bytes(dati)
            return True
        grezzo = file.with_name(f"{file.stem}_grezzo{estensione}")
        grezzo.write_bytes(dati)
        try:
            subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(grezzo), "-c:v", "libx264", "-pix_fmt", "yuv420p", str(file)],
                           check=True, capture_output=True)
        except (OSError, subprocess.CalledProcessError):
            log(f"   ⚠️  Non riesco a convertire il video {estensione} in mp4: nel flusso usa un nodo che salva mp4, e controlla ffmpeg")
            return False
        grezzo.unlink()
        return True

    def _gira(self, id_modello: str, file: Path, log, prompt: str, formato: str, durata: int | None = None,
              partenza: Path | None = None, fine: Path | None = None, riferimenti=()) -> bool:
        try:
            flusso = flussi.leggi(id_modello)
            punti = flussi.analizza(flusso)
            if punti["partenza"] and not partenza:
                log("   ⚠️  Questo flusso parte da un'immagine: fai prima la tavola e tieni acceso «Parti dallo storyboard»")
                return False
            if punti["riferimenti"] and not riferimenti:
                log("   ⚠️  Questo flusso vuole un'immagine di riferimento e qui non ce n'è: per la prima tavola usane uno che parte solo dal testo")
                return False
            carica = lambda f: self._carica(f) if f else None
            pronto = flussi.prepara(flusso, prompt, formato, durata, carica(partenza if punti["partenza"] else None),
                                    carica(fine if punti["fine"] else None),
                                    [self._carica(f) for f in list(riferimenti)[:len(punti["riferimenti"])]])
            return self._genera(pronto, file, log)
        except FileNotFoundError:
            log(f"   ⚠️  Il flusso «{id_modello}» non c'è più: scegline un altro in Modelli")
        except urllib.error.HTTPError as e:
            log(f"   ⚠️  ComfyUI ha rifiutato il flusso: {self._spiega(e)}")
        except OSError as e:
            log(f"   ⚠️  ComfyUI non risponde su {self.indirizzo()}: {getattr(e, 'reason', e)}")
        except ValueError as e:
            log(f"   ⚠️  Flusso «{id_modello}»: {e}")
        return False

    def genera_video(self, id_modello, prompt, formato, durata, file, immagine=None, log=print, riferimenti=(), fine=None,
                     muto=False, qualita="", voce=None) -> bool:
        if immagine and (self.modello(id_modello) or {}).get("da_immagine"):
            log("   🖼️  Parto dallo storyboard come primo fotogramma")
        return self._gira(id_modello, file, log, prompt, formato, durata, immagine, fine, riferimenti)

    def genera_immagine(self, id_modello, prompt, formato, file, log=print, riferimenti=()) -> bool:
        return self._gira(id_modello, file, log, prompt, formato, riferimenti=riferimenti)


# ---------------------------------------------------------------------------
# A mano: per generare sul sito (dove valgono anche le generazioni illimitate del piano) o in ChatGPT
# ---------------------------------------------------------------------------


class Manuale(Motore):
    id = "manuale"
    nome = "A mano"
    descrizione = "Troupe ti dà il prompt di ogni inquadratura; tu generi dove vuoi e ricarichi tavole e clip."
    manuale = True

    def configurato(self) -> bool:
        return True

    def stato(self) -> dict:
        return {"collegato": True, "saldo": None, "testo": "Copi i prompt e ricarichi tu tavole e clip"}

    def catalogo(self, forza: bool = False) -> dict:
        voce = {"id": "a-mano", "nome": "Lo scelgo io dove genero", "durate": [], "formati": [],
                "da_immagine": None, "campo_immagine": None, "riferimenti": False}
        return {"video": [voce], "immagini": [voce], "aggiornato": time.time()}

    def genera_video(self, *args, log=print, **kwargs) -> bool:
        log("   ✋ Modalità a mano: copia il prompt, genera la clip e ricaricala nell'inquadratura")
        return False

    def genera_immagine(self, *args, log=print, **kwargs) -> bool:
        log("   ✋ Modalità a mano: copia il prompt, genera la tavola e ricaricala nell'inquadratura")
        return False


MOTORI: dict[str, Motore] = {m.id: m for m in (HiggsfieldAbbonamento(), Higgsfield(), SulComputer(), ComfyUI(), Manuale())}


def motore_predefinito() -> str:
    """Senza una scelta in Impostazioni: la chiave API se c'è, poi l'abbonamento, altrimenti a mano."""
    if MOTORI["higgsfield"].configurato():
        return "higgsfield"
    if HiggsfieldAbbonamento.programma():
        return "higgsfield-abbonamento"
    return "manuale"
