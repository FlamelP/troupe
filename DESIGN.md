---
name: Troupe
description: Ufficio di produzione per film generati con AI, dall'idea all'export in quattro fasi.
colors:
  giallo: "#f5c518"
  giallo-chiaro: "#ffd84a"
  giallo-fondo: "#2c250b"
  giallo-testo: "#f8dc7a"
  verde: "#6fcf7b"
  rosso: "#c4321f"
  rosso-chiaro: "#ff9d8f"
  nero: "#0f0e0c"
  pannello: "#18160f"
  pannello-2: "#211e16"
  pannello-3: "#2b271d"
  linea: "#332e22"
  linea-forte: "#4a4334"
  testo: "#efe8d8"
  tenue: "#a39a85"
  carta: "#f6f1e4"
  inchiostro: "#1d1a14"
typography:
  display:
    fontFamily: "Bebas Neue, Oswald, sans-serif"
    fontSize: "56px"
    fontWeight: 400
    lineHeight: 0.95
    letterSpacing: "0.01em"
  headline:
    fontFamily: "Bebas Neue, Oswald, sans-serif"
    fontSize: "28px"
    fontWeight: 400
    lineHeight: 1
    letterSpacing: "0.02em"
  title:
    fontFamily: "Bebas Neue, Oswald, sans-serif"
    fontSize: "26px"
    fontWeight: 400
    lineHeight: 1
    letterSpacing: "0.02em"
  body:
    fontFamily: "Archivo, system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.55
    fontFeature: "tnum"
  label:
    fontFamily: "Archivo, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 500
    lineHeight: 1.55
  button:
    fontFamily: "Archivo, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: 1
  script:
    fontFamily: "Courier Prime, Courier New, monospace"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.6
rounded:
  page: "4px"
  badge: "6px"
  field: "10px"
  panel: "14px"
  dialog: "16px"
  pill: "99px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "16px"
  xl: "20px"
  2xl: "28px"
  3xl: "40px"
  4xl: "48px"
components:
  button-primary:
    backgroundColor: "{colors.giallo}"
    textColor: "{colors.inchiostro}"
    typography: "{typography.button}"
    rounded: "{rounded.pill}"
    padding: "10px 18px"
  button-primary-hover:
    backgroundColor: "{colors.giallo-chiaro}"
  button-secondary:
    backgroundColor: "{colors.pannello-2}"
    textColor: "{colors.testo}"
    typography: "{typography.button}"
    rounded: "{rounded.pill}"
    padding: "10px 18px"
  button-secondary-hover:
    backgroundColor: "{colors.pannello-3}"
  button-rec:
    backgroundColor: "{colors.rosso}"
    textColor: "#ffffff"
    typography: "{typography.button}"
    rounded: "{rounded.pill}"
    padding: "10px 18px"
  button-text:
    backgroundColor: "transparent"
    textColor: "{colors.tenue}"
    typography: "{typography.button}"
    rounded: "{rounded.pill}"
    padding: "10px 8px"
  button-small:
    rounded: "{rounded.pill}"
    padding: "7px 12px"
  input:
    backgroundColor: "{colors.pannello}"
    textColor: "{colors.testo}"
    typography: "{typography.body}"
    rounded: "{rounded.field}"
    padding: "11px 13px"
  segment:
    backgroundColor: "{colors.pannello}"
    textColor: "{colors.testo}"
    rounded: "{rounded.pill}"
    padding: "8px 14px"
  segment-selected:
    backgroundColor: "{colors.giallo-fondo}"
    textColor: "{colors.giallo-testo}"
  panel:
    backgroundColor: "{colors.pannello}"
    textColor: "{colors.testo}"
    rounded: "{rounded.panel}"
    padding: "18px"
  next-step-band:
    backgroundColor: "{colors.giallo-fondo}"
    textColor: "{colors.giallo-testo}"
    rounded: "{rounded.panel}"
    padding: "16px 18px 16px 20px"
  next-step-band-calm:
    backgroundColor: "{colors.pannello}"
    textColor: "{colors.tenue}"
  rail:
    backgroundColor: "{colors.pannello}"
    width: "280px"
    padding: "20px 14px"
  rail-item:
    textColor: "{colors.testo}"
    rounded: "{rounded.field}"
    padding: "10px"
  rail-item-current:
    backgroundColor: "{colors.pannello-3}"
  rail-item-next:
    textColor: "{colors.giallo-testo}"
  script-page:
    backgroundColor: "{colors.carta}"
    textColor: "{colors.inchiostro}"
    typography: "{typography.script}"
    rounded: "{rounded.page}"
    padding: "64px 72px"
    width: "760px"
  dialog:
    backgroundColor: "{colors.pannello-2}"
    textColor: "{colors.testo}"
    rounded: "{rounded.dialog}"
    padding: "26px"
    width: "540px"
