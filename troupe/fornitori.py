"""Chi può scrivere per la troupe senza stare sul computer: con una chiave (API) o con un abbonamento.

Quasi tutte le API parlano la lingua di OpenAI: per aggiungerne una basta una voce in API.
Gli abbonamenti passano dal programma ufficiale di chi li vende (Claude Code, Codex), installato e collegato dall'utente:
Troupe gli fa una domanda e legge la risposta, senza mai toccare password o credenziali.
Per Gemini l'abbonamento non c'è: Google vieta di usare quell'accesso da altri programmi.
"""

import base64
import json
import os
import re
import shutil
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import fermate
import testo_locale

# id -> nome, variabile della chiave, indirizzo (vuoto = quello di fabbrica), dove si crea la chiave, cosa offre
API = {
    "anthropic": ("Claude", "ANTHROPIC_API_KEY", "", "https://console.anthropic.com/settings/keys", "I modelli di Anthropic."),
    "openai": ("OpenAI", "OPENAI_API_KEY", "", "https://platform.openai.com/api-keys", "I modelli GPT."),
    "gemini": ("Gemini", "GEMINI_API_KEY", "https://generativelanguage.googleapis.com/v1beta/openai/", "https://aistudio.google.com/apikey", "I modelli di Google."),
    "deepseek": ("DeepSeek", "DEEPSEEK_API_KEY", "https://api.deepseek.com/v1", "https://platform.deepseek.com/api_keys", "I modelli di DeepSeek."),
    "xai": ("Grok", "XAI_API_KEY", "https://api.x.ai/v1", "https://console.x.ai", "I modelli di xAI."),
    "mistral": ("Mistral", "MISTRAL_API_KEY", "https://api.mistral.ai/v1", "https://console.mistral.ai/api-keys", "I modelli europei di Mistral."),
    "qwen": ("Qwen", "DASHSCOPE_API_KEY", "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", "https://modelstudio.console.alibabacloud.com", "I modelli di Alibaba, dalla sede internazionale."),
    "moonshot": ("Kimi", "MOONSHOT_API_KEY", "https://api.moonshot.ai/v1", "https://platform.moonshot.ai/console/api-keys", "I modelli di Moonshot."),
    "zai": ("GLM", "ZAI_API_KEY", "https://api.z.ai/api/paas/v4/", "https://z.ai/manage-apikey/apikey-list", "I modelli di Z.ai."),
    "minimax": ("MiniMax", "MINIMAX_API_KEY", "https://api.minimax.io/v1", "https://platform.minimax.io", "I modelli di MiniMax."),
    "groq": ("Groq", "GROQ_API_KEY", "https://api.groq.com/openai/v1", "https://console.groq.com/keys", "Modelli aperti, molto veloci."),
    "openrouter": ("OpenRouter", "OPENROUTER_API_KEY", "https://openrouter.ai/api/v1", "https://openrouter.ai/keys", "Una chiave sola per i modelli di quasi tutti."),
}
ABBONAMENTI = {
    "claude-code": {"nome": "Claude", "programma": "claude", "tramite": "Claude Code", "guida": "https://code.claude.com/docs/en/setup",
                    "spiega": "Con il tuo piano Claude a pagamento, tramite Claude Code. Conta nei limiti d'uso del piano.",
                    "stato": ["auth", "status"], "accedi": ["auth", "login"],
                    "modelli": [("opus", "Opus", "il più capace"), ("sonnet", "Sonnet", "più veloce, consuma meno"), ("haiku", "Haiku", "il più leggero")]},
    "codex": {"nome": "ChatGPT", "programma": "codex", "tramite": "Codex", "guida": "https://developers.openai.com/codex/cli",
              "spiega": "Con il tuo piano ChatGPT, tramite Codex. Conta nei limiti d'uso del piano.",
              "stato": ["login", "status"], "accedi": ["login"],
              "modelli": [("predefinito", "Quello scelto da Codex", "si aggiorna da solo")]},
}
CHIAVI = {f: v[1] for f, v in API.items()}
NOMI = {**{f: v[0] for f, v in API.items()}, **{f: f"{v['nome']}, abbonamento" for f, v in ABBONAMENTI.items()}, "locale": "modello locale"}
PREDEFINITI = {"anthropic": "claude-opus-5-5", "openai": "gpt-5", **{f: v["modelli"][0][0] for f, v in ABBONAMENTI.items()}}
ATTESA_ABBONAMENTO = 15 * 60

NON_SCRIVONO = re.compile(r"audio|realtime|tts|transcri|image|imagin|embed|moderation|instruct$|codex|whisper|guard|ocr|video|veo|lyria|live|robotics|aqa|voxtral|"
                          r"speech|music|banana|computer-use|asr|rerank|translat|deep-research|search|:batch|:tee", re.I)


def variabile_modello(fornitore: str) -> str:
    return {"anthropic": "TROUPE_CLAUDE_MODEL", "openai": "TROUPE_OPENAI_MODEL"}.get(fornitore) or f"TROUPE_MODELLO_{fornitore.upper().replace('-', '_')}"


