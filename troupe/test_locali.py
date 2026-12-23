"""Prove dei modelli locali con server finti: non serve avere Ollama o ComfyUI.

    python -m unittest test_locali
"""

import base64
import hashlib
import io
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
import unittest
import zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from unittest import mock

import app
import audio
import fermate
import flussi
import modelli
import motori
import ritocchi
import studio
import fornitori
import istruzioni
import sonori
import tempi
import testo_locale
import visivi


def nodo(classe, titolo="", **ingressi):
    return {"class_type": classe, "inputs": ingressi, "_meta": {"title": titolo or classe}}


def immagine():
    return {"3": nodo("KSampler", seed=1, steps=8, positive=["6", 0], negative=["7", 0], latent_image=["5", 0], model=["4", 0]),
            "4": nodo("UNETLoader", unet_name="m"), "5": nodo("EmptyLatentImage", width=1024, height=1024, batch_size=1),
            "7": nodo("CLIPTextEncode", text="brutto", clip=["4", 1]), "6": nodo("CLIPTextEncode", text="gatto", clip=["4", 1]),
            "9": nodo("SaveImage", images=["3", 0], filename_prefix="x")}


def wan(fine=False):
    """Da immagine a video, stile Wan: il prompt passa per il nodo che prende anche la tavola."""
    extra = {"end_image": ["12", 0]} if fine else {}
    f = {"3": nodo("KSamplerAdvanced", noise_seed=["20", 0], positive=["8", 0], negative=["8", 1], latent_image=["8", 2]),
         "20": nodo("PrimitiveInt", value=5),
         "8": nodo("WanFirstLastFrameToVideo" if fine else "WanImageToVideo", width=832, height=480, length=81, batch_size=1,
                   positive=["6", 0], negative=["7", 0], start_image=["11", 0], **extra),
         "7": nodo("CLIPTextEncode", text="brutto"), "6": nodo("CLIPTextEncode", text=["21", 0]),
         "21": nodo("PrimitiveStringMultiline", value="cammina"),
         "11": nodo("LoadImage", image="a.png"), "30": nodo("CreateVideo", images=["3", 0], fps=16), "31": nodo("SaveVideo", video=["30", 0])}
    if fine:
        f = {"12": nodo("LoadImage", image="b.png"), **f}  # prima dell'altra: conta il collegamento, non l'ordine
    return f


def flux():
    """Niente KSampler: il prompt si trova dal guider, i semi e le misure in nodi a parte."""
    return {"1": nodo("SamplerCustomAdvanced", noise=["2", 0], guider=["3", 0], latent_image=["5", 0]),
            "2": nodo("RandomNoise", noise_seed=9), "3": nodo("BasicGuider", conditioning=["4", 0]),
            "4": nodo("FluxGuidance", guidance=3.5, conditioning=["6", 0]),
            "6": nodo("CLIPTextEncodeFlux", clip_l="a", t5xxl="a", guidance=3.5),
            "5": nodo("EmptySD3LatentImage", width=["7", 0], height=["8", 0], batch_size=1),
            "7": nodo("PrimitiveInt", value=1024), "8": nodo("PrimitiveInt", value=1024),
            "10": nodo("ModelSamplingFlux", width=1024, height=1024), "9": nodo("SaveImage", images=["1", 0])}


istruzioni.FILE = Path(tempfile.gettempdir()) / "troupe-prova-senza-istruzioni.json"  # le prove non guardano quelle di chi usa Troupe


class Flussi(unittest.TestCase):
    def test_immagine(self):
        f = flussi.prepara(immagine(), "un cane", "16:9")
        self.assertEqual(f["6"]["inputs"]["text"], "un cane")
        self.assertEqual(f["7"]["inputs"]["text"], "brutto")
        self.assertNotEqual(f["3"]["inputs"]["seed"], 1)
        l, a = f["5"]["inputs"]["width"], f["5"]["inputs"]["height"]
        self.assertAlmostEqual(l / a, 16 / 9, delta=0.08)
        self.assertLess(abs(l * a / 1024**2 - 1), 0.06)

    def test_video_da_immagine(self):
        punti = flussi.analizza(wan())
        self.assertEqual((punti["tipo"], punti["partenza"], punti["fine"]), ("video", "11", None))
        self.assertEqual(flussi.durate(punti), [2, 3, 4, 5])
        f = flussi.prepara(wan(), "corre", "9:16", 3, "t.jpg")
        self.assertEqual(f["21"]["inputs"]["value"], "corre")
        self.assertEqual(f["11"]["inputs"]["image"], "t.jpg")
        self.assertEqual(f["8"]["inputs"]["length"], 49)
        self.assertNotEqual(f["20"]["inputs"]["value"], 5)
        self.assertLess(f["8"]["inputs"]["width"], f["8"]["inputs"]["height"])
        self.assertEqual(flussi.prepara(wan(), "x", "16:9", 10, "t")["8"]["inputs"]["length"], 81)

    def test_ultimo_fotogramma(self):
        punti = flussi.analizza(wan(fine=True))
        self.assertEqual((punti["partenza"], punti["fine"]), ("11", "12"))
        self.assertEqual(flussi.prepara(wan(True), "x", "16:9", 5, "t", "z")["12"]["inputs"]["image"], "z")
        self.assertNotIn("end_image", flussi.prepara(wan(True), "x", "16:9", 5, "t")["8"]["inputs"])

    def test_flux(self):
        f = flussi.prepara(flux(), "un cane", "9:16")
        self.assertEqual((f["6"]["inputs"]["clip_l"], f["6"]["inputs"]["t5xxl"]), ("un cane", "un cane"))
        self.assertEqual(f["7"]["inputs"]["value"], f["10"]["inputs"]["width"])
        self.assertLess(f["7"]["inputs"]["value"], f["8"]["inputs"]["value"])

    def test_titolo_a_mano(self):
        f = immagine()
        f["3"]["class_type"] = "Misterioso"
        with self.assertRaisesRegex(flussi.FlussoNonValido, "troupe:prompt"):
            flussi.analizza(f)
        f["6"]["_meta"]["title"] = "troupe:prompt"
        self.assertEqual(flussi.analizza(f)["prompt"], [("6", "text")])

    def test_non_validi(self):
        for f, motivo in (({"nodes": [], "links": []}, "Export"), ([], "API"), ({"1": {"a": 1}}, "API"),
                          ({k: v for k, v in immagine().items() if k != "9"}, "salva")):
            with self.assertRaisesRegex(flussi.FlussoNonValido, motivo):
                flussi.analizza(f)


class ServerFinto(unittest.TestCase):
    """Ogni prova dà le risposte: {(metodo, inizio del percorso): funzione(corpo) -> (codice, byte)}"""

    def servi(self, risposte):
        self.richieste = []
        prova = self

        class Gestore(BaseHTTPRequestHandler):
            def rispondi(self):
                corpo = self.rfile.read(int(self.headers.get("Content-Length") or 0))
                prova.richieste.append((self.path, corpo))
                f = next((f for (m, p), f in risposte.items() if m == self.command and self.path.startswith(p)), None)
                codice, dati = f(corpo) if f else (404, b"{}")
                self.send_response(codice)
                self.end_headers()
                self.wfile.write(dati if isinstance(dati, bytes) else json.dumps(dati).encode())

            do_GET = do_POST = rispondi

            def log_message(self, *a):
                pass

        server = ThreadingHTTPServer(("127.0.0.1", 0), Gestore)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        return f"http://127.0.0.1:{server.server_port}"

    def ambiente(self, **valori):
        p = mock.patch.dict(os.environ, valori)
        p.start()
        self.addCleanup(studio.ricarica_impostazioni)
        self.addCleanup(p.stop)
        studio.ricarica_impostazioni()

    def inviato(self, percorso):
        return [json.loads(c) for p, c in self.richieste if p.startswith(percorso)]


class Scrittura(ServerFinto):
    def ollama(self, risposte, capacita=("completion", "thinking")):
        coda = list(risposte)
        url = self.servi({("GET", "/api/tags"): lambda c: (200, {"models": [{"name": "m:9b", "size": 6e9}]}),
                          ("POST", "/api/show"): lambda c: (200, {"capabilities": list(capacita)}),
                          ("POST", "/api/chat"): lambda c: (200, {"message": {"content": coda.pop(0)}, "prompt_eval_count": 7, "eval_count": 3})})
        self.ambiente(TROUPE_PROVIDER="locale", TROUPE_LOCALE_DOVE="server", TROUPE_LOCALE_URL=url + "/v1", TROUPE_LOCALE_MODELLO="m:9b", TROUPE_LOCALE_CONTESTO="16384")
        p = mock.patch.object(studio.consumi, "registra")
        self.registra = p.start()
        self.addCleanup(p.stop)

    def test_ollama(self):
        self.ollama(["non è json", '<think>mah {</think>{"a": 1} fine'])
        self.assertEqual(testo_locale.elenca_modelli()[0]["nota"], "6.0 GB")
        self.assertEqual(studio.chiedi_json("s", "m"), {"a": 1})
        corpo = self.inviato("/api/chat")[-1]
        self.assertEqual((corpo["options"]["num_ctx"], corpo["think"], corpo["format"]), (16384, False, "json"))
        self.registra.assert_called_with("locale", "m:9b", 7, 3, None)

    def test_senza_vista_l_agente_lavora_lo_stesso(self):
        self.ollama(['{"x": 1}'])
        with tempfile.TemporaryDirectory() as tmp:
            foto = Path(tmp) / "f.jpg"
            foto.write_bytes(b"x")
            bibbia = {"materiali": [{"tipo": "immagine", "uso": "stile", "file": "f.jpg"}]}
            with mock.patch.object(studio, "immagine_per_agenti", return_value=foto):
                studio.esegui_agente({"chiave": "luci", "nome": "Prova", "compito": "", "vede": ["stile"]}, bibbia, cartella=Path(tmp))
        self.assertEqual(bibbia["luci"], {"x": 1})
        self.assertNotIn("IMMAGINI ALLEGATE", self.inviato("/api/chat")[0]["messages"][1]["content"])

    def test_con_vista(self):
        self.ollama(['{"ok": true}'], ("completion", "vision"))
        with tempfile.NamedTemporaryFile(suffix=".jpg") as f:
            studio.chiedi_json("s", "m", [Path(f.name)])
        self.assertEqual(len(self.inviato("/api/chat")[0]["messages"][1]["images"]), 1)

    def test_testo_troppo_lungo(self):
        self.ollama([])
        with self.assertRaisesRegex(RuntimeError, "Memoria di lavoro"):
            studio.chiedi_json("s", "m" * 60000)

    def test_compatibile_openai(self):
        url = self.servi({("GET", "/v1/models"): lambda c: (200, {"data": [{"id": "q"}]}),
                          ("POST", "/v1/chat/completions"): lambda c: (400, {"error": "model does not support images"}) if b"image_url" in c
                          else (200, {"choices": [{"message": {"content": '```json\n{"a": 2}\n```'}, "finish_reason": "stop"}]})})
        self.ambiente(TROUPE_PROVIDER="locale", TROUPE_LOCALE_DOVE="server", TROUPE_LOCALE_URL=url, TROUPE_LOCALE_MODELLO="q")
        self.assertEqual(testo_locale.elenca_modelli()[0]["id"], "q")
        with mock.patch.object(studio.consumi, "registra"):
            self.assertEqual(studio.chiedi_json("s", "m"), {"a": 2})
        with self.assertRaises(testo_locale.SenzaVista):
            testo_locale.chiedi("s", "m", [("image/jpeg", "eA==")])

    def test_mai_su_un_ai_a_pagamento(self):
        self.ambiente(TROUPE_PROVIDER="locale", TROUPE_LOCALE_MODELLO="", ANTHROPIC_API_KEY="finta")
        self.assertIsNone(studio.fornitore_attivo())

    def test_spento(self):
        self.ambiente(TROUPE_LOCALE_DOVE="server", TROUPE_LOCALE_URL="http://127.0.0.1:9", TROUPE_LOCALE_MODELLO="q")
        with self.assertRaisesRegex(RuntimeError, "non risponde"):
            testo_locale.chiedi("s", "m")


