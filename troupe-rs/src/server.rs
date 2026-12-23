//! Un server HTTP piccolo, solo per questo computer: le pagine di Troupe, le sue richieste in JSON e i file dei film a pezzi.

use std::borrow::Cow;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::base::*;

const RESTA_APERTA: Duration = Duration::from_secs(5);
const COLLEGAMENTI: usize = 64;
const TESTATA_MASSIMA: u64 = 64 << 10;
const CORPO_MASSIMO: u64 = 4 << 30;

pub struct Domanda {
    pub metodo: String,
    /// I pezzi dell'indirizzo, già leggibili: «/api/lavori/x» è ["api", "lavori", "x"].
    pub strada: Vec<String>,
    parametri: Vec<(String, String)>,
    intestazioni: Vec<(String, String)>,
    corpo: Vec<u8>,
}

impl Domanda {
    pub fn parametro(&self, nome: &str) -> &str {
        self.parametri.iter().find(|p| p.0 == nome).map_or("", |p| &p.1)
    }

    pub fn testa(&self, nome: &str) -> &str {
        self.intestazioni.iter().find(|i| i.0 == nome).map_or("", |i| &i.1)
    }

    /// Il JSON mandato dalla pagina. Un altro sito non può mandarlo senza che il browser chieda prima il permesso.
    pub fn corpo<'a, T: Deserialize<'a>>(&'a self) -> R<T> {
        if !self.testa("content-type").to_ascii_lowercase().starts_with("application/json") {
            return http(422, "La richiesta deve essere in JSON.");
        }
        serde_json::from_slice(&self.corpo).map_err(|e| Errore::Http(422, format!("Richiesta non valida: {e}")))
    }

    pub fn corpo_facoltativo<'a, T: Deserialize<'a> + Default>(&'a self) -> R<T> {
        if self.corpo.is_empty() { Ok(T::default()) } else { self.corpo() }
    }

    /// Le modifiche si accettano solo dalle pagine di Troupe, non da un altro sito aperto nello stesso browser.
    fn da_un_altro_sito(&self) -> bool {
        let origine = self.testa("origin");
        self.metodo != "GET" && !origine.is_empty() && origine.split_once("://").map_or(origine, |o| o.1) != self.testa("host")
    }
}

pub enum Corpo {
    Dati(Cow<'static, [u8]>),
    File(PathBuf),
}

pub struct Esito {
    codice: u16,
    tipo: &'static str,
    corpo: Corpo,
    /// Il nome con cui il browser lo salva; vuoto se lo deve mostrare.
    allegato: String,
}

impl Esito {
    pub fn json(v: &Value) -> Self {
        Self::con_codice(200, v)
    }

    fn con_codice(codice: u16, v: &Value) -> Self {
        Self { codice, tipo: "application/json", corpo: Corpo::Dati(v.to_string().into_bytes().into()), allegato: String::new() }
    }

    pub fn dati(nome: &str, dati: impl Into<Cow<'static, [u8]>>) -> Self {
        Self { codice: 200, tipo: tipo_di(nome), corpo: Corpo::Dati(dati.into()), allegato: String::new() }
    }

    pub fn file(p: PathBuf) -> Self {
        Self { codice: 200, tipo: tipo_di(&nome_file(&p)), corpo: Corpo::File(p), allegato: String::new() }
    }