def modello(fornitore: str) -> str:
    return os.getenv(variabile_modello(fornitore)) or PREDEFINITI.get(fornitore, "")


def _cliente(fornitore: str):
    from openai import OpenAI

    return OpenAI(api_key=os.getenv(CHIAVI[fornitore]), base_url=API[fornitore][2] or None)


def elenca_modelli(fornitore: str) -> list[dict]:
    """I modelli di testo che la chiave può usare, chiesti direttamente al fornitore. Prima i più nuovi."""
    if fornitore == "anthropic":
        import anthropic

        return [{"id": m.id, "nome": m.display_name or m.id} for m in anthropic.Anthropic().models.list(limit=100)]
    voci = [m for m in _cliente(fornitore).models.list() if not NON_SCRIVONO.search(m.id)]
    if fornitore == "openai":
        voci = [m for m in voci if re.match(r"gpt-|chatgpt-|o\d", m.id)]
    voci.sort(key=lambda m: getattr(m, "created", None) or 0, reverse=True)
    return [{"id": i, "nome": getattr(m, "name", None) or i} for m in voci for i in [m.id.removeprefix("models/")]]


def errore_chiaro(e: Exception) -> str:
    codice, testo = getattr(e, "status_code", None), str(e)
    if codice in (401, 403) or re.search(r"api.?key", testo, re.I):
        return "La chiave non viene accettata: potrebbe essere scaduta, revocata o incollata a metà. Creane una nuova e sostituiscila."
    if codice == 402 or re.search(r"insufficient|quota|balance|billing", testo, re.I):
        return "La chiave è giusta ma il credito è finito: ricaricalo sul sito del fornitore."
    if codice == 429:
        return "Troppe richieste in poco tempo: riprova fra qualche minuto."
    return f"Non risponde: {testo[:200]}"


def chiedi_api(fornitore: str, sistema: str, messaggio: str, foto: list[tuple[str, str]]) -> tuple[str, int, int]:
    """Per tutti quelli compatibili con OpenAI. Restituisce il testo e i token letti e scritti."""
    import openai

    if not modello(fornitore):
        raise RuntimeError(f"Scegli quale modello di {NOMI[fornitore]} usare dalla pagina Modelli.")
    contenuto = [*({"type": "image_url", "image_url": {"url": f"data:{t};base64,{f}"}} for t, f in foto), {"type": "text", "text": messaggio}] if foto else messaggio
    try:
        risposta = _cliente(fornitore).chat.completions.create(
            model=modello(fornitore), messages=[{"role": "system", "content": sistema}, {"role": "user", "content": contenuto}])
    except openai.APIStatusError as e:
        if foto and e.status_code in (400, 404, 415, 422) and re.search(r"image|vision|multimodal|modalit|content.*(type|string)", str(e), re.I):
            raise testo_locale.SenzaVista(f"{modello(fornitore)} non guarda le immagini") from e
        raise RuntimeError(f"{NOMI[fornitore]}: {errore_chiaro(e)}") from e
    uso = risposta.usage
    if not risposta.choices:
        raise RuntimeError(f"{NOMI[fornitore]} ha risposto senza testo: riprova o scegli un altro modello.")
    return risposta.choices[0].message.content or "", uso.prompt_tokens if uso else 0, uso.completion_tokens if uso else 0


# ---------------------------------------------------------------------------
# Abbonamenti
# ---------------------------------------------------------------------------

_stati: dict[str, tuple[float, dict]] = {}


def programma(abbonamento: str) -> str | None:
    nome = ABBONAMENTI[abbonamento]["programma"]
    altrove = os.pathsep.join(str(p) for p in (Path.home() / ".local/bin", "/opt/homebrew/bin", "/usr/local/bin"))
    return shutil.which(nome) or shutil.which(nome, path=altrove)


def _ambiente() -> dict:
    """Senza chiavi API, che avrebbero la precedenza sull'abbonamento, e senza i segni di un'altra sessione aperta."""
    return {k: v for k, v in os.environ.items() if not k.startswith(("ANTHROPIC_", "CLAUDE", "OPENAI_", "CODEX_API"))}


def stato_abbonamento(abbonamento: str, forza: bool = False) -> dict:
    quando, stato = _stati.get(abbonamento, (0, {}))
    if not forza and time.time() - quando < 30:
        return stato
    dati, dove = ABBONAMENTI[abbonamento], programma(abbonamento)
    stato = {"installato": bool(dove), "collegato": False}
    if dove:
        try:
            r = subprocess.run([dove, *dati["stato"]], capture_output=True, text=True, timeout=20, env=_ambiente(), stdin=subprocess.DEVNULL)
            if abbonamento == "claude-code":
                voce = json.loads(r.stdout or "{}")
                stato["collegato"] = bool(voce.get("loggedIn")) and voce.get("authMethod") == "claude.ai"
            else:
                stato["collegato"] = r.returncode == 0 and "chatgpt" in (r.stdout + r.stderr).lower()
        except (OSError, ValueError, subprocess.TimeoutExpired):
            pass
    _stati[abbonamento] = (time.time(), stato)
    return stato