# Un llama-server che risponde come quello vero, per il poco che serve
MOTORE_FINTO = f"""#!{sys.executable}
import json, sys
from http.server import *
class G(BaseHTTPRequestHandler):
    def r(self):
        c = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        self.send_response(200); self.end_headers()
        testo = json.dumps({{"argomenti": sys.argv[1:], "corpo": json.loads(c or b"0")}})
        self.wfile.write(json.dumps({{"choices": [{{"message": {{"content": testo}}, "finish_reason": "stop"}}]}}).encode())
    do_GET = do_POST = r
    def log_message(self, *a): pass
if "rotto" in sys.argv[2]: sys.exit("memoria finita")
HTTPServer(("127.0.0.1", int(sys.argv[sys.argv.index("--port") + 1])), G).serve_forever()
"""


class Archivio(ServerFinto):
    PESI, OCCHI = os.urandom(3_000_000), os.urandom(50_000)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(modelli.spegni)
        self.addCleanup(modelli.scaricamenti.clear)
        self.casa = Path(tmp.name)
        self.ambiente(TROUPE_CARTELLA_MODELLI=tmp.name, TROUPE_PROVIDER="locale", TROUPE_LOCALE_DOVE="troupe", TROUPE_LOCALE_CONTESTO="16384")
        for nome, valore in (("MARGINE_DISCO", 0), ("BLOCCO", 65536)):
            p = mock.patch.object(modelli, nome, valore)
            p.start()
            self.addCleanup(p.stop)

    def hub(self, file, cadute=0, rovina=False, attesa=0.0, pezzi=True):
        """Hugging Face e GitHub insieme. `cadute`: quante volte la connessione si interrompe a metà file."""
        prova, self.riprese, self.cadute = self, [], cadute
        tar = io.BytesIO()
        with tarfile.open(fileobj=tar, mode="w:gz") as t:
            info = tarfile.TarInfo("llama-b1/llama-server")
            info.size, info.mode = len(MOTORE_FINTO), 0o755
            t.addfile(info, io.BytesIO(MOTORE_FINTO.encode()))
        pacco = tar.getvalue()

        class Gestore(BaseHTTPRequestHandler):
            def do_GET(self):
                percorso = self.path.split("?")[0]
                if "/resolve/main/" in percorso:
                    return self.pesi(file[percorso.split("/resolve/main/")[1]])
                nome = f"llama-b1-bin-{modelli.pacchetti_adatti(platform.system(), platform.machine())[-1]}.tar.gz"
                dati = (pacco if percorso == "/pacco" else json.dumps(
                    [{"tag_name": "b1", "assets": [{"name": nome, "size": len(pacco), "browser_download_url": f"{prova.url}/pacco",
                                                     "digest": "sha256:" + hashlib.sha256(pacco).hexdigest()}]}] if percorso == "/rilasci"
                    else [{"path": n, "size": len(d), "lfs": {"oid": hashlib.sha256(d).hexdigest()}} for n, d in file.items()] if percorso.endswith("/tree/main")
                    else {"tags": ["license:mit"]}).encode())
                self.send_response(200)
                self.end_headers()
                self.wfile.write(dati)

            def pesi(self, dati):
                da, a = (self.headers.get("Range") or "bytes=0-")[6:].split("-") if pezzi else ("0", "")
                da, dati = int(da), dati[:int(a) + 1] if a else dati
                prova.riprese.append(da)
                self.send_response(206 if da or a else 200)
                self.send_header("Content-Length", str(len(dati) - da))
                self.end_headers()
                dati = bytes(len(dati)) if rovina else dati
                fine = len(dati)
                if prova.cadute and len(dati) > 100_000:
                    prova.cadute -= 1
                    fine = da + (len(dati) - da) // 2
                for i in range(da, fine, 100_000):
                    try:
                        self.wfile.write(dati[i:min(i + 100_000, fine)])
                    except OSError:
                        return
                    time.sleep(attesa)

            def log_message(self, *a):
                pass

        server = ThreadingHTTPServer(("127.0.0.1", 0), Gestore)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        self.url = f"http://127.0.0.1:{server.server_port}"
        for nome, valore in (("HF", self.url), ("GITHUB", self.url + "/rilasci")):
            p = mock.patch.object(modelli, nome, valore)
            p.start()
            self.addCleanup(p.stop)

    def scarica(self, file="M-Q4_K_M.gguf", repo="chi/M-GGUF"):
        stato = modelli.scarica(repo, file)
        stato["pausa"] = 0
        self.aspetta(lambda: stato["id"] not in modelli.scaricamenti or stato["stato"] not in ("in_corso", "in_coda"))
        return stato

    def aspetta(self, condizione):
        scadenza = time.time() + 15
        while not condizione():
            self.assertLess(time.time(), scadenza, "ci mette troppo")
            time.sleep(0.02)

    def test_versioni(self):
        self.hub({"M-Q8_0.gguf": b"x" * 9, "M-UD-Q4_K_M.gguf": b"x" * 5, "mmproj-F32.gguf": b"x" * 4, "mmproj-F16.gguf": b"x" * 2, "mmproj-BF16.gguf": b"x" * 2,
                  "G/M-BF16-00001-of-00002.gguf": b"x" * 9, "G/M-BF16-00002-of-00002.gguf": b"x" * 9, "M-F16-00001-of-00003.gguf": b"x", "imatrix.gguf": b"x"})
        v = modelli.versioni("chi/M-GGUF")["versioni"]
        self.assertEqual([(x["nome"], x["byte"], x["consigliata"]) for x in v], [("UD-Q4_K_M", 7, True), ("Q8_0", 11, False), ("BF16", 20, False)])
        self.assertEqual([p["percorso"] for p in v[0]["parti"]], ["M-UD-Q4_K_M.gguf", "mmproj-F16.gguf"])
        with self.assertRaises(ValueError):
            modelli.versioni("../../etc")

    @unittest.skipIf(platform.system() == "Windows", "il motore finto è uno script Unix")
    def test_scarica_e_scrive(self):
        self.hub({"M-Q4_K_M.gguf": self.PESI, "mmproj-F16.gguf": self.OCCHI}, cadute=2)
        self.assertEqual(self.scarica()["errore"], "")
        self.assertEqual((self.casa / "chi__M-GGUF" / "M-Q4_K_M.gguf").read_bytes(), self.PESI)
        self.assertGreater(self.riprese[1], 0)  # riprende, non ricomincia
        self.assertFalse(list(self.casa.rglob("*.parte")) + list(self.casa.rglob("*.sospeso")))
        voce, = testo_locale.elenca_modelli()
        self.ambiente(TROUPE_LOCALE_MODELLO=voce["id"])
        self.assertEqual(studio.fornitore_attivo(), "locale")
        with mock.patch.object(studio.consumi, "registra"):
            esito = studio.chiedi_json("s", "m")
        self.assertIn("--mmproj", esito["argomenti"])
        self.assertEqual(esito["argomenti"][esito["argomenti"].index("-c") + 1], "16384")
        self.assertEqual(esito["corpo"]["response_format"], {"type": "json_object"})
        processo = modelli._acceso["processo"]
        modelli.accendi(voce["id"], 16384)
        self.assertIs(modelli._acceso["processo"], processo)  # non si riaccende a ogni domanda
        modelli.elimina(voce["id"])
        self.assertIsNotNone(processo.poll())
        self.assertFalse((self.casa / "chi__M-GGUF").exists())

    @unittest.skipIf(platform.system() == "Windows", "il motore finto è uno script Unix")
    def test_non_si_accende(self):
        self.hub({"rotto-Q4_K_M.gguf": b"x" * 9})
        self.scarica("rotto-Q4_K_M.gguf")
        with self.assertRaisesRegex(RuntimeError, "più leggera.*memoria finita"):
            modelli.accendi("chi/M-GGUF/rotto-Q4_K_M.gguf", 16384)

    def test_senza_occhi(self):
        self.hub({"M-Q4_K_M.gguf": b"x" * 9})
        self.scarica()
        self.ambiente(TROUPE_LOCALE_MODELLO="chi/M-GGUF/M-Q4_K_M.gguf")
        with self.assertRaises(testo_locale.SenzaVista):
            testo_locale.chiedi("s", "m", [("image/jpeg", "eA==")])

    def test_ferma_riavvia_riprendi(self):
        self.hub({"M-Q4_K_M.gguf": self.PESI}, attesa=0.02)
        stato = modelli.scarica("chi/M-GGUF", "M-Q4_K_M.gguf")
        with self.assertRaisesRegex(ValueError, "già"):
            modelli.scarica("chi/M-GGUF", "M-Q4_K_M.gguf")
        self.aspetta(lambda: stato["fase"] == "scarico" and stato["fatti"] > 500_000)
        modelli.ferma(stato["id"])
        self.aspetta(lambda: stato["stato"] == "fermo")
        modelli.scaricamenti.clear()  # come dopo un riavvio
        ripreso, = modelli.elenco_scaricamenti()
        self.assertEqual(ripreso["stato"], "fermo")
        self.assertGreater(ripreso["fatti"], 500_000)
        self.scarica()
        self.assertGreater(self.riprese[-1], 0)
        self.assertEqual(len(modelli.scaricati()), 1)

    def test_coda(self):
        self.hub({"M-Q4_K_M.gguf": self.PESI, "M-Q5_K_M.gguf": self.PESI, "M-Q8_0.gguf": self.PESI, "mmproj-F16.gguf": b"y" * 5}, attesa=0.02)
        uno, due, tre = (modelli.scarica("chi/M-GGUF", f"M-{q}.gguf") for q in ("Q4_K_M", "Q5_K_M", "Q8_0"))
        self.assertEqual([s["stato"] for s in (uno, due, tre)], ["in_corso", "in_coda", "in_coda"])
        with self.assertRaisesRegex(ValueError, "già"):
            modelli.scarica("chi/M-GGUF", "M-Q5_K_M.gguf")
        self.aspetta(lambda: uno["fase"] == "scarico" and uno["fatti"] > 500_000)
        modelli.anticipa(tre["id"])
        self.aspetta(lambda: tre["stato"] == "in_corso")
        self.assertEqual([s["id"] for s in modelli.elenco_scaricamenti()], [tre["id"], uno["id"], due["id"]])
        self.assertEqual((uno["stato"], uno["ferma"]), ("in_coda", False))
        modelli.ferma(due["id"])
        self.assertEqual(due["stato"], "fermo")
        self.aspetta(lambda: list(modelli.scaricamenti) == [due["id"]])
        self.assertTrue(any(r > 400_000 for r in self.riprese))  # il primo ha ripreso da dove era
        self.assertEqual(len(modelli.scaricati()), 2)

    def test_a_pezzi(self):
        with mock.patch.object(modelli, "PEZZO", 300_000):
            self.hub({"M-Q4_K_M.gguf": self.PESI}, cadute=3, attesa=0.02)
            stato = modelli.scarica("chi/M-GGUF", "M-Q4_K_M.gguf")
            stato["pausa"] = 0
            self.aspetta(lambda: stato["fase"] == "scarico" and stato["fatti"] > 1_000_000)
            modelli.ferma(stato["id"])
            self.aspetta(lambda: stato["stato"] == "fermo")
            avuti = (self.casa / "chi__M-GGUF" / "M-Q4_K_M.gguf.parte").read_bytes()
            self.assertTrue(avuti and self.PESI.startswith(avuti))  # sul disco solo roba in ordine
            self.assertEqual(self.scarica()["errore"], "")  # l'impronta torna
            self.assertIn(len(avuti), self.riprese)
        self.assertEqual((self.casa / "chi__M-GGUF" / "M-Q4_K_M.gguf").read_bytes(), self.PESI)

    def test_server_senza_pezzi(self):
        with mock.patch.object(modelli, "PEZZO", 300_000):
            self.hub({"M-Q4_K_M.gguf": self.PESI}, pezzi=False)
            self.assertEqual(self.scarica()["errore"], "")

    def test_un_errore_non_blocca_la_coda(self):
        self.hub({"M-Q4_K_M.gguf": self.PESI, "M-Q8_0.gguf": self.PESI}, rovina=True)
        uno, due = (modelli.scarica("chi/M-GGUF", f"M-{q}.gguf") for q in ("Q4_K_M", "Q8_0"))
        self.aspetta(lambda: uno["stato"] == due["stato"] == "errore")

    def test_rinuncia_tiene_gli_altri(self):
        self.hub({"M-Q4_K_M.gguf": b"x" * 9, "M-Q8_0.gguf": self.PESI, "mmproj-F16.gguf": b"y" * 5}, attesa=0.02)
        self.scarica()
        stato = modelli.scarica("chi/M-GGUF", "M-Q8_0.gguf")
        self.aspetta(lambda: stato["fase"] == "scarico" and stato["fatti"] > 200_000)
        modelli.ferma(stato["id"])
        self.aspetta(lambda: stato["stato"] == "fermo")
        modelli.butta(stato["id"])
        self.assertEqual(sorted(f.name for f in (self.casa / "chi__M-GGUF").iterdir()), ["M-Q4_K_M.gguf", "M-Q4_K_M.json", "mmproj-F16.gguf"])

    def test_file_rovinato(self):
        self.hub({"M-Q4_K_M.gguf": self.PESI}, rovina=True)
        self.assertIn("rovinato", self.scarica()["errore"])
        self.assertEqual(modelli.scaricati(), [])

    def test_disco_pieno(self):
        self.hub({"M-Q4_K_M.gguf": self.PESI})
        with mock.patch.object(modelli, "spazio_libero", return_value=10), self.assertRaisesRegex(ValueError, "spazio"):
            modelli.scarica("chi/M-GGUF", "M-Q4_K_M.gguf")

    def test_pacchetti(self):
        self.assertEqual(modelli.pacchetti_adatti("Windows", "AMD64")[0], "win-vulkan-x64")
        self.assertEqual(modelli.pacchetti_adatti("Linux", "aarch64")[-1], "ubuntu-arm64")
        self.assertEqual(modelli.pacchetti_adatti("Darwin", "arm64"), ["macos-arm64"])


