//! Chi può scrivere per la troupe senza stare sul computer: con una chiave (API) o con un abbonamento.
//!
//! Quasi tutte le API parlano la lingua di OpenAI: per aggiungerne una basta una voce in API.
//! Gli abbonamenti passano dal programma ufficiale di chi li vende (Claude Code, Codex), installato e collegato dall'utente:
//! Troupe gli fa una domanda e legge la risposta, senza mai toccare password o credenziali.
//! Per Gemini l'abbonamento non c'è: Google vieta di usare quell'accesso da altri programmi.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use base64::prelude::*;
use serde_json::{json, Value};

use crate::base::*;
use crate::rx;
use crate::testo_locale::{contenuto, Detta, Foto};

pub struct Api {
    pub id: &'static str,
    pub nome: &'static str,
    pub chiave: &'static str,
    base: &'static str,
    /// Dove si crea la chiave.
    pub dove: &'static str,
    pub offre: &'static str,
}

const fn api(id: &'static str, nome: &'static str, chiave: &'static str, base: &'static str, dove: &'static str, offre: &'static str) -> Api {
    Api { id, nome, chiave, base, dove, offre }
}

pub static API: &[Api] = &[
    api("anthropic", "Claude", "ANTHROPIC_API_KEY", "https://api.anthropic.com", "https://console.anthropic.com/settings/keys", "I modelli di Anthropic."),
    api("openai", "OpenAI", "OPENAI_API_KEY", "https://api.openai.com/v1", "https://platform.openai.com/api-keys", "I modelli GPT."),
    api("gemini", "Gemini", "GEMINI_API_KEY", "https://generativelanguage.googleapis.com/v1beta/openai", "https://aistudio.google.com/apikey", "I modelli di Google."),
    api("deepseek", "DeepSeek", "DEEPSEEK_API_KEY", "https://api.deepseek.com/v1", "https://platform.deepseek.com/api_keys", "I modelli di DeepSeek."),
    api("xai", "Grok", "XAI_API_KEY", "https://api.x.ai/v1", "https://console.x.ai", "I modelli di xAI."),
    api("mistral", "Mistral", "MISTRAL_API_KEY", "https://api.mistral.ai/v1", "https://console.mistral.ai/api-keys", "I modelli europei di Mistral."),
    api("qwen", "Qwen", "DASHSCOPE_API_KEY", "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", "https://modelstudio.console.alibabacloud.com", "I modelli di Alibaba, dalla sede internazionale."),
    api("moonshot", "Kimi", "MOONSHOT_API_KEY", "https://api.moonshot.ai/v1", "https://platform.moonshot.ai/console/api-keys", "I modelli di Moonshot."),
    api("zai", "GLM", "ZAI_API_KEY", "https://api.z.ai/api/paas/v4", "https://z.ai/manage-apikey/apikey-list", "I modelli di Z.ai."),
    api("minimax", "MiniMax", "MINIMAX_API_KEY", "https://api.minimax.io/v1", "https://platform.minimax.io", "I modelli di MiniMax."),
    api("groq", "Groq", "GROQ_API_KEY", "https://api.groq.com/openai/v1", "https://console.groq.com/keys", "Modelli aperti, molto veloci."),
    api("openrouter", "OpenRouter", "OPENROUTER_API_KEY", "https://openrouter.ai/api/v1", "https://openrouter.ai/keys", "Una chiave sola per i modelli di quasi tutti."),
];

pub struct Abbonamento {
    pub id: &'static str,
    pub nome: &'static str,
    programma: &'static str,
    pub tramite: &'static str,
    pub guida: &'static str,
    pub spiega: &'static str,
    stato: &'static [&'static str],
    accedi: &'static [&'static str],
    pub modelli: &'static [(&'static str, &'static str, &'static str)],
}

