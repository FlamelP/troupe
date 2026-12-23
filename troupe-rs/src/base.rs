//! Gli attrezzi di tutti: impostazioni, cartelle, errori, JSON, orologio, programmi esterni e rete.

use std::collections::HashMap;
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::fermate;

// --- Errori --------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Errore {
    /// L'ha chiesto l'utente: chi raccoglie gli errori per riprovare non deve trattenerlo.
    Fermato,
    /// Il modello legge solo testo: chi gli passa immagini decide se farne a meno.
    SenzaVista(String),
    /// Una frase per l'utente.
    Detto(String),
    /// Una risposta HTTP precisa per la pagina.
    Http(u16, String),
}

pub type R<T> = Result<T, Errore>;

impl fmt::Display for Errore {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Errore::Fermato => f.write_str("fermato"),
            Errore::SenzaVista(t) | Errore::Detto(t) | Errore::Http(_, t) => f.write_str(t),
        }
    }
}

impl From<std::io::Error> for Errore {
    fn from(e: std::io::Error) -> Self {
        Errore::Detto(e.to_string())
    }
}

impl From<serde_json::Error> for Errore {
    fn from(e: serde_json::Error) -> Self {
        Errore::Detto(format!("JSON non valido: {e}"))
    }
}

pub fn detto<T>(testo: impl Into<String>) -> R<T> {
    Err(Errore::Detto(testo.into()))
}

pub fn http<T>(codice: u16, testo: impl Into<String>) -> R<T> {
    Err(Errore::Http(codice, testo.into()))
}

/// Un lavoro andato storto non deve bloccare gli altri: il lucchetto si riprende comunque.
pub fn chiudi<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Un'espressione regolare preparata una volta sola.
#[macro_export]
macro_rules! rx {
    ($schema:expr) => {{
        static RX: std::sync::OnceLock<regex_lite::Regex> = std::sync::OnceLock::new();
        RX.get_or_init(|| regex_lite::Regex::new($schema).unwrap())
    }};
}

// --- Cartelle ------------------------------------------------------------------

/// Dove stanno film, chiavi e modelli: TROUPE_CARTELLA, oppure accanto al programma o dove lo si apre se ci sono già,
/// oppure la cartella dei dati dell'utente.
pub fn casa() -> &'static Path {
    static CASA: OnceLock<PathBuf> = OnceLock::new();
    CASA.get_or_init(|| {
        if let Some(c) = std::env::var_os("TROUPE_CARTELLA").filter(|c| !c.is_empty()) {
            return std::path::absolute(&c).unwrap_or(c.into());
        }
        let vicino = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
        for c in [vicino, std::env::current_dir().ok()].into_iter().flatten() {
            if c.join("output").is_dir() || c.join(".env").is_file() {
                return c;
            }
        }
        let utente = cartella_utente();
        if cfg!(target_os = "macos") {
            utente.join("Library/Application Support/Troupe")
        } else if cfg!(windows) {
            std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or(utente).join("Troupe")
        } else {
            utente.join(".local/share/troupe")
        }
    })
}

pub fn output() -> PathBuf {
    casa().join("output")
}

pub fn cartella_utente() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default()
}

// --- Impostazioni: l'ambiente più il file .env -----------------------------------

fn ambiente() -> &'static RwLock<HashMap<String, String>> {
    static AMBIENTE: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
    AMBIENTE.get_or_init(|| {
        let mut m: HashMap<String, String> =
            std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect();
        for riga in std::fs::read_to_string(file_env()).unwrap_or_default().lines() {
            if let Some((k, v)) = riga_env(riga) {
                m.entry(k).or_insert(v); // quello che c'è già nell'ambiente vince
            }
        }
        RwLock::new(m)
    })
}

pub fn file_env() -> PathBuf {
    casa().join(".env")
}

fn riga_env(riga: &str) -> Option<(String, String)> {
    let riga = riga.trim();
    let (k, v) = riga.strip_prefix("export ").unwrap_or(riga).split_once('=')?;
    let (k, v) = (k.trim(), v.trim());
    if k.is_empty() || k.starts_with('#') {
        return None;
    }
    for apice in ['\'', '"'] {
        if let Some((dentro, _)) = v.strip_prefix(apice).and_then(|r| r.split_once(apice)) {
            return Some((k.into(), dentro.into()));
        }
    }
    let v = if v.starts_with('#') { "" } else { v.split(" #").next().unwrap_or("").trim_end() };
    Some((k.into(), v.into()))
}