# Un sd-cli che fa un file vero (con ffmpeg) e scrive l'avanzamento come quello buono
SD_FINTO = f"""#!{sys.executable}
import json, subprocess, sys
a = sys.argv[1:]
v = lambda k: a[a.index(k) + 1]
if "esplodi" in v("-p"): sys.exit("[ERROR] ggml: failed to allocate buffer")
for n in range(1, int(v("--steps")) + 1): print(f"\\r  |==>| {{n}}/{{v('--steps')}} - 1.50s/it", end="", flush=True)
video = "-M" in a
durata = ["-t", str(int(v("--video-frames")) / int(v("--fps"))), "-c:v", "mjpeg"] if video else ["-frames:v", "1"]
suono = ["-f", "lavfi", "-i", "sine"] if "--audio-vae" in a else []
subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "lavfi", "-i", f"testsrc=s={{v('-W')}}x{{v('-H')}}:r={{v('--fps') if video else 1}}", *suono, *durata, v("-o")], check=True)
open(__file__ + ".json", "w").write(json.dumps(a))
"""


class Visivi(ServerFinto):
    """I modelli per immagini e video: pezzi da più repo, condivisi, e il programma che li fa girare."""
    KLEIN, ZETA, FAST = "chi/FLUX.2-klein-4B-GGUF", "chi/Z-Image-Turbo-GGUF", "chi/FastWan2.2-TI2V-5B-GGUF"
    LTX = "chi/LTX-2.5-GGUF"

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(modelli.scaricamenti.clear)
        self.casa, self.chiesti = Path(tmp.name) / "m", []
        self.casa.mkdir()
        self.film = Path(tmp.name) / "film"
        self.film.mkdir()
        self.ambiente(TROUPE_CARTELLA_MODELLI=str(self.casa), TROUPE_LOCALE_RISOLUZIONE="svelta")
        repo = {self.KLEIN: ["k-Q4_0.gguf", "k-Q8_0.gguf"], self.ZETA: ["z-Q4_K.gguf"], self.FAST: ["f-q6_k.gguf"],
                "chi/Wan2.2-I2V-A14B-GGUF": ["LowNoise/w-LowNoise-Q4_K_S.gguf", "HighNoise/w-HighNoise-Q4_K_S.gguf", "LowNoise/w-LowNoise-Q8_0.gguf"],
                self.LTX: ["l-dev-Q4_K_M.gguf", "distilled/l-distilled-Q4_K_M.gguf"]}
        for fam in visivi.FAMIGLIE:
            for _, r, percorso, _ in fam["pezzi"]:
                repo.setdefault(r, []).append(percorso)
        dati = lambda r, f: f"{r}/{f}".encode() * 50
        zip_, prova = io.BytesIO(), self
        with zipfile.ZipFile(zip_, "w") as z:
            info = zipfile.ZipInfo("sd-cli")
            info.external_attr = 0o100755 << 16
            z.writestr(info, SD_FINTO)
            info = zipfile.ZipInfo("libsd.so")
            info.external_attr = 0o120777 << 16
            z.writestr(info, "sd-cli")
        pacco = zip_.getvalue()
        nome = {"Darwin": "sd-master-1-bin-Darwin-macOS-26.7.3-arm64.zip", "Linux": "sd-master-1-bin-Linux-Ubuntu-24.04-x86_64.zip"}.get(platform.system(), "")

        class Gestore(BaseHTTPRequestHandler):
            def do_GET(self):
                p = self.path.split("?")[0]
                if "/resolve/main/" in p:
                    r, f = p[1:].split("/resolve/main/")
                    prova.chiesti.append(Path(f).name)
                    corpo = dati(r, f)
                elif p.endswith("/tree/main"):
                    r = p.removeprefix("/api/models/").removesuffix("/tree/main")
                    corpo = json.dumps([{"type": "file", "path": f, "size": len(dati(r, f)), "lfs": {"oid": hashlib.sha256(dati(r, f)).hexdigest()}}
                                        for f in dict.fromkeys(repo[r])]).encode()
                elif p == "/pacco":
                    corpo = pacco
                elif p.startswith("/sd/tags/"):
                    corpo = json.dumps({"tag_name": "master-1", "assets": [{"name": nome, "size": len(pacco), "browser_download_url": f"{prova.url}/pacco"}]}).encode()
                elif p == "/api/models":
                    corpo = json.dumps([{"id": r} for r in (*(r for r in repo if r.startswith("chi/")), "chi/FLUX.2-klein-4B-text-encoder-GGUF")]).encode()
                else:
                    corpo = b'{"tags": ["license:mit"]}'
                self.send_response(200)
                self.end_headers()
                self.wfile.write(corpo)

            def log_message(self, *a):
                pass

        server = ThreadingHTTPServer(("127.0.0.1", 0), Gestore)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        self.url = f"http://127.0.0.1:{server.server_port}"
        for chiave, valore in (("HF", self.url), ("GITHUB_VISIVI", self.url + "/sd"), ("MARGINE_DISCO", 0)):
            p = mock.patch.object(modelli, chiave, valore)
            p.start()
            self.addCleanup(p.stop)
        self.motore, self.detto = motori.MOTORI["troupe"], []

    def scarica(self, repo, file):
        stato = modelli.scarica(repo, file)
        scadenza = time.time() + 15
        while stato["id"] in modelli.scaricamenti and stato["stato"] == "in_corso":
            self.assertLess(time.time(), scadenza)
            time.sleep(0.02)
        self.assertEqual(stato["errore"], "")
        return stato["id"]

    def comando(self):
        return json.loads(Path(str(modelli.motore("visivi")) + ".json").read_text())

    def test_versioni_e_ricerca(self):
        v = modelli.versioni("chi/Wan2.2-I2V-A14B-GGUF")["versioni"]
        self.assertEqual([x["nome"] for x in v], ["Q4_K_S"])  # la Q8 non ha il suo gemello
        self.assertEqual([p["opzione"] for p in v[0]["parti"]], ["--diffusion-model", "--high-noise-diffusion-model", "--t5xxl", "--vae"])
        self.assertEqual({m["repo"] for m in modelli.cerca("x", "immagini")}, {self.KLEIN, self.ZETA})
        self.assertEqual({m["repo"] for m in modelli.cerca("", "immagini")}, {self.KLEIN, self.ZETA})  # senza parole: i più scaricati
        self.assertEqual({m["repo"] for m in modelli.cerca("x", "video")}, {self.FAST, self.LTX, "chi/Wan2.2-I2V-A14B-GGUF"})

    @unittest.skipIf(platform.system() == "Windows", "il motore finto è uno script Unix")
    def test_pezzi_in_comune(self):
        klein, zeta = self.scarica(self.KLEIN, "k-Q4_0.gguf"), self.scarica(self.ZETA, "z-Q4_K.gguf")
        self.assertEqual(self.chiesti.count("Qwen3-4B-Q4_K_M.gguf"), 1)
        self.assertEqual(testo_locale.modelli.scaricati("scrittura"), [])  # il lettore di prompt non è un modello che scrive
        modelli.elimina(klein)
        self.assertIsNotNone(modelli.trova(zeta))
        self.assertFalse((self.casa / "Comfy-Org__vae-text-encorder-for-flux-klein-4b").exists())
        modelli.elimina(zeta)
        self.assertEqual([c.name for c in self.casa.iterdir()], [".motore"])

    @unittest.skipUnless(shutil.which("ffmpeg") and platform.system() != "Windows", "serve ffmpeg")
    def test_tavola_e_clip(self):
        klein, fast = self.scarica(self.KLEIN, "k-Q4_0.gguf"), self.scarica(self.FAST, "f-q6_k.gguf")
        catalogo = self.motore.catalogo()
        self.assertEqual(([m["id"] for m in catalogo["immagini"]], [m["id"] for m in catalogo["video"]]), ([klein], [fast]))
        tavola, clip = self.film / "storyboard_01.jpg", self.film / "clip_01.mp4"
        self.assertTrue(self.motore.genera_immagine(klein, "a cat (small)", "9:16", tavola, self.detto.append, [Path("a.jpg")] * 6))
        c = self.comando()
        self.assertEqual((c.count("-r"), c[c.index("-p") + 1]), (4, "a cat, small,"))
        with mock.patch.object(modelli.tempi, "passi") as passi:
            self.assertTrue(self.motore.genera_video(fast, "a cat", "9:16", 8, clip, tavola, self.detto.append))
        c = self.comando()
        self.assertEqual([c[c.index(k) + 1] for k in ("-W", "-H", "--video-frames", "--sigmas", "-i")], ["480", "832", "121", "1,0.757,0.522,0", str(tavola)])
        self.assertTrue(passi.called)
        self.assertNotIn("passo", " ".join(self.detto))  # a chi guarda si dà la percentuale
        self.assertAlmostEqual(float(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(clip)], capture_output=True).stdout), 5, delta=0.2)
        self.assertEqual(sorted(f.name for f in self.film.iterdir()), ["clip_01.mp4", "storyboard_01.jpg"])
        prima = tavola.read_bytes()
        self.assertFalse(self.motore.genera_immagine(klein, "esplodi", "9:16", tavola, self.detto.append))
        self.assertIn("memoria non basta", self.detto[-1])
        self.assertEqual(tavola.read_bytes(), prima)  # la tavola di prima resta
        studio.monta([clip, clip], self.film)
        self.assertTrue((self.film / "film.mp4").exists())  # clip mute: il film si monta lo stesso

    @unittest.skipUnless(shutil.which("ffmpeg") and platform.system() != "Windows", "serve ffmpeg")
    def test_ltx_ha_il_suo_audio(self):
        self.assertEqual([v["file"] for v in modelli.versioni(self.LTX)["versioni"]], ["l-dev-Q4_K_M.gguf"])
        ltx, clip = self.scarica(self.LTX, "l-dev-Q4_K_M.gguf"), self.film / "clip_01.mp4"
        self.assertTrue(self.motore.genera_video(ltx, "a cat", "9:16", 2, clip, None, self.detto.append))
        self.assertTrue(studio.ha_audio(clip))
        studio.mixa(clip, self.film / "pronta.mp4")
        self.assertTrue(studio.ha_audio(self.film / "pronta.mp4"))
        self.assertTrue(self.motore.genera_video(ltx, "a cat", "9:16", 2, clip, None, self.detto.append, muto=True))
        self.assertFalse(studio.ha_audio(clip))

    def test_anisora(self):
        fam = visivi.riconosci("Index-Anisora-V3.2-GGUF")
        c = visivi.argomenti(fam, {}, "two fighters clash", (480, 832), "x.avi", 1, 5, "t.jpg")
        self.assertEqual(c[c.index("--video-frames") + 1], "81")
        self.assertIn("motion score", c[c.index("-p") + 1])
        self.assertIsNone(visivi.riconosci("flux-3-image-klein-GGUF"))  # si avvia in un altro modo: meglio non proporlo

    def test_usa_un_servizio(self):
        import app
        finto = mock.Mock(id="higgsfield", accesso="api", manuale=False, audio=True, chiavi=[], opzioni=[], nome="H")
        finto.stato.return_value = {"collegato": True}
        finto.catalogo.return_value = {"video": [{"id": "k45", "nome": "Kling 4.5 Preview", "durate": [5]}], "immagini": []}
        with mock.patch.dict(motori.MOTORI, higgsfield=finto), mock.patch.object(app, "scrivi_env") as scritto, mock.patch.dict(os.environ):
            app.usa_modello(app.ModelloDaUsare(id="k45", motore="higgsfield", tipo="video"))
            self.assertEqual((scritto.call_args[0][0]["TROUPE_MODELLO_VIDEO"], studio.MODELLO_VIDEO), ("k45", "k45"))
            self.assertIn("k45", [m["id"] for s in app.modelli_dei_servizi("video", "api") for m in s["modelli"] if s["in_uso"] == "k45"])
            app.usa_modello(app.ModelloDaUsare(id="gpt-x", motore="openai", tipo="scrittura"))
            self.assertEqual(scritto.call_args[0][0], {"TROUPE_PROVIDER": "openai", "TROUPE_OPENAI_MODEL": "gpt-x"})
        studio.ricarica_impostazioni()

    def test_pacchetti(self):
        self.assertEqual(modelli.pacchetti_visivi("Windows", "AMD64")[0], "win-vulkan-x64")
        self.assertEqual(modelli.pacchetti_visivi("Darwin", "x86_64"), [])