pub static ABBONAMENTI: &[Abbonamento] = &[
    Abbonamento {
        id: "claude-code", nome: "Claude", programma: "claude", tramite: "Claude Code", guida: "https://code.claude.com/docs/en/setup",
        spiega: "Con il tuo piano Claude a pagamento, tramite Claude Code. Conta nei limiti d'uso del piano.",
        stato: &["auth", "status"], accedi: &["auth", "login"],
        modelli: &[("opus", "Opus", "il più capace"), ("sonnet", "Sonnet", "più veloce, consuma meno"), ("haiku", "Haiku", "il più leggero")],
    },
    Abbonamento {
        id: "codex", nome: "ChatGPT", programma: "codex", tramite: "Codex", guida: "https://developers.openai.com/codex/cli",
        spiega: "Con il tuo piano ChatGPT, tramite Codex. Conta nei limiti d'uso del piano.",
        stato: &["login", "status"], accedi: &["login"],
        modelli: &[("predefinito", "Quello scelto da Codex", "si aggiorna da solo")],
    },
];
const ATTESA_ABBONAMENTO: u64 = 15 * 60;

pub fn di_api(id: &str) -> Option<&'static Api> {
    API.iter().find(|a| a.id == id)
}

pub fn di_abbonamento(id: &str) -> Option<&'static Abbonamento> {
    ABBONAMENTI.iter().find(|a| a.id == id)
}

pub fn nome(id: &str) -> String {
    match (di_api(id), di_abbonamento(id)) {
        (Some(a), _) => a.nome.into(),
        (_, Some(a)) => format!("{}, abbonamento", a.nome),
        _ => "modello locale".into(),
    }
}

/// Tutti gli id, nell'ordine delle impostazioni.
pub fn tutti() -> impl Iterator<Item = &'static str> {
    API.iter().map(|a| a.id).chain(ABBONAMENTI.iter().map(|a| a.id)).chain(["locale"])
}

pub fn variabile_modello(id: &str) -> String {
    match id {
        "anthropic" => "TROUPE_CLAUDE_MODEL".into(),
        "openai" => "TROUPE_OPENAI_MODEL".into(),
        _ => format!("TROUPE_MODELLO_{}", id.to_uppercase().replace('-', "_")),
    }
}

pub fn modello(id: &str) -> String {
    let predefinito = match id {
        "anthropic" => "claude-opus-5-5",
        "openai" => "gpt-5",
        _ => di_abbonamento(id).map(|a| a.modelli[0].0).unwrap_or(""),
    };
    env_o(&variabile_modello(id), predefinito)
}

/// Una richiesta all'API, con la chiave al posto giusto.
fn chiama_api(a: &Api, percorso: &str, corpo: Option<&Value>, attesa: f64) -> Result<Value, Rete> {
    let chiave = env(a.chiave);
    let autorizza = format!("Bearer {chiave}");
    let mut testa = vec![("Content-Type", "application/json")];
    if a.id == "anthropic" {
        testa.extend([("x-api-key", chiave.as_str()), ("anthropic-version", "2023-06-01")]);
    } else {
        testa.push(("Authorization", &autorizza));
    }
    let corpo = corpo.map(|c| c.to_string());
    let (metodo, url) = (if corpo.is_some() { "POST" } else { "GET" }, format!("{}{percorso}", a.base));
    let mut volte = 0;
    loop {
        match chiama(metodo, &url, &testa, corpo.as_deref().map(str::as_bytes), attesa) {
            // un attimo di traffico si supera da solo
            Err(Rete::Stato(408 | 409 | 429 | 500..=599, t)) if volte < 2 && !t.contains("insufficient_quota") => {
                volte += 1;
                std::thread::sleep(Duration::from_millis(700 * volte));
            }
            altro => return altro.and_then(json_di),
        }
    }
}