/// Il valore di un'impostazione; vuoto se manca.
pub fn env(chiave: &str) -> String {
    ambiente().read().unwrap_or_else(|e| e.into_inner()).get(chiave).cloned().unwrap_or_default()
}

pub fn env_o(chiave: &str, altrimenti: &str) -> String {
    let v = env(chiave);
    if v.is_empty() { altrimenti.into() } else { v }
}

pub fn metti_env(chiave: &str, valore: &str) {
    let mut m = ambiente().write().unwrap_or_else(|e| e.into_inner());
    if valore.is_empty() {
        m.remove(chiave);
    } else {
        m.insert(chiave.into(), valore.into());
    }
}

// --- JSON ----------------------------------------------------------------------

pub static NIENTE: Value = Value::Null;

pub fn leggi_json(file: &Path) -> R<Value> {
    Ok(serde_json::from_slice(&std::fs::read(file)?)?)
}

/// Il JSON scritto nei file, con i rientri: `spazi` 2 per i film, 1 per le schede.
pub fn json_bello(v: &Value, spazi: usize) -> Vec<u8> {
    let mut uscita = Vec::new();
    let rientro = &b"        "[..spazi];
    let mut s = serde_json::Serializer::with_formatter(&mut uscita, serde_json::ser::PrettyFormatter::with_indent(rientro));
    let _ = serde::Serialize::serialize(v, &mut s);
    uscita
}

pub fn json_testo(v: &Value) -> String {
    String::from_utf8(json_bello(v, 2)).unwrap_or_default()
}

/// Prima accanto, poi al suo posto: se il computer si spegne a metà il file di prima è ancora intero.
pub fn scrivi_sicuro(file: &Path, dati: &[u8]) -> R<()> {
    let provvisorio = con_nome(file, &format!(".{}.nuovo", nome_file(file)));
    std::fs::write(&provvisorio, dati)?;
    Ok(std::fs::rename(&provvisorio, file)?)
}

pub fn vero(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Un valore scritto in una frase.
pub fn parola(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::String(s) => s.clone(),
        altro => altro.to_string(),
    }
}

/// Il testo di un campo: vuoto se manca, se è nullo o se è falso.
pub fn st(v: &Value, campo: &str) -> String {
    match &v[campo] {
        Value::String(s) => s.clone(),
        altro if vero(altro) => altro.to_string(),
        _ => String::new(),
    }
}

/// Come `st`, senza copiare: solo per i campi che sono già testo.
pub fn s<'a>(v: &'a Value, campo: &str) -> &'a str {
    v[campo].as_str().unwrap_or("")
}

pub fn intero(v: &Value) -> i64 {
    match v {
        Value::Number(n) => n.as_i64().unwrap_or_else(|| n.as_f64().unwrap_or(0.0) as i64),
        Value::String(t) => t.trim().parse::<f64>().unwrap_or(0.0) as i64,
        Value::Bool(b) => *b as i64,
        _ => 0,
    }
}

pub fn n(v: &Value, campo: &str) -> i64 {
    intero(&v[campo])
}

pub fn decimale(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok())).unwrap_or(0.0)
}

pub fn lista<'a>(v: &'a Value, campo: &str) -> &'a [Value] {
    v[campo].as_array().map(Vec::as_slice).unwrap_or(&[])
}

/// Come `v[campo]`, ma se il campo non c'è non lo crea.
pub fn lista_mut<'a>(v: &'a mut Value, campo: &str) -> &'a mut [Value] {
    v.get_mut(campo).and_then(Value::as_array_mut).map(Vec::as_mut_slice).unwrap_or(&mut [])
}

/// Gli elementi di `bibbia[parte][elenco]`.
pub fn dentro<'a>(bibbia: &'a Value, parte: &str, elenco: &str) -> &'a [Value] {
    lista(&bibbia[parte], elenco)
}

pub fn dentro_mut<'a>(bibbia: &'a mut Value, parte: &str, elenco: &str) -> &'a mut [Value] {
    bibbia.get_mut(parte).map(|p| lista_mut(p, elenco)).unwrap_or(&mut [])
}

pub fn togli_campo(v: &mut Value, campo: &str) -> Option<Value> {
    v.as_object_mut()?.shift_remove(campo)
}