    pub fn da_salvare(self, nome: impl Into<String>) -> Self {
        Self { allegato: nome.into(), ..self }
    }
}

fn tipo_di(nome: &str) -> &'static str {
    match estensione(Path::new(nome)).as_str() {
        ".html" => "text/html; charset=utf-8",
        ".css" => "text/css; charset=utf-8",
        ".js" => "text/javascript; charset=utf-8",
        ".woff2" => "font/woff2",
        ".svg" => "image/svg+xml",
        ".jpg" | ".jpeg" => "image/jpeg",
        ".png" => "image/png",
        ".webp" => "image/webp",
        ".gif" => "image/gif",
        ".mp4" | ".m4v" => "video/mp4",
        ".mp3" => "audio/mpeg",
        ".wav" => "audio/wav",
        ".pdf" => "application/pdf",
        ".zip" => "application/zip",
        ".json" => "application/json",
        ".wasm" => "application/wasm",
        ".md" => "text/markdown; charset=utf-8",
        ".txt" | ".srt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// La porta di sempre o, se la usa già un altro programma, una delle successive.
pub fn ascolta(prima: u16) -> io::Result<TcpListener> {
    let libera = |p: &u16| TcpStream::connect(("127.0.0.1", *p)).is_err();
    TcpListener::bind(("127.0.0.1", (prima..prima.saturating_add(20)).find(libera).unwrap_or(prima)))
}

pub fn servi(ascolto: TcpListener, rispondi: fn(&Domanda) -> R<Esito>) {
    static APERTI: AtomicUsize = AtomicUsize::new(0);
    struct Uno;
    impl Drop for Uno {
        fn drop(&mut self) {
            APERTI.fetch_sub(1, Ordering::SeqCst);
        }
    }
    for flusso in ascolto.incoming() {
        let Ok(flusso) = flusso else {
            std::thread::sleep(Duration::from_millis(50)); // troppi file aperti: si riprova
            continue;
        };
        APERTI.fetch_add(1, Ordering::SeqCst);
        let uno = Uno;
        if APERTI.load(Ordering::SeqCst) <= COLLEGAMENTI {
            let _ = std::thread::Builder::new().stack_size(1 << 20).spawn(move || {
                let _uno = uno;
                let _ = conversa(flusso, rispondi);
            });
        }
    }
}

fn conversa(flusso: TcpStream, rispondi: fn(&Domanda) -> R<Esito>) -> io::Result<()> {
    flusso.set_nodelay(true)?;
    flusso.set_read_timeout(Some(RESTA_APERTA))?;
    let mut entrata = BufReader::new(flusso.try_clone()?);
    let mut uscita = flusso;
    loop {
        let (domanda, chiude) = match leggi(&mut entrata, &mut uscita) {
            Ok(Some(d)) => d,
            Ok(None) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                return manda(&mut uscita, &Esito::con_codice(400, &json!({"detail": e.to_string()})), &Domanda::vuota(), true);
            }
            Err(e) => return Err(e),
        };
        let esito = if domanda.da_un_altro_sito() { http(403, "Questa richiesta arriva da un altro sito.") } else { al_riparo(&domanda, rispondi) };
        let esito = esito.unwrap_or_else(|e| match e {
            Errore::Http(codice, testo) => Esito::con_codice(codice, &json!({"detail": testo})),
            altro => Esito::con_codice(400, &json!({"detail": format!("{}.", maiuscola(&altro.to_string()).trim_end_matches('.'))})),
        });
        manda(&mut uscita, &esito, &domanda, chiude)?;
        if chiude {
            return Ok(());
        }
    }
}

/// Un inciampo del programma è un errore di quella richiesta, non la fine di Troupe.
fn al_riparo(d: &Domanda, rispondi: fn(&Domanda) -> R<Esito>) -> R<Esito> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rispondi(d))).unwrap_or_else(|_| http(500, "Qualcosa si è rotto dentro Troupe: i dettagli sono nel terminale."))
}

impl Domanda {
    fn vuota() -> Self {
        Self { metodo: "GET".into(), strada: vec![], parametri: vec![], intestazioni: vec![], corpo: vec![] }
    }
}

fn storta<T>(perche: &str) -> io::Result<T> {
    Err(io::Error::new(io::ErrorKind::InvalidData, perche.to_string()))
}