/// I modelli di testo che la chiave può usare, chiesti direttamente al fornitore. Prima i più nuovi.
pub fn elenca_modelli(a: &Api) -> Result<Vec<Value>, Rete> {
    if a.id == "anthropic" {
        let r = chiama_api(a, "/v1/models?limit=100", None, 60.0)?;
        return Ok(lista(&r, "data").iter().map(|m| json!({"id": m["id"], "nome": m["display_name"].as_str().filter(|x| !x.is_empty()).unwrap_or(s(m, "id"))})).collect());
    }
    let non_scrivono = rx!("(?i)audio|realtime|tts|transcri|image|imagin|embed|moderation|instruct$|codex|whisper|guard|ocr|video|veo|lyria|live|robotics|aqa|voxtral|speech|music|banana|computer-use|asr|rerank|translat|deep-research|search|:batch|:tee");
    let mut r = chiama_api(a, "/models", None, 60.0)?;
    let mut voci: Vec<Value> = r["data"].as_array_mut().map(std::mem::take).unwrap_or_default();
    voci.retain(|m| !non_scrivono.is_match(s(m, "id")) && (a.id != "openai" || rx!(r"^(gpt-|chatgpt-|o\d)").is_match(s(m, "id"))));
    voci.sort_by_key(|m| -n(m, "created"));
    Ok(voci
        .iter()
        .map(|m| {
            let id = s(m, "id").trim_start_matches("models/");
            json!({"id": id, "nome": m["name"].as_str().filter(|x| !x.is_empty()).unwrap_or(id)})
        })
        .collect())
}

pub fn errore_chiaro(codice: Option<u16>, testo: &str) -> String {
    if matches!(codice, Some(401 | 403)) || rx!("(?i)api.?key").is_match(testo) {
        return "La chiave non viene accettata: potrebbe essere scaduta, revocata o incollata a metà. Creane una nuova e sostituiscila.".into();
    }
    if codice == Some(402) || rx!("(?i)insufficient|quota|balance|billing").is_match(testo) {
        return "La chiave è giusta ma il credito è finito: ricaricalo sul sito del fornitore.".into();
    }
    if codice == Some(429) {
        return "Troppe richieste in poco tempo: riprova fra qualche minuto.".into();
    }
    format!("Non risponde: {}", taglia(testo, 200))
}

pub fn errore_di(e: &Rete) -> String {
    match e {
        Rete::Stato(c, t) => errore_chiaro(Some(*c), t),
        Rete::Giu(t) => errore_chiaro(None, t),
    }
}

/// Con una chiave. Restituisce il testo e i token letti e scritti.
pub fn chiedi_api(a: &Api, sistema: &str, messaggio: &str, foto: &[Foto]) -> R<Detta> {
    let modello = modello(a.id);
    if modello.is_empty() {
        return detto(format!("Scegli quale modello di {} usare dalla pagina Modelli.", a.nome));
    }
    let claude = a.id == "anthropic";
    let (percorso, corpo) = if claude {
        ("/v1/messages", json!({"model": modello, "max_tokens": 16000, "system": sistema, "messages": [{"role": "user", "content": blocchi(messaggio, foto)}]}))
    } else {
        ("/chat/completions", json!({"model": modello, "messages": [{"role": "system", "content": sistema}, {"role": "user", "content": contenuto(messaggio, foto)}]}))
    };
    let r = chiama_api(a, percorso, Some(&corpo), 600.0).map_err(|e| match &e {
        Rete::Stato(400 | 404 | 415 | 422, t) if !claude && !foto.is_empty() && rx!("(?i)image|vision|multimodal|modalit|content.*(type|string)").is_match(t) => {
            Errore::SenzaVista(format!("{modello} non guarda le immagini"))
        }
        _ => Errore::Detto(format!("{}: {}", a.nome, errore_di(&e))),
    })?;
    if claude {
        let testo = lista(&r, "content").iter().filter(|b| b["type"] == "text").map(|b| s(b, "text")).collect();
        return Ok((testo, n(&r["usage"], "input_tokens"), n(&r["usage"], "output_tokens")));
    }
    let Some(scelta) = lista(&r, "choices").first() else { return detto(format!("{} ha risposto senza testo: riprova o scegli un altro modello.", a.nome)) };
    Ok((st(&scelta["message"], "content"), n(&r["usage"], "prompt_tokens"), n(&r["usage"], "completion_tokens")))
}

/// Il messaggio come lo vuole Claude.
fn blocchi(messaggio: &str, foto: &[Foto]) -> Value {
    let mut c: Vec<Value> = foto.iter().map(|(t, f)| json!({"type": "image", "source": {"type": "base64", "media_type": t, "data": f}})).collect();
    c.push(json!({"type": "text", "text": messaggio}));
    c.into()
}

// --- Abbonamenti -----------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
pub struct Stato {
    pub installato: bool,
    pub collegato: bool,
}

