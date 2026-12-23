# Troupe

Racconti un'idea, una squadra di agenti AI la trasforma in un video: sceneggiatura, dialoghi, regia, luci, tavole, clip, voci, suoni, musica e montaggio.

Gira sul tuo computer. Puoi usare modelli gratuiti che Troupe scarica da sé, abbonamenti che hai già (Claude, ChatGPT, Higgsfield) o le chiavi dei vari servizi, anche mescolandoli.

## Scaricarlo

Dalla pagina [Releases](https://github.com/FlamelP/troupe/releases/latest):

| | File | Serve |
|---|---|---|
| **Mac** | `Troupe-mac.dmg` | macOS 12 o successivo, processore Apple o Intel |
| **Windows** | `Troupe.exe` | Windows 10 o 11 a 64 bit |

**Mac.** Apri il file e trascina Troupe in Applicazioni. La prima volta il Mac lo blocca, perché non è firmato con un certificato Apple: vai in Impostazioni di Sistema, Privacy e sicurezza, e premi «Apri comunque».

**Windows.** Non c'è niente da installare: apri `Troupe.exe`. Se compare «PC protetto da Windows», premi «Ulteriori informazioni» e poi «Esegui comunque». Se la finestra non si apre, installa [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/): di solito c'è già.

Per montare il film e controllare le clip serve anche **ffmpeg**:

```bash
brew install ffmpeg      # Mac
winget install ffmpeg    # Windows
```

## Il primo film

1. In **Modelli** scegli chi scrive e chi disegna e gira: sul tuo computer, con un abbonamento o con una chiave.
2. Premi **Nuovo film** e racconta l'idea. Il produttore ti fa al massimo tre domande.
3. La troupe scrive il copione. Lo puoi correggere a mano o chiedere una modifica a parole.
4. Genera le **tavole**, un'immagine per inquadratura: costano molto meno delle clip e mostrano subito se il film funziona.
5. **Gira** le clip. Troupe le controlla, aggiunge voci, suoni e musica, e monta il film.
6. In **Esporta** trovi il film, i sottotitoli, le clip e il progetto da passare a qualcun altro.

Prima di spendere crediti Troupe ti dice quanto e chiede conferma. I lavori in corso si vedono in alto, con il tempo che manca, e si possono fermare.

## Generare sul tuo computer

È gratis, ma conta la memoria. Troupe indica quali modelli reggono sul tuo computer. Le immagini sono alla portata di molti; **le clip sono molto più pesanti**: con 16 GB di memoria una clip di pochi secondi può richiedere ore. Per i video conviene una scheda grafica capace, oppure un servizio online.

I motori scaricati da Troupe non ci sono per i Mac Intel: lì i modelli locali passano da ComfyUI.

## Dove stanno i film

| | Cartella |
|---|---|
| **Mac** | `~/Library/Application Support/Troupe` |
| **Windows** | `%APPDATA%\Troupe` |

Dentro ci sono i film, i modelli scaricati e le chiavi. Le chiavi restano in un file sul tuo computer: non condividere quella cartella. Per passare un film a qualcuno usa **Esporta**.

## Cosa c'è qui dentro

- [`troupe-rs`](troupe-rs/README.md): Troupe in Rust, quello che scarichi. Come compilarlo e modificarlo.
- [`troupe`](troupe/README.md): le pagine dell'interfaccia, usate da entrambe le versioni, e la prima versione in Python. Il suo README spiega nel dettaglio agenti, impostazioni e modelli.
- [`DESIGN.md`](DESIGN.md): le regole dell'interfaccia.

## A che punto è

Troupe è alla prima versione. La finestra è provata su Mac e su Windows, ma con il programma in Rust non è ancora stato girato un film intero: comincia da una sola tavola. Su Linux si compila dal codice.
