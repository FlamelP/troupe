"""I modelli scaricati da Troupe: si cercano su Hugging Face, si scaricano e si usano, senza altri programmi.

Un modello è solo un file di pesi (formato GGUF). A farlo girare ci pensano due programmi liberi, che Troupe scarica
insieme al primo modello che ne ha bisogno: llama.cpp per chi scrive (si accende quando serve e si spegne con Troupe),
stable-diffusion.cpp per immagini e video (parte per ogni tavola o clip). Quali pezzi servono ai modelli visivi sta in visivi.py.

Tutto sta in troupe/modelli (o in TROUPE_CARTELLA_MODELLI, per esempio su un disco esterno):
    <autore>__<nome>/<file>.gguf + <file>.json     un modello con la sua scheda
    .motore/<versione>/                            llama.cpp e stable-diffusion.cpp
"""

import atexit
import contextlib
import concurrent.futures
import hashlib
import json
import os
import platform
import random
import re
import shutil
import socket
import stat
import subprocess
import tarfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import fermate
import sonori
import tempi
import visivi

HF = "https://huggingface.co"
GITHUB = "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=5"
GITHUB_VISIVI = "https://api.github.com/repos/leejet/stable-diffusion.cpp/releases"
VERSIONE_VISIVI = "master-1282-96eeca1"  # esce quasi ogni giorno e i comandi possono cambiare: si usa quella su cui è scritto visivi.py
GITHUB_SONORI = "https://api.github.com/repos/0xShug0/audio.cpp/releases"
VERSIONE_SONORI = "v0.9.9"  # come sopra: è quella su cui è scritto sonori.py
BLOCCO = 1024 * 1024
PEZZO = 16 * BLOCCO  # un file grande arriva a pezzi, su più connessioni: Hugging Face limita la velocità di ognuna
CONNESSIONI = 4
MARGINE_DISCO = 2 * 10**9  # un disco pieno fa più danni di un modello in meno
MARGINE_MEMORIA = 2.5 * 10**9  # oltre ai pesi: il film da tenere a mente
MARGINE_LAVORO = {"immagini": 3 * 10**9, "video": 5 * 10**9, "voci": 2 * 10**9, "suoni": 2 * 10**9, "musica": 3 * 10**9}  # oltre al pezzo più grande: pixel e onde in lavorazione
PEZZI = re.compile(r"-(\d{5})-of-(\d{5})\.gguf$", re.I)
VERSIONE = re.compile(r"(?:UD-)?(?:IQ\d\w*|Q\d\w*|BF16|F16|F32)(?=[.-]|$)", re.I)

# Punti di partenza provati da molti; tutto il resto si trova con la ricerca.
CONSIGLIATI = [
    {"repo": "unsloth/Qwen3.5-9B-GGUF", "file": "Qwen3.5-9B-Q4_K_M.gguf", "nome": "Qwen 3.5 9B", "gb": 6.6,
     "nota": "Il più equilibrato. Guarda anche le immagini, quindi controlla tavole e clip."},
    {"repo": "unsloth/gemma-4-E4B-it-GGUF", "file": "gemma-4-E4B-it-Q4_K_M.gguf", "nome": "Gemma 4 E4B", "gb": 6.0,
     "nota": "L'alternativa di Google. Guarda anche le immagini."},
    {"repo": "unsloth/Qwen3.5-4B-GGUF", "file": "Qwen3.5-4B-Q4_K_M.gguf", "nome": "Qwen 3.5 4B", "gb": 3.4,
     "nota": "Per i computer con poca memoria. Guarda anche le immagini, scrive in modo più semplice."},
    {"repo": "Nanbeige/Nanbeige4.3-3B-GGUF", "file": "Nanbeige4.3-3B-Q4_K_M.gguf", "nome": "Nanbeige 4.3 3B", "gb": 2.8,
     "nota": "Looped transformer nato per gli agenti. Dichiara solo inglese e cinese, e non guarda le immagini."},
    {"repo": "unsloth/Qwen3.6-35B-A3B-GGUF", "file": "Qwen3.6-35B-A3B-UD-Q4_K_M.gguf", "nome": "Qwen 3.6 35B", "gb": 23.0,
     "nota": "Per i computer potenti. Guarda anche le immagini."},
]


def cartella() -> Path:
    return Path(os.getenv("TROUPE_CARTELLA_MODELLI") or Path(__file__).parent / "modelli").expanduser()


def _apri(url: str, attesa: float = 20, **intestazioni):
    return urllib.request.urlopen(urllib.request.Request(url, headers=intestazioni), timeout=attesa)


def _json(url: str):
    try:
        with _apri(url) as risposta:
            return json.loads(risposta.read())
    except urllib.error.HTTPError as e:
        sito = urllib.parse.urlparse(url).netloc
        if e.code in (401, 403) and "huggingface" in sito:
            raise RuntimeError("questo modello si scarica solo dopo averne accettato le condizioni su Hugging Face: scegline un altro") from e
        raise RuntimeError(f"{sito} ha risposto {e.code}: riprova tra poco") from e
    except OSError as e:
        raise RuntimeError(f"non riesco a collegarmi a {urllib.parse.urlparse(url).netloc}: controlla la connessione") from e


# ---------------------------------------------------------------------------
# Il computer: quanta memoria e quanto disco
# ---------------------------------------------------------------------------