# Claude Code e Codex finti: ripetono quello che ricevono, nel formato di quelli veri
ABBONATO = f"""#!{sys.executable}
import json, os, sys
a, dentro = sys.argv[1:], "" if "status" in sys.argv else sys.stdin.read()
spia = {{"argomenti": a, "dentro": dentro, "chiavi": [k for k in os.environ if "API_KEY" in k], "file": os.listdir(".")}}
if a[:2] == ["auth", "status"]: print(json.dumps({{"loggedIn": True, "authMethod": "claude.ai"}}))
elif a[:2] == ["login", "status"]: print("Logged in using ChatGPT", file=sys.stderr)
elif "limite" in dentro: print(json.dumps({{"type": "result", "is_error": True, "result": "limite raggiunto"}}))
elif a[0] == "exec":
    print(json.dumps({{"type": "item.completed", "item": {{"type": "agent_message", "text": json.dumps(spia)}}}}))
    print(json.dumps({{"type": "turn.completed", "usage": {{"input_tokens": 5, "output_tokens": 2}}}}))
else: print(json.dumps({{"type": "result", "is_error": False, "result": json.dumps(spia), "usage": {{"input_tokens": 3, "cache_read_input_tokens": 4, "output_tokens": 2}}}}))
"""


@unittest.skipIf(platform.system() == "Windows", "i programmi finti sono script Unix")
class Abbonamenti(ServerFinto):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(fornitori._stati.clear)
        for nome in ("claude", "codex"):
            file = Path(tmp.name) / nome
            file.write_text(ABBONATO)
            file.chmod(0o755)
        self.ambiente(PATH=tmp.name + os.pathsep + os.environ["PATH"], ANTHROPIC_API_KEY="finta", TROUPE_PROVIDER="claude-code")
        p = mock.patch.object(studio.consumi, "registra")
        self.registra = p.start()
        self.addCleanup(p.stop)

    def test_claude(self):
        self.assertTrue(fornitori.stato_abbonamento("claude-code")["collegato"])
        foto = Path(tempfile.gettempdir()) / "troupe-prova.png"
        foto.write_bytes(b"x")
        self.addCleanup(foto.unlink)
        esito = studio.chiedi_json("regole", "ciao", [foto])
        self.assertEqual((esito["chiavi"], esito["file"]), ([], []))  # niente chiavi a consumo, niente file dell'utente
        self.assertEqual(esito["argomenti"][esito["argomenti"].index("--tools") + 1], "")
        self.assertEqual([c["type"] for c in json.loads(esito["dentro"])["message"]["content"]], ["image", "text"])
        self.assertEqual(self.registra.call_args[0][:4], ("claude-code", "opus", 7, 2))
        with self.assertRaisesRegex(RuntimeError, "Claude Code: limite raggiunto"):
            studio.chiedi_al_modello("regole", "limite")
        self.assertIn("Cambia account", fornitori.errore_abbonamento("claude-code", "Failed to authenticate: OAuth session expired"))

    def test_codex(self):
        self.ambiente(TROUPE_PROVIDER="codex")
        self.assertTrue(fornitori.stato_abbonamento("codex")["collegato"])
        esito = studio.chiedi_json("regole", "ciao")
        self.assertIn("read-only", esito["argomenti"])
        self.assertIn("regole", esito["dentro"])


PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")


