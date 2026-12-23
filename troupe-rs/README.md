# Troupe in Rust

Lo stesso Troupe di [`../troupe`](../troupe/README.md), in un programma solo: niente Python né librerie da installare. Le pagine sono dentro il programma.

Come si usa, quali agenti ci sono e come si scelgono i modelli è scritto nel [README di Troupe](../troupe/README.md). Qui c'è solo quello che cambia.

## Compilare e aprire

Serve [Rust](https://rustup.rs). Per il controllo delle clip e il montaggio serve anche `ffmpeg`.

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

I dati sono gli stessi della versione Python: `output/`, `.env`, `istruzioni.json`, `modelli/`, `flussi/`. La cartella è la prima che va bene fra queste:

1. quella scritta in `TROUPE_CARTELLA`;
2. quella del programma o quella da cui lo apri, se contiene già `output` o `.env`;
3. la cartella dei dati dell'utente.

Per aprire i film che hai già:

```bash
TROUPE_CARTELLA=../troupe ./target/release/troupe
```

Non tenere aperte insieme la versione Python e quella in Rust sulla stessa cartella: ognuna salverebbe sopra l'altra.

## Cosa cambia rispetto a Python

- Un altro sito aperto nel browser non può far partire lavori in Troupe: le sue richieste vengono rifiutate.
- Un archivio rovinato non lascia un film a metà, e un film rovinato non blocca l'elenco.
- `.env` nasce leggibile solo da te.
- Chiudere Troupe ferma anche i modelli che stanno lavorando sul computer.

La generazione dura uguale: la fanno gli stessi programmi esterni.

## Lavorarci

```bash
cargo test
cargo clippy
TROUPE_WEB=../troupe/web cargo run
```

`TROUPE_WEB` legge le pagine dalla cartella invece che dal programma, così le modifiche si vedono ricaricando. Senza, le pagine sono quelle del momento in cui hai compilato.
