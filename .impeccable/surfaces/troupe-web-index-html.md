---
version: 1
slug: "troupe-web-index-html"
primary_target: "troupe/web/index.html"
related_targets: ["troupe/web/app.js","troupe/web/style.css"]
---

# Troupe web app

Scope: the whole local web app in troupe/web (films, new film, film workspace, models, settings). Mode: operate.

Audience and job: people making AI videos on their own computer, also reviewing from the phone. Job: take a film from idea to export, seeing for every shot what is done, what is outdated and what to redo, approving each cheap step before an expensive one.

Constraints: keep every feature and the API in troupe-rs/src/app.rs; UI written in Italian and translated at runtime; fonts already bundled (Archivo, Courier Prime); no build step, no framework. Direction rolled and built without a choice round: the user asked for the redesign to be done before continuing.

## Direction contract

THESIS: The film is its shots. One table holds each shot's whole chain (prompt, board, clip, sound) on one row, so nothing about a shot lives on another page. It refuses the node canvas and the page-per-phase wizard.

OWN-WORLD: The lined script of the script supervisor. Cool grey-green ground, white sheets, bottle-green top bar, ink text; six coloured pencils identify shots everywhere. Courier Prime only for film titles, screenplay and prompts; Archivo for all UI. Red pencil only for spending and danger. Blue revision paper marks changed lines.

STORY: The user opens a film, reads one sentence saying what comes next, sees every shot's chain, redoes the one link that is wrong.

FIRST VIEWPORT: Bottle-green bar; film title in Courier with next step and its one button on the right; tabs; then the shot table with sticky column heads carrying counts and bulk actions, first row fully visible with its images.

FORM: Copione rigato, position 3 on the ordered list; seed:c31d234583d416bc. Signature move: each shot is a pencil line. In the screenplay it runs down the scene it covers; in the table it runs through the chain: straight where done, dashed where missing, wavy where outdated.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