class AMano(ServerFinto):
    """Le modifiche fatte dalla pagina, senza agenti."""

    def setUp(self):
        from fastapi.testclient import TestClient
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        p = mock.patch.object(app, "OUTPUT", Path(tmp.name))
        p.start()
        self.addCleanup(p.stop)
        self.c = Path(tmp.name) / "f"
        aspetto = "A tall elf with silver hair and green eyes"
        inq = lambda n, **k: {"numero": n, **k}
        studio.salva({
            "brief": {"titolo": "T", "logline": "l"}, "idea": "i",
            "sceneggiatura": {"personaggi": [{"nome": "Iside", "ruolo": "", "carattere": ""}, {"nome": "Fèixū (Fei)", "ruolo": "", "carattere": ""}],
                              "scene": [{"numero": 1, "luogo": "Ponte", "momento": "", "cosa_succede": "Iside saluta Fèixū."}, {"numero": 2, "luogo": "Stiva", "momento": "", "cosa_succede": "Buio."}]},
            "dialoghi": {"battute": [{"scena": 1, "personaggio": "Iside", "battuta": "Bella corda.", "tono": ""}]},
            "script_doctor": {"note": []}, "continuity": {"note": []},
            "casting": {"personaggi": [{"nome": "Iside", "scheda_visiva_en": aspetto + ".", "descrizione_breve_en": "the silver elf", "recitazione": ""}, {"nome": "Fèixū (Fei)", "scheda_visiva_en": "", "recitazione": ""}]},
            "art_department": {"ambienti": [{"scena": 1, "ambiente_en": "Deck"}, {"scena": 2, "ambiente_en": "Hold"}], "costumi": [{"personaggio": "Iside", "scene": "1, 2", "costume_en": "Robe"}]},
            "regia": {"inquadrature": [inq(1, scena=1, durata_secondi=5, piano="", movimento_camera="", azione="Iside saluta", recitazione="", battuta="Iside: «Bella corda»"),
                                       inq(2, scena=2, durata_secondi=5, piano="", movimento_camera="", azione="Fèixū trema", recitazione="", battuta="")]},
            "fotografia": {"stile_generale": "s", "inquadrature": [inq(1, ottica=""), inq(2, ottica="")]}, "luci": {"schema_generale": "", "inquadrature": [inq(1, luce=""), inq(2, luce="")]},
            "prompt": {"inquadrature": [inq(1, durata_secondi=5, prompt=f"{aspetto}. She says: «Bella corda»", primo_fotogramma="a"), inq(2, durata_secondi=5, prompt="hold", primo_fotogramma="b")]},
            "voci": {"Iside": "v1"}, "materiali": [],
        }, self.c)
        self.web = TestClient(app.app)

    def cambia(self, dove, valore, prima=None, codice=200):
        r = self.web.put("/api/progetti/f/testi", json={"ritocchi": [{"dove": dove, "valore": valore, "prima": prima}]})
        self.assertEqual(r.status_code, codice, r.text)
        return r.json().get("bibbia") or r.json()

    def chiama(self, percorso, corpo, codice=200, metodo="post"):
        r = self.web.request(metodo, f"/api/progetti/f/{percorso}", json=corpo)
        self.assertEqual(r.status_code, codice, r.text)
        return r.json()

    def cose(self, b):
        return [(r["cosa"], r["a"]) for r in b.get("da_riportare", [])]

    def test_ogni_campo_della_pagina_e_ammesso(self):
        pagina = (Path(app.__file__).parent / "web" / "app.js").read_text()
        parti = "|".join(sorted({c.split(".")[0] for c in ritocchi.CAMPI}))
        usati = {re.sub(r"\$\{[^}]*\}", "#", m) for m in re.findall(rf'["`]((?:{parti})\.[^"`\s]*\w)["`]', pagina)}
        self.assertGreater(len(usati), 12)
        self.assertEqual({u for u in usati if u not in ritocchi.CAMPI}, set())

    def test_solo_i_testi_del_film(self):
        for dove in ("voci.Iside", "sceneggiatura.scene.0.numero", "sceneggiatura.scene.9.luogo", "brief.formato", "__class__.x"):
            self.cambia(dove, "x", codice=400)
        self.cambia("sceneggiatura.scene.0.cosa_succede", " ", codice=400)
        self.cambia("sceneggiatura.scene.0.luogo", "Prua", prima="un altro testo", codice=400)
        self.assertNotIn("ultima_modifica", app.carica("f"))

    def test_battuta_arriva_in_inquadratura_e_prompt(self):
        b = self.cambia("dialoghi.battute.0.battuta", "Bel nodo", prima="Bella corda.")
        self.assertEqual(b["regia"]["inquadrature"][0]["battuta"], "Iside: «Bel nodo»")
        self.assertIn("«Bel nodo»", b["prompt"]["inquadrature"][0]["prompt"])
        self.assertEqual(self.cose(b), [])
        b = self.cambia("regia.inquadrature.0.battuta", "Iside: «Che nodo»")
        self.assertEqual(b["dialoghi"]["battute"][0]["battuta"], "Che nodo")
        self.assertIn("«Che nodo»", b["prompt"]["inquadrature"][0]["prompt"])
        b = self.cambia("dialoghi.battute.0.personaggio", "Fèixū (Fei)")
        self.assertEqual(b["regia"]["inquadrature"][0]["battuta"], "Fèixū (Fei): «Che nodo»")
        self.assertEqual([a for _, a in self.cose(b)], ["prompt"])
        self.cambia("dialoghi.battute.0.personaggio", "Nessuno", codice=400)

    def test_aspetto_nel_prompt_e_scene_da_riportare(self):
        b = self.cambia("casting.personaggi.0.scheda_visiva_en", "A short elf with red hair")
        self.assertTrue(b["prompt"]["inquadrature"][0]["prompt"].startswith("A short elf with red hair. She"))
        self.assertEqual(self.cose(b), [])
        b = self.cambia("sceneggiatura.scene.1.cosa_succede", "Si accende una luce.")
        self.assertEqual(self.cose(b), [("Cosa succede nella scena 2", "regia")])
        self.assertEqual(ritocchi.chi_adegua(b), ritocchi.CHI_ADEGUA["regia"])
        ritocchi.riportato(b, ["prompt", "continuity"])
        self.assertEqual(len(b["da_riportare"]), 1)
        ritocchi.riportato(b, [a["chiave"] for a in studio.AGENTI])
        self.assertNotIn("da_riportare", b)

    def test_nome_cambia_ovunque_e_si_annulla(self):
        self.chiama("materiali", {"materiali": [{"nome": f"{n}.png", "dati": base64.b64encode(PNG).decode(), "uso": "personaggio", "nota": "", "personaggio": "Fèixū (Fei)"} for n in "ab"]})
        self.cambia("sceneggiatura.personaggi.1.nome", "Iside", codice=400)
        b = self.cambia("sceneggiatura.personaggi.1.nome", "Marta")
        self.assertEqual(b["sceneggiatura"]["scene"][0]["cosa_succede"], "Iside saluta Marta.")
        self.assertEqual(b["regia"]["inquadrature"][1]["azione"], "Marta trema")
        self.assertEqual(b["casting"]["personaggi"][1]["nome"], "Marta")
        self.assertEqual([m["personaggio"] for m in b["materiali"]], ["Marta", "Marta"])
        b = self.chiama("annulla", None)["bibbia"]
        self.assertEqual(b["regia"]["inquadrature"][1]["azione"], "Fèixū trema")
        self.assertEqual([m["personaggio"] for m in b["materiali"]], ["Fèixū (Fei)"] * 2)

    def test_annullare_un_prompt_non_invecchia_la_clip(self):
        (self.c / "clip_01.mp4").write_bytes(b"x")
        os.utime(self.c / "clip_01.mp4", (time.time() - 60,) * 2)
        r = self.web.put("/api/progetti/f/testi", json={"ritocchi": [{"dove": "prompt.inquadrature.0.prompt", "valore": "altro"}]}).json()
        self.assertEqual(r["superati"], ["clip_01.mp4"])
        self.assertEqual(self.chiama("annulla", None)["superati"], [])

    def test_scene_battute_e_personaggi(self):
        b = self.chiama("parti", {"cosa": "scena", "dati": {"scena": 1, "cosa_succede": "Nuova"}})["bibbia"]
        self.assertEqual([(s["numero"], s["cosa_succede"][:5]) for s in b["sceneggiatura"]["scene"]], [(1, "Iside"), (2, "Nuova"), (3, "Buio.")])
        self.assertEqual([i["scena"] for i in b["regia"]["inquadrature"]], [1, 3])
        self.assertEqual(b["art_department"]["costumi"][0]["scene"], "1, 3")
        self.assertEqual(self.cose(self.cambia("sceneggiatura.scene.2.luogo", "Cella")), [("La scena 2 (nuova)", "regia"), ("Il luogo nella scena 3", "regia")])
        b = self.chiama("parti", {"cosa": "battuta", "dati": {"scena": 2, "personaggio": "Iside", "battuta": "Oh"}})["bibbia"]
        self.assertEqual([d["scena"] for d in b["dialoghi"]["battute"]], [1, 2])
        self.chiama("parti/togli", {"cosa": "personaggio", "quale": "Iside"}, 400)
        b = self.chiama("parti/togli", {"cosa": "scena", "quale": 2})["bibbia"]
        self.assertEqual([i["scena"] for i in b["regia"]["inquadrature"]], [1, 2])
        self.assertEqual(self.cose(b), [("Il luogo nella scena 2", "regia")])
        b = self.chiama("parti/togli", {"cosa": "battuta", "quale": 0})["bibbia"]
        self.assertEqual((b["dialoghi"]["battute"], b["regia"]["inquadrature"][0]["battuta"]), ([], ""))
        b = self.chiama("parti/togli", {"cosa": "personaggio", "quale": "Iside"})["bibbia"]
        self.assertEqual((len(b["casting"]["personaggi"]), b["art_department"]["costumi"], b["voci"]), (1, [], {}))
        b = self.chiama("parti", {"cosa": "personaggio", "dati": {"nome": "Bruno"}})["bibbia"]
        self.assertEqual(b["casting"]["personaggi"][-1]["nome"], "Bruno")
        studio.script_markdown(b)

    def test_inquadrature(self):
        (self.c / "clip_03.mp4").write_bytes(b"x")  # di una tolta: il suo numero non si riusa
        b = self.chiama("parti", {"cosa": "inquadratura", "dati": {"scena": 1, "azione": "Il mare"}})["bibbia"]
        for parte in ritocchi.PER_INQUADRATURA:
            self.assertEqual([i["numero"] for i in b[parte]["inquadrature"]], [1, 4, 2])
        with self.assertRaises(app.HTTPException):
            app.richiedi_prompt(b, None)
        app.richiedi_prompt(b, [1])
        for n in (4, 1):
            b = self.chiama("parti/togli", {"cosa": "inquadratura", "quale": n})["bibbia"]
        self.assertEqual(self.cose(b), [])  # la nuova è stata tolta: non c'è più niente da riportare
        self.chiama("parti/togli", {"cosa": "inquadratura", "quale": 2}, 400)
        studio.script_markdown(b)

    def test_il_film_si_rimonta_senza_la_clip_tolta(self):
        for f in ("clip_01.mp4", "clip_02.mp4", "film.mp4"):
            (self.c / f).write_bytes(b"x")
        with mock.patch.object(studio, "rimonta") as rimonta, mock.patch.object(app.shutil, "which", return_value="ffmpeg"):
            r = self.chiama("parti/togli", {"cosa": "inquadratura", "quale": 1})
            fine = time.time() + 5
            while "f" in app.occupati and time.time() < fine:
                time.sleep(0.01)
            self.assertEqual(r["file"], ["clip_02.mp4", "film.mp4", "script.md"])
            self.assertEqual(rimonta.call_count, 1)
            self.cambia("fotografia.palette", "blu")
            self.assertEqual(rimonta.call_count, 1)

    def test_riporta_fa_lavorare_solo_chi_serve(self):
        self.chiama("riporta", None, 400)
        self.cambia("art_department.costumi.0.costume_en", "Red coat")
        with mock.patch.object(studio, "esegui_agente") as agente:
            lavoro = self.chiama("riporta", None)["id"]
            fine = time.time() + 5
            while app.lavori[lavoro]["stato"] == "in_corso" and time.time() < fine:
                time.sleep(0.02)
        self.assertEqual(app.lavori[lavoro]["stato"], "finito")
        self.assertEqual([c.args[0]["chiave"] for c in agente.call_args_list], ritocchi.CHI_ADEGUA["prompt"])
        self.assertIn("il costume di Iside", agente.call_args_list[0].args[2])
        b = app.carica("f")
        self.assertNotIn("da_riportare", b)
        self.assertIn("Riporta nel film", b["ultima_modifica"]["richiesta"])

    def test_foto_dei_personaggi(self):
        foto = lambda chi, n: {"nome": f"{chi[0]}{n}.png", "dati": base64.b64encode(PNG).decode(), "uso": "personaggio", "nota": "", "personaggio": chi}
        r = self.chiama("materiali", {"materiali": [foto("Iside", 1), foto("Iside", 2), foto("Iside", 3), foto("Fèixū (Fei)", 1)]})
        self.assertEqual(self.cose(r["bibbia"]), [("Le foto di Iside", "casting"), ("Le foto di Fèixū (Fei)", "casting")])
        self.assertEqual(r["materiali"][0]["personaggi"], ["Iside"])
        b = r["bibbia"]
        b["regia"]["inquadrature"][0]["azione"] = "Iside e Fèixū"
        nomi = lambda n, **k: [(f.stem, chi) for f, chi in studio.foto_di_scena(b, self.c, n, **k)]
        self.assertEqual(nomi(2), [("F1", "character 1")])
        self.assertEqual(nomi(1, massimo=3), [("I1", "the silver elf"), ("I2", "the silver elf"), ("F1", "character 2")])
        self.assertEqual([f for f, _ in nomi(1, massimo=3, tieni_un_posto=True)], ["I1", "F1"])  # il posto per lo stile, senza perdere nessuno
        dice = studio.legenda(studio.foto_di_scena(b, self.c, 1, 3))
        self.assertIn("Reference image 3: character 2.", dice)
        self.assertEqual(dice.count("draw it only once"), 1)
        b["materiali"] = [{"file": "I1.png", "uso": "personaggio", "tipo": "immagine", "nota": "Iside, la strega"}]  # quelle di prima, senza scheda
        self.assertEqual([f for f, _ in nomi(1)], ["I1"])


