//! Troupe, in un programma solo: un server per questo computer, le sue pagine e chi fa lavorare i modelli.
#![cfg_attr(all(windows, feature = "finestra"), windows_subsystem = "windows")] // niente finestra nera dietro a quella di Troupe

mod agenti;
mod app;
mod audio;
mod base;
mod consumi;
mod fermate;
#[cfg(feature = "finestra")]
mod finestra;
mod flussi;
mod fornitori;
mod impostazioni;
mod istruzioni;
mod lavori;
mod lingue;
mod modelli;
mod motori;
mod registro;
mod ritocchi;
mod server;
mod sonori;
mod studio;
mod tempi;
mod testo_locale;
mod visivi;

use base::*;

const USO: &str = "Troupe

  troupe                             apre Troupe nel browser
  troupe terminale                   crea un film dal terminale
  troupe terminale --riprendi FILM   riapre la cartella di un film
  troupe terminale --prova           arriva fino ai prompt, senza generare niente";

fn main() {
    #[cfg(feature = "finestra")]
    finestra::prepara();
    let mut argomenti = std::env::args().skip(1);
    let (mut terminale, mut prova, mut riprendi) = (false, false, None);
    while let Some(a) = argomenti.next() {
        match a.as_str() {
            "terminale" => terminale = true,
            "--prova" => (terminale, prova) = (true, true),
            "--riprendi" => match argomenti.next() {
                Some(c) => (terminale, riprendi) = (true, Some(c.into())),
                None => esci("--riprendi vuole la cartella del film."),
            },
            "--version" => return println!("Troupe {}", env!("CARGO_PKG_VERSION")),
            _ => return println!("{USO}"),
        }
    }
    if let Err(e) = std::fs::create_dir_all(output()) {
        esci(&format!("Non riesco a scrivere in {}: {e}", casa().display()));
    }
    if terminale {
        let esito = studio::terminale(riprendi, prova);
        modelli::spegni_tutto();
        return match esito {
            Ok(()) | Err(Errore::Fermato) => {}
            Err(e) => esci(&e.to_string()),
        };
    }
    // due Troupe sugli stessi film si salverebbero sopra: se è già aperto si va da lui
    let (_solo, gia) = unico();
    let indirizzo = gia.unwrap_or_else(avvia);
    #[cfg(feature = "finestra")]
    if env("BROWSER").is_empty() {
        if let Err(e) = finestra::apri(indirizzo, aspetta_uscita, chiudi_tutto) {
            esci(&format!("Non riesco ad aprire la finestra: {e}"));
        }
        return;
    }
    apri_browser(&indirizzo);
    if _solo.is_some() {
        aspetta_uscita();
        chiudi_tutto();
    }
}

fn file_aperto() -> std::path::PathBuf {
    output().join(".aperto")
}

/// Il blocco che tiene chi è aperto; se lo ha già un altro Troupe, il suo indirizzo.
fn unico() -> (Option<std::fs::File>, Option<String>) {
    let Ok(f) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).read(true).open(file_aperto()) else { return (None, None) };
    match f.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => {
            let porta = std::fs::read_to_string(file_aperto().with_extension("porta")).ok().and_then(|p| p.trim().parse::<u16>().ok());
            match porta {
                Some(p) => (None, Some(format!("http://localhost:{p}"))),
                None => esci("Troupe è già aperto."),
            }
        }
        _ => (Some(f), None),
    }
}

/// Fa partire il server e dice il suo indirizzo.
fn avvia() -> String {
    let ascolto = server::ascolta(env("TROUPE_PORTA").parse().unwrap_or(8765)).unwrap_or_else(|e| esci(&format!("Non riesco ad aprire Troupe: {e}")));
    let porta = ascolto.local_addr().map_or(8765, |a| a.port());
    let _ = std::fs::write(file_aperto().with_extension("porta"), porta.to_string());
    let indirizzo = format!("http://localhost:{porta}");
    println!("Troupe è su {indirizzo}");
    prepara_uscita();
    let servizio = std::thread::Builder::new().stack_size(256 << 10).spawn(move || server::servi(ascolto, app::rispondi));
    if let Err(e) = servizio {
        esci(&e.to_string());
    }
    indirizzo
}

/// Il modello locale occupa gigabyte di memoria: si chiude insieme a Troupe.
fn chiudi_tutto() {
    lavori::ferma_tutto();
    modelli::spegni_tutto();
}

fn esci(perche: &str) -> ! {
    eprintln!("{perche}");
    std::process::exit(1)
}

fn apri_browser(indirizzo: &str) {
    let scelto = env("BROWSER");
    let mut c = if !scelto.is_empty() {
        comando(scelto)
    } else if cfg!(target_os = "macos") {
        comando("open")
    } else if cfg!(windows) {
        comando("explorer")
    } else {
        comando("xdg-open")
    };
    c.arg(indirizzo);
    let _ = fornitori::lancia(c);
}

#[cfg(unix)]
fn segnali() -> libc::sigset_t {
    unsafe {
        let mut s = std::mem::zeroed();
        libc::sigemptyset(&mut s);
        for x in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            libc::sigaddset(&mut s, x);
        }
        s
    }
}

/// Prima di far partire gli altri thread, che ereditano la scelta: le richieste di chiudere le legge solo `aspetta_uscita`.
#[cfg(unix)]
fn prepara_uscita() {
    unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &segnali(), std::ptr::null_mut()) };
}

#[cfg(unix)]
fn aspetta_uscita() {
    let mut quale = 0;
    unsafe { libc::sigwait(&segnali(), &mut quale) };
}

/// Su Windows chiudere la finestra chiude anche i programmi partiti da qui.
#[cfg(not(unix))]
fn prepara_uscita() {}

#[cfg(not(unix))]
fn aspetta_uscita() {
    loop {
        std::thread::park();
    }
}
