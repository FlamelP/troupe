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
cp .env.example .env    # poi apri .env e metti le chiavi
brew install ffmpeg     # per controllo qualità e montaggio
```

## Interfaccia web

```bash
python app.py
```

Si apre il browser su http://localhost:8765. Da lì:
1. **Racconti l'idea** e rispondi alle domande del produttore.
2. **Guardi la troupe lavorare**: ogni agente si illumina quando tocca a lui.
3. **Leggi il film** in quattro schede:
   - **Sceneggiatura**, impaginata come un copione;
   - **Inquadrature**, con storyboard, clip e prompt. Ogni prompt si può ritoccare a mano;
   - **Personaggi e mondo**: cast, costumi, ambienti, look;
   - **Note della troupe**: script doctor, continuity, controllo qualità.
4. **Chiedi modifiche** a un agente preciso, **generi lo storyboard** oppure premi **Approva e gira**: prima vedi il budget, poi parte la generazione.

In alto a destra vedi se agenti, Higgsfield e ffmpeg sono pronti. I progetti restano nella colonna a sinistra.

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

1. Crea una chiave API dal tuo account Higgsfield e mettila in `HF_KEY` nel formato `chiave:segreto`.
2. Scegli il modello video dalla loro documentazione e copia il percorso in `HIGGSFIELD_VIDEO_MODEL`.

Finché uno dei due manca, il programma resta in modalità prova e non consuma crediti.
Al primo test reale prova un video corto (10 secondi = 2 clip), con `TROUPE_RITENTATIVI=0`.
Se un modello vuole parametri diversi da `prompt` / `aspect_ratio` / `duration`, si cambiano in `genera_video()` dentro `studio.py`.