class Istruzioni(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        p = mock.patch.object(istruzioni, "FILE", Path(tmp.name) / "istruzioni.json")
        p.start()
        self.addCleanup(p.stop)

    def visto(self, funzione, risposta):
        with mock.patch.object(studio, "chiedi_json", return_value=risposta) as chiedi:
            funzione()
        return chiedi.call_args.args[0]

    def test_il_formato_resta(self):
        voci = {v["chiave"]: v for v in istruzioni.elenco()}
        self.assertTrue(all(a["chiave"] in voci for a in studio.AGENTI))
        self.assertFalse([k for k, v in voci.items() if v["cambiata"] or not v["testo"] or "Formato:" in v["testo"] or "SOLO con JSON" in v["testo"]])
        self.assertFalse([k for k, v in voci.items() if not v["fisso"] and not k.startswith("tipo_")])
        regista = next(a for a in studio.AGENTI if a["chiave"] == "regia")
        lavora = lambda: studio.esegui_agente(regista, {"impostazioni": {"tipo_video": "reportage"}})
        self.assertIn("Prima l'arco del film", self.visto(lavora, {"inquadrature": []}))
        from fastapi.testclient import TestClient

        with TestClient(app.app) as c:
            r = c.put("/api/istruzioni/regia", json={"testo": "Solo piani sequenza."})
            self.assertTrue(r.json()["cambiata"])
            c.put("/api/istruzioni/tipo_reportage", json={"testo": "Sempre di notte."})
            sistema = self.visto(lavora, {"inquadrature": []})
            for pezzo in ("Solo piani sequenza.", 'Formato: {"inquadrature"', "Sempre di notte.", studio.SOLO_JSON):
                self.assertIn(pezzo, sistema)
            self.assertNotIn("Prima l'arco del film", sistema)
            self.assertIn("regia: Regista. Solo piani sequenza.", self.visto(lambda: studio.scegli_agente("x", {}), {"agente": "regia"}))
            self.assertFalse(c.put("/api/istruzioni/regia", json={"testo": "  "}).json()["cambiata"])  # vuoto: torna l'originale
            self.assertFalse(c.put("/api/istruzioni/regia", json={"testo": istruzioni.elenco()[0]["originale"][:0]}).json()["cambiata"])
            self.assertEqual(c.put("/api/istruzioni/boh", json={"testo": "x"}).status_code, 404)
            self.assertEqual(c.put("/api/istruzioni/regia", json={"testo": "x" * 20_001}).status_code, 400)

    def test_file_rovinato(self):
        istruzioni.FILE.write_text("{non json")
        self.assertIn("arco del film", istruzioni.testo("regia"))


class Tempi(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.file, self.ora = Path(tmp.name) / "t.json", 1000.0
        p = mock.patch.object(tempi.time, "time", lambda: self.ora)
        p.start()
        self.addCleanup(p.stop)

    def test_impara(self):
        pezzi = [("Tavola 1", "k"), ("Tavola 2", "k"), ("Tavola 3", "k")]
        a = tempi.Andamento(self.file)
        a.segna(1, pezzi)
        self.assertIsNone(a.adesso()["mancano"])  # la prima volta non si inventa niente
        self.assertEqual(a.adesso()["quota"], 0)
        a.passi(1, 4, 10)
        self.assertEqual((a.adesso()["mancano"], a.adesso()["almeno"]), (90, True))
        self.ora += 10
        self.assertEqual((a.adesso()["pezzi"][0]["quota"], a.adesso()["mancano"]), (0.333, 80))
        self.ora -= 10
        self.ora += 100
        a.segna(2, pezzi)
        self.ora += 40
        adesso = a.adesso()
        self.assertEqual((adesso["mancano"], adesso["almeno"], adesso["passo"]), (160, False, [2, 3]))
        self.assertEqual([(p["stato"], p["secondi"], p["previsti"]) for p in adesso["pezzi"]], [("fatto", 100, None), ("ora", None, 60), ("dopo", None, 100)])
        a.fallito()
        a.segna(3, pezzi)
        self.ora += 500  # più del solito: nessun numero
        self.assertIsNone(a.adesso()["mancano"])
        self.assertEqual(json.loads(self.file.read_text()), {"k": [100]})  # quella non riuscita non insegna niente
        nuovo = tempi.Andamento(self.file)
        nuovo.segna(1, pezzi[:1])
        self.assertEqual(nuovo.adesso()["mancano"], 100)

    def test_dopo_l_ultimo_passo(self):
        a = tempi.Andamento(self.file)
        a.segna(1, [("Clip 1", "c")])
        self.ora += 100
        a.passi(19, 20, 5)
        self.assertFalse(a.adesso()["finale"])
        a.passi(20, 20, 5)
        self.ora += 300  # compone i fotogrammi: la barra non dice di essere arrivata e nessuno promette un minuto
        x = a.adesso()
        self.assertEqual((x["finale"], x["mancano"], x["quota"]), (True, None, 0.95))
        a.compone(3, 10, 60)  # i pezzi del video: ora quanto manca si sa
        self.assertEqual((a.adesso()["mancano"], a.adesso()["finale"]), (420, True))
        a.fa("Controllo la clip 1")
        self.assertFalse(a.adesso()["finale"])
        self.assertEqual(json.loads(self.file.read_text()), {"c|finale": [300]})
        b = tempi.Andamento(self.file)  # la volta dopo l'ultima fase è nel conto già dai primi passi
        b.segna(1, [("Clip 1", "c")])
        b.passi(10, 20, 5)
        self.assertEqual(b.adesso()["mancano"], 350)

    def test_altri_pezzi_nello_stesso_lavoro(self):
        a = tempi.Andamento(self.file)
        a.segna(1, [("Clip 1", "c")])
        self.ora += 10
        a.segna(1, [("Audio 1", "a")])
        self.assertEqual([(p["nome"], p["stato"]) for p in a.adesso()["pezzi"]], [("Clip 1", "fatto"), ("Audio 1", "ora")])
        self.assertEqual(a.adesso()["passo"], [1, 1])


class Fermare(AMano):
    """«Ferma»: si smette subito, quello che c'era resta e il film torna libero."""

    locals().update({n: None for n in dir(AMano) if n.startswith("test_")})  # solo la preparazione, non le sue prove

    def setUp(self):
        super().setUp()
        self.addCleanup(app.lavori.clear)
        self.addCleanup(modelli.spegni)

    def aspetta(self, condizione, secondi=8):
        scadenza = time.time() + secondi
        while not (esito := condizione()):
            self.assertLess(time.time(), scadenza, "ci mette troppo")
            time.sleep(0.02)
        return esito

    def ferma(self, lavoro):
        self.assertEqual(self.web.post(f"/api/lavori/{lavoro['id']}/ferma").json(), {"ok": True})
        self.aspetta(lambda: lavoro["stato"] != "in_corso")
        self.assertEqual((lavoro["stato"], lavoro["errore"]), ("fermato", None))
        self.aspetta(lambda: "f" not in app.occupati)
        self.assertEqual(self.web.get("/api/lavori").json()["film"], [])

    def programma(self, corpo):
        file = self.c / "lento"
        file.write_text(f"#!{sys.executable}\nimport sys, time\n{corpo}")
        file.chmod(0o755)
        return file

    @unittest.skipIf(platform.system() == "Windows", "il programma finto è uno script Unix")
    def test_tavola_sul_computer(self):
        """La prima arriva, la seconda si ferma a metà: resta la prima e la vecchia della seconda."""
        (self.c / "storyboard_02.jpg").write_bytes(b"vecchia")
        lento = self.programma("a = sys.argv[1:]\nif a[1] == 'b': time.sleep(60)\nopen(a[0], 'wb').write(b'nuova')\n")
        (self.c / ".motore").mkdir()
        bibbia = json.loads((self.c / "bibbia.json").read_text())
        for i, primo in zip(bibbia["prompt"]["inquadrature"], "ab"):
            i["primo_fotogramma"] = primo
        studio.salva(bibbia, self.c)
        motore = motori.MOTORI["troupe"]
        voce = {"id": "m", "tipo": "immagini", "famiglia": "x", "repo": "r", "parti": []}
        pezze = [mock.patch.object(modelli, "trova", return_value=voce), mock.patch.object(modelli, "installa_motore", return_value=lento),
                 mock.patch.object(modelli, "cartella", return_value=self.c), mock.patch.object(visivi, "famiglia", return_value={"passi": 4}),
                 mock.patch.object(visivi, "argomenti", side_effect=lambda f, p, uscita, prompt, **_: [uscita, prompt]),
                 mock.patch.object(studio, "prompt_tavola", side_effect=lambda i, *a: i["primo_fotogramma"]), mock.patch.object(studio, "motore_immagini", return_value=motore),
                 mock.patch.object(motore, "configurato", return_value=True, create=True), mock.patch.object(motore, "modello", return_value={}, create=True),
                 mock.patch.object(studio, "MODELLO_IMMAGINI", "m"), mock.patch.object(studio, "controllo_tavola", return_value={"ok": True})]
        for p in pezze:
            p.start()
            self.addCleanup(p.stop)
        lavoro = app.avvia_lavoro("storyboard", "f", lambda l: studio.genera_storyboard(bibbia, self.c))
        self.aspetta(lambda: app.andamenti[lavoro["id"]].adesso()["passo"] == [2, 2] and modelli._lavoro)
        visto, = self.web.get("/api/lavori").json()["film"]
        self.assertEqual((visto["titolo"], visto["adesso"]["passo"], visto["adesso"]["cosa"], visto["ferma"]), ("T", [2, 2], "Disegno la tavola 2", False))
        self.assertEqual([p["stato"] for p in visto["adesso"]["pezzi"]], ["fatto", "ora"])
        self.assertIsNotNone(visto["adesso"]["mancano"])  # la prima ha insegnato quanto dura
        processo = modelli._lavoro
        self.ferma(lavoro)
        self.assertIsNotNone(processo.poll())
        self.assertEqual([(self.c / f"storyboard_0{n}.jpg").read_bytes() for n in (1, 2)], [b"nuova", b"vecchia"])
        self.assertEqual(list(self.c.glob("*_grezza*")), [])
        self.assertTrue(modelli._turno.acquire(blocking=False))  # il prossimo può partire
        modelli._turno.release()

    @unittest.skipIf(platform.system() == "Windows", "il programma finto è uno script Unix")
    def test_agente_in_abbonamento(self):
        """Una modifica fermata a metà lascia il film com'era."""
        prima = (self.c / "bibbia.json").read_bytes()
        lento = str(self.programma("time.sleep(60)"))
        chiede = lambda *a, **k: fermate.esegui([lento], "", 60)
        with mock.patch.object(studio, "chiedi_al_modello", side_effect=chiede):
            r = self.web.post("/api/progetti/f/modifica", json={"agente": 1, "nota": "più buio"}).json()
            lavoro = app.lavori[r["id"]]
            self.aspetta(lambda: lavoro["log"])
            time.sleep(0.2)
            self.ferma(lavoro)
        self.assertEqual((self.c / "bibbia.json").read_bytes(), prima)

    def test_chi_scrive_sul_computer(self):
        """Il modello locale si spegne: l'errore che ne esce non è un errore."""
        spento = threading.Event()

        def risponde(*_):
            spento.wait(20)
            raise RuntimeError("il server si è chiuso")
        with mock.patch.object(modelli, "accendi", return_value="u"), mock.patch.object(modelli, "spegni", spento.set), \
                mock.patch.object(testo_locale, "_compatibile", risponde), mock.patch.object(testo_locale, "dove", return_value="troupe"):
            lavoro = app.avvia_lavoro("troupe", "f", lambda l: testo_locale.chiedi("s", "m", []))
            self.aspetta(lambda: modelli._in_scrittura)
            self.ferma(lavoro)
        self.assertEqual(modelli._in_scrittura, 0)

    def test_a_un_servizio_si_aspetta_il_pezzo_chiesto(self):
        arrivata, chieste = threading.Event(), []

        def gira(_m, _p, _f, _d, file, *a, **k):
            chieste.append(file.name)
            arrivata.wait(20)
            file.write_bytes(b"clip")
            return True
        bibbia = json.loads((self.c / "bibbia.json").read_text())
        (self.c / "film.mp4").write_bytes(b"x")
        motore = mock.Mock(audio=False, genera_video=gira)
        with mock.patch.object(studio, "motore", return_value=motore), mock.patch.object(studio, "suono_a_parte", return_value=False), \
                mock.patch.object(studio, "rimonta") as rimonta, mock.patch.object(studio, "controllo_qualita", side_effect=lambda *a: fermate.controlla()):
            lavoro = app.avvia_lavoro("video", "f", lambda l: app.rimontando(bibbia, self.c, lambda: studio.genera_video(bibbia, self.c)))
            self.aspetta(lambda: chieste)
            self.web.post(f"/api/lavori/{lavoro['id']}/ferma")
            time.sleep(0.1)
            self.assertEqual((lavoro["stato"], lavoro["ferma"]), ("in_corso", True))
            arrivata.set()
            self.ferma(lavoro)
        self.assertEqual(chieste, ["clip_01.mp4"])  # la seconda non parte
        self.assertEqual((self.c / "clip_01.mp4").read_bytes(), b"clip")
        rimonta.assert_called_once()

    def test_comfyui(self):
        chiesti = []

        def chiama(_s, percorso, dati=None, **_):
            chiesti.append((percorso, json.loads(dati) if dati else None))
            return json.dumps({"/prompt": {"prompt_id": "p"}, "/queue": {"queue_running": [[0, "p"]], "queue_pending": []}}.get(percorso, {})).encode()
        with mock.patch.object(motori.ComfyUI, "_chiama", chiama), mock.patch.object(motori.ComfyUI, "PAUSA", 0.02):
            lavoro = app.avvia_lavoro("storyboard", "f", lambda l: motori.ComfyUI()._genera({}, self.c / "x.jpg", studio.log))
            self.aspetta(lambda: len(chiesti) > 3)
            self.ferma(lavoro)
        self.assertEqual(chiesti[-1], ("/interrupt", {"prompt_id": "p"}))

    def test_quello_che_non_c_e(self):
        self.assertEqual(self.web.post("/api/lavori/boh/ferma").json(), {"ok": True})


class Api(ServerFinto):
    def test_compatibile(self):
        voce = lambda nome, quando: {"id": nome, "created": quando, "object": "model"}
        url = self.servi({("GET", "/v1/models"): lambda c: (200, {"data": [voce("models/g-2", 2), voce("g-tts", 3), voce("g-9", 9)]}),
                          ("POST", "/v1/chat"): lambda c: (400, {"error": {"message": "unknown variant image_url"}}) if b"image_url" in c else (200, {
                              "id": "1", "object": "chat.completion", "created": 1, "model": "d", "usage": {"prompt_tokens": 9, "completion_tokens": 1, "total_tokens": 10},
                              "choices": [{"index": 0, "finish_reason": "stop", "message": {"role": "assistant", "content": '{"ok": 1}'}}]})})
        self.ambiente(TROUPE_PROVIDER="deepseek", DEEPSEEK_API_KEY="finta", TROUPE_MODELLO_DEEPSEEK="d")
        with mock.patch.dict(fornitori.API, deepseek=("DeepSeek", "DEEPSEEK_API_KEY", url + "/v1", "", "")), mock.patch.object(studio.consumi, "registra") as registra:
            self.assertEqual([m["id"] for m in fornitori.elenca_modelli("deepseek")], ["g-9", "g-2"])
            self.assertEqual(studio.chiedi_json("s", "m"), {"ok": 1})
            with self.assertRaises(testo_locale.SenzaVista):
                fornitori.chiedi_api("deepseek", "s", "m", [("image/png", "eA==")])
        self.assertEqual(registra.call_args[0][:4], ("deepseek", "d", 9, 1))


def suona(file, secondi, hz=440, volume=1.0):
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "lavfi", "-i", f"sine={hz}:d={secondi}", "-af", f"volume={volume}", str(file)], check=True)
    return file