def memoria() -> int:
    try:
        return os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES")
    except (AttributeError, ValueError, OSError):
        pass
    try:  # Windows
        import ctypes

        kb = ctypes.c_ulonglong()
        ctypes.windll.kernel32.GetPhysicallyInstalledSystemMemory(ctypes.byref(kb))
        return kb.value * 1024
    except (AttributeError, OSError):
        return 0


def ci_sta(byte: float, margine: float = MARGINE_MEMORIA) -> str:
    """"si", "limite" o "no": una stima sulla memoria del computer, quella che c'è sempre."""
    totale = memoria()
    if not totale:
        return ""
    quota = (byte + margine) / totale
    return "si" if quota <= 0.7 else "limite" if quota <= 0.9 else "no"


def spazio_libero() -> int:
    dove = cartella()
    while not dove.exists() and dove != dove.parent:
        dove = dove.parent
    return shutil.disk_usage(dove).free


# ---------------------------------------------------------------------------
# Hugging Face: cercare un modello e scegliere la versione
# ---------------------------------------------------------------------------


def _licenza(etichette: list[str]) -> str:
    return next((t.removeprefix("license:") for t in etichette if t.startswith("license:")), "")


DA_CHIEDERE = re.compile(r"uncensored|abliterat|heretic|nsfw|porn|unbound", re.I)  # si trovano solo cercandoli per nome


MARCHE = [("Qwen", r"qwen|qwq"), ("Gemma", r"gemma"), ("DeepSeek", r"deepseek"), ("Mistral", r"mistral|mixtral|ministral|magistral|devstral"), ("Llama", r"llama"), ("GPT-OSS", r"gpt-?oss"),
          ("GLM", r"\bglm"), ("Kimi", r"kimi"), ("MiniMax", r"minimax"), ("Nemotron", r"nemotron"), ("Muse", r"muse"), ("Phi", r"\bphi-?\d"), ("Granite", r"granite")]


def gruppo(repo: str, file: str = "") -> str:
    """La marca sotto cui si trova nella pagina Modelli."""
    if fam := sonori.di_file(file):
        return fam["nome"]
    nome = repo.split("/")[-1]
    if fam := visivi.riconosci(nome):
        return fam["nome"]
    return next((m for m, schema in MARCHE if re.search(schema, nome, re.I)), "Altri")


def cerca(testo: str, tipo: str = "scrittura") -> list[dict]:
    """Senza testo, i più scaricati."""
    if tipo in sonori.RUOLI:
        return []  # quelli che partono davvero sono già tutti fra i consigliati

    def chiedi(parole: str, quanti: int) -> list[dict]:
        return _json(f"{HF}/api/models?" + urllib.parse.urlencode({**({"search": parole} if parole else {}), "filter": "gguf", "sort": "downloads", "limit": quanti}))

    if tipo == "scrittura":  # la ricerca trova anche modelli per immagini, voci e vettori: qui servono quelli che scrivono
        scrivono = ("text-generation", "image-text-to-text", "any-to-any", None)
        voci = [m for m in chiedi(testo, 100) if m.get("pipeline_tag") in scrivono and not visivi.riconosci(m["id"].split("/")[1])]
    else:  # solo quelli che poi partono davvero
        parole = [testo] if testo else [f["cerca"] for f in visivi.FAMIGLIE if f["tipo"] == tipo]
        with ThreadPoolExecutor(4) as insieme:
            trovati = {m["id"]: m for elenco in insieme.map(lambda p: chiedi(p, 100), parole) for m in elenco}
        voci = [m for m in trovati.values() if (visivi.riconosci(m["id"].split("/")[1]) or {}).get("tipo") == tipo]
        voci.sort(key=lambda m: -(m.get("downloads") or 0))
    if not testo:
        voci = [m for m in voci if not DA_CHIEDERE.search(m["id"])]
    return [{"repo": m["id"], "gruppo": gruppo(m["id"]), "scaricato": m.get("downloads") or 0, "licenza": _licenza(m.get("tags", [])), "riservato": bool(m.get("gated")),
             "vede": tipo == "scrittura" and m.get("pipeline_tag") in ("image-text-to-text", "any-to-any")} for m in voci][:30]


def _controlla_repo(repo: str) -> str:
    if not re.fullmatch(r"[\w.-]+/[\w.-]+", repo) or ".." in repo:
        raise ValueError("nome del modello non valido")
    return repo


