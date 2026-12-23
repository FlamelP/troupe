---
name: Troupe
description: Il copione rigato. Uno studio video locale dove ogni inquadratura è una riga.
colors:
  piano: "#e6ebe8"
  foglio: "#ffffff"
  velo: "#f3f6f4"
  linea: "#cbd4cf"
  linea-forte: "#8d9a94"
  testo: "#16211d"
  tenue: "#52605a"
  verde: "#12463a"
  verde-vivo: "#1a6351"
  verde-chiaro: "#d3e5dd"
  rosso: "#b3261a"
  rosso-fondo: "#f9e1dc"
  ambra: "#7d4e00"
  revisione: "#d3e4f6"
  matita-1: "#c23a2a"
  matita-2: "#2559b0"
  matita-3: "#24794a"
  matita-4: "#7c3fa5"
  matita-5: "#b85f06"
  matita-6: "#0f7b86"
  nero-video: "#000000"
  bianco: "#ffffff"
  verde-su-barra: "#cfe2da"
  attenzione-fondo: "#ffe2a8"
  rosso-scuro: "#7d170d"
  rosso-premuto: "#941c12"
  verde-premuto: "#0c332a"
  verde-tocco: "#bcd6cb"
  verde-colonna: "#8fb5a6"
  segnaposto: "#66736d"
  prompt: "#33413b"
  ambra-barra: "#b87600"
  ambra-su-barra: "#ffd58a"
  attenzione-testo: "#4d3000"
  logo-rosa: "#f2b8a8"
  logo-menta: "#a9d3c4"
typography:
  film-title:
    fontFamily: "Courier Prime, Courier New, monospace"
    fontSize: "26px"
    fontWeight: 700
    lineHeight: 1.12
    letterSpacing: "-0.02em"
  headline:
    fontFamily: "Archivo, system-ui, sans-serif"
    fontSize: "28px"
    fontWeight: 650
    lineHeight: 1.15
  title:
    fontFamily: "Archivo, system-ui, sans-serif"
    fontSize: "18px"
    fontWeight: 650
    lineHeight: 1.25
  body:
    fontFamily: "Archivo, system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: 1.5
  help:
    fontFamily: "Archivo, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
  script:
    fontFamily: "Courier Prime, Courier New, monospace"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: 1.5
rounded:
  page: "3px"
  inner: "4px"
  control: "6px"
  sheet: "8px"
  dialog: "10px"
spacing:
  row-gap: "12px"
  cell: "14px"
  sheet: "24px"
  page: "32px"
components:
  button-primary:
    backgroundColor: "{colors.verde}"
    textColor: "{colors.bianco}"
    rounded: "{rounded.control}"
    height: "38px"
    padding: "0 15px"
  button-spend:
    backgroundColor: "{colors.rosso}"
    textColor: "{colors.bianco}"
    rounded: "{rounded.control}"
  button:
    backgroundColor: "{colors.foglio}"
    textColor: "{colors.testo}"
    rounded: "{rounded.control}"
  input:
    backgroundColor: "{colors.foglio}"
    textColor: "{colors.testo}"
    rounded: "{rounded.control}"
    padding: "9px 12px"
---

# Design System: Troupe

## Overview

**Il copione rigato.** Sul set la segretaria di edizione tira una riga verticale sul copione per ogni inquadratura girata. Troupe prende da lì il suo unico segno forte: un'inquadratura è una riga colorata, uguale nel copione, nella striscia e lungo la sua catena. Tutto il resto è un'interfaccia normale, quieta e densa: barra in alto, schede, tabelle, moduli.

Il film è fatto delle sue inquadrature, quindi la schermata principale è un banco di montaggio: uno schermo solo, la striscia delle inquadrature, e quella scelta aperta con la sua catena intera: prompt, tavola, clip, suono. Niente di un'inquadratura sta su un'altra pagina.

## Colors

- **Piano, foglio, velo:** il tavolo verde grigio, i fogli bianchi dove si lavora, le zone secondarie dentro un foglio.
- **Verde bottiglia:** barra, azione principale, scelta attiva. Il verde vivo dice "fatto".
- **Rosso:** compare solo dove si spendono crediti o si elimina qualcosa.
- **Revisione:** azzurro delle pagine riviste. Segna solo ciò che è cambiato.
- **Matite 1-6:** identificano le inquadrature, in ciclo. Non indicano mai uno stato: lo stato lo dice la forma della riga.

**La regola della riga.** Continua: fatto. Ondulata: fatto col prompt vecchio. Tratteggiata: manca. Lo stato è sempre ripetuto anche a parole.

## Typography

Archivo per tutta l'interfaccia, su una scala fissa (28, 18, 15 nei campi, 14, 13; 22 e 24 solo per le cifre di spesa). Courier Prime solo per ciò che è scrittura del film: titoli dei film, copione, prompt. Mai per etichette o numeri dell'interfaccia. Testi lunghi sotto i 70 caratteri.