---

# Design System: Troupe

## Overview

**Creative North Star: "L'ufficio di produzione"**

Troupe è la stanza dove si tiene il film mentre passa di mano in mano: un ufficio di produzione notturno, quasi nero e caldo, con i fogli che contano messi sul tavolo. Ogni film percorre le stesse quattro fasi in ordine (Scrittura, Pre-produzione, Riprese, Montaggio ed export) e lo schermo dice sempre il passo successivo. La gerarchia non nasce da tanti colori ma da un solo giallo che indica dove sei e cosa fare adesso; il resto sono superfici scure a strati e filetti sottili.

La densità è da strumento di lavoro, non da vetrina: corpo a 15px, righe compatte, pannelli con filetto da 1px, numeri tabellari ovunque. I titoli di pagina e di film sono in Bebas Neue, maiuscolo condensato da cartellone, e danno la voce di cinema; tutta l'interfaccia è in Archivo. Il copione è l'unico oggetto chiaro: una pagina carta in Courier Prime posata sul fondo scuro, come un foglio vero sul tavolo.

Il lavoro procede per approvazioni: ogni passo economico precede uno costoso. Per questo il rosso è riservato a ciò che spende crediti o distrugge, e il verde a ciò che è fatto. Il sistema rifiuta la pagina unica con schede e una barra di pulsanti tutti uguali: c'è sempre un'azione primaria, una sola.

**Key Characteristics:**
- Fondo quasi nero caldo con tre livelli di pannello e filetti da 1px al posto delle ombre.
- Un solo giallo per fase corrente, banda del prossimo passo, azione primaria e selezione.
- Verde solo per "fatto", rosso solo per spesa, pericolo e collegamenti mancanti.
- Bebas Neue per i titoli, Archivo per l'interfaccia, Courier Prime solo per copione, prompt e registro.
- Pulsanti a pillola, campi e pannelli con angoli morbidi (10px e 14px).
- Un solo set di icone a tratto da 1.75px, inline SVG.

## Colors

Una tavolozza di neri caldi e carta, con un giallo da ciak come unica voce e due colori di stato.

### Primary
- **Giallo ciak** (giallo): fase corrente nella rotaia, banda del prossimo passo, pulsante primario, sottolineatura della navigazione e delle schede attive, segmento selezionato, passo corrente della procedura, anello di focus, selezione del testo e cursore. Le cifre della stima crediti nel dialogo "Prima di girare".
- **Giallo acceso** (giallo-chiaro): solo hover del pulsante primario.
- **Fondo giallo** (giallo-fondo): campitura della banda del prossimo passo, del segmento selezionato, del ruolo al lavoro e della zona di trascinamento attiva.
- **Testo giallo** (giallo-testo): testo leggibile su fondo giallo scuro e voce della fase successiva nella rotaia.

### Secondary
- **Verde fatto** (verde): segni di fase completata (cerchio pieno con spunta in nero), passi fatti della procedura, controllo qualità approvato, spia di collegamento attivo, "già impostata".

