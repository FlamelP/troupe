# Troupe 🎬

Una squadra di agenti AI che trasforma la tua idea in un video: con Claude, OpenAI e Higgsfield, oppure con modelli gratuiti sul tuo computer.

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
- **Controllo delle tavole**: boccia solo gli errori evidenti (soggetto sbagliato, corpi deformati, scritte, collage). Si ferma al primo tentativo che passa. Se vengono bocciati tutti resta quello coi difetti meno gravi, col prompt che l'ha disegnato; gli altri si conservano e con **Confronta i tentativi** ne scegli un altro. Vale anche per le clip.
- **Montaggio**: unisce le clip in `film.mp4`. Serve ffmpeg.

## Aprire Troupe

Le istruzioni per scaricarlo sono nel [README principale](../README.md), quelle per compilarlo in [`troupe-rs`](../troupe-rs/README.md). Per controllo qualità e montaggio serve anche `ffmpeg`.

Senza finestra Troupe si apre nel browser su http://localhost:8765, o sulla prima porta libera dopo quella se è già occupata (per sceglierla: `TROUPE_PORTA` nel file `.env`).

## Interfaccia

### Home: i tuoi film
Una galleria con copertina, fase e tempo dall'ultima modifica di ogni film. Da qui cerchi, **importi** un pacchetto `.troupe.zip` (anche da un altro computer) e crei un **Nuovo film**.
Al primo avvio la home mostra i **Primi passi**: collega gli agenti, collega Higgsfield, crea il primo film.

### Impostazioni
Dalla barra in alto. La prima voce è la **lingua**: italiano, inglese, francese, tedesco o spagnolo. All'inizio è quella del tuo computer. Vale per i menu e per quello che scrivono gli agenti nei film nuovi; un film già fatto resta com'è. La lingua dei dialoghi si sceglie film per film.
 Chi scrive, disegna e gira si sceglie in [Modelli](#scegliere-i-modelli); qui resta come si lavora, e compare solo quello che ha senso coi modelli in uso:
- decidi se ogni clip deve **partire dalla sua tavola dello storyboard**, quando il modello lo permette.

Regista e prompt engineer sanno quali durate e formati accetta il modello scelto. Se un formato non c'è, Troupe usa il più vicino e te lo scrive nel registro.

Ci sono anche i crediti per secondo, per la stima del budget, e quante volte il controllo qualità può rigirare una clip.
Le chiavi finiscono nel file `.env`, leggibile solo da te, e valgono subito, senza riavviare. In alto a destra vedi sempre se agenti, Higgsfield e ffmpeg sono pronti.

**Lavori in corso.** Quando Troupe lavora, in alto compare quanti lavori ci sono: aprilo per vedere a che punto sono e fermarli. Nel film una tabella dice cosa è fatto, cosa è in lavorazione e cosa aspetta, con il tempo previsto: Troupe lo impara dalle durate vere, modello per modello, quindi la prima volta è solo un minimo. Quello che è già pronto resta. Sul tuo computer si ferma subito; con un servizio a pagamento si aspetta il pezzo già chiesto e non ne parte un altro. Una modifica al film fermata a metà lascia il film com'era.

**Avanzate.** In fondo alle Impostazioni trovi le istruzioni di ogni agente: regole comuni, produttore, gli undici della troupe, controlli, voci, musica e doppiaggio. Riscrivile come vuoi e premi *Salva*: valgono dal prossimo lavoro, e *Rimetti l'originale* torna indietro. Il formato della risposta non si tocca, perché serve a Troupe per leggerla. Le tue versioni stanno in `troupe/istruzioni.json`.

### Spesa degli agenti
Nella barra in alto c'è un indicatore **Agenti**: la percentuale del budget mensile già spesa in token pagati a consumo (verde, giallo oltre l'80%, rosso oltre il 100%). Senza budget mostra la spesa del mese in dollari.
In **Impostazioni** trovi:
- il riepilogo del mese: spesa, token letti e scritti, chiamate, prezzo del modello in uso;
- la spesa per film e gli ultimi mesi;
- la scelta del budget mensile, da $5 a $500.

Le API di Claude e OpenAI si pagano a consumo e non dicono "quanto resta": Troupe conta i token di ogni chiamata (in `output/.consumi.jsonl`) e li moltiplica per il listino ufficiale in `prezzi.json` (in dollari, come fatturano). È una stima: il limite di spesa vero si imposta sul sito del fornitore, e i crediti video del motore non sono compresi. Quando i listini cambiano, aggiorna `prezzi.json`.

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

### Il film: il banco di montaggio
In alto ci sono il titolo e una frase che dice **cosa manca**, con il suo bottone. Sotto, quattro schede:

