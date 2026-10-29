# Troupe 🎬

Una squadra di agenti AI che trasforma la tua idea in un video con Higgsfield.

## La troupe

| # | Agente | Cosa fa |
|---|--------|---------|
| – | **Produttore** | Ti fa al massimo 3 domande e fissa il brief (durata, formato, tono, piattaforma) |
| 1 | **Sceneggiatore** | Storia divisa in scene, personaggi |
| 2 | **Dialoghista** | Battute e voce narrante |
| 3 | **Script doctor** | Rilegge e corregge buchi di trama, ritmo, gancio, finale |
| 4 | **Casting e character designer** | Scheda visiva fissa di ogni personaggio, copiata in ogni prompt per avere sempre lo stesso volto |
| 5 | **Scenografo e costumista** | Ambienti di ogni scena, costumi, trucco |
| 6 | **Regista** | Divide il film in inquadrature da 5-10 s: piano, camera, azione, recitazione |
| 7 | **Direttore della fotografia** | Stile, palette, ottiche, color grading |
| 8 | **Capo elettricista** | Luce di ogni inquadratura |
| 9 | **Prompt engineer** | Un prompt in inglese per inquadratura, evitando ciò che i filtri bloccano |
| 10 | **Segretaria di edizione** | Controlla la continuity tra un'inquadratura e l'altra e corregge i prompt |

Dopo la tua approvazione:
- **Budget**: ti dice quante clip e quanti secondi stai per generare (e i crediti stimati) e chiede conferma.
- **Controllo qualità**: guarda alcuni fotogrammi di ogni clip, boccia quelle con volti deformati o personaggi sbagliati e le rigenera con un prompt corretto. Serve ffmpeg.
- **Montaggio**: unisce le clip in `film.mp4`. Serve ffmpeg.

## Installazione

```bash
cd troupe
python3 -m venv .venv && source .venv/bin/activate
pip install -r requirements.txt
brew install ffmpeg     # per controllo qualità e montaggio
```

## Interfaccia web

```bash
.venv/bin/python app.py
```

Si apre il browser su http://localhost:8765.

### Home: i tuoi film
Una galleria con copertina, fase e tempo dall'ultima modifica di ogni film. Da qui cerchi, **importi** un pacchetto `.troupe.zip` (anche da un altro computer) e crei un **Nuovo film**.
Al primo avvio la home mostra i **Primi passi**: collega gli agenti, collega Higgsfield, crea il primo film.

### Impostazioni
Dalla barra in alto. Lì:
- scegli **quale AI usa la troupe**, Claude oppure OpenAI, e incolli la sua chiave;
- scegli il **modello** da un elenco che arriva da solo dal fornitore: sono i modelli che la tua chiave può usare davvero. Se ne escono di nuovi, premi **Aggiorna**;
- incolli la chiave Higgsfield e il modello video.

Ci sono anche i crediti per secondo, per la stima del budget, e quante volte il controllo qualità può rigirare una clip.
Le chiavi finiscono nel file `troupe/.env`, leggibile solo da te, e valgono subito, senza riavviare. In alto a destra vedi sempre se agenti, Higgsfield e ffmpeg sono pronti.

### Nuovo film, in quattro passi
1. **Idea**, in una frase o una pagina.
2. **Il film**: formato (16:9, 9:16, 1:1, 4:5, 21:9), durata, piattaforma, parole (dialoghi, voce narrante, nessuna), lingua, stile visivo, tono e note per la troupe. Quello che lasci su "decide il produttore" lo sceglie la troupe.
3. **Materiali**: trascini foto e documenti e per ognuno scegli a cosa serve:

| Uso | Chi lo guarda |
|-----|---------------|
| Personaggio (scrivi chi è nella nota) | Casting, Prompt engineer |
| Ambiente / location | Scenografo, Direttore della fotografia |
| Stile / moodboard | Scenografo, Direttore della fotografia |
| Prodotto / logo | Sceneggiatore, Scenografo, Prompt engineer |
| Documento (txt, md, pdf) | Tutta la troupe legge il testo |