### Tertiary
- **Rosso rec** (rosso): pulsante "Gira" e conferme distruttive (pulsante rec), spia di collegamento mancante, avviso di errore.
- **Rosso chiaro** (rosso-chiaro): hover delle azioni di eliminazione testuali e clip bocciata dal controllo qualità.

### Neutral
- **Nero di sala** (nero): fondo di pagina e testo sui segni verdi.
- **Pannello** (pannello): rotaia del film, carte, campi, banda calma, righe di esportazione.
- **Pannello 2** (pannello-2): pulsante secondario, hover delle voci, anteprime vuote, dialoghi.
- **Pannello 3** (pannello-3): hover del pulsante secondario, voce corrente della rotaia, cifre del budget, avviso informativo.
- **Filetto** (linea): bordi di pannelli, campi e separatori.
- **Filetto forte** (linea-forte): bordi in hover, contorni dei segni di fase in attesa, bordi tratteggiati, scrollbar.
- **Testo carta** (testo): testo principale sul fondo scuro.
- **Testo tenue** (tenue): spiegazioni, metadati, etichette, voci inattive.
- **Carta copione** (carta): solo la pagina del copione.
- **Inchiostro** (inchiostro): testo sul giallo e sulla carta.

### Named Rules
**The One Yellow Rule.** Il giallo dice "sei qui" o "fai questo". Una schermata ha una sola azione primaria gialla; tutte le altre azioni sono secondarie o testuali.

**The Spend Is Red Rule.** Il rosso pieno compare solo su ciò che costa crediti o cancella (Gira, conferme di eliminazione) e sugli errori. Mai per decorare.

**The Done Is Green Rule.** Il verde significa completato o funzionante, nient'altro.

## Typography

**Display Font:** Bebas Neue (con Oswald, sans-serif)
**Body Font:** Archivo variabile, pesi 400, 500, 600 (con system-ui, sans-serif)
**Label/Mono Font:** Courier Prime 400, 400 corsivo, 700 (con Courier New, monospace)

**Character:** Un maiuscolo condensato da locandina per dare nome alle cose, una grottesca solida e sobria per lavorare, una macchina da scrivere per il testo che la troupe scrive. Tutti i font sono inclusi nell'app e funzionano senza rete.

### Hierarchy
- **Display** (Bebas 400, 56px, 0.95; 44px sotto 900px): titolo di pagina e titolo della fase nel lavoro sul film.
- **Headline** (Bebas 400, 28px, 1): titoli di sezione, dialoghi, gruppi delle impostazioni; il nome del film nella rotaia sale a 30px.
- **Title** (Bebas 400, 26px, 1): titoli delle carte (film, personaggi); 22px per il titolo dell'inquadratura, con il dettaglio in Archivo 13px tenue accanto.
- **Body** (Archivo 400, 15px, 1.55): tutto il testo dell'interfaccia, cifre tabellari attive; spiegazioni limitate a 64ch.
- **Label** (Archivo 500, 13px): etichette dei campi, schede, metadati. Le etichette di dato nelle carte sono 12px a peso 600 in tenue; i testi d'aiuto 12px a 400.
- **Pulsanti** (Archivo 600, 14px, 1; 13px nella variante piccola).
- **Copione** (Courier Prime 400, 15px, 1.6): pagina del copione, prompt modificabili (13px), descrizioni in inglese copiate nei prompt (13px tenue), registro della troupe (13px), codice.

### Named Rules
**The Typewriter Rule.** Courier Prime è riservato a ciò che è scritto dalla troupe o va nei prompt: copione, prompt, registro, descrizioni in inglese. Mai per etichette o interfaccia.

**The Marquee Rule.** Bebas Neue solo per nomi e titoli (pagine, fasi, film, sezioni, carte, numeri grandi), mai per frasi o testo corrente. Non ha pesi: la gerarchia si fa con la dimensione.

## Layout

Una barra superiore fissa alta 60px con logo, navigazione e spie dei collegamenti, sfondo nero al 94% con sfocatura. Le viste normali sono centrate a 1240px massimo con margini 40px 48px 96px; impostazioni e procedura del nuovo film si restringono a 760px e 820px.

