# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users
Una sola persona, il proprietario, che crea video generati con AI per sé e per lavoro. Lavora soprattutto dal Mac, ma vuole anche controllare e approvare i film dal telefono. Non servono account, ruoli o condivisione.

## Product Purpose
Troupe trasforma un'idea in un video finito con Higgsfield. Una squadra di agenti AI fa il lavoro di una troupe vera: scrive, dà forma ai personaggi e al mondo, divide il film in inquadrature e scrive i prompt. L'utente approva in ogni fase prima di spendere crediti. Il successo è un film coerente (stessi volti, stessi costumi, stessa luce) ottenuto con poche decisioni chiare e senza crediti sprecati.

## Positioning
Non è un singolo prompt verso un modello video. È una catena di ruoli cinematografici (produttore, sceneggiatore, dialoghista, script doctor, casting, scenografo e costumista, regista, direttore della fotografia, luci, prompt engineer, continuity), seguita dal controllo qualità sulle clip. Ogni ruolo si può interrogare e correggere singolarmente, e chi viene dopo si adegua.

## Operating Context
- Gira in locale: `troupe-rs` (Rust) serve `troupe/web/` nella sua finestra o su http://localhost:8765; da terminale si usa `troupe terminale`.
- Interfaccia e testi degli agenti in italiano, inglese, francese, tedesco e spagnolo.
- Flusso: idea e scelte del film → materiali del cliente (foto di personaggi e luoghi, moodboard, prodotto e logo, documenti) → domande del produttore → troupe al lavoro → revisione e modifiche → storyboard (immagini, economiche) → riprese (video, costose, con stima dei crediti) → controllo qualità e montaggio → esportazioni.
- Generi frequenti: contenuti social brevi, spot e pubblicità con materiali del cliente, corti narrativi con dialoghi, videoclip musicali.
- I lavori lunghi (agenti, Higgsfield) girano in background e la pagina ne segue l'avanzamento.

## Capabilities and Constraints
- Agenti con Claude o OpenAI; video e storyboard con Higgsfield (`higgsfield-client`); ffmpeg facoltativo per controllo qualità e montaggio.
- Chiavi e modelli si impostano dall'interfaccia e finiscono in `troupe/.env`.
- Un film vive in `troupe/output/<cartella>/` (bibbia.json, script.md, materiali/, storyboard_XX.jpg, clip_XX.mp4, film.mp4). L'eliminazione sposta il film in `output/.cestino`.
- Esportazioni: film, clip e storyboard (zip), prompt (txt), sottotitoli (srt), script (md), copione da stampare, pacchetto `.troupe.zip` reimportabile.
- I nomi esatti dei modelli video Higgsfield non sono noti a priori: li inserisce l'utente.
- Interfaccia in italiano.

## Brand Commitments
Nome: Troupe. Lessico da set cinematografico ("Ciak, si gira", copione, inquadrature, riprese) usato con misura.

## Evidence on Hand
Nessun video reale generato finora, nessuna testimonianza o cliente: non inventarne.

## Product Principles
1. Prima si approva, poi si spende: ogni passo costoso è preceduto da uno economico (copione, poi storyboard, poi video) e da una stima.
2. Sempre chiaro a che punto è il film e qual è il prossimo passo.
3. Ogni decisione della troupe si può vedere, correggere o rifare da sola, senza ricominciare da capo.
4. I materiali del cliente vincono sulle idee degli agenti.
5. Funziona bene anche dal telefono per rivedere e approvare.