## Layout

Barra di 52px sempre in vista. Pagine a 1180px, il film a 1500px, i moduli a 760px. Il banco ha due colonne: se il film è verticale lo schermo sta a sinistra per tutta l'altezza e la striscia sopra l'inquadratura aperta; se è orizzontale la striscia sta sotto lo schermo. Da telefono: schermo, striscia, inquadratura. Il film ha tre schede (Film, Copione, Materiali); le parti sorelle, come Testo, Cast e Look, sono pulsanti a scelta dentro la scheda.

Le scelte rare stanno chiuse sotto "Avanzate" o "Altre scelte".

## Elevation & Depth

Piatto. Un foglio si stacca dal piano per il colore, non per l'ombra. L'ombra è solo per ciò che galleggia: menu, elenchi a discesa, dialoghi, avvisi.

## Shapes

Raggio 3px per la pagina del copione, 4px per immagini e voci di menu, 6px per i controlli, 8px per i fogli, 10px per i dialoghi. Cerchi solo per i numeri delle inquadrature.

## Components

- **Pulsanti:** verde pieno per l'unica azione principale della vista, bianco con bordo per le altre, solo testo per le secondarie, rosso pieno solo per "Gira". Verbo più oggetto, senza frecce.
- **Prossimo passo:** in alto a destra del titolo, una frase e un pulsante.
- **Schermo:** uno solo. Mostra il film; la miniatura della tavola o della clip la porta sullo schermo grande, «Torna al film» lo rimette. Niente altri lettori nella pagina.
- **Catena:** la matita scende lungo quattro anelli, ognuno con il suo esito e i suoi comandi. Il prompt resta chiuso finché non serve.
- **Copione:** foglio bianco con le righe a destra di ogni scena, cliccabili, con la tavola in cima.
- **Schede:** un foglio bianco con le voci affiancate e un solo riquadro verde chiaro che scorre sotto quella scelta (240 ms), come fa quello bianco nel menù. Dove ci stanno (Modelli, Impostazioni), sotto il nome c'è la **scelta attuale**: chi fa quel mestiere, quanto vale quell'impostazione. Niente schede a linguetta né sottolineature. L'indice delle Impostazioni segue la lettura e su schermo stretto resta in alto.
- **Testo vivo:** ogni testo del film si cambia dov'è. A riposo è testo e basta; passandoci sopra prende il fondo verde chiaro e una matitina (sempre visibile sui telefoni). Premuto diventa un campo con lo stesso carattere, «Salva» e «Lascia com'era»: mai una finestra. Un testo che manca è un bottone di testo, «Scrivi il ruolo».
- **Riga dei ritocchi:** azzurro di revisione, sotto le schede. Compare solo se c'è qualcosa da riportare nelle inquadrature o un ritocco appena fatto da annullare.
- **Lavori in corso:** nella barra, solo quando ce ne sono: rotellina, numero e un elenco con a che punto è ognuno e «Ferma». «Ferma» è un bottone normale, non rosso: quello che è pronto resta.
- **Tabella del lavoro:** una riga per tavola, clip o agente: nome, stato (Fatto, In lavorazione, In attesa, Non riuscito) e tempo. Sopra, sempre: percentuale, quanto manca, a che ora finisce. Mai il registro tecnico né «passo 1 di 20». Con un pezzo solo la tabella non serve. Cambiando scheda il riquadro resta fermo. Anche nell'elenco dei film, sotto quello in lavorazione, ci sono barra, percentuale e tempo.
- **Avanzate:** in fondo alle Impostazioni, una fisarmonica chiusa. Dentro, una riga per agente divisa da linee (niente riquadri), «Modificata» o «Da salvare» in ambra, il testo in Courier Prime e sotto la parte fissa, solo da leggere.
- **Esporta:** una scheda sua, dopo Materiali: prima il film da scaricare con la sua immagine, sotto un solo riquadro con gli altri file; tutta la riga si preme.
- **Striscia:** le tavole in fila, larghe quanto la durata, con sopra la riga di matita che dice lo stato della clip. Un ago segue il film. Quella aperta ha il bordo nero.
- **Elenco dei film:** ogni film mostra la striscia delle sue tavole; le caselle vuote sono le tavole mancanti.

## Do's and Don'ts

### Do:
- Usa la matita dell'inquadratura ovunque quell'inquadratura compaia.
- Scrivi cosa manca con parole normali ("2 clip da girare").
- Mostra il costo prima di ogni azione rossa.

### Don't:
- Non usare il rosso o le matite come decorazione.
- Non unire informazioni con punti medi, non scrivere etichette tutte maiuscole o soprattitoli sopra i titoli.
- Non ripetere lo stato del film in più punti della stessa schermata.
- Non mettere riquadri dentro riquadri.