Il lavoro sul film è a due colonne: rotaia fissa a sinistra di 280px (indietro a tutti i film, nome del film, dati, le quattro fasi con segno e conteggio, separatore, Materiali e Note, Gestisci in fondo) e area di lavoro fino a 1180px con margini 32px 44px 96px. In alto la banda del prossimo passo, poi la testata di fase (titolo display, spiegazione, azioni secondarie a destra), poi le schede e il contenuto.

Le collezioni usano griglie a riempimento automatico: film 260px minimi con 20px di spazio, carte 280px con 14px, inquadrature 280px (200px per formati verticali) con 16px, materiali 200px. Il ritmo verticale si basa su 8, 12, 16, 20, 28 e 40px: 28px sotto le testate, 32px sotto la banda, 40px tra blocchi.

Sotto 900px: margini a 16px, titolo display a 44px, la rotaia diventa una testata orizzontale sopra il lavoro con le fasi come pastiglie compatte (solo la fase corrente mostra il nome, le altre solo il segno), griglie a una colonna, campi a una colonna, la procedura mostra solo il nome del passo corrente, le spie mostrano solo i collegamenti mancanti in forma breve. In stampa resta solo il copione.

## Elevation & Depth

Il sistema è piatto e a strati tonali: la profondità viene da nero, pannello, pannello 2 e pannello 3, separati da filetti da 1px. Le ombre esistono solo per gli oggetti che stanno davvero sopra il piano di lavoro: la pagina del copione, i dialoghi e l'avviso.

### Shadow Vocabulary
- **Foglio sul tavolo** (`box-shadow: 0 24px 50px -24px rgba(0, 0, 0, .8)`): solo la pagina del copione.
- **Dialogo** (`box-shadow: 0 30px 60px -20px rgba(0, 0, 0, .8)`): dialoghi modali, con fondo dietro al 65% di nero.
- **Avviso** (`box-shadow: 0 12px 30px -8px rgba(0, 0, 0, .7)`): l'avviso in basso al centro.

### Named Rules
**The Flat Office Rule.** Pannelli, carte, campi e pulsanti non hanno ombra: si distinguono per livello tonale e filetto. L'hover schiarisce il livello o il filetto; solo la carta del film si solleva di 2px.

## Shapes

Angoli morbidi e costanti: pillola per tutto ciò che si preme o si sceglie (pulsanti, segmenti, ricerca), 10px per campi, voci della rotaia, note e riquadri interni, 14px per pannelli e carte, 16px per i dialoghi, 6px per le piccole targhette sopra le immagini. La pagina del copione ha angoli quasi vivi (4px), come un foglio. I segni di fase sono cerchi da 26px con contorno da 1.5px. Le zone di caricamento e gli stati vuoti usano un bordo tratteggiato in filetto forte. Le immagini sono ritagliate a 16:9 o 9:16 dentro i riquadri.

## Components

### Buttons
Pillole compatte e decise, un solo pulsante giallo per vista.
- **Shape:** pillola (99px), filetto da 1px.
- **Primary:** giallo con testo inchiostro; hover giallo acceso.
- **Secondary:** pannello 2 con filetto; hover pannello 3 e filetto forte.
- **Rec:** rosso pieno con testo bianco, per "Gira" e conferme distruttive.
- **Text:** senza fondo né bordo, testo tenue; hover pannello 2 e testo carta. La variante pericolo diventa rosso chiaro in hover.
- **Small:** 7px 12px, 13px.
- **Hover / Focus / Active:** transizione 160ms; premuto scende di 1px; disabilitato al 45%. Il focus è un anello giallo da 2px a 2px di distanza.
- **In attesa:** l'icona è sostituita da uno spinner a cerchio aperto in currentColor.
- **Icon button:** 34px, angoli 8px, senza fondo, hover pannello 2.

### Chips (segmenti)
- **Style:** pillole in pannello con filetto, 13px, per scelte singole della procedura (genere, durata, formato con la sagoma del rapporto disegnata a filo).
- **State:** selezionato con filetto giallo, fondo giallo e testo giallo; hover filetto forte.

