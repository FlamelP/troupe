# Troupe, il programma

Un programma solo: un piccolo server per questo computer, con dentro la sua interfaccia. Niente da installare.

È tutto in Rust, anche l'interfaccia: `pagina/` diventa WebAssembly e il browser la esegue. Fuori da Rust restano l'HTML e il CSS di [`../troupe/web`](../troupe/web), poche righe di JavaScript che accendono la pagina e il file di collegamento che wasm-bindgen crea da solo.

Come si usa, quali agenti ci sono e come si scelgono i modelli è scritto nella [guida](../troupe/README.md).

## Compilare e aprire

Serve [Rust](https://rustup.rs), col bersaglio per la pagina: `rustup target add wasm32-unknown-unknown`. Al resto pensa `cargo build`. Per il controllo delle clip e il montaggio serve anche `ffmpeg`.

```bash
cargo build --release
./target/release/troupe
```

```
troupe                             apre Troupe nel browser
troupe terminale                   lavora dal terminale
troupe terminale --riprendi FILM   riapre la cartella di un film
troupe terminale --prova           arriva fino ai prompt, senza generare niente
```

## Troupe.exe

```powershell
cargo build --release --features finestra
```

Il programma è `target\release\troupe.exe`: ha la sua finestra e non va installato. Senza `--features finestra` Troupe si apre nel browser, su tutti i sistemi.

## Troupe.app

Una vera app per Mac, con la sua finestra: niente terminale e niente browser.

```bash
mac/crea-app.sh                        # per questo Mac
mac/crea-app.sh --universale --dmg     # per tutti i Mac, pronta da condividere
```

Crea `target/Troupe.app`, da trascinare in Applicazioni. Serve macOS 12 o successivo.

- I film stanno in `~/Library/Application Support/Troupe`. Se li hai già altrove, metti lì un collegamento alla loro cartella.
- I film esportati finiscono in Download e il Finder te li mostra.
- Se esci mentre c'è un lavoro in corso o del testo non salvato, te lo chiede prima.
- L'app non è firmata con un certificato Apple: su un altro Mac la prima volta va autorizzata da Impostazioni di Sistema, Privacy e sicurezza.

## Creare una versione da scaricare

Alza `version` in `Cargo.toml`, poi:

```bash
git tag v0.1.0 && git push origin v0.1.0
```

GitHub prova Troupe, crea i programmi per Mac e Windows e li mette fra le Releases. Le istruzioni sono in `.github/workflows/programmi.yml`.

## Due copie aperte

Due Troupe non si aprono mai sugli stessi film: il secondo mostra il primo.

## Dove stanno i film

I dati sono in `output/`, `.env`, `istruzioni.json`, `modelli/`, `flussi/`. La cartella è la prima che va bene fra queste:

1. quella scritta in `TROUPE_CARTELLA`;
2. quella del programma o quella da cui lo apri, se contiene già `output` o `.env`;
3. la cartella dei dati dell'utente.

Per aprire i film che hai già:

```bash
TROUPE_CARTELLA=../troupe ./target/release/troupe
```

## Com'è fatto

- Un altro sito aperto nel browser non può far partire lavori in Troupe: le sue richieste vengono rifiutate.
- Un archivio rovinato non lascia un film a metà, e un film rovinato non blocca l'elenco.
- `.env` nasce leggibile solo da te.
- Chiudere Troupe ferma anche i modelli che stanno lavorando sul computer.

## Le lingue

I testi nascono in italiano, nelle pagine e nel programma. `../troupe/web/lingue/` ha un dizionario per lingua, `{"testo italiano": "traduzione"}`; `pagina/src/traduci.rs` lo applica mentre le pagine compaiono, anche ai messaggi che arrivano dal programma. `src/lingue.rs` usa gli stessi dizionari per il menu e le domande di sistema.

Nei testi `{n}` è un numero e `{0}`, `{1}` un pezzo qualunque, che a sua volta si traduce. Un testo che manca resta in italiano: `mancanti()`, nella console della pagina, dice quali. Per una lingua nuova servono il suo dizionario, una riga in `lingue.rs` e una in `pagina/src/impostazioni.rs`, dove si sceglie. `cargo test` controlla che i dizionari siano completi.

## Lavorarci

```bash
cargo test
cargo clippy
TROUPE_WEB=../troupe/web cargo run
```

`TROUPE_WEB` legge HTML e CSS dalla cartella invece che dal programma, così le modifiche si vedono ricaricando. L'interfaccia in `pagina/` invece si ricompila con `cargo build`. Un errore della pagina si vede nella console del browser.