def versioni(repo: str) -> dict:
    """Le versioni di un modello, dalla più leggera. Quelle divise in più file contano come una."""
    _controlla_repo(repo)
    if repo == sonori.REPO:
        return _versioni_sonore()
    if fam := visivi.riconosci(repo.split("/")[1]):
        return _versioni_visive(repo, fam)
    file = [f for f in _json(f"{HF}/api/models/{repo}/tree/main?recursive=true") if f["path"].lower().endswith(".gguf")]
    scheda = lambda f: {"percorso": f["path"], "byte": f["size"], "sha256": (f.get("lfs") or {}).get("oid", "")}
    # mmproj sono gli occhi del modello: un file a parte, uguale per tutte le versioni. BF16 pesa la metà di F32 e vede uguale.
    occhi = sorted((f for f in file if "mmproj" in f["path"].lower()), key=lambda f: (not re.search(r"(?<!B)F16", f["path"]), f["size"]))
    gruppi: dict[str, list] = {}
    for f in file:
        if "mmproj" in f["path"].lower() or re.search(r"imatrix|dflash|mtp|draft", f["path"], re.I):
            continue
        gruppi.setdefault(PEZZI.sub(".gguf", f["path"]), []).append(f)
    elenco = []
    for nome, pezzi in gruppi.items():
        pezzi.sort(key=lambda f: f["path"])
        trovata = PEZZI.search(pezzi[0]["path"])
        if trovata and len(pezzi) != int(trovata[2]):
            continue  # ne manca un pezzo
        tutti = [scheda(f) for f in pezzi] + [scheda(f) for f in occhi[:1]]
        byte = sum(f["byte"] for f in tutti)
        sigla = VERSIONE.findall(Path(nome).stem)
        elenco.append({"file": pezzi[0]["path"], "nome": sigla[-1] if sigla else Path(nome).stem, "byte": byte, "ci_sta": ci_sta(byte),
                       "consigliata": bool(sigla) and sigla[-1].upper().removeprefix("UD-") == "Q4_K_M", "parti": tutti, "vede": bool(occhi)})
    if not elenco:
        raise RuntimeError("qui non ci sono file che Troupe sa usare (serve il formato GGUF)")
    return {"repo": repo, "licenza": _licenza(_json(f"{HF}/api/models/{repo}").get("tags", [])), "pagina": f"{HF}/{repo}",
            "versioni": sorted(elenco, key=lambda v: v["byte"])}


def _albero(repo: str) -> dict[str, dict]:
    return {f["path"]: {"repo": repo, "percorso": f["path"], "byte": f["size"], "sha256": (f.get("lfs") or {}).get("oid", "")}
            for f in _json(f"{HF}/api/models/{repo}/tree/main?recursive=true") if f.get("type", "file") == "file"}


def _versioni_visive(repo: str, fam: dict) -> dict:
    """Come `versioni`, ma ogni versione porta con sé tutti i pezzi che le servono, anche da altri modelli."""
    alberi = {r: _albero(r) for r in {repo, *(p[1] for p in fam["pezzi"])}}
    try:
        comuni = [{**alberi[r][percorso], "opzione": opzione} for opzione, r, percorso, _ in fam["pezzi"]]
    except KeyError as e:
        raise RuntimeError(f"su Hugging Face non c'è più un pezzo che serve a questo modello ({e.args[0]})") from e
    gemello, elenco = fam.get("gemello"), []
    for percorso, pesi in alberi[repo].items():
        if not percorso.lower().endswith(".gguf") or PEZZI.search(percorso) or re.search(r"mmproj|lora|vae|encoder", percorso, re.I) or (fam.get("escludi") and re.search(fam["escludi"], percorso, re.I)):
            continue
        parti = [{**pesi, "opzione": "--diffusion-model"}]
        if gemello:
            opzione, questo, altro = gemello
            compagno = alberi[repo].get(percorso.replace(questo, altro))
            if questo not in percorso or not compagno:
                continue
            parti.append({**compagno, "opzione": opzione})
        parti += comuni
        sigla = VERSIONE.findall(Path(percorso).stem)
        elenco.append({"file": percorso, "nome": sigla[-1].upper() if sigla else Path(percorso).stem, "byte": sum(p["byte"] for p in parti),
                       "manca": sum(p["byte"] for p in parti if not _percorso(repo, p).exists()), "parti": parti, "vede": False,
                       "ci_sta": ci_sta(max(p["byte"] for p in parti), MARGINE_LAVORO[fam["tipo"]]), "tipo": fam["tipo"], "famiglia": fam["id"]})
    if not elenco:
        raise RuntimeError("qui non ci sono file che Troupe sa usare (serve il formato GGUF)")
    elenco.sort(key=lambda v: v["byte"])
    scelti = [c["file"] for c in visivi.CONSIGLIATI if c["repo"] == repo]
    migliore = next((v for v in elenco if v["file"] in scelti), None) or next((v for v in elenco if v["nome"].startswith("Q4")), elenco[0])
    for v in elenco:
        v["consigliata"] = v is migliore
    return {"repo": repo, "tipo": fam["tipo"], "licenza": _licenza(_json(f"{HF}/api/models/{repo}").get("tags", [])), "pagina": f"{HF}/{repo}", "versioni": elenco}


def _versioni_sonore() -> dict:
    albero = _albero(sonori.REPO)
    elenco = [{"file": f["file"], "nome": f["titolo"], "byte": pesi["byte"], "ci_sta": ci_sta(pesi["byte"], MARGINE_LAVORO[f["tipo"]]), "consigliata": True, "parti": [pesi],
               "vede": False, "tipo": f["tipo"], "famiglia": f["id"], "licenza": f["licenza"]} for f in sonori.FAMIGLIE if (pesi := albero.get(f["file"]))]
    return {"repo": sonori.REPO, "licenza": "", "pagina": f"{HF}/{sonori.REPO}", "versioni": elenco}