### Cards / Containers
- **Corner Style:** 14px.
- **Background:** pannello; i riquadri interni usano pannello 2 o 3.
- **Shadow Strategy:** nessuna, vedi Elevation & Depth.
- **Border:** filetto da 1px; hover filetto forte.
- **Internal Padding:** 18px per le carte, 22px per i gruppi delle impostazioni, 14px 16px per la carta del film sotto la copertina.

### Inputs / Fields
- **Style:** fondo pannello, filetto da 1px, angoli 10px, 11px 13px; etichetta sopra in 13px tenue, aiuto sotto in 12px.
- **Focus:** il filetto diventa giallo, senza alone.
- **Hover:** filetto forte.

### Navigation
- **Barra:** voci in Archivo 500 tenue, hover carta, voce attiva in carta con sottolineatura gialla da 2px a filo del bordo della barra. Le schede di sezione usano lo stesso linguaggio.
- **Rotaia del film:** voci da 10px di padding e angoli 10px con segno di fase, nome e conteggio tenue a destra. Fatta: segno verde pieno con spunta. Prossima: segno con contorno e numero gialli, nome in testo giallo. Corrente: fondo pannello 3. Sotto 900px diventa una fila di pastiglie e la corrente prende un filetto carta.

### Banda del prossimo passo
Il componente firma: fondo giallo scuro, filetto giallo al 55%, angoli 14px, frase in testo giallo con l'inizio in grassetto giallo pieno, e a destra una sola azione primaria con eventuali azioni testuali. Quando c'è un lavoro in corso il grassetto è preceduto da uno spinner giallo e un registro richiudibile; quando il film non chiede nulla diventa "calma": pannello, filetto normale, testo tenue con grassetto verde. Quando cambia entra dall'alto di 4px in 420ms.

### Pagina del copione
Foglio carta largo al massimo 760px, Courier Prime 15px, margini 64px 72px (32px 22px su telefono), titolo centrato in maiuscolo, intestazioni di scena in grassetto maiuscolo, ambienti in corsivo 13px, battute centrate su 360px con il personaggio in maiuscolo. Stampabile da sola.

### Inquadratura
Carta da 14px con media 16:9 o 9:16 in un riquadro da 10px, numero grande in Bebas come segnaposto, targhetta di stato in alto a sinistra, titolo Bebas 22px, dati in una lista a due colonne (84px di etichetta), prompt modificabile in Courier dentro un dettaglio richiudibile, esito del controllo qualità in verde o rosso chiaro.

## Do's and Don'ts

### Do:
- **Do** usare i token di `:root` per ogni colore, raggio e font; il giallo solo per stato corrente, prossimo passo, primaria e selezione.
- **Do** mettere una sola azione primaria gialla per vista, di solito nella banda del prossimo passo.
- **Do** separare superfici con livello tonale e filetto da 1px; riservare l'ombra a copione, dialoghi e avviso.
- **Do** disegnare le icone con il set a tratto da 1.75px (18px, 15px nella variante piccola) in currentColor.
- **Do** usare il pulsante rec rosso per ogni azione che spende crediti o cancella, preceduta da una stima o una conferma.
- **Do** mantenere le cifre tabellari e le transizioni a 160ms, rispettando la riduzione del movimento.

### Don't:
- **Don't** mettere Bebas Neue su frasi, pulsanti o etichette, né Courier Prime sull'interfaccia.
- **Don't** usare il giallo come decorazione o per più di un'azione primaria nella stessa vista.
- **Don't** usare il verde o il rosso fuori dal loro significato di stato.
- **Don't** aggiungere ombre a carte, pannelli o pulsanti.
- **Don't** introdurre icone a riempimento, icone di altri set o caratteri usati come icone.
- **Don't** costruire una pagina unica con una barra di pulsanti tutti uguali: ogni film segue le quattro fasi e la vista dice il passo successivo.