def volume(file, da, a, hz=None):
    """Il volume medio in dB di un pezzo di file, volendo di una nota sola."""
    filtro = f"atrim={da}:{a}," + (f"bandpass=f={hz}:w=60," if hz else "") + "volumedetect"
    uscita = subprocess.run(["ffmpeg", "-i", str(file), "-vn", "-af", filtro, "-f", "null", "-"], capture_output=True, text=True).stderr
    return float(re.search(r"mean_volume: (-?[\d.]+|-inf)", uscita)[1])


class VociFinte(audio.Servizio):
    """Un servizio che «parla» con un fischio lungo un secondo."""
    id, nome, accesso = "finto", "Finto", "api"
    modelli = {r: [{"id": "m", "nome": "M"}] for r in audio.RUOLI}

    def __init__(self):
        self.dette, self.rotte = [], set()

    def pronto(self, modello):
        return True

    def voci(self, modello):
        return [{"id": "v1", "nome": "Uno", "anteprima": "da fare"}, {"id": "v2", "nome": "Due", "anteprima": "https://x/y.mp3"}]

    def voce(self, modello, testo, voce, lingua, uscita, log):
        if testo in self.rotte:
            raise RuntimeError("niente da fare")
        self.dette.append((testo, voce, lingua))
        suona(uscita, 1, 1000)

    def suono(self, modello, testo, durata, uscita, log):
        suona(uscita, durata, 200)

    def musica(self, modello, testo, durata, uscita, log):
        self.brano = (testo, durata)
        suona(uscita, 3, 440)