static STATI: Mutex<Vec<(&'static str, f64, Stato)>> = Mutex::new(Vec::new());

/// Senza chiavi API, che avrebbero la precedenza sull'abbonamento, e senza i segni di un'altra sessione aperta.
fn suo_comando(programma: &Path) -> Command {
    let mut c = comando(programma);
    let via: Vec<String> = c
        .get_envs()
        .filter_map(|(k, _)| k.to_str())
        .filter(|k| ["ANTHROPIC_", "CLAUDE", "OPENAI_", "CODEX_API"].iter().any(|p| k.starts_with(p)))
        .map(String::from)
        .collect();
    for k in via {
        c.env_remove(k);
    }
    c
}

pub fn stato(a: &'static Abbonamento) -> Stato {
    if let Some(x) = chiudi(&STATI).iter().find(|x| x.0 == a.id && ora() - x.1 < 30.0) {
        return x.2;
    }
    let mut stato = Stato::default();
    if let Some(p) = trova_ovunque(a.programma) {
        stato.installato = true;
        let mut c = suo_comando(&p);
        c.args(a.stato);
        if let Ok(u) = esegui(c, None, Some(Duration::from_secs(20))) {
            stato.collegato = if a.id == "claude-code" {
                serde_json::from_str::<Value>(&u.testo).is_ok_and(|v| vero(&v["loggedIn"]) && v["authMethod"] == "claude.ai")
            } else {
                u.codice == 0 && (u.testo + &u.errori).to_lowercase().contains("chatgpt")
            };
        }
    }
    let mut tutti = chiudi(&STATI);
    tutti.retain(|x| x.0 != a.id);
    tutti.push((a.id, ora(), stato));
    stato
}

/// Lancia un programma e lo lascia fare.
pub fn lancia(mut c: Command) -> R<()> {
    let mut figlio = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    std::thread::spawn(move || figlio.wait());
    Ok(())
}

/// Apre nel browser la pagina di accesso ufficiale; il resto lo fa l'utente.
pub fn accedi(a: &Abbonamento) -> R<()> {
    let Some(p) = trova_ovunque(a.programma) else { return detto(format!("Prima installa {}.", a.tramite)) };
    let mut c = suo_comando(&p);
    c.args(a.accedi);
    chiudi(&STATI).retain(|x| x.0 != a.id);
    lancia(c)
}

pub fn chiedi_abbonamento(a: &Abbonamento, sistema: &str, messaggio: &str, foto: &[Foto]) -> R<Detta> {
    let Some(p) = trova_ovunque(a.programma) else { return detto(format!("{} non è più installato: rimettilo o scegli un altro modello dalla pagina Modelli.", a.tramite)) };
    let vuota = Provvisoria::nuova(&std::env::temp_dir(), "troupe-")?; // una cartella vuota: non deve vedere né toccare i file di nessuno
    let claude = a.id == "claude-code";
    let mut c = suo_comando(&p);
    c.current_dir(&vuota.0);
    let ingresso = if claude { per_claude(&mut c, sistema, messaggio, foto) } else { per_codex(&mut c, sistema, messaggio, foto, &vuota.0)? };
    let u = match esegui_fermabile(c, Some(ingresso), Some(Duration::from_secs(ATTESA_ABBONAMENTO))) {
        Ok(u) => u,
        Err(Intoppo::Tempo) => return detto(format!("{} non ha risposto in {} minuti: riprova.", a.tramite, ATTESA_ABBONAMENTO / 60)),
        Err(Intoppo::Errore(e)) => return Err(e),
    };
    let eventi: Vec<Value> = u.testo.lines().filter_map(|r| serde_json::from_str(r).ok()).collect();
    let esito = if claude { leggi_claude(&eventi) } else { leggi_codex(&eventi) };
    match esito {
        Ok(d) if u.codice == 0 && !d.0.is_empty() => Ok(d),
        altro => {
            let errore = altro.err().filter(|e| !e.is_empty()).unwrap_or_else(|| u.errori.trim().to_string());
            detto(errore_abbonamento(a, if errore.is_empty() { "nessuna risposta" } else { &errore }))
        }
    }
}

fn errore_abbonamento(a: &Abbonamento, errore: &str) -> String {
    // il programma si crede collegato anche quando l'accesso è scaduto
    if rx!("(?i)authenticat|oauth|log ?in|401|unauthori").is_match(errore) {
        return format!("L'accesso a {} è scaduto: in Modelli, Scrittura, Abbonamento premi «Cambia account» ed entra di nuovo.", a.nome);
    }
    format!("{}: {}", a.tramite, coda(errore, 300))
}

fn per_claude(c: &mut Command, sistema: &str, messaggio: &str, foto: &[Foto]) -> String {
    c.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--model", &modello("claude-code"), "--system-prompt", sistema]);
    c.args(["--tools", "", "--safe-mode", "--strict-mcp-config", "--no-session-persistence"]);
    json!({"type": "user", "message": {"role": "user", "content": blocchi(messaggio, foto)}}).to_string() + "\n"
}

fn leggi_claude(eventi: &[Value]) -> Result<Detta, String> {
    let Some(fine) = eventi.iter().rev().find(|e| e["type"] == "result") else { return Err(String::new()) };
    let testo = st(fine, "result");
    if vero(&fine["is_error"]) {
        return Err(if testo.is_empty() { "ha dato errore".into() } else { testo });
    }
    let uso = &fine["usage"];
    Ok((testo, n(uso, "input_tokens") + n(uso, "cache_creation_input_tokens") + n(uso, "cache_read_input_tokens"), n(uso, "output_tokens")))
}

fn per_codex(c: &mut Command, sistema: &str, messaggio: &str, foto: &[Foto], cartella: &Path) -> R<String> {
    c.args(["exec", "--ephemeral", "--skip-git-repo-check", "--ignore-user-config", "--sandbox", "read-only"]);
    for (i, (tipo, dati)) in foto.iter().enumerate() {
        let file: PathBuf = cartella.join(format!("foto{i}.{}", tipo.split('/').nth(1).unwrap_or("jpeg")));
        std::fs::write(&file, BASE64_STANDARD.decode(dati).unwrap_or_default())?;
        c.arg("--image").arg(file);
    }
    let modello = modello("codex");
    if modello != "predefinito" {
        c.args(["--model", &modello]);
    }
    c.args(["--json", "-"]);
    Ok(format!("{sistema}\n\nRispondi solo con il testo richiesto, senza usare strumenti.\n\n{messaggio}"))
}

fn leggi_codex(eventi: &[Value]) -> Result<Detta, String> {
    let testo = eventi.iter().rev().find(|e| e["type"] == "item.completed" && e["item"]["type"] == "agent_message").map(|e| st(&e["item"], "text"));
    if let Some(t) = testo {
        let uso = eventi.iter().rev().find(|e| e["type"] == "turn.completed").map(|e| &e["usage"]).unwrap_or(&NIENTE);
        return Ok((t, n(uso, "input_tokens"), n(uso, "output_tokens")));
    }
    let male = eventi.iter().rev().find(|e| e["type"] == "turn.failed" || e["type"] == "error");
    Err(male.map(|e| [st(&e["error"], "message"), st(e, "message"), "ha dato errore".into()].into_iter().find(|t| !t.is_empty()).unwrap()).unwrap_or_default())
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn legge_le_risposte() {
        let e = [json!({"type": "result", "result": "{}", "usage": {"input_tokens": 1, "cache_read_input_tokens": 2, "output_tokens": 3}})];
        assert_eq!(leggi_claude(&e), Ok(("{}".into(), 3, 3)));
        assert_eq!(leggi_claude(&[json!({"type": "result", "is_error": true, "result": "OAuth token expired"})]), Err("OAuth token expired".into()));
        let e = [json!({"type": "item.completed", "item": {"type": "agent_message", "text": "ciao"}}), json!({"type": "turn.completed", "usage": {"input_tokens": 5, "output_tokens": 1}})];
        assert_eq!(leggi_codex(&e), Ok(("ciao".into(), 5, 1)));
        assert!(errore_abbonamento(&ABBONAMENTI[0], "OAuth token expired").contains("scaduto"));
    }
}
