---
version: 1
slug: "troupe-web-index-html"
primary_target: "troupe/web/index.html"
related_targets: ["troupe/web/app.js","troupe/web/style.css"]
---

# Troupe web app

Scope: the whole local web app in troupe/web (home, new film, film workspace, settings). Mode: operate.

Audience and job: one person making AI videos (social, spots, narrative shorts, music clips), mostly on a Mac, also reviewing and approving from the phone. Job: take a film from idea to export, approving each cheap step before an expensive one.

Constraints: keep every existing feature and the API in troupe/app.py; Italian UI; dark, yellow accent, Bebas Neue display, Courier Prime only for the screenplay and prompts.

## Direction contract

THESIS: A production office where every film walks the same four phases in order (Scrittura, Pre-produzione, Riprese, Montaggio ed export) and the screen always says the next step. It refuses the all-in-one page with tabs and a toolbar of equal buttons.

OWN-WORLD: Near-black ground #0f0e0c, warmer panel layer #18160f for the film rail, hairlines #332e22, paper text #efe8d8, muted #a39a85, one yellow #f5c518 for the current phase, the next-step band and primary actions only; green #6fcf7b for done, red #c4321f for spend and danger. Bebas Neue for page and film titles only, Archivo for all UI, Courier Prime for the screenplay page and prompts. One stroke-icon set, 1.75px.

STORY: The user sees their films with their phase, opens one, reads where it stands in the rail, does the step the band proposes, and moves on through the phases; corrections happen in the phase where the thing lives.

FIRST VIEWPORT: Film workspace: left rail 280px with back to all films, film title, the four phases with status marks and counts, then Materiali and Note, then Gestisci at the bottom. Main: yellow next-step band with one primary button on top, then the phase title with a one-line explanation and its own secondary actions, then the phase content (storyboard grid, shot list, player and export rows). Home: a grid of film cards with cover, title, phase and next step, plus Nuovo film. New film: four-step wizard with a step indicator.

FORM: Ufficio di produzione, position 4 on the ordered list; seed:55458d901772145c

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