/// Restituisce il campo, creandolo se manca.
pub fn assicura<'a>(v: &'a mut Value, campo: &str, nuovo: Value) -> &'a mut Value {
    if !v.is_object() {
        *v = Value::Object(Default::default());
    }
    v.as_object_mut().unwrap().entry(campo.to_string()).or_insert(nuovo)
}

pub fn arrotonda(x: f64, cifre: i32) -> f64 {
    let f = 10f64.powi(cifre);
    (x * f).round() / f
}

// --- Testi ---------------------------------------------------------------------

pub fn maiuscola(t: &str) -> String {
    let mut c = t.chars();
    c.next().map(|p| p.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub fn taglia(t: &str, massimo: usize) -> &str {
    t.char_indices().nth(massimo).map(|(i, _)| &t[..i]).unwrap_or(t)
}

/// Gli ultimi `massimo` caratteri.
pub fn coda(t: &str, massimo: usize) -> &str {
    let salta = t.chars().count().saturating_sub(massimo);
    t.char_indices().nth(salta).map(|(i, _)| &t[i..]).unwrap_or("")
}

pub fn di_parola(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Per gli indirizzi: come `urllib.parse.quote`; `salvi` sono i caratteri da lasciare.
pub fn per_url(t: &str, salvi: &str) -> String {
    let mut u = String::with_capacity(t.len());
    for b in t.bytes() {
        let c = b as char;
        if b.is_ascii_alphanumeric() || "_.-~".contains(c) || (b.is_ascii() && salvi.contains(c)) {
            u.push(c);
        } else {
            u.push_str(&format!("%{b:02X}"));
        }
    }
    u
}

pub fn da_url(t: &str, piu_e_spazio: bool) -> String {
    let (b, mut u, mut i) = (t.as_bytes(), Vec::with_capacity(t.len()), 0);
    while i < b.len() {
        let esa = |c: u8| (c as char).to_digit(16).map(|x| x as u8);
        match b[i] {
            b'%' if i + 2 < b.len() && esa(b[i + 1]).is_some() && esa(b[i + 2]).is_some() => {
                u.push(esa(b[i + 1]).unwrap() * 16 + esa(b[i + 2]).unwrap());
                i += 2;
            }
            b'+' if piu_e_spazio => u.push(b' '),
            c => u.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&u).into_owned()
}

// --- File ----------------------------------------------------------------------

pub fn nome_file(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Solo il nome, senza cartelle: anche per i nomi che arrivano dalla pagina.
pub fn solo_nome(t: &str) -> String {
    nome_file(Path::new(t))
}

pub fn radice(p: &Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// L'estensione col punto, minuscola; vuota se non c'è.
pub fn estensione(p: &Path) -> String {
    p.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

pub fn con_nome(p: &Path, nome: &str) -> PathBuf {
    p.with_file_name(nome)
}

pub fn quando(p: &Path) -> Option<f64> {
    p.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs_f64())
}

pub fn peso(p: &Path) -> u64 {
    p.metadata().map(|m| m.len()).unwrap_or(0)
}

pub fn via(p: &Path) {
    let _ = std::fs::remove_file(p);
}

/// I nomi in una cartella, in ordine.
pub fn nomi(cartella: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        std::fs::read_dir(cartella).map(|d| d.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Una cartella provvisoria, che sparisce quando non serve più.
pub struct Provvisoria(pub PathBuf);

impl Provvisoria {
    pub fn nuova(dove: &Path, prefisso: &str) -> R<Self> {
        let c = dove.join(format!("{prefisso}{}", a_caso(12)));
        std::fs::create_dir_all(&c)?;
        Ok(Self(c))
    }
}

impl Drop for Provvisoria {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Un file provvisorio, che sparisce quando non serve più.
pub struct FileProvvisorio(pub PathBuf);

impl Drop for FileProvvisorio {
    fn drop(&mut self) {
        via(&self.0);
    }
}

// --- Caso e orologio -------------------------------------------------------------

/// Per nomi e semi: un numero imprevedibile a ogni chiamata.
pub fn numero_a_caso() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

pub fn a_caso(cifre: usize) -> String {
    let mut t = String::new();
    while t.len() < cifre {
        t.push_str(&format!("{:016x}", numero_a_caso()));
    }
    t.truncate(cifre);
    t
}

pub fn ora() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Anno, mese, giorno, ora, minuti e secondi qui, adesso.
#[cfg(unix)]
fn orologio() -> [i32; 6] {
    unsafe {
        let t = ora() as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        [tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec]
    }
}

#[cfg(windows)]
fn orologio() -> [i32; 6] {
    extern "system" {
        fn GetLocalTime(t: *mut [u16; 8]);
    }
    let mut t = [0u16; 8];
    unsafe { GetLocalTime(&mut t) };
    [t[0], t[1], t[3], t[4], t[5], t[6]].map(i32::from)
}

pub fn mese() -> String {
    let o = orologio();
    format!("{}-{:02}", o[0], o[1])
}

pub fn data_e_ora() -> String {
    let o = orologio();
    format!("{}{:02}{:02}-{:02}{:02}{:02}", o[0], o[1], o[2], o[3], o[4], o[5])
}

// --- Il computer -----------------------------------------------------------------

#[cfg(unix)]
pub fn memoria() -> u64 {
    unsafe { (libc::sysconf(libc::_SC_PAGESIZE).max(0) as u64) * (libc::sysconf(libc::_SC_PHYS_PAGES).max(0) as u64) }
}

#[cfg(windows)]
pub fn memoria() -> u64 {
    extern "system" {
        fn GetPhysicallyInstalledSystemMemory(kb: *mut u64) -> i32;
    }
    let mut kb = 0;
    unsafe { GetPhysicallyInstalledSystemMemory(&mut kb) };
    kb * 1024
}

#[cfg(unix)]
#[allow(clippy::unnecessary_cast)]
pub fn spazio_libero(dove: &Path) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(dove.as_os_str().as_bytes()) else { return 0 };
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut s) != 0 {
            return 0;
        }
        s.f_bavail as u64 * s.f_frsize as u64
    }
}

#[cfg(windows)]
pub fn spazio_libero(dove: &Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn GetDiskFreeSpaceExW(dove: *const u16, libero: *mut u64, totale: *mut u64, tutto: *mut u64) -> i32;
    }
    let largo: Vec<u16> = dove.as_os_str().encode_wide().chain([0]).collect();
    let mut libero = 0;
    unsafe { GetDiskFreeSpaceExW(largo.as_ptr(), &mut libero, std::ptr::null_mut(), std::ptr::null_mut()) };
    libero
}

// --- Programmi esterni -----------------------------------------------------------

fn in_cartelle(nome: &str, percorsi: &std::ffi::OsStr) -> Option<PathBuf> {
    let finali: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ""] } else { &[""] };
    std::env::split_paths(percorsi).flat_map(|c| finali.iter().map(move |f| c.join(format!("{nome}{f}")))).find(|p| eseguibile(p))
}

fn eseguibile(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata().map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
    }
    #[cfg(not(unix))]
    p.is_file()
}

pub fn trova_programma(nome: &str) -> Option<PathBuf> {
    in_cartelle(nome, env("PATH").as_ref())
}

/// Anche nei posti che un programma aperto dalla scrivania non si vede nel PATH.
pub fn trova_ovunque(nome: &str) -> Option<PathBuf> {
    trova_programma(nome).or_else(|| {
        [cartella_utente().join(".local/bin"), "/opt/homebrew/bin".into(), "/usr/local/bin".into()]
            .iter()
            .find_map(|c| in_cartelle(nome, c.as_os_str()))
    })
}

pub fn ha_ffmpeg() -> bool {
    trova_programma("ffmpeg").is_some()
}

/// Un comando con le impostazioni di Troupe nell'ambiente.
pub fn comando(programma: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(programma);
    c.env_clear().envs(ambiente().read().unwrap_or_else(|e| e.into_inner()).iter());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // senza aprire una finestra nera
    }
    c
}

pub struct Uscita {
    /// Negativo se il programma è stato ucciso.
    pub codice: i32,
    pub testo: String,
    pub errori: String,
}

pub enum Intoppo {
    Tempo,
    Errore(Errore),
}

impl From<std::io::Error> for Intoppo {
    fn from(e: std::io::Error) -> Self {
        Intoppo::Errore(e.into())
    }
}

/// Aspetta la fine senza tenere il lucchetto: intanto qualcun altro può uccidere il programma.
pub fn aspetta(figlio: &Mutex<Child>, limite: Option<Instant>) -> Option<i32> {
    let mut pausa = 5;
    loop {
        if let Ok(Some(stato)) = chiudi(figlio).try_wait() {
            return Some(stato.code().unwrap_or(-1));
        }
        if limite.is_some_and(|l| Instant::now() > l) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(pausa));
        pausa = (pausa * 2).min(100);
    }
}

