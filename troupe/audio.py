"""Voci, suoni e musica: chi li fa, qualunque sia il motore che gira le clip.

Ogni ruolo («voci», «suoni», «musica») ha il suo servizio e il suo modello, scelti nella pagina Modelli.
Chi non ha mai scelto e gira con l'abbonamento Higgsfield tiene le voci e i suoni di Higgsfield, come prima.
"""

import base64
import hashlib
import json
import os
import shutil
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

import fornitori
import modelli
import sonori
from motori import MOTORI, motore_predefinito

RUOLI = sonori.RUOLI
MESTIERE = {"voci": "le voci", "suoni": "i suoni d'ambiente", "musica": "la musica"}
LINGUE = {"it": "italiano", "en": "inglese", "es": "spagnolo", "fr": "francese", "de": "tedesco", "pt": "portoghese", "ja": "giapponese",
          "zh": "cinese", "ko": "coreano", "ru": "russo", "pl": "polacco", "nl": "olandese", "ar": "arabo", "hi": "hindi", "tr": "turco"}


def codice_lingua(nome: str) -> str:
    """«Italiano» → «it». Una lingua che non conosciamo resta vuota: il modello la capisce dal testo."""
    nome = nome.strip().lower()
    return nome if nome in LINGUE else next((c for c, n in LINGUE.items() if n in nome), "")


# ---------------------------------------------------------------------------
# I servizi
# ---------------------------------------------------------------------------


def _manda(url: str, corpo: dict | None, attesa: float = 180, **intestazioni) -> bytes:
    dati = json.dumps(corpo).encode() if corpo is not None else None
    richiesta = urllib.request.Request(url, dati, {"Content-Type": "application/json", **intestazioni})
    try:
        with urllib.request.urlopen(richiesta, timeout=attesa) as r:
            return r.read()
    except urllib.error.HTTPError as e:
        testo = e.read().decode(errors="replace")
        try:
            dettaglio = json.loads(testo)
            dettaglio = dettaglio.get("detail") or dettaglio.get("error") or dettaglio
            testo = (dettaglio.get("message") or testo) if isinstance(dettaglio, dict) else str(dettaglio)
        except (ValueError, AttributeError):
            pass
        if "quota" in testo.lower() or e.code == 402:
            testo = f"il credito non basta: {testo}"
        elif e.code in (401, 429):
            errore = RuntimeError(testo)
            errore.status_code = e.code
            testo = fornitori.errore_chiaro(errore)
        raise RuntimeError(testo[:300] or f"il servizio ha risposto {e.code}") from e
    except OSError as e:
        raise RuntimeError(f"non riesco a collegarmi a {urllib.parse.urlparse(url).netloc}: controlla la connessione") from e


def in_mp3(origine: Path, uscita: Path) -> None:
    """Qualunque formato arrivi, nel film c'è sempre un mp3. Quello di prima resta finché il nuovo non è pronto."""
    if not shutil.which("ffmpeg"):
        raise RuntimeError("per l'audio serve ffmpeg: installalo e riprova")
    provvisorio = uscita.with_name(f"{uscita.stem}_nuovo.mp3")
    try:
        esito = subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(origine), "-vn", "-ar", "48000", "-b:a", "192k", str(provvisorio)], capture_output=True, text=True)
        if esito.returncode or not provvisorio.exists():
            raise RuntimeError("questo file audio non si legge")
        provvisorio.replace(uscita)
    finally:
        provvisorio.unlink(missing_ok=True)


class Servizio:
    """`voce`, `suono` e `musica` scrivono il file o lanciano RuntimeError con una frase per l'utente."""
    id = nome = accesso = guida = testo = ""
    chiave: tuple | None = None  # (variabile, etichetta)
    modelli: dict[str, list[dict]] = {}

    def elenco(self, ruolo: str) -> list[dict]:
        return self.modelli.get(ruolo, [])

    def pronto(self, modello: str) -> bool:
        return bool(self.chiave and os.getenv(self.chiave[0]))

    def voci(self, modello: str) -> list[dict]:
        return []

    def parla(self, modello: str, lingua: str) -> bool:
        return True


