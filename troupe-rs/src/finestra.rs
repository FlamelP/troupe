//! La finestra di Troupe.app: le stesse pagine, con il motore web che il sistema ha già.

use crate::{base::*, fornitori, lavori, lingue, lingue::t};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Window, WindowBuilder},
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

const FONDO: (u8, u8, u8, u8) = (230, 235, 231, 255); // quello delle pagine: aprendosi la finestra non lampeggia

enum Avviso {
    #[cfg(target_os = "macos")]
    Ricarica,
    /// La pagina si è aperta: se intanto la lingua è cambiata, il menu la segue.
    #[cfg(target_os = "macos")]
    Aperta,
    /// L'utente vuole uscire: prima si chiede alla pagina se c'è del testo non salvato.
    Esci,
    Saputo { bozze: bool },
    /// Lo chiede il sistema: si esce e basta.
    Subito,
}

/// Da chiamare per prima: dopo, le impostazioni sono già lette.
pub fn prepara() {
    completa_path();
    #[cfg(windows)]
    {
        // `troupe terminale` scrive nel terminale da cui è stato aperto
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(processo: u32) -> i32;
        }
        unsafe { AttachConsole(u32::MAX) };
    }
}

/// Aperto dalla scrivania un programma non eredita il PATH del terminale, e non troverebbe ffmpeg né Claude Code.
fn completa_path() {
    let mut cartelle: Vec<PathBuf> = Vec::new();
    #[cfg(unix)]
    if std::env::var_os("TERM").is_none() {
        let (detto, sentito) = mpsc::channel();
        std::thread::spawn(move || {
            let shell = std::env::var("SHELL").unwrap_or("/bin/zsh".into());
            let u = std::process::Command::new(shell).args(["-ilc", "printf '\\n%s' \"$PATH\""]).stdin(std::process::Stdio::null()).output();
            let _ = detto.send(u.map(|u| String::from_utf8_lossy(&u.stdout).lines().last().unwrap_or_default().to_string()).unwrap_or_default());
        });
        let suo = sentito.recv_timeout(Duration::from_secs(4)).unwrap_or_default();
        cartelle.extend(std::env::split_paths(&suo).filter(|c| c.is_absolute()));
    }
    let ora = std::env::var_os("PATH").unwrap_or_default();
    let solite = [cartella_utente().join(".local/bin"), "/opt/homebrew/bin".into(), "/usr/local/bin".into()];
    for c in std::env::split_paths(&ora).chain(if cfg!(unix) { solite.to_vec() } else { vec![] }) {
        if !cartelle.contains(&c) {
            cartelle.push(c);
        }
    }
    if let Ok(tutte) = std::env::join_paths(cartelle) {
        std::env::set_var("PATH", tutte);
    }
}

fn apri_fuori(cosa: &str) {
    let mut c = comando(if cfg!(target_os = "macos") { "open" } else { "explorer" });
    c.arg(cosa);
    let _ = fornitori::lancia(c);
}

/// Sul Mac senza questo menu non funzionano nemmeno copia e incolla. Su Windows ci pensa il motore web.
#[cfg(target_os = "macos")]
fn menu() -> muda::Result<muda::Menu> {
    use muda::{accelerator::Accelerator, Menu, MenuItem, PredefinedMenuItem as Solita, Submenu};
    let tasto = |t: &str| t.parse::<Accelerator>().ok();
    let voce = |id: &str, nome: &str, t: &str| MenuItem::with_id(id, nome, true, tasto(t));
    let (riga, riga2, riga3) = (Solita::separator(), Solita::separator(), Solita::separator());
    Menu::with_items(&[
        &Submenu::with_items(
            "Troupe",
            true,
            &[
                &Solita::about(Some(&t("Informazioni su Troupe")), None),
                &riga,
                &Solita::hide(Some(&t("Nascondi Troupe"))),
                &Solita::hide_others(Some(&t("Nascondi altre"))),
                &Solita::show_all(Some(&t("Mostra tutte"))),
                &riga2,
                &voce("esci", &t("Esci da Troupe"), "CmdOrCtrl+Q"),
            ],
        )?,
        &Submenu::with_items(
            t("Modifica"),
            true,
            &[
                &Solita::undo(Some(&t("Annulla (menu)"))),
                &Solita::redo(Some(&t("Ripristina"))),
                &riga3,
                &Solita::cut(Some(&t("Taglia"))),
                &Solita::copy(Some(&t("Copia"))),
                &Solita::paste(Some(&t("Incolla"))),
                &Solita::select_all(Some(&t("Seleziona tutto"))),
            ],
        )?,
        &Submenu::with_items(t("Vista"), true, &[&voce("ricarica", &t("Ricarica"), "CmdOrCtrl+R"), &Solita::fullscreen(Some(&t("A tutto schermo")))])?,
        &Submenu::with_items(t("Finestra"), true, &[&Solita::minimize(Some(&t("Contrai"))), &voce("esci", &t("Chiudi"), "CmdOrCtrl+W")])?,
    ])
}