def accedi(abbonamento: str) -> None:
    """Apre nel browser la pagina di accesso ufficiale; il resto lo fa l'utente."""
    dove = programma(abbonamento)
    if not dove:
        raise RuntimeError(f"Prima installa {ABBONAMENTI[abbonamento]['tramite']}.")
    subprocess.Popen([dove, *ABBONAMENTI[abbonamento]["accedi"]], env=_ambiente(), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    _stati.pop(abbonamento, None)


def chiedi_abbonamento(abbonamento: str, sistema: str, messaggio: str, foto: list[tuple[str, str]]) -> tuple[str, int, int]:
    dati, dove = ABBONAMENTI[abbonamento], programma(abbonamento)
    if not dove:
        raise RuntimeError(f"{dati['tramite']} non è più installato: rimettilo o scegli un altro modello dalla pagina Modelli.")
    with tempfile.TemporaryDirectory() as vuota:  # una cartella vuota: non deve vedere né toccare i file di nessuno
        comando, ingresso = (_claude if abbonamento == "claude-code" else _codex)(dove, sistema, messaggio, foto, Path(vuota))
        try:
            r = fermate.esegui(comando, ingresso, ATTESA_ABBONAMENTO, env=_ambiente(), cwd=vuota)
        except subprocess.TimeoutExpired:
            raise RuntimeError(f"{dati['tramite']} non ha risposto in {ATTESA_ABBONAMENTO // 60} minuti: riprova.") from None
        eventi = []
        for riga in r.stdout.splitlines():
            try:
                eventi.append(json.loads(riga))
            except ValueError:
                pass
        testo, letti, scritti, errore = (_leggi_claude if abbonamento == "claude-code" else _leggi_codex)(eventi)
    if errore or r.returncode or not testo:
        raise RuntimeError(errore_abbonamento(abbonamento, errore or r.stderr.strip() or "nessuna risposta"))
    return testo, letti, scritti


def errore_abbonamento(abbonamento: str, errore: str) -> str:
    dati = ABBONAMENTI[abbonamento]
    if re.search(r"authenticat|oauth|log ?in|401|unauthori", errore, re.I):  # il programma si crede collegato anche quando l'accesso è scaduto
        return f"L'accesso a {dati['nome']} è scaduto: in Modelli, Scrittura, Abbonamento premi «Cambia account» ed entra di nuovo."
    return f"{dati['tramite']}: {errore[-300:]}"


def _claude(dove, sistema, messaggio, foto, cartella) -> tuple[list[str], str]:
    contenuto = [*({"type": "image", "source": {"type": "base64", "media_type": t, "data": f}} for t, f in foto), {"type": "text", "text": messaggio}]
    comando = [dove, "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--model", modello("claude-code"),
               "--system-prompt", sistema, "--tools", "", "--safe-mode", "--strict-mcp-config", "--no-session-persistence"]
    return comando, json.dumps({"type": "user", "message": {"role": "user", "content": contenuto}}) + "\n"


def _leggi_claude(eventi) -> tuple[str, int, int, str]:
    fine = next((e for e in reversed(eventi) if e.get("type") == "result"), {})
    uso = fine.get("usage") or {}
    letti = sum(uso.get(k) or 0 for k in ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"))
    testo = str(fine.get("result") or "")
    return ("", 0, 0, testo or "ha dato errore") if fine.get("is_error") else (testo, letti, uso.get("output_tokens") or 0, "")


def _codex(dove, sistema, messaggio, foto, cartella) -> tuple[list[str], str]:
    comando = [dove, "exec", "--ephemeral", "--skip-git-repo-check", "--ignore-user-config", "--sandbox", "read-only"]
    for n, (tipo, dati) in enumerate(foto):
        file = cartella / f"foto{n}.{tipo.split('/')[1]}"
        file.write_bytes(base64.b64decode(dati))
        comando += ["--image", str(file)]
    if modello("codex") != "predefinito":
        comando += ["--model", modello("codex")]
    return [*comando, "--json", "-"], f"{sistema}\n\nRispondi solo con il testo richiesto, senza usare strumenti.\n\n{messaggio}"


def _leggi_codex(eventi) -> tuple[str, int, int, str]:
    testi = [e["item"].get("text", "") for e in eventi if e.get("type") == "item.completed" and (e.get("item") or {}).get("type") == "agent_message"]
    uso = next((e.get("usage") or {} for e in reversed(eventi) if e.get("type") == "turn.completed"), {})
    errore = next((str((e.get("error") or {}).get("message") or e.get("message") or "ha dato errore") for e in reversed(eventi) if e.get("type") in ("turn.failed", "error")), "")
    return (testi[-1], uso.get("input_tokens") or 0, uso.get("output_tokens") or 0, "") if testi else ("", 0, 0, errore)


def stati_abbonamenti() -> dict[str, dict]:
    with ThreadPoolExecutor(2) as insieme:
        return dict(zip(ABBONAMENTI, insieme.map(stato_abbonamento, ABBONAMENTI)))