class ElevenLabs(Servizio):
    id, nome, accesso = "elevenlabs", "ElevenLabs", "api"
    base = "https://api.elevenlabs.io"
    guida = "https://elevenlabs.io/app/settings/api-keys"
    chiave = ("ELEVENLABS_API_KEY", "Chiave ElevenLabs")
    modelli = {"voci": [{"id": "eleven_multilingual_v2", "nome": "Multilingual v2", "nota": "la più stabile, 29 lingue"},
                        {"id": "eleven_v3", "nome": "Eleven v3", "nota": "la più espressiva"}],
               "suoni": [{"id": "eleven_text_to_sound_v2", "nome": "Sound Effects v2", "nota": "fino a 30 secondi"}],
               "musica": [{"id": "music_v1", "nome": "Eleven Music", "nota": "fino a dieci minuti, serve un piano a pagamento"}]}
    _voci: tuple = ("", 0.0, [])

    def _chiedi(self, percorso: str, corpo: dict | None = None, attesa: float = 180) -> bytes:
        return _manda(self.base + percorso, corpo, attesa, **{"xi-api-key": os.getenv(self.chiave[0], "")})

    def voci(self, modello: str) -> list[dict]:
        chiave, quando, elenco = self._voci
        if chiave != os.getenv(self.chiave[0]) or time.time() - quando > 300:
            elenco = []
            for v in json.loads(self._chiedi("/v1/voices", attesa=30)).get("voices", []):
                tratti = [str(t) for k in ("gender", "age", "accent") if (t := (v.get("labels") or {}).get(k))]
                elenco.append({"id": v["voice_id"], "nome": ", ".join([v["name"], *tratti]), "anteprima": v.get("preview_url") or ""})
            ElevenLabs._voci = (os.getenv(self.chiave[0]), time.time(), elenco)
        return elenco

    def voce(self, modello, testo, voce, lingua, uscita, log):
        uscita.write_bytes(self._chiedi(f"/v1/text-to-speech/{urllib.parse.quote(voce)}", {"text": testo, "model_id": modello}))

    def suono(self, modello, testo, durata, uscita, log):
        uscita.write_bytes(self._chiedi("/v1/sound-generation", {"text": testo, "model_id": modello, "duration_seconds": round(min(max(durata, 0.5), 30), 1)}))

    def musica(self, modello, testo, durata, uscita, log):
        uscita.write_bytes(self._chiedi("/v1/music", {"prompt": testo[:4000], "model_id": modello, "force_instrumental": True,
                                                       "music_length_ms": int(min(max(durata, 3), 600) * 1000)}, attesa=600))