/// La prossima richiesta, e se dopo si chiude. Niente se il browser se n'è andato.
fn leggi(entrata: &mut BufReader<TcpStream>, uscita: &mut TcpStream) -> io::Result<Option<(Domanda, bool)>> {
    let mut testata = entrata.by_ref().take(TESTATA_MASSIMA);
    let mut riga = String::new();
    if testata.read_line(&mut riga)? == 0 {
        return Ok(None);
    }
    let mut parti = riga.split_whitespace();
    let (Some(metodo), Some(indirizzo), Some(versione)) = (parti.next(), parti.next(), parti.next()) else { return storta("Richiesta non valida.") };
    let (percorso, coda) = indirizzo.split_once('?').unwrap_or((indirizzo, ""));
    let mut d = Domanda {
        metodo: metodo.into(),
        strada: percorso.split('/').skip(1).map(|p| da_url(p, false)).collect(),
        parametri: coda.split('&').filter(|p| !p.is_empty()).map(|p| p.split_once('=').unwrap_or((p, ""))).map(|(k, v)| (da_url(k, true), da_url(v, true))).collect(),
        ..Domanda::vuota()
    };
    let vecchio = versione == "HTTP/1.0";
    loop {
        let mut riga = String::new();
        if testata.read_line(&mut riga)? == 0 || !riga.ends_with('\n') {
            return storta("Richiesta non valida.");
        }
        let riga = riga.trim_end();
        if riga.is_empty() {
            break;
        }
        if let Some((k, v)) = riga.split_once(':') {
            d.intestazioni.push((k.trim().to_ascii_lowercase(), v.trim().into()));
        }
    }
    let chiude = vecchio || d.testa("connection").eq_ignore_ascii_case("close");
    if !d.testa("transfer-encoding").is_empty() {
        return storta("La richiesta deve dire quanto è lunga.");
    }
    let lungo = d.testa("content-length");
    let lungo: u64 = if lungo.is_empty() { 0 } else { lungo.parse().or_else(|_| storta("Richiesta non valida."))? };
    if lungo > CORPO_MASSIMO {
        return storta("Il file è troppo grande.");
    }
    if d.testa("expect").eq_ignore_ascii_case("100-continue") {
        uscita.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    if lungo > 0 {
        d.corpo.reserve_exact(lungo.min(64 << 20) as usize);
        if entrata.by_ref().take(lungo).read_to_end(&mut d.corpo)? as u64 != lungo {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    Ok(Some((d, chiude)))
}

/// Da dove a dove (escluso) manda un file chi ne chiede un pezzo. Un errore se il pezzo non c'è.
fn pezzo(chiesto: &str, tutto: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some((da, a)) = chiesto.strip_prefix("bytes=").filter(|c| !c.contains(',')).and_then(|c| c.split_once('-')) else { return Ok(None) };
    let (da, a) = match (da.trim().parse::<u64>(), a.trim().parse::<u64>()) {
        (Ok(da), Ok(a)) => (da, a.saturating_add(1).min(tutto)),
        (Ok(da), Err(_)) => (da, tutto),
        (Err(_), Ok(ultimi)) => (tutto.saturating_sub(ultimi), tutto),
        _ => return Ok(None),
    };
    if da < a { Ok(Some((da, a))) } else { Err(()) }
}

fn manda(uscita: &mut TcpStream, e: &Esito, d: &Domanda, chiude: bool) -> io::Result<()> {
    let mut codice = e.codice;
    let mut righe = String::new();
    let (mut file, tutto, firma) = match &e.corpo {
        Corpo::Dati(dati) => {
            let firma = dati.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3));
            (None, dati.len() as u64, if e.tipo == "application/json" { String::new() } else { format!("\"{firma:x}\"") })
        }
        Corpo::File(p) => match File::open(p).and_then(|f| Ok((f.metadata()?, f))) {
            Ok((m, f)) => {
                let cambiato = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_nanos());
                (Some(f), m.len(), format!("\"{cambiato:x}-{:x}\"", m.len()))
            }
            Err(_) => return manda(uscita, &Esito::con_codice(404, &json!({"detail": "Il file non c'è più."})), d, chiude),
        },
    };
    let (mut da, mut a) = (0, tutto);
    if !firma.is_empty() {
        righe += &format!("ETag: {firma}\r\nCache-Control: no-cache\r\n");
        if codice == 200 && d.testa("if-none-match").split(',').any(|x| x.trim().trim_start_matches("W/") == firma) {
            codice = 304;
        }
    }
    if file.is_some() {
        righe += "Accept-Ranges: bytes\r\n";
        let ancora_quello = d.testa("if-range").is_empty() || d.testa("if-range") == firma;
        match pezzo(d.testa("range"), tutto) {
            _ if codice != 200 || !ancora_quello => {}
            Ok(None) => {}
            Ok(Some(p)) => {
                (codice, da, a) = (206, p.0, p.1);
                righe += &format!("Content-Range: bytes {da}-{}/{tutto}\r\n", a - 1);
            }
            Err(()) => {
                (codice, a) = (416, 0);
                righe += &format!("Content-Range: bytes */{tutto}\r\n");
            }
        }
    }
    if codice == 304 {
        a = 0;
    } else {
        righe += &format!("Content-Type: {}\r\nContent-Length: {}\r\n", e.tipo, a - da);
        if !e.allegato.is_empty() {
            righe += &format!("Content-Disposition: attachment; filename=\"{}\"\r\n", e.allegato);
        }
    }
    if chiude {
        righe += "Connection: close\r\n";
    }
    let motivo = match codice { 200 => "OK", 206 => "Partial Content", 304 => "Not Modified", 404 => "Not Found", 400..=499 => "Bad Request", _ => "Error" };
    let testata = format!("HTTP/1.1 {codice} {motivo}\r\n{righe}\r\n");
    if d.metodo == "HEAD" {
        a = da;
    }
    match (&e.corpo, &mut file) {
        (_, Some(f)) => {
            uscita.write_all(testata.as_bytes())?;
            f.seek(SeekFrom::Start(da))?;
            let mandati = io::copy(&mut f.take(a - da), uscita)?;
            if mandati != a - da {
                return Err(io::ErrorKind::UnexpectedEof.into()); // il file si è accorciato mentre lo leggevamo
            }
        }
        (Corpo::Dati(dati), _) => {
            let mut tutto = testata.into_bytes();
            tutto.extend_from_slice(&dati[da as usize..a as usize]);
            uscita.write_all(&tutto)?;
        }
        _ => {}
    }
    uscita.flush()
}