- **Storyboard**: il film come una pagina di fumetto. Ogni inquadratura ha due vignette, da dove parte la clip e dove arriva; premine una per aprirla. La fine si disegna dall'inizio, così è la stessa ripresa, e se rifai l'inizio va rifatta anche lei. Arrivare sulla vignetta di fine lo sanno fare solo alcuni modelli video (Wan 2.2 I2V 14B, LTX-2.5, diversi modelli Higgsfield): se il tuo non lo sa fare, Troupe te lo dice.
- **Film**: uno schermo, la **striscia** delle inquadrature e quella scelta aperta accanto, con tutta la sua catena: **prompt, tavola, clip e suono**. Premi un'inquadratura e il film va al suo punto; premi la miniatura della tavola o della clip per vederla sullo schermo grande. Ogni pezzo si rifà o si carica da solo; **Rifai tutto** vale per l'intero film. La riga colorata è continua se il pezzo è fatto, ondulata se il prompt è cambiato dopo, tratteggiata se manca. Con **Apri** ritocchi il prompt e vedi regia, ottica e luce. Prima di girare vedi sempre clip, secondi e crediti stimati.
- **Copione**: il *Testo* impaginato come un copione vero, con accanto a ogni scena le righe colorate delle inquadrature che la coprono, come le segna la segretaria di edizione: premi una riga e si apre l'inquadratura. Nella stessa scheda ci sono il *Cast* con le voci e il *Look* con luce, stile e ambienti. Da qui **chiedi una modifica** a un agente preciso (chi viene dopo si adegua).
- **Tutto si cambia a mano**: premi un testo del copione, del cast, del look o di un'inquadratura (prompt e note di regia compresi), scrivi e salva: niente agenti, niente spesa. «Aggiungi o togli» sotto ogni scena serve per battute, inquadrature e scene; nel *Cast* aggiungi personaggi e costumi. I nomi cambiano in tutto il film, una battuta anche nell'inquadratura e nel prompt che la dicono. Quello che resta indietro lo trovi in una riga in alto: «Riporta nel film» fa lavorare solo gli agenti che servono, oppure annulli l'ultimo ritocco.
- **Foto dei personaggi**: nel *Cast* ogni scheda accetta tutte le foto che vuoi, anche trascinate. Per ogni tavola Troupe passa al modello quelle di chi è in quadro (una a testa, poi le altre finché c'è posto) e gli dice quali sono la stessa persona. Serve un modello che guardi le foto di riferimento: tra quelli locali FLUX.2 klein sì, Z-Image no.
- **Materiali**: foto e documenti del film più quelli che aggiungi dopo, con un bottone per far rifare il lavoro alla troupe usandoli. In *Musica* scegli il brano sotto il film; in *Note* trovi script doctor, continuity, controllo qualità e le tue scelte.
- **Esporta**: il film da scaricare, le altre lingue e tutto il resto:
  - film `.mp4`;
  - clip e storyboard `.zip`;
  - prompt `.txt`, da incollare anche in Higgsfield dentro ChatGPT;
  - sottotitoli `.srt`;
  - script `.md`;
  - copione da stampare o salvare in PDF;
  - pacchetto completo `.troupe.zip`.

Nel menu **Gestisci** trovi **Rinomina**, **Duplica** (per provare una variante senza toccare l'originale) ed **Elimina** (il film va in `output/.cestino`, da dove si recupera).
Se la troupe si ferma a metà (chiave mancante, errore), il film resta salvato e la frase in alto offre di farla ripartire da dove si era interrotta.
Dal telefono si legge in colonna: schermo, striscia, inquadratura aperta.

## Da terminale

```bash
troupe terminale --prova                       # tutto il flusso, ma non genera niente
troupe terminale                               # flusso completo con generazione video
troupe terminale --riprendi output/mio-film    # riprende un progetto salvato
```

Il terminale parla solo italiano. Quando vedi lo script puoi:
- **a**: approvare e generare;
- **m**: chiedere una modifica a un agente preciso. Lui rifà la sua parte e quelli dopo si adeguano;
- **s**: generare lo storyboard, cioè due vignette per inquadratura, inizio e fine. Costa molto meno di un video e mostra subito se il look funziona;
- **q**: uscire. Il progetto resta in `output/<titolo>/` (`script.md` da leggere, `bibbia.json` con tutti i dati).

Nella cartella del progetto trovi anche `clip_XX.mp4`, `storyboard_XX.jpg` (inizio), `fine_XX.jpg` (fine), `controllo_qualita.json` e `film.mp4`.

## Scegliere i modelli

La pagina **Modelli** ha una scheda per mestiere (scrittura, immagini, video) e per ognuno scegli come accedere:

- **Sul tuo computer**: modelli gratuiti da scaricare;
- **Abbonamento**: per immagini e video il tuo account Higgsfield, con Kling, Seedance, Veo e gli altri del catalogo; per scrivere il tuo piano Claude o ChatGPT;
- **API**: una chiave, si paga a consumo. Per scrivere: Claude, OpenAI, Gemini, DeepSeek, Grok, Mistral, Qwen, Kimi, GLM, MiniMax, Groq e OpenRouter. Per immagini e video: Higgsfield.

A sinistra scegli la marca, a destra il modello. L'elenco arriva dal fornitore, quindi i modelli nuovi compaiono da soli.

**Scrivere con un abbonamento.** Troupe usa il programma ufficiale di chi vende il piano, che installi e colleghi tu: [Claude Code](https://code.claude.com/docs/en/setup) per Claude, [Codex](https://developers.openai.com/codex/cli) per ChatGPT. Gli passa la domanda e legge la risposta: non vede password né credenziali, e il programma lavora in una cartella vuota, senza accesso ai tuoi file. Le richieste contano nei limiti d'uso del tuo piano. Per Gemini serve la chiave: Google non permette di usare quell'accesso da altri programmi.

**Kling, Veo e Seedance sul computer?** No: chi li fa non pubblica i file. I più vicini che si scaricano sono LTX-2.5, Wan 2.2 e AniSora.

Si possono mescolare. Scegliere un modello non spende niente: i crediti partono solo quando generi.

## Modelli sul tuo computer

Troupe può lavorare senza chiavi e senza crediti. Puoi anche mescolare: per esempio copione con Claude, tavole sul tuo computer e clip su Higgsfield.

### Scrittura
Dalla pagina **Modelli** cerchi un modello su Hugging Face (Qwen, Gemma, Mistral…), premi **Scarica** e poi **Usa**. Non serve altro: il programma che lo fa girare, [llama.cpp](https://github.com/ggml-org/llama.cpp), arriva insieme al primo modello.
- Accanto a ogni versione vedi quanto pesa e se sta nella memoria del computer. Nel dubbio prendi la `Q4_K_M`.
- I modelli si scaricano uno alla volta: gli altri aspettano in coda, e con **Scarica prima** ne fai passare uno davanti. Lo scaricamento si può fermare e riprendere, e il file viene controllato quando arriva.
- I modelli stanno in `modelli/`, accanto ai film; per metterli altrove, `TROUPE_CARTELLA_MODELLI` nel file `.env`.
- Ogni modello ha la sua licenza: la leggi prima di scaricare.
- Sui Mac con processore Intel llama.cpp non offre una versione pronta: lì serve Ollama.

#### Con un altro programma
Va bene anche ogni programma compatibile con l'API di OpenAI: [Ollama](https://ollama.com), [LM Studio](https://lmstudio.ai), llama.cpp, vLLM…
1. Installa il programma e scarica un modello. Se **guarda anche le immagini** (con Ollama sono quelli marcati "vision"), fa anche il controllo di tavole e clip; altrimenti quei controlli si saltano e te lo dice il registro.
2. In Modelli → Scrittura → Sul tuo computer apri **Ollama e altri** e scegli il modello. Se non è Ollama, cambia l'**Indirizzo del programma** (LM Studio: `http://localhost:1234`).
3. **Memoria di lavoro**: un film chiede circa 20.000 token. Coi modelli scaricati da Troupe e con Ollama la imposta Troupe; negli altri programmi impostala anche lì.

I modelli piccoli scrivono peggio di Claude e OpenAI e sbagliano più spesso il formato delle risposte: Troupe le richiede fino a tre volte. Usa il più grande che il tuo computer regge.

### Immagini e video
Dalla pagina **Modelli**, scheda **Immagini** o **Video**, premi **Scarica** e poi **Usa**. Ogni modello arriva con i pezzi che gli servono (chi legge il prompt, chi compone i pixel): quelli in comune si scaricano una volta sola. Li fa girare [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp), che Troupe scarica da sola.

- Funzionano queste famiglie, anche nelle varianti di altri autori: FLUX.2 klein e Z-Image Turbo per le immagini; Wan 2.2 (5B e 14B da immagine), FastWan 2.2, AniSora 3.2 (anime) e LTX-2.5 (versione dev, licenza gratuita sotto i 10 milioni di dollari di fatturato annuo) per i video. Per aggiungerne una c'è `troupe-rs/src/visivi.rs`.
- Solo LTX-2.5 fa anche voci e suoni, insieme alla clip; con gli altri le clip sono mute. Durano fino a 5 secondi e hanno bisogno di ffmpeg. Senza una scheda grafica potente possono chiedere molto tempo.
- Non c'è una versione pronta per i Mac con processore Intel e per Windows e Linux su ARM: lì serve ComfyUI.

### Audio: voci, suoni e musica
L'audio si sceglie a parte dal motore video, dalla pagina **Modelli**, scheda **Audio**. Voci, suoni e musica possono avere ognuno un modello diverso:

| | Sul computer | Abbonamento | API |
|---|---|---|---|
| **Voci** | Supertonic 3, Qwen3 TTS | Higgsfield | ElevenLabs, Gemini |
| **Suoni** | Stable Audio 3 SFX, MOSS SoundEffect 2 | Higgsfield | ElevenLabs |
| **Musica** | ACE-Step 1.5, Stable Audio 3 Music | | ElevenLabs |

- I modelli sul computer li fa girare [audio.cpp](https://github.com/0xShug0/audio.cpp) (Apache 2.0), che Troupe scarica col primo modello. Manca una versione pronta per Windows e Linux su ARM. Serve ffmpeg.
- **Voci**: in *Copione, Cast* ogni personaggio ha la sua; «Ascolta» gli fa dire la sua prima battuta. Nella scheda *Film* puoi caricare la tua voce al posto di quella generata.
- **Musica**: in *Materiali*, alla voce *Musica*, la compone la troupe, oppure carichi un brano. Si abbassa da sola quando qualcuno parla, si ripete se è corta e sfuma alla fine. Cambiare volume rimonta il film senza rigenerare niente.
- **Altre lingue**: nella scheda *Esporta* le battute si traducono e si ridicono con le stesse voci, in un film a parte coi suoi sottotitoli. Le labbra restano quelle dell'originale. Se cambi una battuta, si rifà solo quella.
- Senza chi fa le voci, le clip con una battuta tengono l'audio del modello video.

### Con ComfyUI

Li fa [ComfyUI](https://www.comfy.org), su Windows, Linux e Mac. Quale modello usare dipende dalla tua scheda video: lo scegli e lo provi in ComfyUI, poi lo dai a Troupe.
1. In ComfyUI apri un modello pronto da **Browse Templates** e scarica i file che chiede.
2. Provalo lì, con le misure e la lunghezza che il tuo computer regge: Troupe non le supera.
3. **File → Export (API)**, e in Modelli → Video → Sul tuo computer → ComfyUI aggiungi il file `.json` con **Aggiungi un flusso**. Finisce in `troupe/flussi/`.
4. Scegli il flusso come modello video o modello per lo storyboard.

Troupe cambia da solo prompt, seme, formato, durata e immagini:

| Flusso | A cosa serve |
|--------|--------------|
| da testo a immagine | storyboard |
| immagine con riferimenti | storyboard dalla seconda tavola in poi, o con le foto dei personaggi: vuole sempre almeno un'immagine |
| da immagine a video | clip che partono dalla tavola (consigliato) |
| primo e ultimo fotogramma | clip che vanno dalla vignetta di inizio a quella di fine |
| da testo a video | clip senza storyboard |

Se non trova un punto, dai al nodo in ComfyUI il titolo `troupe:prompt`, `troupe:partenza` o `troupe:fine` ed esporta di nuovo. Il flusso deve salvare con un nodo Save Image o Save Video.

Con ComfyUI non ci sono voci e suoni a parte: le clip hanno l'audio del modello, se ne genera uno.

## Motori video

La generazione di storyboard e clip passa da `troupe-rs/src/motori.rs`. In Modelli → Video scegli uno di questi, oltre a [ComfyUI](#immagini-e-video):

**Higgsfield, abbonamento** (quello giusto se hai un piano su higgsfield.ai)
1. Installa una volta il programma ufficiale: `npm install -g @higgsfield/cli`.
2. In Modelli → Video → Abbonamento premi **Collegati** (oppure nel Terminale `higgsfield auth login`) ed entra col tuo account.
3. Scegli modello video e modello per lo storyboard: il catalogo arriva dal tuo account, con formati e durate.

Usa i crediti del piano alla tariffa normale (le generazioni "illimitate" valgono solo sul sito). Prima di girare vedi i **crediti esatti** di ogni clip e il tuo **saldo**. Le foto dei personaggi caricate tra i materiali arrivano come riferimento ai modelli che le accettano (Seedance, Wan 3.0, Kling 4.0…).

**Higgsfield, API**: con la chiave API e il credito prepagato in dollari della console di Higgsfield (prodotto separato dall'abbonamento).

**A mano**: Troupe non genera niente da sé. In ogni inquadratura **copi il prompt**, generi dove vuoi (sul sito, dove valgono anche le generazioni illimitate del piano, o in ChatGPT) e **carichi la tavola o la clip** nell'inquadratura. Il bottone "Carica la tua clip" c'è anche con gli altri motori, per sostituire una clip con una fatta altrove.

Al primo test reale prova un video corto (10 secondi = 2 clip), con le rigenerazioni a "Mai".
