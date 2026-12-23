//! Su Windows mette nel programma l'icona e il nome che si vedono in Esplora file.
fn main() {
    println!("cargo:rerun-if-changed=windows/troupe.ico");
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("windows/troupe.ico").set("ProductName", "Troupe").set("FileDescription", "Troupe");
        r.compile().expect("le risorse di Windows");
    }
}