class Gemini(Servizio):
    id, nome, accesso = "gemini", "Gemini", "api"
    base = "https://generativelanguage.googleapis.com"
    guida = "https://aistudio.google.com/apikey"
    chiave = ("GEMINI_API_KEY", "Chiave Gemini")
    modelli = {"voci": [{"id": "gemini-3.8-flash-tts", "nome": "Gemini 3.8 Flash TTS", "nota": "la più curata"},
                        {"id": "gemini-3.8-flash-lite-tts", "nome": "Gemini 3.8 Flash Lite TTS", "nota": "la più economica"}]}
    DONNE = {"Zephyr": "brillante", "Kore": "decisa", "Leda": "giovane", "Aoede": "leggera", "Callirrhoe": "rilassata", "Autonoe": "brillante", "Despina": "morbida",
             "Erinome": "limpida", "Laomedeia": "allegra", "Achernar": "delicata", "Gacrux": "matura", "Pulcherrima": "diretta", "Vindemiatrix": "gentile", "Sulafat": "calda"}
    UOMINI = {"Puck": "allegra", "Charon": "da documentario", "Fenrir": "eccitata", "Orus": "decisa", "Enceladus": "sussurrata", "Iapetus": "limpida", "Umbriel": "rilassata",
              "Algieba": "morbida", "Algenib": "roca", "Rasalgethi": "da documentario", "Alnilam": "decisa", "Schedar": "regolare", "Achird": "amichevole",
              "Zubenelgenubi": "informale", "Sadachbia": "vivace", "Sadaltager": "colta"}

    def voci(self, modello: str) -> list[dict]:
        return [{"id": n, "nome": f"{n}, {genere}, {tono}", "anteprima": "da fare"} for genere, gruppo in (("femminile", self.DONNE), ("maschile", self.UOMINI)) for n, tono in gruppo.items()]

    def voce(self, modello, testo, voce, lingua, uscita, log):
        corpo = {"model": modello, "input": [{"type": "user_input", "content": [{"type": "text", "text": testo}]}],
                 "response_format": {"type": "audio"}, "generation_config": {"speech_config": [{"voice": voce}]}}
        risposta = json.loads(_manda(f"{self.base}/v1beta/interactions", corpo, **{"x-goog-api-key": os.getenv(self.chiave[0], "")}))
        audio = [c["data"] for passo in risposta.get("steps", []) if passo.get("type") == "model_output" for c in passo.get("content", []) if c.get("type") == "audio" and c.get("data")]
        if not audio:
            raise RuntimeError("Gemini non ha mandato nessun audio: riprova o cambia modello")
        uscita.write_bytes(base64.b64decode(audio[-1]))


class Higgsfield(Servizio):
    """Le voci e i suoni compresi nell'abbonamento, attraverso il programma ufficiale."""
    id, nome, accesso = "higgsfield-abbonamento", "Higgsfield, abbonamento", "abbonamento"
    modelli = {"voci": [{"id": "elevenlabs_v4", "nome": "ElevenLabs v4", "nota": "usa i crediti del piano"}],
               "suoni": [{"id": "mirelo_text_to_audio", "nome": "Mirelo", "nota": "usa i crediti del piano"}]}

    @property
    def motore(self):
        return MOTORI[self.id]

    def pronto(self, modello: str) -> bool:
        return True  # se il collegamento manca lo dice il motore, col motivo

    def voci(self, modello: str) -> list[dict]:
        return self.motore.voci()

    def _fatto(self, riuscito: bool) -> None:
        if not riuscito:
            raise RuntimeError("")  # il motivo il motore l'ha già scritto nel registro

    def voce(self, modello, testo, voce, lingua, uscita, log):
        self._fatto(self.motore.genera_voce(testo, voce, uscita, log))

    def suono(self, modello, testo, durata, uscita, log):
        self._fatto(self.motore.genera_suono(testo, durata, uscita, log))


class SulComputer(Servizio):
    id, nome, accesso = "troupe", "Il tuo computer", "locale"

    def _famiglia(self, modello: str) -> dict | None:
        voce = modelli.trova(modello)
        return sonori.famiglia(voce["famiglia"]) if voce and voce["tipo"] in RUOLI else None

    def pronto(self, modello: str) -> bool:
        return bool(self._famiglia(modello))

    def voci(self, modello: str) -> list[dict]:
        fam = self._famiglia(modello)
        return [{"id": i, "nome": n, "anteprima": "da fare"} for i, n in fam["voci"]] if fam else []

    def parla(self, modello: str, lingua: str) -> bool:
        fam = self._famiglia(modello)
        return not fam or not lingua or lingua in fam["lingue"]

    def voce(self, modello, testo, voce, lingua, uscita, log):
        modelli.genera(modello, uscita, log, testo=testo, voce=voce, lingua=lingua or "en")

    def suono(self, modello, testo, durata, uscita, log):
        modelli.genera(modello, uscita, log, testo=testo, durata=durata)

    musica = suono


