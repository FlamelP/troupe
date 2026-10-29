"""Motori di generazione video e immagini.

Troupe non parla direttamente con Higgsfield: parla con un "motore". Per aggiungerne un altro
(Runway, Luma, fal.ai...) basta scrivere una classe come `Higgsfield` qui sotto e registrarla in MOTORI.

Ogni motore sa:
- quali chiavi gli servono (`chiavi`) e se sono presenti (`configurato`);
- quali modelli offre (`catalogo`), con durate e formati ammessi;
- generare una clip (`genera_video`) e un'immagine di storyboard (`genera_immagine`).
"""

import json
import os
import re
import time
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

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


class Motore:
    id = ""
    nome = ""
    # (variabile d'ambiente, etichetta, aiuto)
    chiavi: list[tuple[str, str, str]] = []

    def configurato(self) -> bool:
        return all(os.getenv(variabile) for variabile, *_ in self.chiavi)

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
                     immagine: Path | None = None, log=print) -> bool:
        raise NotImplementedError

    def genera_immagine(self, id_modello: str, prompt: str, formato: str, file: Path, log=print) -> bool:
        raise NotImplementedError


# ---------------------------------------------------------------------------
# Higgsfield
# ---------------------------------------------------------------------------


class Higgsfield(Motore):
    id = "higgsfield"
    nome = "Higgsfield"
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

    def genera_video(self, id_modello, prompt, formato, durata, file, immagine=None, log=print) -> bool:
        info = self.modello(id_modello)
        endpoint, argomenti = id_modello, {"prompt": prompt}
        if immagine and info and info["da_immagine"]:
            import higgsfield_client

            log("   🖼️  Parto dallo storyboard come primo fotogramma")
            endpoint = info["da_immagine"]
            argomenti[info["campo_immagine"]] = higgsfield_client.upload_file(str(immagine))
        self._adatta(info, argomenti, formato, durata, log)
        return self._chiama(endpoint, argomenti, file, "mp4|mov|webm", ("video", "videos"), log)

    def genera_immagine(self, id_modello, prompt, formato, file, log=print) -> bool:
        argomenti = {"prompt": prompt}
        self._adatta(self.modello(id_modello), argomenti, formato, None, log)
        return self._chiama(id_modello, argomenti, file, "jpe?g|png|webp", ("images", "image"), log)


MOTORI: dict[str, Motore] = {m.id: m for m in (Higgsfield(),)}