/// Lancia un programma e ne raccoglie le parole.
pub fn esegui(c: Command, ingresso: Option<String>, attesa: Option<Duration>) -> Result<Uscita, Intoppo> {
    lancia_e_leggi(c, ingresso, attesa, false)
}

/// Come `esegui`, ma se l'utente ferma il lavoro il programma si spegne subito.
pub fn esegui_fermabile(c: Command, ingresso: Option<String>, attesa: Option<Duration>) -> Result<Uscita, Intoppo> {
    lancia_e_leggi(c, ingresso, attesa, true)
}

fn lancia_e_leggi(mut c: Command, ingresso: Option<String>, attesa: Option<Duration>, fermabile: bool) -> Result<Uscita, Intoppo> {
    c.stdin(if ingresso.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut figlio = c.spawn()?;
    let scrive = figlio.stdin.take().zip(ingresso).map(|(mut f, t)| std::thread::spawn(move || drop(f.write_all(t.as_bytes()))));
    let raccogli = |mut f: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = f.read_to_end(&mut b);
            String::from_utf8_lossy(&b).into_owned()
        })
    };
    let testo = raccogli(Box::new(figlio.stdout.take().unwrap()));
    let errori = raccogli(Box::new(figlio.stderr.take().unwrap()));
    let figlio = Arc::new(Mutex::new(figlio));
    let limite = attesa.map(|a| Instant::now() + a);
    let fine = if fermabile {
        let mio = figlio.clone();
        fermate::spegnendo(move || drop(chiudi(&mio).kill()), || Ok(aspetta(&figlio, limite)))
    } else {
        Ok(aspetta(&figlio, limite))
    };
    let codice = match fine {
        Ok(Some(codice)) => codice,
        male => {
            let _ = chiudi(&figlio).kill();
            let _ = chiudi(&figlio).wait();
            return Err(male.err().map_or(Intoppo::Tempo, Intoppo::Errore));
        }
    };
    if let Some(t) = scrive {
        let _ = t.join();
    }
    if fermabile && codice != 0 && fermate::richiesta() {
        return Err(Intoppo::Errore(Errore::Fermato));
    }
    Ok(Uscita { codice, testo: testo.join().unwrap_or_default(), errori: errori.join().unwrap_or_default() })
}