@unittest.skipUnless(shutil.which("ffmpeg"), "serve ffmpeg")
class Audio(ServerFinto):
    @classmethod
    def setUpClass(cls):
        cls.base = tempfile.TemporaryDirectory()
        cls.muta = Path(cls.base.name) / "muta.mp4"
        cls.sonora = Path(cls.base.name) / "sonora.mp4"
        for file, extra in ((cls.muta, []), (cls.sonora, ["-f", "lavfi", "-i", "sine=3000:d=4"])):
            subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=gray:s=64x64:r=24:d=4", *extra, "-pix_fmt", "yuv420p", str(file)], check=True)

    @classmethod
    def tearDownClass(cls):
        cls.base.cleanup()

    def film(self, ruoli=("voci", "suoni", "musica"), clip=None):
        self.finto = VociFinte()
        p = mock.patch.dict(audio.SERVIZI, {"finto": self.finto})
        p.start()
        self.addCleanup(p.stop)
        self.ambiente(TROUPE_MOTORE_VIDEO="troupe", TROUPE_AUDIO="a-parte", **{audio.variabili(r)[0]: "finto" if r in ruoli else "no" for r in audio.RUOLI})
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        c = Path(tmp.name)
        for n in (1, 2):
            shutil.copy(clip or self.muta, c / f"clip_{n:02d}.mp4")
        bibbia = {"brief": {"titolo": "T", "lingua_dialoghi": "Italiano"}, "casting": {"personaggi": [{"nome": "Ada"}]},
                  "regia": {"inquadrature": [{"numero": 1, "durata_secondi": 4, "battuta": ""}, {"numero": 2, "durata_secondi": 4, "battuta": "Ada: «Ciao a tutti»"}]},
                  "prompt": {"inquadrature": [{"numero": n, "durata_secondi": 4, "prompt": "p", "suono": "wind"} for n in (1, 2)]}}
        self.registro = []
        studio.usa_log(self.registro.append)
        self.addCleanup(studio.usa_log, print)
        studio.salva(bibbia, c)
        return bibbia, c

    def rispondi(self, *risposte):
        p = mock.patch.object(studio, "chiedi_json", side_effect=list(risposte))
        self.addCleanup(p.stop)
        return p.start()

    def test_voci_suoni_e_musica_che_si_abbassa(self):
        bibbia, c = self.film()
        self.rispondi({"voci": {"Ada": "v2"}}, {"musica": "calm piano, 70 bpm"})
        self.assertEqual(studio.genera_audio(bibbia, c), 2)
        self.assertEqual(self.finto.dette, [("Ciao a tutti", "v2", "it")])
        self.assertTrue(studio.genera_musica(bibbia, c, "un piano"))
        self.assertEqual(self.finto.brano, ("calm piano, 70 bpm", 8.0))
        studio.rimonta(bibbia, c)
        film = c / "film.mp4"
        self.assertAlmostEqual(studio.durata_file(film), 8, delta=0.15)
        sola, sotto = volume(film, 1, 3, 440), volume(film, 4.7, 5.3, 440)  # il brano dura tre secondi: si ripete
        self.assertGreater(sola - sotto, 6)
        self.assertGreater(volume(film, 4.7, 5.3, 1000), volume(film, 1, 3, 1000) + 20)
        self.assertGreater(volume(film, 6.1, 6.2, 440) - sotto, -3)
        self.assertEqual([f.name for f in c.iterdir() if "grezzo" in f.name or f.name.startswith(".")], [])

    def test_solo_voci_e_solo_suoni(self):
        bibbia, c = self.film(("voci",), self.sonora)
        self.assertEqual([studio.suono_a_parte(bibbia, c, n) for n in (1, 2)], [False, True])
        self.rispondi({"voci": {"Ada": "v1"}})
        self.assertEqual(studio.genera_audio(bibbia, c), 2)
        studio.rimonta(bibbia, c)
        self.assertGreater(volume(c / "film.mp4", 1, 3, 3000), volume(c / "film.mp4", 5, 7, 3000) + 20)  # muta tiene il suo audio
        bibbia, c = self.film(("suoni",), self.sonora)
        self.assertEqual([studio.suono_a_parte(bibbia, c, n) for n in (1, 2)], [True, False])
        studio.genera_audio(bibbia, c)
        self.assertFalse((c / "suono_02.mp3").exists())
        bibbia, c = self.film(())
        self.assertFalse(studio.audio_a_parte())

    def test_cambio_di_servizio(self):
        bibbia, c = self.film()
        bibbia["voci"] = {"Ada": "di-un-altro"}
        self.rispondi({"voci": {"Ada": "v1"}})
        studio.assegna_voci(bibbia)
        self.assertEqual(bibbia["voci"], {"Ada": "v1"})
        studio.assegna_voci(bibbia)  # adesso è valida: non richiede niente

    def test_registrata(self):
        bibbia, c = self.film()
        bibbia["voci"] = {"Ada": "v1"}
        suona(studio.registrata(c, 2), 8, 700)  # più lunga della clip: si affretta
        self.assertEqual(studio.genera_audio(bibbia, c), 2)
        self.assertEqual(self.finto.dette, [])
        voce = studio.voce_nel_tempo(c / "clip_02.mp4", 4)
        self.assertEqual((voce["file"].name, voce["velocita"]), ("registrata_02.mp3", studio.VELOCITA_MASSIMA))
        suona(c / "labiale_02.wav", 4)
        os.utime(c / "clip_02.mp4", (time.time() + 5, time.time() + 5))
        os.utime(studio.registrata(c, 2), (1, 1))
        self.assertEqual(studio.voce_nel_tempo(c / "clip_02.mp4", 4)["file"].name, "labiale_02.wav")
        self.assertIsNone(studio.voce_nel_tempo(c / "clip_01.mp4", 4))

    def test_doppiaggio(self):
        bibbia, c = self.film()
        bibbia["voci"] = {"Ada": "v1"}
        studio.rimonta(bibbia, c)
        chiesto = self.rispondi({"battute": [{"numero": 2, "testo": "Hi everyone"}]}, {"battute": [{"numero": "2", "testo": "Hello all"}]}, {"battute": [{"numero": 2, "testo": "Bye"}]})
        self.assertEqual(studio.doppia(bibbia, c, "en"), 1)
        self.assertEqual(self.finto.dette, [("Hi everyone", "v1", "en")])
        self.assertTrue((c / "film_en.mp4").exists())
        self.assertFalse(studio.doppiaggio_vecchio(bibbia, "en"))
        self.assertIn("Hi everyone", app.sottotitoli(bibbia, "en"))
        self.assertIn("Ciao a tutti", app.sottotitoli(bibbia))
        bibbia["regia"]["inquadrature"][1]["battuta"] = "Ada: «Addio»"
        self.assertTrue(studio.doppiaggio_vecchio(bibbia, "en"))
        self.finto.rotte.add("Hello all")
        self.assertEqual(studio.doppia(bibbia, c, "en"), 0)  # non arriva: il film doppiato di prima resta
        self.assertTrue((c / "film_en.mp4").exists())
        self.assertEqual(studio.doppia(bibbia, c, "en"), 1)
        self.assertEqual(chiesto.call_count, 3)

    def test_assaggio(self):
        _, c = self.film()
        self.assertEqual(audio.anteprima("v2", "x", "it", c), "https://x/y.mp3")
        file = audio.anteprima("v1", "x", "it", c / "a")
        self.assertEqual(audio.anteprima("v1", "x", "it", c / "a"), file)
        self.assertEqual(len(self.finto.dette), 1)
        with self.assertRaisesRegex(RuntimeError, "elenco"):
            audio.anteprima("v9", "x", "it", c)

    def test_elevenlabs(self):
        suono = suona(Path(self.base.name) / "e.mp3", 1).read_bytes()
        url = self.servi({("GET", "/v1/voices"): lambda c: (200, {"voices": [{"voice_id": "a1", "name": "Bea", "labels": {"gender": "female"}, "preview_url": "https://p"}]}),
                          ("POST", "/v1/text-to-speech/a1"): lambda c: (200, suono), ("POST", "/v1/sound-generation"): lambda c: (200, suono),
                          ("POST", "/v1/music"): lambda c: (402, {"detail": {"status": "paid", "message": "Upgrade"}})})
        self.ambiente(ELEVENLABS_API_KEY="k-di-prova", TROUPE_VOCI="elevenlabs", TROUPE_SUONI="elevenlabs", TROUPE_MUSICA="elevenlabs",
                      TROUPE_MODELLO_VOCI="", TROUPE_MODELLO_SUONI="", TROUPE_MODELLO_MUSICA="")  # non le scelte di chi lancia le prove
        with mock.patch.object(audio.ElevenLabs, "base", url), tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(audio.voci(), [{"id": "a1", "nome": "Bea, female", "anteprima": "https://p"}])
            f, detti = Path(tmp) / "x.mp3", []
            self.assertTrue(audio.genera_voce("Ciao", "a1", f))
            self.assertEqual(self.inviato("/v1/text")[0], {"text": "Ciao", "model_id": "eleven_multilingual_v2"})
            self.assertTrue(audio.genera_suono("wind", 60, f))
            self.assertEqual(self.inviato("/v1/sound")[0]["duration_seconds"], 30)
            self.assertFalse(audio.genera_musica("piano", 2, f, detti.append))
            self.assertIn("credito non basta: Upgrade", detti[0])
            self.assertEqual(self.inviato("/v1/music")[0]["music_length_ms"], 3000)

    def test_gemini(self):
        dati = base64.b64encode(suona(Path(self.base.name) / "g.wav", 1).read_bytes()).decode()
        url = self.servi({("POST", "/v1beta/interactions"): lambda c: (200, {"steps": [{"type": "thought"}, {"type": "model_output", "content": [{"type": "audio", "data": dati}]}]})})
        self.ambiente(GEMINI_API_KEY="k-di-prova", TROUPE_VOCI="gemini")
        with mock.patch.object(audio.Gemini, "base", url), tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(len({v["id"] for v in audio.voci()}), 30)
            self.assertTrue(audio.genera_voce("Ciao", "Kore", Path(tmp) / "x.mp3"))
            self.assertAlmostEqual(studio.durata_file(Path(tmp) / "x.mp3"), 1, delta=0.1)
        self.assertEqual(self.inviato("/v1beta")[0]["generation_config"], {"speech_config": [{"voice": "Kore"}]})

    def test_sul_computer(self):
        """Un audio.cpp finto: scrive il comando che riceve e un file audio."""
        with tempfile.TemporaryDirectory() as tmp:
            self.ambiente(TROUPE_CARTELLA_MODELLI=tmp, TROUPE_VOCI="troupe", TROUPE_MODELLO_VOCI=f"{sonori.REPO}/{sonori.FAMIGLIE[0]['file']}")
            self.assertFalse(audio.attivo("voci"))
            fam, casa = sonori.FAMIGLIE[0], modelli._casa(sonori.REPO)
            casa.mkdir(parents=True)
            (casa / Path(fam["file"]).name).write_bytes(b"pesi")
            (casa / "s.json").write_text(json.dumps({"id": f"{sonori.REPO}/{fam['file']}", "nome": fam["titolo"], "repo": sonori.REPO, "file": fam["file"], "byte": 4,
                                                     "parti": [{"percorso": fam["file"], "byte": 4}], "tipo": "voci", "famiglia": fam["id"]}))
            programma = Path(tmp) / ".motore" / "v" / "audiocpp_cli"
            programma.parent.mkdir(parents=True)
            finto = suona(Path(tmp) / "finto.wav", 1)
            programma.write_text(f"#!{sys.executable}\nimport json, shutil, sys\nopen({str(Path(tmp) / 'comando')!r}, 'w').write(json.dumps(sys.argv[1:]))\n"
                                 f"if 'rompi' in sys.argv: sys.exit('audiocpp_cli failed: niente')\nshutil.copy({str(finto)!r}, sys.argv[-1])\n")
            programma.chmod(0o755)
            self.assertTrue(audio.attivo("voci"))
            self.assertEqual(modelli.scaricati("voci")[0]["gruppo"], "Supertonic")
            self.assertFalse(motori.MOTORI["troupe"].configurato())  # sa parlare, non girare
            self.assertEqual(motori.MOTORI["troupe"].catalogo()["video"], [])
            f, detti = Path(tmp) / "x.mp3", []
            self.assertTrue(audio.genera_voce("Ciao", "F1", f, detti.append, "it"))
            comando = json.loads((Path(tmp) / "comando").read_text())
            self.assertEqual(comando[:4] + comando[8:14], ["--task", "tts", "--family", "supertonic", "--text", "Ciao", "--language", "it", "--voice-id", "F1"])
            self.assertFalse(audio.genera_voce("Ciao", "F1", f, detti.append, "zh"))
            self.assertIn("non parla cinese", detti[-1])
            self.assertFalse(audio.genera_voce("rompi", "F1", f, detti.append, "it"))
            self.assertIn("niente", detti[-1])
            self.assertTrue(f.exists())  # quella di prima resta

    def test_catalogo_e_pacchetti(self):
        albero = {f["file"]: {"repo": sonori.REPO, "percorso": f["file"], "byte": 10, "sha256": "x"} for f in sonori.FAMIGLIE[1:]}
        with mock.patch.object(modelli, "_albero", return_value=albero):
            v = modelli.versioni(sonori.REPO)["versioni"]
        self.assertEqual(len(v), len(sonori.FAMIGLIE) - 1)
        self.assertEqual({c["tipo"] for c in modelli.consigliati()}, {"scrittura", "immagini", "video", *audio.RUOLI})
        nomi = ["macos-arm64-metal", "macos-x64-cpu", "ubuntu-x64-cpu-portable", "ubuntu-x64-vulkan-portable", "windows-x64-cpu-portable", "windows-x64-vulkan-portable"]
        for sistema, arco, atteso in (("Darwin", "arm64", nomi[0]), ("Darwin", "x86_64", nomi[1]), ("Linux", "x86_64", nomi[3]), ("Windows", "AMD64", nomi[5])):
            self.assertEqual(modelli.pacchetti_sonori(sistema, arco)[0], atteso)
        self.assertEqual(modelli.pacchetti_sonori("Linux", "aarch64"), [])
        self.assertIn("[Instrumental]", sonori.argomenti(sonori.famiglia("ace-step"), "p", "u", "piano", 900))
        self.assertEqual(sonori.argomenti(sonori.famiglia("moss-soundeffect"), "p", "u", "wind", 90)[-3], "30.0")

    def test_scelta_dalla_pagina(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(app, "FILE_ENV", Path(tmp) / ".env"):
            self.ambiente(TROUPE_MOTORE_VIDEO="higgsfield-abbonamento", TROUPE_VOCI="", TROUPE_SUONI="", TROUPE_MUSICA="", TROUPE_CARTELLA_MODELLI=tmp, GEMINI_API_KEY="k-di-prova")
            self.assertEqual([audio.scelto(r)[1] for r in audio.RUOLI], ["elevenlabs_v4", "mirelo_text_to_audio", ""])  # chi c'era prima non perde niente
            app.usa_modello(app.ModelloDaUsare(id="gemini-3.8-flash-tts", motore="gemini", tipo="voci"))
            self.assertEqual(app.modello_adesso("voci")["dove"], "Gemini")
            self.assertEqual([s["motore"] for s in app.modelli_dei_servizi("voci", "api") if s["in_uso"]], ["gemini"])
            self.assertEqual([s["motore"] for s in app.modelli_dei_servizi("musica", "api")], ["elevenlabs"])
            app.usa_modello(app.ModelloDaUsare(id="", motore="no", tipo="voci"))
            self.assertIsNone(app.modello_adesso("voci"))
            with self.assertRaises(app.HTTPException):
                app.usa_modello(app.ModelloDaUsare(id="m", motore="gemini", tipo="suoni"))

    def test_percorsi_del_film(self):
        """Dalla pagina: carico musica e voce, cambio il volume, doppio, tolgo tutto."""
        bibbia, c = self.film()
        bibbia["voci"] = {"Ada": "v1"}
        studio.salva(bibbia, c)
        studio.rimonta(bibbia, c)
        dati = base64.b64encode(suona(Path(self.base.name) / "m.wav", 2).read_bytes()).decode()
        manda = lambda tipo, n: app.carica_file(c.name, tipo, n, app.FileCaricato(nome="m.wav", dati=dati))

        def fine(lavoro):
            limite = time.time() + 30
            while lavoro["stato"] == "in_corso" and time.time() < limite:
                time.sleep(0.02)
            self.assertEqual((lavoro["stato"], lavoro["errore"]), ("finito", None))

        with mock.patch.object(app, "OUTPUT", c.parent), mock.patch.object(studio, "chiedi_json", return_value={"battute": [{"numero": 2, "testo": "Hi"}]}):
            self.assertIn("musica.mp3", manda("musica", 0)["file"])
            self.assertIn("registrata_02.mp3", manda("voce", 2)["file"])
            with self.assertRaises(app.HTTPException):
                manda("voce", 9)
            fine(app.volume_musica(c.name, app.VolumeMusica(volume="alta")))
            self.assertEqual(app.carica(c.name)["musica"], {"volume": "alta", "caricata": "m.wav"})
            with self.assertRaises(app.HTTPException):
                app.doppia(c.name, app.Lingua(lingua="it"))
            fine(app.doppia(c.name, app.Lingua(lingua="en")))
            self.assertEqual(app.dettaglio_progetto(c.name)["doppiaggi"], [{"codice": "en", "nome": "inglese", "pronto": True, "vecchio": False}])
            self.assertTrue(str(app.esporta(c.name, "film", "en").path).endswith("film_en.mp4"))
            fine(app.togli_registrazione(c.name, 2))
            fine(app.togli_musica(c.name))
            resto = app.togli_doppiaggio(c.name, "en")
        self.assertEqual((resto["doppiaggi"], [f for f in resto["file"] if f.endswith(".mp3") or "en" in f]), ([], []))


class Comfy(ServerFinto):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp)
        for bersaglio, nome, valore in ((flussi, "CARTELLA", self.tmp / "flussi"), (motori.ComfyUI, "PAUSA", 0.01),
                                        (motori.ComfyUI, "_stato_cache", None)):
            p = mock.patch.object(bersaglio, nome, valore)
            p.start()
            self.addCleanup(p.stop)
        self.righe, self.motore = [], motori.ComfyUI()
        self.tavola = self.tmp / "tavola.jpg"
        self.tavola.write_bytes(b"\xff\xd8dati")

    def comfy(self, uscite=None, stato=None, **altre):
        giri = iter([{}, {}])
        self.ambiente(TROUPE_COMFYUI_URL=self.servi({
            ("GET", "/system_stats"): lambda c: (200, {"devices": [{"name": "cuda:0"}]}),
            ("POST", "/upload/image"): lambda c: (200, {"name": "caricata.jpg", "subfolder": ""}),
            ("POST", "/prompt"): altre.get("prompt", lambda c: (200, {"prompt_id": "p1"})),
            ("GET", "/history/p1"): lambda c: (200, next(giri, {"p1": {"outputs": uscite or {}, "status": stato or {"status_str": "success"}}})),
            ("GET", "/queue"): lambda c: (200, {"queue_running": [[0, "p1"]], "queue_pending": []}),
            ("GET", "/view"): lambda c: (200, altre.get("dati", b"contenuto"))}))

    def test_immagine(self):
        flussi.aggiungi("../../Mia foto!.json", json.dumps(immagine()))
        self.assertEqual([m["id"] for m in self.motore.catalogo()["immagini"]], ["Mia foto"])
        self.comfy({"8": {"images": [{"filename": "a.png", "type": "temp"}]}, "9": {"images": [{"filename": "b.png", "subfolder": "", "type": "output"}]}})
        self.assertTrue(self.motore.stato()["collegato"])
        self.assertTrue(self.motore.genera_immagine("Mia foto", "un cane", "16:9", self.tmp / "s.jpg", self.righe.append), self.righe)
        self.assertEqual((self.tmp / "s.jpg").read_bytes(), b"contenuto")
        self.assertTrue(any("filename=b.png" in p for p, _ in self.richieste))

    def test_video(self):
        flussi.aggiungi("wan.json", json.dumps(wan()))
        self.comfy({"31": {"images": [{"filename": "v.mp4", "type": "output"}], "animated": [True]}})
        self.assertTrue(self.motore.genera_video("wan", "corre", "9:16", 5, self.tmp / "clip.mp4", self.tavola, self.righe.append), self.righe)
        self.assertIn(self.tavola.read_bytes(), next(c for p, c in self.richieste if p == "/upload/image"))
        self.assertEqual(self.inviato("/prompt")[0]["prompt"]["11"]["inputs"]["image"], "caricata.jpg")
        self.assertFalse(self.motore.genera_video("wan", "corre", "9:16", 5, self.tmp / "c2.mp4", None, self.righe.append))
        self.assertIn("fai prima la tavola", self.righe[-1])

    @unittest.skipUnless(shutil.which("ffmpeg"), "serve ffmpeg")
    def test_webm_diventa_mp4(self):
        webm = self.tmp / "v.webm"
        subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", "color=red:s=64x64:d=1", str(webm)], check=True)
        flussi.aggiungi("wan.json", json.dumps(wan()))
        self.comfy({"31": {"gifs": [{"filename": "v.webm", "type": "output"}]}}, dati=webm.read_bytes())
        self.assertTrue(self.motore.genera_video("wan", "x", "1:1", 5, self.tmp / "c.mp4", self.tavola, self.righe.append), self.righe)
        self.assertGreater(studio.durata_file(self.tmp / "c.mp4"), 0.5)

    def test_errori(self):
        flussi.aggiungi("f.json", json.dumps(immagine()))
        gira = lambda: self.motore.genera_immagine("f", "x", "1:1", self.tmp / "s.jpg", self.righe.append)
        self.comfy(prompt=lambda c: (400, {"error": {"message": "invalid"}, "node_errors": {"4": {
            "class_type": "UNETLoader", "errors": [{"message": "Value not in list", "details": "unet_name: 'm'"}]}}}))
        self.assertFalse(gira())
        self.assertIn("UNETLoader: Value not in list unet_name", self.righe[-1])
        self.comfy(stato={"status_str": "error", "messages": [["execution_error", {"exception_message": "out of memory"}]]})
        self.assertFalse(gira())
        self.assertIn("out of memory", self.righe[-1])
        self.ambiente(TROUPE_COMFYUI_URL="http://127.0.0.1:9")
        self.assertFalse(gira())
        self.assertIn("non risponde", self.righe[-1])
        self.assertFalse(self.motore.configurato())


if __name__ == "__main__":
    unittest.main()