SERVIZI: dict[str, Servizio] = {s.id: s for s in (SulComputer(), Higgsfield(), ElevenLabs(), Gemini())}
NESSUNO = "no"


# ---------------------------------------------------------------------------
# Chi fa cosa
# ---------------------------------------------------------------------------


def variabili(ruolo: str) -> tuple[str, str]:
    return f"TROUPE_{ruolo.upper()}", f"TROUPE_MODELLO_{ruolo.upper()}"


def scelto(ruolo: str) -> tuple[Servizio | None, str]:
    """Il servizio e il modello di un ruolo; (None, "") se non lo fa nessuno."""
    chi, quale = (os.getenv(v) or "" for v in variabili(ruolo))
    if not chi and ruolo != "musica" and (os.getenv("TROUPE_MOTORE_VIDEO") or motore_predefinito()) == Higgsfield.id:
        chi, quale = Higgsfield.id, ""
    servizio = SERVIZI.get(chi)
    if not servizio:
        return None, ""
    return servizio, quale or next((m["id"] for m in servizio.elenco(ruolo)), "")


def attivo(ruolo: str) -> bool:
    servizio, modello = scelto(ruolo)
    return bool(servizio and servizio.pronto(modello))


def _richiesto(ruolo: str) -> tuple[Servizio, str]:
    servizio, modello = scelto(ruolo)
    if not servizio or not servizio.pronto(modello):
        raise RuntimeError(f"nessuno fa {MESTIERE[ruolo]}: scegli un modello in Modelli, alla voce Audio")
    return servizio, modello


def voci() -> list[dict]:
    servizio, modello = _richiesto("voci")
    return [{"anteprima": "", **v} for v in servizio.voci(modello)]


def _genera(ruolo: str, quale: str, file: Path, log, *argomenti) -> bool:
    grezzo = file.with_name(f"{file.stem}_grezzo.wav")
    try:
        servizio, modello = _richiesto(ruolo)
        if quale == "voce" and not servizio.parla(modello, argomenti[2]):
            raise RuntimeError(f"il modello delle voci non parla {LINGUE.get(argomenti[2], argomenti[2])}: scegline un altro in Modelli")
        getattr(servizio, quale)(modello, *argomenti, grezzo, log)
        in_mp3(grezzo, file)
        return True
    except RuntimeError as e:
        if str(e):
            log(f"   ⚠️  {str(e)[:1].upper()}{str(e)[1:]}")
        return False
    finally:
        grezzo.unlink(missing_ok=True)


def genera_voce(testo: str, voce: str, file: Path, log=print, lingua: str = "") -> bool:
    return _genera("voci", "voce", file, log, testo, voce, lingua)


def genera_suono(testo: str, durata: float, file: Path, log=print) -> bool:
    return _genera("suoni", "suono", file, log, testo, durata)


def genera_musica(testo: str, durata: float, file: Path, log=print) -> bool:
    return _genera("musica", "musica", file, log, testo, durata)


def anteprima(voce: str, testo: str, lingua: str, dove: Path) -> str | Path:
    """Come suona una voce: l'indirizzo dell'assaggio del servizio, oppure un file fatto qui una volta sola."""
    info = next((v for v in voci() if v["id"] == voce), None)
    if not info:
        raise RuntimeError("questa voce non c'è più nell'elenco")
    if info["anteprima"] != "da fare":
        if not info["anteprima"]:
            raise RuntimeError("questo servizio non offre un assaggio delle voci")
        return info["anteprima"]
    servizio, modello = scelto("voci")
    file = dove / f"{hashlib.sha1('|'.join((servizio.id, modello, voce, lingua, testo)).encode()).hexdigest()[:20]}.mp3"
    if not file.exists():
        dove.mkdir(parents=True, exist_ok=True)
        messaggi = []
        if not genera_voce(testo, voce, file, messaggi.append, lingua):
            raise RuntimeError(messaggi[-1].strip(" ⚠️") if messaggi else "la voce non è arrivata")
    return file
