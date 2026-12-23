//! Prima del programma si prepara la pagina: `pagina/` diventa WebAssembly, che poi `app.rs` mette dentro il programma.
//! Su Windows ci mette anche l'icona e il nome che si vedono in Esplora file.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=windows/troupe.ico");
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("windows/troupe.ico").set("ProductName", "Troupe").set("FileDescription", "Troupe");
        r.compile().expect("le risorse di Windows");
    }
    for p in ["pagina/src", "pagina/Cargo.toml", "pagina/Cargo.lock"] {
        println!("cargo:rerun-if-changed={p}");
    }
    pagina();
}

fn pagina() {
    let uscita = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    // sempre la stessa cartella, comunque si compili Troupe: la pagina è una sola
    let lavoro = Path::new("target/pagina");
    let mut c = Command::new(std::env::var_os("CARGO").expect("CARGO"));
    c.args(["build", "--release", "--locked", "--target", "wasm32-unknown-unknown", "--manifest-path", "pagina/Cargo.toml", "--target-dir"]).arg(lavoro);
    // le scelte fatte per il programma non valgono per la pagina
    for (nome, _) in std::env::vars_os() {
        let n = nome.to_string_lossy();
        if n == "RUSTFLAGS" || n == "CARGO_ENCODED_RUSTFLAGS" || n == "RUSTC_WRAPPER" || n == "RUSTC_WORKSPACE_WRAPPER" || n.starts_with("CARGO_BUILD_") || n.starts_with("CARGO_PROFILE_") {
            c.env_remove(&nome);
        }
    }
    let fatto = c.status().expect("cargo per la pagina");
    assert!(fatto.success(), "La pagina non si compila. Se manca il bersaglio: rustup target add wasm32-unknown-unknown");
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(lavoro.join("wasm32-unknown-unknown/release/pagina.wasm"))
        .web(true)
        .and_then(|b| b.typescript(false).generate(&uscita))
        .expect("il collegamento fra la pagina e il browser");
}