/// ffmpeg: o riesce, o dice cosa non va.
pub fn ffmpeg<T: AsRef<std::ffi::OsStr>>(argomenti: impl IntoIterator<Item = T>) -> R<()> {
    let mut c = comando("ffmpeg");
    c.args(["-y", "-loglevel", "error"]).args(argomenti);
    match esegui(c, None, None) {
        Ok(u) if u.codice == 0 => Ok(()),
        Ok(u) => detto(format!("ffmpeg non ce l'ha fatta: {}", coda(u.errori.trim(), 200))),
        Err(Intoppo::Errore(e)) => Err(e),
        Err(Intoppo::Tempo) => detto("ffmpeg ci mette troppo"),
    }
}

/// Più cose insieme, con al massimo `quanti` aiutanti; i risultati restano in ordine.
pub fn insieme<'a, T: Sync, U: Send>(quanti: usize, voci: &'a [T], f: impl Fn(&'a T) -> U + Sync) -> Vec<U> {
    let prossimo = std::sync::atomic::AtomicUsize::new(0);
    let fatti: Mutex<Vec<(usize, U)>> = Mutex::new(Vec::with_capacity(voci.len()));
    std::thread::scope(|s| {
        for _ in 0..quanti.min(voci.len()) {
            s.spawn(|| loop {
                let i = prossimo.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(v) = voci.get(i) else { break };
                let u = f(v);
                chiudi(&fatti).push((i, u));
            });
        }
    });
    let mut fatti = fatti.into_inner().unwrap_or_else(|e| e.into_inner());
    fatti.sort_by_key(|(i, _)| *i);
    fatti.into_iter().map(|(_, u)| u).collect()
}

// --- Rete ------------------------------------------------------------------------

/// Una richiesta andata male: ha risposto con un errore, oppure non ha risposto.
pub enum Rete {
    Stato(u16, String),
    Giu(String),
}