#[cfg(test)]
mod prove {
    use super::*;

    fn finto(d: &Domanda) -> R<Esito> {
        match d.strada[0].as_str() {
            "panico" => panic!("prova"),
            "file" => Ok(Esito::file(d.parametro("p").into())),
            "corpo" => Ok(Esito::json(&d.corpo::<Value>()?)),
            _ => detto("non va"),
        }
    }

    fn chiedi(porta: u16, testo: &str) -> String {
        let mut c = TcpStream::connect(("127.0.0.1", porta)).unwrap();
        c.write_all(testo.as_bytes()).unwrap();
        let mut r = String::new();
        c.read_to_string(&mut r).unwrap();
        r
    }

    #[test]
    fn pezzi_di_file() {
        assert_eq!(pezzo("bytes=2-4", 10), Ok(Some((2, 5))));
        assert_eq!(pezzo("bytes=-3", 10), Ok(Some((7, 10))));
        assert_eq!(pezzo("bytes=5-", 10), Ok(Some((5, 10))));
        assert_eq!(pezzo("bytes=10-", 10), Err(()));
        assert_eq!(pezzo("", 10), Ok(None));
    }

    #[test]
    fn risponde() {
        let ascolto = TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = ascolto.local_addr().unwrap().port();
        std::thread::spawn(move || servi(ascolto, finto));
        let f = FileProvvisorio(std::env::temp_dir().join(format!("troupe-{}.txt", a_caso(8))));
        std::fs::write(&f.0, "0123456789").unwrap();
        let dove = f.0.display();

        let r = chiedi(porta, &format!("GET /file?p={dove} HTTP/1.1\r\nRange: bytes=2-4\r\nConnection: close\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 206") && r.contains("bytes 2-4/10") && r.ends_with("\r\n\r\n234"), "{r}");
        let firma = r.split("ETag: ").nth(1).unwrap().lines().next().unwrap();
        let r = chiedi(porta, &format!("GET /file?p={dove} HTTP/1.1\r\nIf-None-Match: {firma}\r\nConnection: close\r\n\r\n"));
        assert!(r.starts_with("HTTP/1.1 304"), "{r}");
        // due richieste sullo stesso collegamento, la seconda col corpo
        let r = chiedi(porta, "GET /panico HTTP/1.1\r\n\r\nPOST /corpo HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: 7\r\nConnection: close\r\n\r\n{\"a\":1}");
        assert!(r.starts_with("HTTP/1.1 500") && r.ends_with("{\"a\":1}"), "{r}");
        let r = chiedi(porta, "POST /corpo HTTP/1.1\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
        assert!(r.starts_with("HTTP/1.1 422"), "{r}");
        let r = chiedi(porta, "POST /corpo HTTP/1.1\r\nHost: localhost:1\r\nOrigin: http://altrove.example\r\nConnection: close\r\n\r\n");
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
        let r = chiedi(porta, "GET /x HTTP/1.1\r\nConnection: close\r\n\r\n");
        assert!(r.starts_with("HTTP/1.1 400") && r.ends_with("{\"detail\":\"Non va.\"}"), "{r}");
    }
}