def consigliati() -> list[dict]:
    """Per ogni mestiere i punti di partenza, col peso che resta da scaricare."""
    voci = [{**c, "tipo": "scrittura", "byte": c["gb"] * 1e9, "manca": c["gb"] * 1e9, "ci_sta": ci_sta(c["gb"] * 1e9)} for c in CONSIGLIATI]
    for c in visivi.CONSIGLIATI:
        fam = visivi.riconosci(c["repo"].split("/")[1])
        pesi = c["pesi"] / (2 if fam.get("gemello") else 1)
        comuni = [(gb, _percorso(r, {"percorso": percorso}).exists()) for _, r, percorso, gb in fam["pezzi"]]
        voci.append({**c, "tipo": fam["tipo"], "byte": (c["pesi"] + sum(gb for gb, _ in comuni)) * 1e9,
                     "manca": (c["pesi"] + sum(gb for gb, c_e in comuni if not c_e)) * 1e9,
                     "ci_sta": ci_sta(max(pesi, *(gb for gb, _ in comuni)) * 1e9, MARGINE_LAVORO[fam["tipo"]])})
    voci += [{"repo": sonori.REPO, "file": f["file"], "nome": f["titolo"], "nota": f["nota"], "licenza": f["licenza"], "tipo": f["tipo"], "byte": f["gb"] * 1e9, "manca": f["gb"] * 1e9,
              "ci_sta": ci_sta(f["gb"] * 1e9, MARGINE_LAVORO[f["tipo"]])} for f in sonori.FAMIGLIE]
    return [{**v, "gruppo": gruppo(v["repo"], v["file"])} for v in voci]


# ---------------------------------------------------------------------------
# I modelli sul disco
# ---------------------------------------------------------------------------


def _casa(repo: str) -> Path:
    return cartella() / _controlla_repo(repo).replace("/", "__")


def _percorso(repo: str, parte: dict) -> Path:
    """Dove sta un pezzo: quelli in comune con altri modelli stanno nella cartella del loro repo."""
    return _casa(parte.get("repo") or repo) / Path(parte["percorso"]).name