impl Rete {
    pub fn testo(&self) -> &str {
        match self {
            Rete::Stato(_, t) | Rete::Giu(t) => t,
        }
    }
}

pub type Risposta = ureq::http::Response<ureq::Body>;

fn agente(locale: bool) -> &'static ureq::Agent {
    static FUORI: OnceLock<ureq::Agent> = OnceLock::new();
    static QUI: OnceLock<ureq::Agent> = OnceLock::new();
    let base = || ureq::Agent::config_builder().http_status_as_error(false).max_idle_connections(2).user_agent("Troupe");
    if locale {
        QUI.get_or_init(|| base().proxy(None).build().into())
    } else {
        FUORI.get_or_init(|| base().build().into())
    }
}

/// Il nome del sito in un indirizzo.
pub fn sito(url: &str) -> &str {
    url.split("://").nth(1).unwrap_or(url).split(['/', '?']).next().unwrap_or("")
}

/// Una richiesta HTTP. `corpo` vuoto con GET; `attesa` vale per tutta la risposta.
pub fn chiama(metodo: &str, url: &str, intestazioni: &[(&str, &str)], corpo: Option<&[u8]>, attesa: f64) -> Result<Risposta, Rete> {
    let casa = sito(url).rsplit_once(':').map(|x| x.0).unwrap_or(sito(url));
    let locale = matches!(casa, "localhost" | "127.0.0.1" | "[::1]");
    let mut r = ureq::http::Request::builder().method(metodo).uri(url);
    for (k, v) in intestazioni {
        r = r.header(*k, *v);
    }
    let agente = agente(locale);
    let tempo = Some(Duration::from_secs_f64(attesa));
    let esito = match corpo {
        Some(c) => r.body(c).map_err(|e| Rete::Giu(e.to_string())).and_then(|r| {
            agente.run(agente.configure_request(r).timeout_global(tempo).build()).map_err(|e| Rete::Giu(e.to_string()))
        }),
        None => r.body(()).map_err(|e| Rete::Giu(e.to_string())).and_then(|r| {
            agente.run(agente.configure_request(r).timeout_global(tempo).build()).map_err(|e| Rete::Giu(e.to_string()))
        }),
    }?;
    let codice = esito.status().as_u16();
    if codice >= 400 {
        let mut testo = String::new();
        let _ = esito.into_body().into_reader().take(200_000).read_to_string(&mut testo);
        return Err(Rete::Stato(codice, testo));
    }
    Ok(esito)
}

pub fn corpo_di(r: Risposta) -> Result<Vec<u8>, Rete> {
    let mut b = Vec::new();
    r.into_body().into_reader().read_to_end(&mut b).map_err(|e| Rete::Giu(e.to_string()))?;
    Ok(b)
}

pub fn json_di(r: Risposta) -> Result<Value, Rete> {
    serde_json::from_slice(&corpo_di(r)?).map_err(|e| Rete::Giu(format!("risposta illeggibile: {e}")))
}

/// Scarica un file scrivendolo man mano sul disco.
pub fn scarica_file(url: &str, file: &Path) -> R<()> {
    let r = chiama("GET", url, &[], None, 1800.0).map_err(|e| Errore::Detto(format!("non riesco a scaricare il risultato: {}", taglia(e.testo(), 200))))?;
    let mut f = std::fs::File::create(file)?;
    std::io::copy(&mut r.into_body().into_reader(), &mut f)?;
    Ok(())
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn righe_env() {
        let r = |t| riga_env(t);
        assert_eq!(r("A=1"), Some(("A".into(), "1".into())));
        assert_eq!(r("export A = 'x # y' # nota"), Some(("A".into(), "x # y".into())));
        assert_eq!(r("A=b c # nota"), Some(("A".into(), "b c".into())));
        assert_eq!(r("A= # nota"), Some(("A".into(), "".into())));
        assert_eq!(r("# A=1"), None);
    }

    #[test]
    fn indirizzi() {
        assert_eq!(per_url("a b/ç", "/"), "a%20b/%C3%A7");
        assert_eq!(da_url("a%20b+%C3%A7%", true), "a b ç%");
        assert_eq!(sito("https://a.b:80/c?d"), "a.b:80");
    }

    #[test]
    fn testi() {
        assert_eq!(taglia("èàì", 2), "èà");
        assert_eq!(coda("èàì", 2), "àì");
        assert_eq!(maiuscola("è vero"), "È vero");
    }
}