/// Da chiudere davvero? Lo si chiede solo se si perde qualcosa.
fn conferma(finestra: &Window, bozze: bool) -> bool {
    let al_lavoro = !lavori::in_corso(|t| t.to_string()).is_empty();
    let perche = match (al_lavoro, bozze) {
        (false, false) => return true,
        (true, false) => "C'è un lavoro in corso. Se esci si ferma, e la parte non finita va rifatta.",
        (false, true) => "Ci sono modifiche al testo non salvate. Se esci le perdi.",
        (true, true) => "C'è un lavoro in corso e ci sono modifiche al testo non salvate. Se esci perdi tutti e due.",
    };
    let esci = t("Esci");
    let scelta = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(t("Vuoi uscire da Troupe?"))
        .set_description(t(perche))
        // Windows non sa scrivere bottoni su misura: lì si risponde Sì o No alla domanda del titolo
        .set_buttons(if cfg!(windows) { rfd::MessageButtons::YesNo } else { rfd::MessageButtons::OkCancelCustom(t("Resta"), esci.clone()) })
        .set_parent(finestra)
        .show();
    match scelta {
        rfd::MessageDialogResult::Yes => true,
        rfd::MessageDialogResult::Custom(x) => x == esci,
        _ => false,
    }
}

/// Apre la finestra e ci resta finché l'utente esce; `alla_fine` ferma lavori e modelli.
pub fn apri(indirizzo: String, aspetta_segnale: fn(), alla_fine: fn()) -> Result<(), Box<dyn std::error::Error>> {
    let giro = EventLoopBuilder::<Avviso>::with_user_event().build();
    let voce: EventLoopProxy<Avviso> = giro.create_proxy();
    let finestra = WindowBuilder::new()
        .with_title("Troupe")
        .with_inner_size(LogicalSize::new(1240.0, 860.0))
        .with_min_inner_size(LogicalSize::new(380.0, 560.0))
        .with_background_color(FONDO);
    #[cfg(windows)] // la stessa icona del file, messa da build.rs
    let finestra = {
        use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
        let icona = |lato: u32| tao::window::Icon::from_resource(1, Some(tao::dpi::PhysicalSize::new(lato, lato))).ok();
        finestra.with_window_icon(icona(32)).with_taskbar_icon(icona(64))
    };
    let finestra = finestra.build(&giro)?;

    #[cfg(target_os = "macos")]
    let mut barra = menu()?;
    #[cfg(target_os = "macos")]
    let mut lingua = lingue::attiva().codice;
    #[cfg(target_os = "macos")]
    barra.init_for_nsapp();
    #[cfg(target_os = "macos")]
    let v = voce.clone();
    #[cfg(target_os = "macos")]
    muda::MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: muda::MenuEvent| {
        let _ = v.send_event(if e.id() == "ricarica" { Avviso::Ricarica } else { Avviso::Esci });
    })));
    let v = voce.clone();
    std::thread::spawn(move || {
        aspetta_segnale();
        let _ = v.send_event(Avviso::Subito);
    });

    let nostro = format!("{indirizzo}/");
    let in_arrivo = Rc::new(RefCell::new(HashMap::<String, PathBuf>::new()));
    let arrivati = in_arrivo.clone();
    // Windows vuole una cartella per i dati del motore web: di suo la farebbe accanto al programma
    let mut contesto = WebContext::new(cfg!(windows).then(|| casa().join(".finestra")));
    let pagina = WebViewBuilder::new_with_web_context(&mut contesto);
    #[cfg(debug_assertions)] // le prove: uno script che usa la pagina e dice com'è andata
    let pagina = match std::env::var("TROUPE_SCRIPT_DI_PROVA").ok().and_then(|f| std::fs::read_to_string(f).ok()) {
        Some(s) => pagina.with_initialization_script(s).with_ipc_handler(|r| println!("{}", r.body())),
        None => pagina,
    };
    #[cfg(target_os = "macos")]
    let v = voce.clone();
    #[cfg(target_os = "macos")]
    let pagina = pagina.with_on_page_load_handler(move |quando, _| {
        if matches!(quando, wry::PageLoadEvent::Finished) {
            let _ = v.send_event(Avviso::Aperta);
        }
    });
    let pagina = pagina
        .with_url(&nostro)
        .with_background_color(FONDO)
        .with_accept_first_mouse(true)
        .with_navigation_handler(move |u| {
            let dentro = u.starts_with(&nostro) || u.starts_with("about:") || u.starts_with("blob:");
            if !dentro {
                apri_fuori(&u);
            }
            dentro
        })
        .with_new_window_req_handler(|u, _| {
            if u.starts_with("http://") || u.starts_with("https://") {
                apri_fuori(&u);
            }
            NewWindowResponse::Deny
        })
        .with_download_started_handler(move |u, dove| {
            // il sistema propone già un nome libero in Download, ma alla fine non ridice qual era
            in_arrivo.borrow_mut().insert(u, dove.clone());
            true
        })
        .with_download_completed_handler(move |u, _, riuscito| {
            let dove = arrivati.borrow_mut().remove(&u);
            if let (true, Some(dove), true) = (riuscito, dove, cfg!(target_os = "macos")) {
                let mut c = comando("open"); // si vede dov'è finito
                c.arg("-R").arg(dove);
                let _ = fornitori::lancia(c);
            }
        })
        .build(&finestra)?;

    let mut chiesto = false;
    giro.run(move |evento, _, controllo| {
        let _ = &contesto;
        *controllo = ControlFlow::Wait;
        match evento {
            #[cfg(target_os = "macos")]
            Event::UserEvent(Avviso::Aperta) => {
                if std::mem::replace(&mut lingua, lingue::attiva().codice) != lingua {
                    if let Ok(nuova) = menu() {
                        nuova.init_for_nsapp();
                        drop(std::mem::replace(&mut barra, nuova));
                    }
                }
            }
            #[cfg(target_os = "macos")]
            Event::UserEvent(Avviso::Ricarica) => drop(pagina.evaluate_script("location.reload()")),
            Event::UserEvent(Avviso::Esci) | Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                let v = voce.clone();
                // la pagina risponde come quando si chiude una scheda del browser; se non risponde, la seconda volta si esce
                let domanda = "!window.dispatchEvent(new Event('beforeunload', { cancelable: true }))";
                let muta = pagina.evaluate_script_with_callback(domanda, move |r| drop(v.send_event(Avviso::Saputo { bozze: r == "true" }))).is_err();
                if std::mem::replace(&mut chiesto, true) || muta {
                    let _ = voce.send_event(Avviso::Saputo { bozze: false });
                }
            }
            Event::UserEvent(Avviso::Saputo { bozze }) => {
                if chiesto && conferma(&finestra, bozze) {
                    *controllo = ControlFlow::Exit;
                }
                chiesto = false;
            }
            Event::UserEvent(Avviso::Subito) => *controllo = ControlFlow::Exit,
            Event::LoopDestroyed => alla_fine(),
            _ => {}
        }
    })
}