4. **Domande**: il produttore chiede solo quello che manca. Rispondi a quello che vuoi, poi **Ciak, si gira**.

Puoi tornare indietro tra i passi senza perdere niente. Poi vedi la troupe lavorare, un ruolo alla volta.

### Il film: l'ufficio di produzione
A sinistra ci sono le fasi del film, con un segno verde quando sono fatte e i conteggi (tavole, clip). In cima c'è sempre una fascia gialla con il **prossimo passo** e il suo bottone.

- **Scrittura**: copione impaginato come un copione vero, cast, ambienti e look. Da qui **chiedi una modifica** a un agente preciso (chi viene dopo si adegua) e stampi il copione.
- **Pre-produzione**: lo storyboard, un'immagine per inquadratura. Fai o rifai le tavole una per una. Sotto "Regia, luce e prompt" ritocchi a mano il prompt.
- **Riprese**: le clip, con il controllo qualità. Giri o rigiri una sola inquadratura o tutto, sempre dopo aver visto clip, secondi e crediti stimati. Il film si rimonta da solo.
- **Montaggio ed export**: il film finito e tutte le esportazioni:
  - film `.mp4`;
  - clip e storyboard `.zip`;
  - prompt `.txt`, da incollare anche in Higgsfield dentro ChatGPT;
  - sottotitoli `.srt`;
  - script `.md`;
  - copione da stampare o salvare in PDF;
  - pacchetto completo `.troupe.zip`.
- **Materiali**: quelli del film più quelli che aggiungi dopo, con un bottone per far rifare il lavoro alla troupe usandoli.
- **Note della troupe**: script doctor, continuity, controllo qualità e le tue scelte.

In fondo alla colonna trovi **Rinomina**, **Duplica** (per provare una variante senza toccare l'originale) ed **Elimina** (il film va in `output/.cestino`, da dove si recupera).
Se la troupe si ferma a metà (chiave mancante, errore), il film resta salvato e la fascia gialla offre di farla ripartire da dove si era interrotta.
Dal telefono le fasi diventano una fila di bottoni in alto, e il resto si legge in colonna.

## Da terminale

```bash
python studio.py --prova                       # tutto il flusso, ma non chiama Higgsfield
python studio.py                               # flusso completo con generazione video
python studio.py --riprendi output/mio-film    # riprende un progetto salvato
```

Quando vedi lo script puoi:
- **a**: approvare e generare;
- **m**: chiedere una modifica a un agente preciso. Lui rifà la sua parte e quelli dopo si adeguano;
- **s**: generare lo storyboard, cioè un'immagine per inquadratura. Costa molto meno di un video e mostra subito se il look funziona;
- **q**: uscire. Il progetto resta in `output/<titolo>/` (`script.md` da leggere, `bibbia.json` con tutti i dati).

Nella cartella del progetto trovi anche `clip_XX.mp4`, `storyboard_XX.jpg`, `controllo_qualita.json` e `film.mp4`.

## Higgsfield

1. Crea una chiave API dal tuo account Higgsfield e incollala in Impostazioni (o in `HF_KEY` nel `.env`, formato `chiave:segreto`).
2. Scegli il modello video dalla loro documentazione e copia il percorso nel campo "Modello video".
3. Facoltativo: se il modello accetta un'immagine di partenza, scrivi il nome del parametro (es. `image_url`) in "Parametro immagine di partenza". Così ogni clip parte dal suo storyboard, ed è il modo migliore per tenere i personaggi uguali.

Finché uno dei due manca, il programma resta in modalità prova e non consuma crediti.
Al primo test reale prova un video corto (10 secondi = 2 clip), con `TROUPE_RITENTATIVI=0`.
Se un modello vuole parametri diversi da `prompt` / `aspect_ratio` / `duration`, si cambiano in `genera_video()` dentro `studio.py`.