def scaricati(tipo: str = "") -> list[dict]:
    voci = []
    for scheda in sorted(cartella().glob("*__*/*.json")):
        try:
            voce = json.loads(scheda.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if all(_percorso(voce["repo"], p).exists() for p in voce["parti"]):
            voce.setdefault("tipo", "scrittura")
            voce["gruppo"] = gruppo(voce["repo"], voce["file"])
            if voce["tipo"] in MARGINE_LAVORO:
                voce["ci_sta"] = ci_sta(max(p["byte"] for p in voce["parti"]), MARGINE_LAVORO[voce["tipo"]])
            else:
                voce["ci_sta"] = ci_sta(voce["byte"])
            if tipo in ("", voce["tipo"]):
                voci.append(voce)
    return voci


def trova(id_modello: str) -> dict | None:
    return next((m for m in scaricati() if m["id"] == id_modello), None)


def elimina(id_modello: str) -> None:
    voce = trova(id_modello)
    if not voce:
        return
    if _acceso and _acceso["id"] == id_modello:
        spegni()
    _cancella_file(voce)


# ---------------------------------------------------------------------------
# Scaricare: uno alla volta, così il primo è pronto presto. Si può fermare e riprendere da dove era arrivato
# ---------------------------------------------------------------------------


class Fermato(Exception):
    pass


scaricamenti: dict[str, dict] = {}


def elenco_scaricamenti() -> list[dict]:
    """Quello in corso, la coda e quelli lasciati a metà, anche prima di un riavvio."""
    for appunto in cartella().glob("*__*/*.sospeso"):
        try:
            s = json.loads(appunto.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if s["id"] not in scaricamenti:
            s["fatti"] = sum(f.stat().st_size for f in _file_di(s))
            scaricamenti.setdefault(s["id"], s)
    posto = {"in_corso": 0, "in_coda": 1}
    return sorted(scaricamenti.values(), key=lambda s: (posto.get(s["stato"], 2), s.get("turno", 0)))


def _file_di(voce: dict) -> list[Path]:
    """I file di una versione già sul disco, interi o a metà."""
    interi = [_percorso(voce["repo"], p) for p in voce["parti"]]
    return [f for intero in interi for f in (intero, intero.with_name(intero.name + ".parte")) if f.exists()]


def _cancella_file(voce: dict) -> None:
    casa = _casa(voce["repo"])
    altri = [m for m in scaricati() + elenco_scaricamenti() if m["id"] != voce["id"]]
    servono = {_percorso(m["repo"], p) for m in altri for p in m["parti"]}  # un pezzo può servire a un altro modello
    toccate = {casa}
    for f in _file_di(voce):
        toccate.add(f.parent)
        if f.with_name(f.name.removesuffix(".parte")) not in servono:
            f.unlink(missing_ok=True)
    for fine in (".json", ".sospeso"):
        (casa / f"{Path(voce['file']).stem}{fine}").unlink(missing_ok=True)
    for cartellina in toccate:
        if cartellina.exists() and not any(cartellina.iterdir()):
            cartellina.rmdir()


_blocco = threading.Lock()


class SenzaPezzi(Exception):
    """Il server manda solo file interi."""


def _a_pezzi(url: str, parte: Path, byte: int, stato: dict, base: int) -> None:
    """Più connessioni insieme, ma sul disco si scrive in ordine: la parte arrivata è sempre buona per riprendere."""
    basta, in_volo = threading.Event(), {}

    def prendi(da: int) -> bytearray:
        a, dati = min(da + PEZZO, byte), bytearray()
        with _apri(url, attesa=60, Range=f"bytes={da}-{a - 1}") as risposta:
            if risposta.status != 206:
                raise SenzaPezzi
            while blocco := risposta.read(BLOCCO):
                if stato["ferma"] or basta.is_set():
                    raise Fermato
                dati += blocco
                in_volo[da] = len(dati)
        if len(dati) != a - da:
            raise ConnectionError("la connessione si è interrotta")
        return dati

    with concurrent.futures.ThreadPoolExecutor(CONNESSIONI) as gruppo, parte.open("ab") as f:
        attesi, prossimo = [], f.tell()
        try:
            while attesi or prossimo < byte:
                while prossimo < byte and len(attesi) < CONNESSIONI + 2:  # due di scorta: uno lento non ferma gli altri
                    attesi.append((prossimo, gruppo.submit(prendi, prossimo)))
                    prossimo += PEZZO
                da, primo = attesi[0]
                if concurrent.futures.wait([primo], timeout=0.5).done:
                    f.write(primo.result())
                    f.flush()
                    in_volo.pop(da, None)
                    attesi.pop(0)
                stato["fatti"] = base + f.tell() + sum(list(in_volo.values()))
        finally:
            basta.set()
            for _, futuro in attesi:
                futuro.cancel()


def _scarica_file(url: str, file: Path, byte: int, sha256: str, stato: dict) -> None:
    if file.exists() and file.stat().st_size == byte:
        stato["fatti"] += byte
        return
    parte = file.with_name(file.name + ".parte")
    base, errori, a_pezzi = stato["fatti"], 0, byte > 2 * PEZZO
    while (avuti := parte.stat().st_size if parte.exists() else 0) < byte:
        stato["fatti"] = base + avuti
        try:
            if a_pezzi:
                _a_pezzi(url, parte, byte, stato, base)
                continue
            with _apri(url, attesa=60, **({"Range": f"bytes={avuti}-"} if avuti else {})) as risposta:
                # chi ignora la ripresa rimanda il file dall'inizio
                with parte.open("ab" if avuti and risposta.status == 206 else "wb") as f:
                    stato["fatti"] = base + f.tell()
                    while pezzo := risposta.read(BLOCCO):
                        if stato["ferma"]:
                            raise Fermato
                        f.write(pezzo)
                        stato["fatti"] += len(pezzo)
                        errori = 0
            if parte.stat().st_size < byte:
                raise ConnectionError("la connessione si è interrotta")
        except SenzaPezzi:
            a_pezzi = False
        except OSError as e:
            if parte.exists() and parte.stat().st_size > avuti:
                errori = 0  # qualcosa è arrivato: la connessione è viva
            if isinstance(e, urllib.error.HTTPError) and e.code in (401, 403, 404):
                raise RuntimeError(f"il file non si può scaricare ({e.code})") from e
            if shutil.disk_usage(file.parent).free < BLOCCO * 10:
                raise RuntimeError("il disco è pieno") from e
            errori += 1
            if errori > 5:
                raise RuntimeError("la connessione cade di continuo: premi Riprendi quando torna stabile") from e
            for _ in range(errori * 2):
                if stato["ferma"]:
                    raise Fermato
                time.sleep(stato.get("pausa", 1))
    if sha256:
        stato["fase"] = "controllo"
        with parte.open("rb") as f:
            impronta = hashlib.file_digest(f, "sha256").hexdigest()
        if impronta != sha256:
            parte.unlink()
            raise RuntimeError("il file è arrivato rovinato e l'ho cancellato: scaricalo di nuovo")
        stato["fase"] = "scarico"
    parte.replace(file)


def scarica(repo: str, file: str) -> dict:
    """Si mette in coda e parte in sottofondo quando è il suo turno; l'avanzamento si legge in `scaricamenti`."""
    id_modello = f"{_controlla_repo(repo)}/{file}"
    if trova(id_modello):
        raise ValueError("questo modello c'è già")
    dettagli = versioni(repo)
    versione = next((v for v in dettagli["versioni"] if v["file"] == file), None)
    if not versione:
        raise ValueError("questa versione non c'è più su Hugging Face")
    casa = _casa(repo)
    gia = sum(f.stat().st_size for f in _file_di({"repo": repo, **versione}))
    with _blocco:
        attesi = [s for s in scaricamenti.values() if s["stato"] in ("in_corso", "in_coda")]
        if any(s["id"] == id_modello for s in attesi):
            raise ValueError("questo modello sta già arrivando")
        # lo spazio deve bastare anche per chi è in coda; un pezzo in comune si conta una volta sola
        pezzi = {_percorso(s["repo"], p): p["byte"] for s in [*attesi, {"repo": repo, **versione}] for p in s["parti"]}
        presi = sum(f.stat().st_size for s in [*attesi, {"repo": repo, **versione}] for f in set(_file_di(s)))
        servono = sum(pezzi.values()) - min(presi, sum(pezzi.values())) + MARGINE_DISCO
        if spazio_libero() < servono:
            raise ValueError(f"non c'è abbastanza spazio: servono {servono / 1e9:.0f} GB liberi{', contando la coda' if attesi else ''}, ne hai {spazio_libero() / 1e9:.0f}")
        stato = scaricamenti[id_modello] = {"id": id_modello, "repo": repo, "file": file, "nome": versione["nome"] if repo == sonori.REPO else f"{repo.split('/')[1].removesuffix('-GGUF')} {versione['nome']}",
                                            "byte": versione["byte"], "parti": versione["parti"], "fatti": gia, "stato": "in_coda", "fase": "motore", "errore": "",
                                            "ferma": False, "cede": False, "turno": max([0, *(s.get("turno", 0) for s in scaricamenti.values())]) + 1, "tipo": versione.get("tipo", "scrittura")}
        _lavori.pop(id_modello, None)  # il suo turno comincia quando c'è il lavoro nuovo, più sotto
        casa.mkdir(parents=True, exist_ok=True)
        appunto = casa / f"{Path(file).stem}.sospeso"
        appunto.write_text(json.dumps({**stato, "stato": "fermo"}, ensure_ascii=False), encoding="utf-8")

    def lavora():
        try:
            installa_motore(motore_di(stato["tipo"]))
            stato.update(fase="scarico", fatti=0)
            for parte in versione["parti"]:
                dove = _percorso(repo, parte)
                dove.parent.mkdir(parents=True, exist_ok=True)
                _scarica_file(f"{HF}/{parte.get('repo') or repo}/resolve/main/{urllib.parse.quote(parte['percorso'])}", dove, parte["byte"], parte["sha256"], stato)
            scheda = {"id": id_modello, "nome": stato["nome"], "repo": repo, "file": file, "byte": versione["byte"], "vede": versione["vede"],
                      "licenza": versione.get("licenza") or dettagli["licenza"], "parti": versione["parti"], "tipo": stato["tipo"], "famiglia": versione.get("famiglia", "")}
            (casa / f"{Path(file).stem}.json").write_text(json.dumps(scheda, ensure_ascii=False, indent=1), encoding="utf-8")
            appunto.unlink(missing_ok=True)
            scaricamenti.pop(id_modello, None)
        except Fermato:
            stato.update(stato="in_coda" if stato["cede"] else "fermo", ferma=False, cede=False, fase="motore")
        except Exception as e:
            stato.update(stato="errore", errore=str(e) or type(e).__name__)
        _prossimo()

    _lavori[id_modello] = lavora
    _prossimo()
    return stato


_lavori: dict = {}  # id -> quello che fa lo scaricamento quando arriva il suo turno


def _prossimo() -> None:
    """Se non sta arrivando niente, tocca al primo della coda."""
    with _blocco:
        if any(s["stato"] == "in_corso" for s in scaricamenti.values()):
            return
        coda = sorted((s for s in scaricamenti.values() if s["stato"] == "in_coda" and s["id"] in _lavori), key=lambda s: s["turno"])
        if coda:
            coda[0]["stato"] = "in_corso"
            threading.Thread(target=_lavori[coda[0]["id"]], daemon=True).start()


def ferma(id_modello: str) -> None:
    with _blocco:
        if stato := scaricamenti.get(id_modello):
            if stato["stato"] == "in_coda":
                stato["stato"] = "fermo"
            elif stato["stato"] == "in_corso":
                stato.update(ferma=True, cede=False)


def anticipa(id_modello: str) -> None:
    """Passa davanti: quello che sta arrivando gli cede il posto e riprende subito dopo, da dove era."""
    with _blocco:
        stato = scaricamenti.get(id_modello)
        if not stato or stato["stato"] != "in_coda":
            return
        primo = min(s.get("turno", 0) for s in scaricamenti.values())
        stato["turno"] = primo - 2
        for s in scaricamenti.values():
            if s["stato"] == "in_corso":
                s.update(ferma=True, cede=True, turno=primo - 1)


def butta(id_modello: str) -> None:
    """Rinuncia a uno scaricamento a metà e libera lo spazio."""
    stato = scaricamenti.get(id_modello)
    if not stato or stato["stato"] in ("in_corso", "in_coda"):
        return
    _cancella_file(stato)
    scaricamenti.pop(id_modello, None)


# ---------------------------------------------------------------------------
# I motori: llama.cpp per scrivere, stable-diffusion.cpp per immagini e video, audio.cpp per voci, suoni e musica
# ---------------------------------------------------------------------------

_installazione = threading.Lock()


def motore_di(tipo: str) -> str:
    return "scrittura" if tipo == "scrittura" else "sonori" if tipo in sonori.RUOLI else "visivi"


def motore(quale: str = "scrittura") -> Path | None:
    nome = {"scrittura": "llama-server", "visivi": "sd-cli", "sonori": "audiocpp_cli"}[quale] + (".exe" if platform.system() == "Windows" else "")
    trovati = sorted((f for f in cartella().glob(f".motore/*/**/{nome}") if ".parte" not in str(f)), key=lambda f: f.stat().st_mtime)
    return trovati[-1] if trovati else None


def pacchetti_adatti(sistema: str, processore: str) -> list[str]:
    """Le versioni di llama.cpp per questo computer, dalla preferita. Vulkan usa le schede NVIDIA, AMD e Intel."""
    arm = processore.lower() in ("arm64", "aarch64")
    if sistema == "Darwin":
        return ["macos-arm64" if arm else "macos-x64"]
    if sistema == "Windows":
        return ["win-cpu-arm64"] if arm else ["win-vulkan-x64", "win-cpu-x64"]
    return ["ubuntu-vulkan-arm64", "ubuntu-arm64"] if arm else ["ubuntu-vulkan-x64", "ubuntu-x64"]


def pacchetti_visivi(sistema: str, processore: str) -> list[str]:
    """Come `pacchetti_adatti`, per stable-diffusion.cpp."""
    arm = processore.lower() in ("arm64", "aarch64")
    if sistema == "Darwin":
        return [r"Darwin-macOS-[\d.]+-arm64"] if arm else []
    if arm:
        return []
    if sistema == "Windows":
        return ["win-vulkan-x64", "win-cpu-x64"]
    return [r"Linux-Ubuntu-[\d.]+-x86_64-vulkan", r"Linux-Ubuntu-[\d.]+-x86_64"]


def pacchetti_sonori(sistema: str, processore: str) -> list[str]:
    """Come `pacchetti_adatti`, per audio.cpp. Le versioni portable vanno anche sui processori più vecchi."""
    arm = processore.lower() in ("arm64", "aarch64")
    if sistema == "Darwin":
        return ["macos-arm64-metal" if arm else "macos-x64-cpu"]
    if arm:
        return []
    return [f"{'windows' if sistema == 'Windows' else 'ubuntu'}-x64-{tipo}-portable" for tipo in ("vulkan", "cpu")]


def _rilasci(indirizzo: str, versione: str) -> list[dict]:
    try:
        return [_json(f"{indirizzo}/tags/{versione}")]
    except RuntimeError:  # quella provata non c'è più: meglio una recente che niente
        return _json(f"{indirizzo}?per_page=5")


# nome, pacchetti per questo computer, dove si leggono le versioni, cosa fare se non ce n'è una adatta
MOTORI = {"scrittura": ("llama.cpp", pacchetti_adatti, lambda: _json(GITHUB), "usa Ollama"),
          "visivi": ("stable-diffusion.cpp", pacchetti_visivi, lambda: _rilasci(GITHUB_VISIVI, VERSIONE_VISIVI), "usa ComfyUI"),
          "sonori": ("audio.cpp", pacchetti_sonori, lambda: _rilasci(GITHUB_SONORI, VERSIONE_SONORI), "usa una API")}


def installa_motore(quale: str = "scrittura") -> Path:
    with _installazione:
        if programma := motore(quale):
            return programma
        nome, pacchetti, leggi, altrimenti = MOTORI[quale]
        adatti = pacchetti(platform.system(), platform.machine())
        rilasci = leggi() if adatti else []
        for adatto in adatti:
            for rilascio in rilasci:
                pacco = next((a for a in rilascio["assets"] if re.search(rf"bin-{adatto}\.(zip|tar\.gz)$", a["name"])), None)
                if pacco:
                    return _estrai_motore(rilascio["tag_name"], pacco, quale)
        raise RuntimeError(f"{nome} non ha una versione pronta per questo computer ({platform.system()} {platform.machine()}): {altrimenti}")


def _apri_zip(archivio: Path, dove: Path) -> None:
    """Come extractall, ma tiene i permessi e i collegamenti: senza, su Mac e Linux il programma non parte."""
    with zipfile.ZipFile(archivio) as z:
        z.extractall(dove)
        if platform.system() == "Windows":
            return
        for voce in z.infolist():
            modo, file = voce.external_attr >> 16, dove / voce.filename
            if stat.S_ISLNK(modo):
                verso = z.read(voce).decode()
                if not (file.parent / verso).resolve().is_relative_to(dove.resolve()):
                    raise RuntimeError("il pacchetto del motore non è come me lo aspettavo: riprova più tardi")
                file.unlink()
                file.symlink_to(verso)
            elif modo & 0o111 and not voce.is_dir():
                file.chmod(0o755)


def _estrai_motore(versione: str, pacco: dict, quale: str = "scrittura") -> Path:
    casa = cartella() / ".motore"
    casa.mkdir(parents=True, exist_ok=True)
    archivio, provvisoria = casa / pacco["name"], casa / f"{versione}.parte"
    try:
        _scarica_file(pacco["browser_download_url"], archivio, pacco["size"], (pacco.get("digest") or "").removeprefix("sha256:"), {"fatti": 0, "ferma": False})
        shutil.rmtree(provvisoria, ignore_errors=True)
        if archivio.suffix == ".zip":
            _apri_zip(archivio, provvisoria)
        else:
            with tarfile.open(archivio) as t:
                t.extractall(provvisoria, filter="data")
        provvisoria.replace(casa / versione)
    finally:
        archivio.unlink(missing_ok=True)
    if not (programma := motore(quale)):
        raise RuntimeError("nel pacchetto del motore non trovo il programma: riprova più tardi")
    programma.chmod(programma.stat().st_mode | 0o111)
    return programma


# --- Accenderlo e spegnerlo ----------------------------------------------------

_acceso: dict | None = None
_accensione = threading.Lock()


def _porta_libera() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def accendi(id_modello: str, contesto: int) -> str:
    """L'indirizzo del motore col modello pronto. Se è già acceso con lo stesso modello risponde subito."""
    global _acceso
    with _accensione:
        if _acceso and _acceso["processo"].poll() is None and (_acceso["id"], _acceso["contesto"]) == (id_modello, contesto):
            return _acceso["url"]
        spegni()
        voce = trova(id_modello)
        if not voce:
            raise RuntimeError("il modello scelto non è più sul computer: scaricane uno dalla pagina Modelli")
        programma, casa, porta = installa_motore(), _casa(voce["repo"]), _porta_libera()
        occhi = next((casa / Path(p["percorso"]).name for p in voce["parti"] if "mmproj" in p["percorso"].lower()), None)
        comando = [str(programma), "-m", str(casa / Path(voce["file"]).name), "--host", "127.0.0.1", "--port", str(porta), "-c", str(contesto),
                   "--parallel", "1", "--reasoning", "off", "--no-ui",
                   "--sleep-idle-seconds", "600",  # dopo dieci minuti fermo libera la memoria
                   *(["--mmproj", str(occhi)] if occhi else [])]
        registro = cartella() / ".motore" / "registro.txt"
        with registro.open("w", encoding="utf-8") as uscita:
            processo = subprocess.Popen(comando, stdout=uscita, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
        _acceso = {"id": id_modello, "contesto": contesto, "url": f"http://127.0.0.1:{porta}", "processo": processo}
        scadenza = time.time() + 15 * 60  # da un disco lento un modello grande ci mette minuti
        while time.time() < scadenza:
            if processo.poll() is not None:
                ultime = " ".join(registro.read_text(encoding="utf-8", errors="replace").splitlines()[-3:])[-300:]
                _acceso = None
                raise RuntimeError(f"il modello non si è acceso, forse la memoria non basta: prova una versione più leggera ({ultime})")
            try:
                with _apri(_acceso["url"] + "/health", attesa=5):
                    return _acceso["url"]
            except OSError:  # 503 finché carica
                time.sleep(0.5)
        spegni()
        raise RuntimeError("il modello ci mette troppo ad accendersi: prova una versione più leggera")


# --- Immagini, video e audio: un lavoro alla volta ------------------------------

_scritture = threading.Condition()
_in_scrittura = 0
_turno = threading.Lock()
_lavoro: subprocess.Popen | None = None
PASSO = re.compile(r"(\d+)/(\d+) - ([\d.]+)(s/it|it/s)")


@contextlib.contextmanager
def in_scrittura():
    """Mentre un agente scrive il suo modello non si può spegnere per far posto a tavole e clip."""
    global _in_scrittura
    with _scritture:
        _in_scrittura += 1
    try:
        yield
    finally:
        with _scritture:
            _in_scrittura -= 1
            _scritture.notify_all()


def smetti_di_scrivere() -> None:
    """Spegne il modello che scrive, se non sta scrivendo anche per un altro film."""
    if _in_scrittura <= 1:
        spegni()


def genera(id_modello: str, uscita: Path, log=print, **richiesta) -> None:
    """Una tavola, una clip, una voce, un suono o un brano. Lancia RuntimeError con una frase da mostrare all'utente."""
    global _lavoro
    voce = trova(id_modello)
    if not voce or voce["tipo"] == "scrittura":
        raise RuntimeError("il modello scelto non è più sul computer: scaricane uno dalla pagina Modelli")
    quale = motore_di(voce["tipo"])
    programma = installa_motore(quale)
    if quale == "sonori":
        fam = sonori.famiglia(voce["famiglia"])
        comando = [str(programma), *sonori.argomenti(fam, str(_percorso(voce["repo"], voce["parti"][0])), str(uscita), **richiesta)]
    else:
        fam = visivi.famiglia(voce["famiglia"])
        pezzi = {p["opzione"]: str(_percorso(voce["repo"], p)) for p in voce["parti"]}
        comando = [str(programma), *visivi.argomenti(fam, pezzi, uscita=str(uscita), seme=random.randrange(2**31), **richiesta)]
    while not _turno.acquire(timeout=0.5):
        fermate.controlla()
    try:
        with _scritture:
            while not _scritture.wait_for(lambda: not _in_scrittura, timeout=0.5):
                fermate.controlla()
            spegni()  # in memoria non ci stanno tutti e due
        fermate.controlla()
        uscita.unlink(missing_ok=True)
        _lavoro = questo = subprocess.Popen(comando, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL)
        righe, resto = [], ""
        passi, a_due = fam.get("passi", 0), "--high-noise-diffusion-model" in comando
        sono_passi = lambda tutti: tutti == passi or (a_due and tutti < passi)  # gli altri conteggi sono file letti e pezzi di immagine
        try:
            with fermate.spegnendo(questo.kill):
                while pezzo := _lavoro.stdout.read1(4096):
                    *nuove, resto = re.split(r"[\r\n]+", resto + pezzo.decode(errors="replace"))
                    righe = [*righe, *(r for r in nuove if r.strip())][-40:]
                    for p in filter(None, map(PASSO.search, nuove)):
                        dice = tempi.passi if sono_passi(int(p[2])) else tempi.compone
                        dice(int(p[1]), int(p[2]), float(p[3]) if p[4] == "s/it" else 1 / max(float(p[3]), 0.001))
                codice = _lavoro.wait()
        except fermate.Interrotto:
            questo.kill()
            questo.wait()
            raise
        finally:
            _lavoro.stdout.close()
            _lavoro = None
        with (cartella() / ".motore" / f"registro-{quale}.txt").open("w", encoding="utf-8") as f:
            f.write("\n".join([*righe, resto]))
    finally:
        _turno.release()
    if codice and fermate.richiesta():
        uscita.unlink(missing_ok=True)
        raise fermate.Interrotto
    if codice or not uscita.exists() or not uscita.stat().st_size:
        errori = [r for r in righe if re.search(r"error|failed", r, re.I)] or righe
        if codice < 0 or re.search(r"alloc|out of memory|insufficient memory", " ".join(errori), re.I):
            raise RuntimeError("il lavoro si è interrotto, probabilmente la memoria non basta: chiudi altri programmi o scegli un modello più leggero")
        raise RuntimeError(f"il modello non ce l'ha fatta: {' '.join(errori[-2:])[-300:] or 'nessun messaggio'}")


def spegni_tutto() -> None:
    if _lavoro and _lavoro.poll() is None:
        _lavoro.terminate()
    spegni()


def spegni() -> None:
    global _acceso
    if _acceso and _acceso["processo"].poll() is None:
        _acceso["processo"].terminate()
        try:
            _acceso["processo"].wait(10)
        except subprocess.TimeoutExpired:
            _acceso["processo"].kill()
    _acceso = None


atexit.register(spegni_tutto)
