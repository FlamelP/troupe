// Troupe: interfaccia web. Nessun framework: poche variabili di stato, viste ridisegnate a mano,
// percorsi nell'hash (#/, #/nuovo, #/film/<id>/<scheda>, #/modelli, #/impostazioni) così il tasto Indietro funziona.

const MAX_MB = 25;
const ICONE_USO = { personaggio: "persona", ambiente: "luogo", stile: "stile", prodotto: "prodotto", documento: "documento" };
const FASI = [
  { id: "scrittura", nome: "Scrittura" },
  { id: "preproduzione", nome: "Pre-produzione" },
  { id: "riprese", nome: "Riprese" },
  { id: "montaggio", nome: "Montaggio ed export" },
];

const $ = (sel, radice = document) => radice.querySelector(sel);
const esc = (testo) => String(testo ?? "").replace(/[&<>"']/g, (c) =>
  ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const icona = (nome, classe = "") => `<svg class="icona ${classe}" aria-hidden="true"><use href="#i-${nome}"/></svg>`;

let configurazione = null;
let progetti = [];
let film = null;          // dettaglio del film aperto
let sondaggio = null;     // timer del lavoro seguito
let lavoroCorrente = null;
let numeriDaGirare = null;
let materialiDaApplicare = false;
/** I film nascono nella lingua di Troupe: ci parlano i personaggi e ci scrivono gli agenti. */
const LINGUE = { it: "italiano", en: "inglese", es: "spagnolo", fr: "francese", de: "tedesco", pt: "portoghese", ja: "giapponese", zh: "cinese", ko: "coreano", ru: "russo", pl: "polacco", nl: "olandese", ar: "arabo", hi: "hindi", tr: "turco" };
const scelteDiPartenza = () => ({ lingua_dialoghi: LINGUE[LINGUA], ...(LINGUA !== "it" && { lingua_testi: LINGUE[LINGUA] }) });
const procedura = { passo: 1, idea: "", impostazioni: scelteDiPartenza(), materiali: [], domande: null, risposte: {} };
let materialiInArrivo = []; // materiali scelti per un film già esistente
let fattePrima = null;      // fasi già fatte prima dell'ultimo lavoro: quelle nuove si accendono

// ---------------------------------------------------------------------------
// Utilità
// ---------------------------------------------------------------------------

async function api(percorso, opzioni = {}) {
  const risposta = await fetch(percorso, {
    headers: { "Content-Type": "application/json" },
    ...opzioni,
    body: opzioni.body ? JSON.stringify(opzioni.body) : undefined,
  });
  const dati = await risposta.json().catch(() => ({}));
  if (!risposta.ok) throw new Error(typeof dati.detail === "string" ? dati.detail : `Errore ${risposta.status}`);
  return dati;
}

function avvisa(messaggio, tipo = "errore") {
  const box = $("#avviso");
  box.textContent = messaggio;
  box.className = `avviso ${tipo === "info" ? "info" : ""}`;
  box.hidden = false;
  clearTimeout(avvisa.timer);
  avvisa.timer = setTimeout(() => (box.hidden = true), 6000);
}

async function conAttesa(bottone, funzione) {
  bottone.disabled = true;
  bottone.classList.add("attesa");
  try {
    return await funzione();
  } catch (e) {
    avvisa(e.message);
  } finally {
    bottone.disabled = false;
    bottone.classList.remove("attesa");
  }
}

/** Finestra di conferma o di richiesta di un testo. Restituisce il testo (o true), oppure null. */
function chiedi({ titolo, testo = "", campo = null, conferma = "Conferma", pericolo = false }) {
  const dialogo = $("#dialogo-domanda");
  $("#domanda-titolo").textContent = titolo;
  $("#domanda-testo").textContent = testo;
  $("#domanda-testo").hidden = !testo;
  $("#domanda-campo").hidden = campo == null;
  $("#domanda-campo").value = campo ?? "";
  $("#domanda-ok").textContent = conferma;
  $("#domanda-ok").className = `btn ${pericolo ? "btn-rec" : "btn-primario"}`;
  dialogo.showModal();
  if (campo != null) $("#domanda-campo").select();
  return new Promise((risolvi) => dialogo.addEventListener("close", () => {
    if (dialogo.returnValue !== "ok") return risolvi(null);
    risolvi(campo != null ? $("#domanda-campo").value.trim() : true);
  }, { once: true }));
}

const leggiFile = (file, comeTesto = false) => new Promise((risolvi, rifiuta) => {
  const lettore = new FileReader();
  lettore.onload = () => risolvi(lettore.result);
  lettore.onerror = () => rifiuta(new Error(`Non riesco a leggere ${file.name}`));
  comeTesto ? lettore.readAsText(file) : lettore.readAsDataURL(file);
});

function quando(secondi) {
  const minuti = Math.round((Date.now() / 1000 - secondi) / 60);
  if (minuti < 1) return "adesso";
  if (minuti < 60) return `${minuti} min fa`;
  const ore = Math.round(minuti / 60);
  if (ore < 24) return `${ore} ${ore === 1 ? "ora" : "ore"} fa`;
  return new Date(secondi * 1000).toLocaleDateString(LOCALE, { day: "numeric", month: "short" });
}

// Il motore video (oggi Higgsfield, domani magari un altro): collegato, pronto per lo storyboard, pronto per girare.
const motoreNome = () => configurazione.motore_nome;
const collegato = () => configurazione.video_collegato;
// col motore "a mano" Troupe non genera niente da sé
// le tavole possono farsi altrove, per esempio sul computer dell'utente
const tavolePronte = () => configurazione.immagini_collegate && configurazione.modello_immagini && !configurazione.motore_immagini_manuale;
const pronto = () => collegato() && configurazione.modello_video && !configurazione.motore_manuale;

// ---------------------------------------------------------------------------
// Percorsi
// ---------------------------------------------------------------------------

function vai(percorso) {
  if (location.hash === percorso) mostra();
  else location.hash = percorso;
}

function mostraVista(id) {
  for (const vista of document.querySelectorAll(".vista")) vista.hidden = vista.id !== id;
  const nav = { "vista-impostazioni": "impostazioni", "vista-modelli": "modelli" }[id] || "home";
  document.querySelectorAll("[data-nav]").forEach((a) => {
    a.classList.toggle("attivo", a.dataset.nav === nav);
    a.dataset.nav === nav ? a.setAttribute("aria-current", "page") : a.removeAttribute("aria-current");
  });
  scorri($(".nav-principale"));
  window.scrollTo({ top: 0 });
}

/**
 * Il riquadro della voce scelta scorre da una all'altra, nel menù e in tutte le schede.
 * Il posto si ricorda per nome: se la barra viene ridisegnata, riparte da dov'era.
 */
const posti = {};
function scorri(nav) {
  const voce = nav && $("[aria-current]", nav);
  if (!voce?.offsetWidth) return;
  const metti = (posto) => ["x", "y", "l", "a"].forEach((asse, n) => nav.style.setProperty(`--${asse}`, `${posto[n]}px`));
  const nome = nav.dataset.scorre, posto = [voce.offsetLeft, voce.offsetTop, voce.offsetWidth, voce.offsetHeight];
  if (!nav.classList.contains("pronta")) {
    metti(posti[nome] || posto);
    nav.offsetWidth; // senza questa lettura il punto di partenza andrebbe perso
    nav.classList.add("pronta");
    misure.observe(nav);
  }
  metti(posti[nome] = posto);
  if (nav.scrollWidth > nav.clientWidth) nav.scrollLeft = voce.offsetLeft - (nav.clientWidth - voce.offsetWidth) / 2;
}
const misure = new ResizeObserver((viste) => viste.forEach((v) => scorri(v.target))); // il carattere arriva dopo, o la finestra si stringe

async function mostra() {
  const [, sezione, id, fase] = location.hash.replace(/^#/, "").split("/");
  if (sezione !== "film" && sezione !== "lavoro") {
    clearInterval(sondaggio);
    lavoroCorrente = null;
  }
  if (sezione === "nuovo") return mostraProcedura();
  if (sezione === "modelli") return mostraModelli(id, fase);
  if (sezione === "impostazioni") return mostraImpostazioni();
  if (sezione === "lavoro") return mostraLavoroNuovo(id);
  if (sezione === "film" && id) return mostraFilm(decodeURIComponent(id), fase || null);
  return mostraHome();
}

window.addEventListener("hashchange", mostra);

// ---------------------------------------------------------------------------
// Barra di stato
// ---------------------------------------------------------------------------

async function caricaStato() {
  configurazione = await api("/api/stato");
  const c = configurazione;
  // in alto si vede solo quello che manca: se è tutto a posto basta una riga
  const manca = [!c.cervello && "agenti", !pronto() && !c.motore_manuale && (collegato() ? "modello video" : motoreNome()), !c.ffmpeg && "ffmpeg"].filter(Boolean);
  $("#stato").className = `stato ${manca.length ? "manca" : ""}`;
  $("#stato").innerHTML = manca.length ? `${icona("avviso", "piccola")}<span>Da collegare: ${esc(manca.map(traduci).join(", "))}</span>` : `${icona("fatto", "piccola")}<span>Tutto collegato</span>`;
  $("#stato").title = [
    c.cervello ? `Agenti: ${c.cervello}` : "Aggiungi una chiave Claude o OpenAI, oppure un modello locale",
    pronto() ? `${motoreNome()} pronto` : `Collega ${motoreNome()} per storyboard e video`,
    c.ffmpeg ? "ffmpeg presente: controllo qualità e montaggio attivi" : "Installa ffmpeg (brew install ffmpeg) per controllo qualità e montaggio",
  ].map(traduci).join(", ");
  caricaConsumi();
  const voce = (valore, nome) => `<label><input type="radio" name="modifica-agente" value="${valore}" ${valore === -1 ? "checked" : ""}><span>${esc(nome)}</span></label>`;
  $("#modifica-agente").innerHTML = voce(-1, "Decide il produttore") + c.agenti.slice(1).map((a, n) => voce(n, a.nome)).join("");
}

// ---------------------------------------------------------------------------
// Spesa degli agenti: indicatore nella barra e riepilogo in Impostazioni
// ---------------------------------------------------------------------------

let consumo = null;
const dollari = (n) => n == null ? "?" : n < 0.01 && n > 0 ? `< $${(0.01).toLocaleString(LOCALE)}` : `$${n.toLocaleString(LOCALE, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
const token = (n) => LINGUA !== "it" ? n.toLocaleString(LOCALE, { notation: "compact", maximumFractionDigits: 1 }) : n >= 1e6 ? `${(n / 1e6).toLocaleString(LOCALE, { maximumFractionDigits: 1 })} mln` : n >= 1e3 ? `${Math.round(n / 1e3)} mila` : String(n);
const livello = (p) => p == null ? "" : p >= 100 ? "oltre" : p >= 80 ? "vicino" : "";

async function caricaConsumi() {
  try { consumo = await api("/api/consumi"); } catch { return; }
  const c = consumo, box = $("#consumo");
  if (!$("#vista-impostazioni").hidden) disegnaConsumi();
  if (!configurazione?.cervello && !c.chiamate) { box.hidden = true; return; }
  box.hidden = false;
  box.className = `consumo ${livello(c.percentuale)}`;
  box.title = c.budget ? `Spesa degli agenti questo mese: ${dollari(c.dollari)} su ${dollari(c.budget)}` : "Spesa degli agenti questo mese: scegli un budget in Impostazioni per vedere la percentuale";
  box.innerHTML = c.budget
    ? `<span class="barra-consumo"><i style="width:${Math.min(c.percentuale, 100)}%"></i></span><strong>${Math.round(c.percentuale)}%</strong><span class="lungo">del budget</span>`
    : `<strong>${dollari(c.dollari)}</strong><span class="lungo">questo mese</span>`;
}

function disegnaConsumi() {
  const box = $("#riepilogo-consumi"), c = consumo;
  if (!box || !c) return;
  $("#indice [data-sezione='riepilogo-consumi'] small").textContent = c.dollari ? `${dollari(c.dollari)} finora` : "niente da pagare";
  const mese = (m, stile = {}) => new Date(`${m}-01`).toLocaleDateString(LOCALE, { month: "long", ...stile });
  const m = c.modello, gratis = m && m.accesso !== "api";
  const chi = !m?.nome ? "" : m.accesso === "locale" ? `Adesso scrive ${m.nome}, sul tuo computer: è gratis.`
    : m.accesso === "abbonamento" ? `Adesso scrive ${m.nome}, compreso nel tuo abbonamento: qui non si aggiunge niente.`
    : m.prezzo ? `Adesso scrive ${m.nome}: ${dollari(m.prezzo[0])} per ogni milione di token letti, ${dollari(m.prezzo[1])} per ogni milione scritti.`
    : `Adesso scrive ${m.nome}, che non è nel listino di Troupe: la sua spesa qui non si vede.`;
  const massimo = Math.max(...c.per_mese.map((x) => x.dollari), 0.01);
  const costo = (n) => n ? dollari(n) : "gratis";
  box.innerHTML = `
    <div class="consumi-testa">
      <div>
        <h2 class="titoletto">Spesa degli agenti a ${esc(mese(c.mese))}</h2>
        <p class="aiuto">${esc(chi)}</p>
      </div>
      <p class="cifra-grande ${livello(c.percentuale)}">${dollari(c.dollari)}${c.budget ? `<small> su ${dollari(c.budget)}</small>` : ""}</p>
    </div>
    ${c.budget ? `<div class="barra-grande ${livello(c.percentuale)}" role="meter" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(c.percentuale)}" aria-label="Budget usato">
        <i style="width:${Math.min(c.percentuale, 100)}%"></i></div>
      <p class="aiuto">${Math.round(c.percentuale)}% del budget mensile usato${c.percentuale >= 100 ? ": hai superato il budget. Troupe non blocca niente, il limite vero lo imposti sul sito del fornitore." : c.percentuale >= 80 ? ": ci sei vicino." : "."}</p>`
      : gratis || !m ? "" : `<p class="aiuto">Scegli qui sopra un budget mensile per vedere la percentuale anche nella barra in alto.</p>`}
    ${c.senza_prezzo.length ? `<p class="qc bocciata">${icona("avviso", "piccola")} Stima per difetto: ${c.senza_prezzo.map(esc).join(", ")} non ${c.senza_prezzo.length === 1 ? "è" : "sono"} nel listino.</p>` : ""}
    ${c.per_film.length ? `<table class="conto"><caption>Ogni film, questo mese</caption><tbody>
      ${c.per_film.map((f) => `<tr><th scope="row">${f.progetto ? `<a href="#/film/${encodeURIComponent(f.progetto)}">${esc(f.titolo)}</a>` : esc(f.titolo)}</th><td>${costo(f.dollari)}</td></tr>`).join("")}</tbody></table>` : ""}
    ${c.per_mese.length > 1 ? `<table class="conto mesi"><caption>Ultimi mesi</caption><tbody>
      ${[...c.per_mese].reverse().map((x) => `<tr><th scope="row">${esc(maiuscola(mese(x.mese)))}</th><td class="tratto" aria-hidden="true"><i style="width:${x.dollari / massimo * 100}%"></i></td><td>${costo(x.dollari)}</td></tr>`).join("")}</tbody></table>` : ""}
    <details class="come-si-conta"><summary>Come si conta</summary>
      <p class="aiuto">Questo mese gli agenti hanno fatto ${c.chiamate} ${c.chiamate === 1 ? "richiesta" : "richieste"}: ${token(c.token_entrata)} token letti e ${token(c.token_uscita)} scritti.
        Troupe li moltiplica per il listino ufficiale, in dollari, aggiornato al ${new Date(c.listino.aggiornato).toLocaleDateString(LOCALE, { day: "numeric", month: "long", year: "numeric" })}. È una stima, e tavole, clip e audio non sono compresi.</p></details>`;
}

// ---------------------------------------------------------------------------
// Stato di un film: in che fase è e qual è il prossimo passo
// ---------------------------------------------------------------------------

/** Accetta sia una voce dell'elenco sia il dettaglio di un film. */
// la durata vera è la somma delle inquadrature: il regista può allungarle per far stare le battute
const durataFilm = () => film?.bibbia?.prompt?.inquadrature?.reduce((t, i) => t + Number(i.durata_secondi || 0), 0);

function statoFilm(f) {
  const totale = f.inquadrature ?? f.budget?.clip ?? 0;
  // tavole e clip fatte col prompt vecchio non contano: vanno rifatte
  const valide = (n) => !f.superati?.includes(n);
  const conta = (prefisso, campo) => (f.file ? f.file.filter((n) => n.startsWith(prefisso) && valide(n)).length : f[campo] ?? 0);
  const tavole = conta("storyboard_", "tavole"), clip = conta("clip_", "clip");
  const montato = f.file ? f.file.includes("film.mp4") && !f.superati?.some((n) => n.startsWith("clip_")) : f.film;
  const completo = f.completo ?? f.da_completare == null;

  const fatte = {
    scrittura: completo,
    preproduzione: completo && totale > 0 && (tavole >= totale || clip >= totale),
    riprese: completo && totale > 0 && clip >= totale,
    montaggio: montato,
  };
  const corrente = FASI.find((fase) => !fatte[fase.id])?.id ?? "montaggio";
  const dettagli = {
    scrittura: completo ? "copione e cast" : "da finire",
    preproduzione: totale ? `${tavole}/${totale} tavole` : "",
    riprese: totale ? `${clip}/${totale} clip` : "",
    montaggio: montato ? "film pronto" : "",
  };
  // se quelle che mancano esistono già, ma col prompt vecchio, sono da rifare e non da fare
  const daRifare = (prefisso, valide) => totale > valide && (f.superati || []).filter((n) => n.startsWith(prefisso)).length >= totale - valide;
  return { totale, tavole, clip, montato, completo, fatte, corrente, dettagli,
    tavoleVecchie: daRifare("storyboard_", tavole), clipVecchie: daRifare("clip_", clip) };
}

/** Fase corrente e prossimo passo in breve, per le schede della home. */
function statoBreve(f) {
  const s = statoFilm(f);
  const quante = (n, una, tante) => `${n} ${n === 1 ? una : tante}`;
  if (!s.completo) return { testo: "La troupe deve finire di scrivere" };
  if (s.tavole < s.totale && s.clip < s.totale) return { testo: `${quante(s.totale - s.tavole, "tavola", "tavole")} da ${s.tavoleVecchie ? "rifare" : "fare"}` };
  if (s.clip < s.totale) return { testo: `${quante(s.totale - s.clip, "clip", "clip")} da ${s.clipVecchie ? "rigirare" : "girare"}` };
  return s.montato ? { fatta: true, testo: "Film pronto" } : { testo: "Clip da montare" };
}

// ---------------------------------------------------------------------------
// Home: i tuoi film
// ---------------------------------------------------------------------------

async function mostraHome() {
  mostraVista("vista-home");
  try { progetti = await api("/api/progetti"); } catch (e) { avvisa(e.message); }
  disegnaHome();
}

function disegnaHome(filtro = "") {
  const c = configurazione;
  const visibili = progetti.filter((p) => !filtro || `${p.titolo} ${p.logline}`.toLowerCase().includes(filtro.toLowerCase()));
  const serveGuida = !c.cervello || !pronto() || !progetti.length;

  $("#vista-home").innerHTML = `
    <div class="testa-home">
      <h1 class="titolone">I tuoi film</h1>
      ${progetti.length ? `<label class="cerca">${icona("cerca")}<input type="search" id="cerca" placeholder="Cerca tra i film" value="${esc(filtro)}" aria-label="Cerca tra i film"></label>` : ""}
      <label class="btn importa">${icona("carica")} Importa<input type="file" id="importa" accept=".zip"></label>
      <a class="btn btn-primario" href="#/nuovo">${icona("piu")} Nuovo film</a>
    </div>

    ${serveGuida ? `
      <section class="primi-passi" aria-labelledby="titolo-passi">
        <h2 class="titoletto" id="titolo-passi">Per cominciare</h2>
        <ol class="passi">
          ${passoGuida(c.cervello, "Scegli chi scrive", "Un modello gratuito da scaricare sul tuo computer, il tuo abbonamento Claude o ChatGPT, oppure una chiave.",
            `<a class="btn btn-piccolo btn-primario" href="#/modelli/scrittura">Scegli un modello</a>`)}
          ${passoGuida(pronto(), "Scegli chi disegna e gira", "Serve per tavole e clip. Puoi farlo anche dopo aver scritto il film.",
            `<a class="btn btn-piccolo" href="#/modelli/immagini">Scegli un modello</a>`)}
          ${passoGuida(progetti.length, "Racconta la prima idea", "Basta una frase: il resto lo chiede il produttore.", `<a class="btn btn-piccolo" href="#/nuovo">Nuovo film</a>`)}
        </ol>
      </section>` : ""}

    ${!progetti.length ? "" : visibili.length ? `<ul class="elenco-film">${visibili.map(rigaFilm).join("")}</ul>`
      : `<p class="vuoto">Nessun film corrisponde a «${esc(filtro)}».</p>`}`;

  $("#cerca")?.addEventListener("input", (e) => {
    const valore = e.target.value;
    disegnaHome(valore);
    const campo = $("#cerca");
    campo.focus();
    campo.setSelectionRange(valore.length, valore.length);
  });
  $("#importa").addEventListener("change", importa);
}

function passoGuida(fatto, titolo, testo, azioni) {
  return `<li class="${fatto ? "fatto" : ""}">${icona(fatto ? "fatto" : "cerchio")}<div><strong>${titolo}</strong>${fatto ? "" : `<p>${testo}</p>`}</div>
    ${fatto ? "" : `<div class="azioni">${azioni}</div>`}</li>`;
}

const TITOLI_LAVORO = { troupe: "La troupe sta lavorando", storyboard: "Sto facendo lo storyboard", video: "Si gira", audio: "Faccio voci e suoni", musica: "Compongo la musica", doppiaggio: "Doppio il film", montaggio: "Rimonto il film" };
let suiFilmOra = []; // i lavori in corso sui film, dall'ultima risposta

/** Sotto un film in elenco: a che punto è chi ci sta lavorando, oppure cosa gli manca. */
function statoRiga(p) {
  const l = suiFilmOra.find((x) => x.progetto === p.id), stato = statoBreve(p);
  if (l) return `<p class="stato-film">${l.ferma ? staFermandosi(l.tipo) : TITOLI_LAVORO[l.tipo] || "Lavoro in corso"}</p>${avanzamento(l.adesso)}`;
  return `<p class="stato-film ${stato.fatta ? "fatta" : ""}">${p.in_lavorazione ? "La troupe sta lavorando" : esc(stato.testo)}<span class="aiuto">${esc(quando(p.modificato))}</span></p>`;
}

/** I lavori vanno avanti mentre si guarda l'elenco; quando uno comincia o finisce si rileggono i film. */
async function aggiornaElenco(suiFilm) {
  const chi = (l) => l.map((x) => x.id).join(), cambiati = chi(suiFilm) !== chi(suiFilmOra);
  suiFilmOra = suiFilm;
  if ($("#vista-home").hidden || !progetti.length) return;
  if (cambiati) {
    try { progetti = await api("/api/progetti"); } catch { return; }
    if ($("#cerca") !== document.activeElement) return disegnaHome($("#cerca")?.value);
  }
  for (const p of progetti) metti($(`[data-stato-di="${CSS.escape(p.id)}"]`), statoRiga(p));
}

/** Un film in elenco è la striscia delle sue inquadrature. */
function rigaFilm(p) {
  const tavole = Object.fromEntries((p.immagini || []).map((n) => [Number(n.match(/\d+/)), n]));
  const caselle = Array.from({ length: Math.min(p.inquadrature, 8) }, (_, n) => tavole[n + 1]
    ? `<img src="/media/${encodeURIComponent(p.id)}/${esc(tavole[n + 1])}" alt="" loading="lazy">` : `<span class="vuota"></span>`);
  return `<li><a class="riga-film" href="#/film/${encodeURIComponent(p.id)}">
      <div class="dati">
        <h2 class="nome-film">${esc(p.titolo)}</h2>
        <p class="logline">${esc(p.logline)}</p>
        <div class="stato-riga" data-stato-di="${esc(p.id)}">${statoRiga(p)}</div>
      </div>
      <div class="striscia" aria-hidden="true">${caselle.join("")}</div>
    </a></li>`;
}

async function importa(e) {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    const { id } = await api("/api/importa", { method: "POST", body: { nome: file.name, dati: await leggiFile(file) } });
    avvisa("Progetto importato.", "info");
    vai(`#/film/${encodeURIComponent(id)}`);
  } catch (err) { avvisa(err.message); }
}

// ---------------------------------------------------------------------------
// Materiali (per un film nuovo o per uno esistente)
// ---------------------------------------------------------------------------

function tipoFile(file) {
  if (file.type.startsWith("image/") || /\.(heic|heif)$/i.test(file.name)) return "immagine";
  if (/\.(txt|md|pdf)$/i.test(file.name)) return "testo";
  return "altro";
}

async function preparaMateriali(files) {
  const pronti = [];
  for (const file of files) {
    if (file.size > MAX_MB * 1024 * 1024) { avvisa(`${file.name} è troppo grande (massimo ${MAX_MB} MB).`); continue; }
    const tipo = tipoFile(file);
    if (tipo === "altro") { avvisa(`${file.name}: posso usare immagini, .txt, .md e .pdf.`); continue; }
    pronti.push({
      nome: file.name, tipo, uso: tipo === "immagine" ? "personaggio" : "documento", nota: "",
      dati: await leggiFile(file),
      testo: /\.(txt|md)$/i.test(file.name) ? await leggiFile(file, true) : null,
      anteprima: tipo === "immagine" && file.type.startsWith("image/") ? URL.createObjectURL(file) : null,
    });
  }
  return pronti;
}

function opzioniUso(scelto) {
  return Object.entries(configurazione.usi_materiale)
    .map(([valore, nome]) => `<option value="${valore}" ${valore === scelto ? "selected" : ""}>${esc(nome)}</option>`).join("");
}

/** Elenco modificabile dei materiali scelti ma non ancora caricati. */
function elencoMateriali(lista, chi) {
  return lista.map((m, n) => `
    <div class="materiale">
      <span class="anteprima" ${m.anteprima ? `style="background-image:url('${m.anteprima}')"` : ""}>${m.anteprima ? "" : icona(ICONE_USO[m.uso])}</span>
      <span class="nome-file">${esc(m.nome)}<small>${m.tipo === "immagine" ? "Immagine" : "Documento"}</small></span>
      <select data-uso="${chi}:${n}" aria-label="A cosa serve ${esc(m.nome)}">${opzioniUso(m.uso)}</select>
      <input data-nota="${chi}:${n}" value="${esc(m.nota)}" placeholder="${m.uso === "personaggio" ? "Chi è? Es. Gennaro, il barista" : "Nota per la troupe (facoltativa)"}" aria-label="Nota su ${esc(m.nome)}">
      <button type="button" class="btn-icona" data-togli="${chi}:${n}" aria-label="Togli ${esc(m.nome)}">${icona("chiudi")}</button>
    </div>`).join("");
}

function zonaMateriali(chi, lista) {
  return `
    <div class="zona" data-zona="${chi}">
      <div class="elenco-materiali" id="elenco-${chi}">${elencoMateriali(lista, chi)}</div>
      <label class="trascina">
        <input type="file" multiple accept="image/*,.heic,.txt,.md,.pdf" data-carica="${chi}">
        ${icona("carica")}
        <span><strong>Trascina qui i file</strong> oppure clicca per sceglierli</span>
        <span class="aiuto">Immagini, .txt, .md e .pdf, fino a ${MAX_MB} MB l'uno</span>
      </label>
    </div>`;
}

const listaDi = (chi) => (chi === "nuovo" ? procedura.materiali : materialiInArrivo);

function ridisegnaElenco(chi) {
  const elenco = $(`#elenco-${chi}`);
  if (elenco) elenco.innerHTML = elencoMateriali(listaDi(chi), chi);
  const carica = $("#carica-materiali");
  if (carica) carica.hidden = !materialiInArrivo.length;
}

async function riceviFile(files, chi) {
  const pronti = await preparaMateriali([...files]);
  listaDi(chi).push(...pronti);
  ridisegnaElenco(chi);
}

document.addEventListener("change", async (e) => {
  const d = e.target.dataset;
  if (d.voce !== undefined) {
    try {
      film = { ...film, ...(await api(urlFilm("/voci"), { method: "PUT", body: { personaggio: d.voce, voce: e.target.value } })) };
      avvisa(`Voce di ${d.voce} salvata. Rifai i suoni in Inquadrature per averla nel film.`, "info");
    } catch (err) { avvisa(err.message); }
    return;
  }
  if (d.caricaFile) {
    const [tipo, numero] = d.caricaFile.split(":");
    const file = e.target.files[0];
    e.target.value = "";
    if (!file) return;
    if (file.size > 300 * 1024 * 1024) return avvisa("Il file è troppo grande (massimo 300 MB).");
    avvisa(`Carico ${file.name}…`, "info");
    try {
      const fase = film.fase;
      film = await api(urlFilm(`/carica/${tipo}/${numero}`), { method: "POST", body: { nome: file.name, dati: await leggiFile(file) } });
      film.fase = fase;
      versioneMedia = Date.now();
      disegnaFilm();
      avvisa(tipo === "musica" ? "Musica caricata." : `${{ tavola: "Tavola", clip: "Clip", voce: "Voce" }[tipo]} dell'inquadratura ${numero} caricata.`, "info");
    } catch (err) { avvisa(err.message); }
    return;
  }
  if (d.fotoDi) { const scelti = [...e.target.files]; e.target.value = ""; return aggiungiFoto(scelti, d.fotoDi); }
  if (d.carica) { riceviFile(e.target.files, d.carica); e.target.value = ""; }
  if (d.uso) {
    const [chi, n] = d.uso.split(":");
    listaDi(chi)[n].uso = e.target.value;
    ridisegnaElenco(chi);
  }
});
document.addEventListener("input", (e) => {
  if (e.target.dataset.bozza) bozze.set(e.target.dataset.bozza, e.target.value);
  if (!e.target.dataset.nota) return;
  const [chi, n] = e.target.dataset.nota.split(":");
  listaDi(chi)[n].nota = e.target.value;
});
for (const evento of ["dragenter", "dragover"]) {
  document.addEventListener(evento, (e) => {
    e.preventDefault(); // un file lasciato fuori dalla zona non deve aprirsi al posto della pagina
    e.target.closest?.("[data-zona]")?.classList.add("sopra");
  });
}
document.addEventListener("dragleave", (e) => e.target.closest?.("[data-zona]")?.classList.remove("sopra"));
document.addEventListener("drop", (e) => {
  e.preventDefault();
  const zona = e.target.closest?.("[data-zona]");
  if (!zona) return;
  zona.classList.remove("sopra");
  if (zona.dataset.zona.startsWith("foto:")) return aggiungiFoto([...e.dataTransfer.files], zona.dataset.zona.slice(5));
  riceviFile(e.dataTransfer.files, zona.dataset.zona);
});

/** Le foto di un personaggio partono subito: a chi servono si sa già. */
async function aggiungiFoto(files, personaggio) {
  if (lavoroCorrente) return avvisa("La troupe sta lavorando su questo film: riprova quando ha finito.");
  const foto = files.filter((f) => tipoFile(f) === "immagine");
  if (!foto.length) return avvisa("Qui servono immagini: JPG, PNG, WebP o HEIC.");
  const pronte = (await preparaMateriali(foto)).map((m) => ({ ...perServer(m), uso: "personaggio", personaggio }));
  if (!pronte.length) return;
  avvisa(pronte.length === 1 ? "Carico la foto…" : `Carico ${pronte.length} foto…`, "info");
  try {
    ridisegnaFilm(await api(urlFilm("/materiali"), { method: "POST", body: { materiali: pronte } }));
    avvisa(`${pronte.length === 1 ? "Foto aggiunta" : `${pronte.length} foto aggiunte`} a ${personaggio}.`, "info");
  } catch (e) { avvisa(e.message); }
}

const perServer = (m) => ({ nome: m.nome, dati: m.dati, uso: m.uso, nota: m.nota });

// ---------------------------------------------------------------------------
// Nuovo film: procedura in quattro passi
// ---------------------------------------------------------------------------

const PASSI = ["Idea", "Il film", "Materiali", "Domande"];

function azzeraProcedura() {
  Object.assign(procedura, { passo: 1, idea: "", impostazioni: scelteDiPartenza(), materiali: [], domande: null, risposte: {} });
}

function mostraProcedura() {
  mostraVista("vista-nuovo");
  disegnaProcedura();
}

function disegnaProcedura() {
  const p = procedura.passo;
  const contenuti = { 1: passoIdea, 2: passoFilm, 3: passoMateriali, 4: passoDomande };
  $("#vista-nuovo").innerHTML = `
    <div class="procedura">
      <ol class="indicatore" aria-label="Passi">
        ${PASSI.map((nome, n) => `<li class="${n + 1 < p ? "fatto" : n + 1 === p ? "ora" : ""}" ${n + 1 === p ? 'aria-current="step"' : ""}>
          ${n + 1 < p ? `<button type="button" data-passo="${n + 1}">${nome}</button>` : nome}</li>`).join("")}
      </ol>
      <form id="form-procedura" novalidate>
        ${contenuti[p]()}
        <div class="piede-procedura">
          ${p > 1 ? `<button type="button" class="btn" data-passo="${p - 1}">Indietro</button>` : `<a class="btn btn-testo" href="#/">Annulla</a>`}
          <span class="spazio"></span>
          ${p < 4 ? `<button class="btn btn-primario" type="submit">Avanti</button>`
            : `<button class="btn btn-primario" type="submit" id="si-gira" ${configurazione.cervello ? "" : "disabled"}>Ciak, si gira</button>`}
        </div>
      </form>
    </div>`;
  if (p === 1) $("#idea").focus();
  if (p === 2) segnaSuggerimenti();
  if (p === 4 && procedura.domande === null && configurazione.cervello) caricaDomande();
}

function passoIdea() {
  return `
    <h1 class="titolone">Raccontami la tua idea</h1>
    <p class="sottotitolo">Una frase o una pagina intera. La troupe parte da qui; tutto quello che non decidi tu lo decide lei.</p>
    <textarea id="idea" name="idea" aria-label="La tua idea" placeholder="Es. Un vecchio barista di Napoli apre il bar all'alba, e ogni mattina il primo cliente è un gatto che sembra capire tutto…">${esc(procedura.idea)}</textarea>`;
}

const STILI = ["Cinematografico realistico", "Spot pubblicitario patinato", "Documentario", "Animazione 3D", "Anime",
  "Noir in bianco e nero", "Vintage anni '70", "Videoclip musicale", "Horror", "Fantasy", "Fantascienza", "Stop motion"];
const TONI = ["Ironico", "Poetico", "Epico", "Drammatico", "Inquietante", "Emozionante", "Divertente", "Elegante"];

/** Pulsanti di suggerimento sotto un campo: lo stile si sostituisce, i toni si sommano. */
function suggerimenti(campo, voci) {
  return `<div class="suggerimenti" role="group" aria-label="Suggerimenti">${voci.map(traduci).map((v) =>
    `<button type="button" class="suggerimento" data-suggerisci="${campo}" data-valore="${esc(v)}">${esc(v)}</button>`).join("")}</div>`;
}

const TIPI_VIDEO = [
  ["racconto", "Racconto con personaggi", "storia, protagonisti e dialoghi"],
  ["reportage", "Reportage ritrovato", "luoghi impossibili ripresi come footage vero, senza dialoghi"],
];

function passoFilm() {
  const i = procedura.impostazioni;
  const scelta = (nome, opzioni, vuoto) => `<select name="${nome}"><option value="">${vuoto}</option>${opzioni
    .map(([v, t]) => `<option value="${esc(v)}" ${String(i[nome] ?? "") === String(v) ? "selected" : ""}>${esc(t ?? v)}</option>`).join("")}</select>`;
  const formati = [["", "Decide il produttore"], ["16:9", "16:9 orizzontale", "16/9"], ["9:16", "9:16 verticale", "9/16"],
    ["1:1", "1:1 quadrato", "1/1"], ["4:5", "4:5 post", "4/5"], ["21:9", "21:9 cinema", "21/9"]];
  return `
    <h1 class="titolone">Il film</h1>
    <p class="sottotitolo">Fissa solo quello che ti sta a cuore. Quello che lasci libero lo decide la troupe.</p>
    <div class="griglia-campi">
      <div class="campo largo"><span>Tipo di video</span>
        <div class="segmenti" role="radiogroup" aria-label="Tipo di video">
          ${TIPI_VIDEO.map(([v, t, nota]) => `<label><input type="radio" name="tipo_video" value="${v}" ${(i.tipo_video || "racconto") === v ? "checked" : ""}>
            <span>${t}<small class="aiuto">${nota}</small></span></label>`).join("")}
        </div>
      </div>
      <div class="campo largo"><span>Formato</span>
        <div class="segmenti" role="radiogroup" aria-label="Formato">
          ${formati.map(([v, t, r]) => `<label><input type="radio" name="formato" value="${v}" ${(i.formato ?? "") === v ? "checked" : ""}>
            <span>${r ? `<i class="forma" style="--r:${r}"></i>` : ""}${t}</span></label>`).join("")}
        </div>
      </div>
      <label class="campo">Durata ${scelta("durata_secondi", [["10", "10 secondi"], ["15", "15 secondi"], ["20", "20 secondi"], ["30", "30 secondi"],
        ["45", "45 secondi"], ["60", "1 minuto"], ["90", "1 minuto e mezzo"], ["120", "2 minuti"]], "Decide il produttore")}</label>
      <div class="campo largo"><label for="campo-stile">Stile visivo</label>
        <input id="campo-stile" name="stile" value="${esc(i.stile ?? "")}" placeholder="Scrivi o scegli qui sotto" autocomplete="off">
        ${suggerimenti("stile", STILI)}</div>
      <div class="campo largo"><label for="campo-tono">Tono</label>
        <input id="campo-tono" name="tono" value="${esc(i.tono ?? "")}" placeholder="Scrivi o scegli qui sotto (anche più di uno)" autocomplete="off">
        ${suggerimenti("tono", TONI)}</div>
      <details class="altre largo" ${["piattaforma", "parlato", "note"].some((k) => i[k]) || (i.lingua_dialoghi ?? LINGUE[LINGUA]) !== LINGUE[LINGUA] ? "open" : ""}><summary>Altre scelte: piattaforma, parole, lingua, note</summary>
      <div class="griglia-campi">
      <label class="campo">Piattaforma ${scelta("piattaforma", [["Instagram / TikTok"], ["YouTube"], ["Spot pubblicitario"], ["Sito web"],
        ["Presentazione"], ["Festival / cortometraggio"]], "Decide il produttore")}</label>
      <label class="campo">Parole ${scelta("parlato", [["Dialoghi"], ["Voce narrante"], ["Dialoghi e voce narrante"],
        ["Nessuna parola, solo immagini"]], "Decide lo sceneggiatore")}</label>
      <label class="campo">Lingua dei dialoghi ${scelta("lingua_dialoghi", [["italiano", "Italiano"], ["inglese", "Inglese"], ["spagnolo", "Spagnolo"],
        ["francese", "Francese"], ["tedesco", "Tedesco"], ["portoghese", "Portoghese"], ["giapponese", "Giapponese"]], "Decide il produttore")}</label>
      <label class="campo largo">Note per la troupe
        <textarea name="note" rows="3" placeholder="Riferimenti, cose da evitare, obblighi (es. logo nell'ultima inquadratura)">${esc(i.note ?? "")}</textarea></label>
      </div></details>
    </div>
`;
}

/** Evidenzia i suggerimenti già presenti nei campi. */
function segnaSuggerimenti() {
  for (const b of document.querySelectorAll("[data-suggerisci]")) {
    const valori = $(`#campo-${b.dataset.suggerisci}`).value.split(",").map((v) => v.trim().toLowerCase());
    b.setAttribute("aria-pressed", valori.includes(b.dataset.valore.toLowerCase()));
  }
}
document.addEventListener("input", (e) => { if (["campo-stile", "campo-tono"].includes(e.target.id)) segnaSuggerimenti(); });

function passoMateriali() {
  return `
    <h1 class="titolone">Materiali</h1>
    <p class="sottotitolo">Foto dei personaggi e dei luoghi, una moodboard, il prodotto o il logo, una sceneggiatura o un brief. Per ogni file scegli a cosa serve: il casting copia i volti, lo scenografo i luoghi, il direttore della fotografia lo stile. Facoltativo.</p>
    ${zonaMateriali("nuovo", procedura.materiali)}`;
}

function passoDomande() {
  if (!configurazione.cervello) {
    return `<h1 class="titolone">Il produttore</h1>
      <p class="nota-riquadro">Per far lavorare la troupe serve un modello che scriva. <a href="#/modelli/scrittura">Sceglilo in Modelli</a>: quello che hai scritto finora resta qui.</p>`;
  }
  const d = procedura.domande;
  return `
    <h1 class="titolone">Il produttore chiede</h1>
    <p class="sottotitolo">Rispondi a quello che vuoi. Dove lasci vuoto decide lui.</p>
    <div id="domande">${d === null ? `<div class="scheletro"></div><div class="scheletro"></div><div class="scheletro"></div>`
      : d.length ? d.map((testo, n) => `
        <label class="domanda"><p>${esc(testo)}</p>
          <input data-risposta="${n}" value="${esc(procedura.risposte[n] ?? "")}" placeholder="La tua risposta"></label>`).join("")
      : `<p class="nota-riquadro">Il produttore ha tutto quello che gli serve. Si può girare.</p>`}</div>`;
}

async function caricaDomande() {
  try {
    const { domande } = await api("/api/domande", {
      method: "POST",
      body: { idea: procedura.idea, impostazioni: impostazioniFilm(),
        materiali: procedura.materiali.map((m) => ({ nome: m.nome, uso: m.uso, nota: m.nota, testo: m.testo })) },
    });
    procedura.domande = domande;
  } catch (e) {
    procedura.domande = [];
    avvisa(e.message);
  }
  if (procedura.passo === 4 && !$("#vista-nuovo").hidden) disegnaProcedura();
}

function impostazioniFilm() {
  const valori = Object.fromEntries(Object.entries(procedura.impostazioni).filter(([, v]) => String(v ?? "").trim()));
  if (valori.durata_secondi) valori.durata_secondi = Number(valori.durata_secondi);
  return valori;
}

/** Salva quello che c'è sullo schermo prima di cambiare passo. */
function raccogliPasso() {
  const form = $("#form-procedura");
  if (!form) return;
  if (procedura.passo === 1) procedura.idea = $("#idea").value.trim();
  if (procedura.passo === 2) {
    const prima = JSON.stringify(impostazioniFilm());
    Object.assign(procedura.impostazioni, Object.fromEntries(new FormData(form)));
    if (JSON.stringify(impostazioniFilm()) !== prima) procedura.domande = null; // nuove scelte, nuove domande
  }
  if (procedura.passo === 3) procedura.domande = null;
  form.querySelectorAll("[data-risposta]").forEach((campo) => (procedura.risposte[campo.dataset.risposta] = campo.value));
}

document.addEventListener("submit", async (e) => {
  if (e.target.id !== "form-procedura") return;
  e.preventDefault();
  raccogliPasso();
  if (procedura.passo === 1 && !procedura.idea) {
    avvisa("Scrivi prima la tua idea.");
    return $("#idea").focus();
  }
  if (procedura.passo < 4) {
    procedura.passo += 1;
    disegnaProcedura();
    window.scrollTo({ top: 0 });
    return;
  }
  await conAttesa($("#si-gira"), async () => {
    const risposte = (procedura.domande || []).map((d, n) => [d, procedura.risposte[n]?.trim() || "Decidi tu."]);
    const lavoro = await api("/api/progetti", {
      method: "POST",
      body: { idea: procedura.idea, risposte, impostazioni: impostazioniFilm(), materiali: procedura.materiali.map(perServer) },
    });
    azzeraProcedura();
    vai(`#/lavoro/${lavoro.id}`);
  });
});

// ---------------------------------------------------------------------------
// La troupe al lavoro su un film nuovo
// ---------------------------------------------------------------------------

function disegnaRuoli(agente, finito, a) {
  return configurazione.agenti.map((ruolo, n) => {
    const stato = finito || n < agente ? "fatto" : n === agente ? "ora" : "", p = a?.pezzi.find((x) => x.nome === ruolo.nome);
    const tempo = p?.stato === "fatto" ? durata(p.secondi) : p?.previsti ? `circa ${durata(p.previsti)}` : "";
    return `<li class="ruolo ${stato}"><span class="n">${stato === "fatto" ? icona("fatto", "piccola") : ""}</span>
      <span class="nome">${esc(ruolo.nome)}</span><span class="tempo">${tempo}</span><span class="fase">${stato === "fatto" ? "Fatto" : stato === "ora" ? "In lavorazione" : "In attesa"}</span></li>`;
  }).join("");
}

function mostraLavoroNuovo(id) {
  mostraVista("vista-lavoro");
  $("#vista-lavoro").innerHTML = `
    <h1 class="titolone">La troupe è al lavoro</h1>
    <p class="sottotitolo">Ogni ruolo legge il lavoro di chi lo precede. Ci vuole qualche minuto: puoi restare qui o tornare ai tuoi film.</p>
    <div id="ferma-nuovo"></div>
    <div id="manca-nuovo"></div>
    <ol class="ruoli" id="ruoli">${disegnaRuoli(0, false)}</ol>
    <div class="errore" id="errore-lavoro" hidden></div>`;
  aggiornaLavori();
  segui(id, (stato) => {
    metti($("#ferma-nuovo"), stato.stato === "in_corso" ? bottoneFerma(stato, "nuovo") : "");
    metti($("#ruoli"), disegnaRuoli(stato.agente ?? 0, stato.stato === "finito", stato.adesso));
    metti($("#manca-nuovo"), stato.stato === "in_corso" ? avanzamento(stato.adesso) : "");
  }, (stato) => {
    caricaConsumi();
    if (stato.stato === "finito") {
      avvisa("La troupe ha finito: ecco il tuo film.", "info");
      return vai(`#/film/${encodeURIComponent(stato.progetto)}/copione`);
    }
    aggiornaLavori();
    if (stato.stato === "fermato") avvisa(stato.progetto ? "Fermato: quello che è già scritto resta, puoi riprendere quando vuoi." : "Fermato prima di cominciare: non è stato creato nessun film.", "info");
    if (stato.progetto) return vai(`#/film/${encodeURIComponent(stato.progetto)}`);
    if (stato.stato === "fermato") return vai("#/");
    $("#errore-lavoro").textContent = `Qualcosa è andato storto: ${stato.errore}`;
    $("#errore-lavoro").hidden = false;
  });
}


/** Segue un lavoro in background finché finisce. */
function segui(id, aggiorna, fine) {
  clearInterval(sondaggio);
  lavoroCorrente = id;
  const passo = async () => {
    let stato;
    try {
      stato = await api(`/api/lavori/${id}`);
    } catch {
      clearInterval(sondaggio);
      lavoroCorrente = null;
      return;
    }
    if (lavoroCorrente !== id) return;
    aggiorna(stato);
    if (stato.stato === "in_corso") return;
    clearInterval(sondaggio);
    lavoroCorrente = null;
    fine(stato);
  };
  passo();
  sondaggio = setInterval(passo, 1200);
}

// ---------------------------------------------------------------------------
// Film: ufficio di produzione
// ---------------------------------------------------------------------------

const maiuscola = (t) => t[0].toUpperCase() + t.slice(1);
const minuscola = (t) => t[0].toLowerCase() + t.slice(1);
let versioneMedia = Date.now(); // cambia solo quando i file possono essere cambiati: così i video non si ricaricano a ogni ridisegno
const media = (nome) => `/media/${encodeURIComponent(film.id)}/${nome}?v=${versioneMedia}`;
const urlFilm = (dopo = "") => `/api/progetti/${encodeURIComponent(film.id)}${dopo}`;
const rottaFilm = (fase) => `#/film/${encodeURIComponent(film.id)}/${fase}`;
const esportazione = (tipo) => urlFilm(`/esporta/${tipo}`);

let aperta = null; // l'inquadratura scelta sul banco
let dettagliAperti = false; // il prompt e le note di regia di quella inquadratura
let scena = null;  // cosa c'è sullo schermo: "tavola", "clip" o il nome di un montato. Vuoto: decide Troupe

async function mostraFilm(id, fase) {
  mostraVista("vista-film");
  if (film?.id !== id) {
    materialiInArrivo = [];
    materialiDaApplicare = false;
    aperta = null;
    scena = null;
    dettagliAperti = false;
    nuovo = null;
    bozze.clear();
  }
  try {
    film = await api(`/api/progetti/${encodeURIComponent(id)}`);
  } catch (e) {
    avvisa(e.message);
    return vai("#/");
  }
  versioneMedia = Date.now();
  // gli indirizzi di prima portano al posto giusto
  const oggi = { scrittura: "copione", mondo: "cast", preproduzione: "film", inquadrature: "film", riprese: "film", montaggio: "film" };
  const scelta = fase || (film.da_completare != null ? "copione" : "film");
  film.fase = oggi[scelta] || (PARTI[scelta] ? scelta : "film");
  if (film.lavoro && lavoroVisto?.id !== film.lavoro) lavoroVisto = await api(`/api/lavori/${film.lavoro}`).catch(() => null);
  disegnaFilm();
  if (film.lavoro && lavoroCorrente !== film.lavoro) seguiInFilm(film.lavoro);
}

// ogni parte del film e la scheda in cui sta
const PARTI = { film: ["film"], copione: ["copione", "Testo"], cast: ["copione", "Cast"], look: ["copione", "Look"], materiali: ["materiali", "Foto e documenti"], musica: ["materiali", "Musica"], note: ["materiali", "Note"], esporta: ["esporta"] };
const FORMATI = { "16:9": "orizzontale 16:9", "9:16": "verticale 9:16", "1:1": "quadrato", "4:5": "verticale 4:5", "21:9": "cinema 21:9" };

// sei matite colorate: un'inquadratura ha lo stesso colore nel copione, nella tabella e nel montaggio
const matita = (numero) => `--matita:var(--matita-${(numero - 1) % 6 + 1})`;

function disegnaFilm() {
  const s = statoFilm(film);
  const cambiata = Boolean(fattePrima);
  fattePrima = null;
  const br = film.bibbia.brief || {};
  const secondi = durataFilm() || br.durata_secondi;
  const quanti = (n, uno, tanti) => `${n || "nessun"} ${n === 1 ? uno : tanti}`;
  const schede = [["film", "Film", s.totale ? quanti(s.totale, "inquadratura", "inquadrature") : "da scrivere"],
    ["copione", "Copione", film.bibbia.sceneggiatura ? quanti(film.bibbia.sceneggiatura.scene.length, "scena", "scene") : "da scrivere"],
    ["materiali", "Materiali", film.materiali.length ? quanti(film.materiali.length, "file", "file") : "nessuno"],
    ["esporta", "Esporta", !montato() ? "da montare" : s.montato ? "film pronto" : "da rimontare"]];
  testi.clear();
  $("#vista-film").innerHTML = `
    <div class="sopra-film"><a class="indietro" href="#/">${icona("indietro", "piccola")} Tutti i film</a>
      <details class="menu gestisci"><summary class="btn btn-testo btn-piccolo">Gestisci</summary>
        <div class="tendina">
          <button data-azione="rinomina">${icona("scrittura", "piccola")} Rinomina</button>
          <button data-azione="duplica">${icona("copia", "piccola")} Duplica</button>
          <button data-azione="stampa">${icona("stampa", "piccola")} Stampa il copione</button>
          <button class="pericolo" data-azione="elimina">${icona("cestino", "piccola")} Elimina</button>
        </div></details></div>
    <header class="testa-film">
      <div class="titolo-film">
        <h1 class="nome-film">${esc(br.titolo || "Senza titolo")}</h1>
        <p class="aiuto">${[secondi && `${secondi} secondi`, FORMATI[br.formato] || br.formato, br.piattaforma?.replace(/\.$/, "")].filter(Boolean).map(esc).join(", ")}</p>
      </div>
      <div id="prossimo">${bandaProssimo(s).replace('class="prossimo', `class="prossimo${cambiata ? " cambiata" : ""}`)}</div>
    </header>
    <div class="barra-schede">
      <nav class="schede piene" id="parti" data-scorre="film" aria-label="Parti del film">
        ${schede.map(([id, nome, ora]) => `<a class="scheda" href="${rottaFilm(id)}" ${PARTI[film.fase][0] === id ? 'aria-current="page"' : ""}><span ${id === "film" ? `data-voce="Il film (scheda)"` : ""}>${nome}</span><small>${ora}</small></a>`).join("")}
      </nav>
    </div>
    ${film.da_completare == null ? barraRitocchi() : ""}
    <div id="fase">${contenutoFase()}</div>`;
  scorri($("#parti"));
  if (film.lavoro && lavoroVisto?.id === film.lavoro && lavoroVisto.stato === "in_corso") disegnaLavoroFilm(lavoroVisto);
  if (lavoroCorrente) blocca();
}

document.addEventListener("click", (e) => {
  const aperto = $(".menu[open]");
  if (aperto && (!aperto.contains(e.target) || e.target.closest(".tendina button:not([data-ferma]), .lavori a"))) aperto.open = false;
});
document.addEventListener("keydown", (e) => {
  const bozza = e.target.dataset?.bozza;
  if (bozza && e.key === "Escape") return lasciaTesto(bozza);
  if (bozza && e.key === "Enter" && !e.isComposing && (e.metaKey || e.ctrlKey || e.target.tagName === "INPUT")) { e.preventDefault(); return salvaTesto(bozza); }
  const aperto = $(".menu[open]");
  if (e.key === "Escape" && aperto) { aperto.open = false; $("summary", aperto).focus(); }
});

function bandaProssimo(s) {
  const b = (testo, azioni, classe = "") => `<section class="prossimo ${classe}" aria-live="polite"><p class="testo">${testo}</p>${azioni ? `<div class="azioni">${azioni}</div>` : ""}</section>`;
  const vaiAScegliere = (mestiere, testo) => `<a class="btn btn-primario" href="#/modelli/${mestiere}">${testo}</a>`;

  if (!s.completo) {
    const chi = configurazione.agenti[film.da_completare + 1]?.nome;
    if (!configurazione.cervello) return b(`<strong>La troupe si è fermata a metà.</strong> Manca il modello che scrive.`, vaiAScegliere("scrittura", "Scegli chi scrive"));
    return b(`<strong>La troupe si è fermata prima di finire.</strong> Tocca a ${esc(chi)}. Succede se un agente va in errore o manca una chiave.`,
      `<button class="btn btn-primario" data-azione="riprendi">Fai ripartire la troupe</button>`);
  }
  const vaiInquadrature = film.fase !== "film" ? `<a class="btn btn-testo" href="${rottaFilm("film")}">Vedi le inquadrature</a>` : "";
  if (configurazione.motore_manuale && s.clip < s.totale) {
    return b(`<strong>Mancano ${s.totale - s.clip} clip.</strong> Copia il prompt di ogni inquadratura, generala dove vuoi e carica qui il file.`, vaiInquadrature);
  }
  if (s.tavole < s.totale && s.clip < s.totale) {
    if (!configurazione.immagini_collegate || !tavolePronte()) return b(`<strong>Il copione è pronto.</strong> Ora servono le tavole, e un modello che le disegni.`,
      vaiAScegliere("immagini", "Scegli chi disegna"));
    const mancanti = s.totale - s.tavole;
    return b(`<strong>${mancanti} ${mancanti === 1 ? "tavola" : "tavole"} da ${s.tavoleVecchie ? "rifare" : "fare"}.</strong> ${s.tavoleVecchie ? "I prompt sono cambiati dopo che le hai fatte." : "Costano molto meno delle clip e mostrano subito il look."}`,
      `${vaiInquadrature}<button class="btn btn-primario" data-azione="storyboard-mancanti">${s.tavoleVecchie ? "Rifai" : "Fai"} le tavole</button>`);
  }
  if (s.clip < s.totale) {
    if (!pronto()) return b(`<strong>Le tavole sono pronte.</strong> Ora servono le clip, e un modello che le giri.`, vaiAScegliere("video", "Scegli chi gira"));
    const mancanti = s.totale - s.clip;
    return b(`<strong>${mancanti} clip da ${s.clipVecchie ? "rigirare" : "girare"}</strong>${stimaCrediti(numeriSenza("clip"))}. Prima di partire vedi il costo.`,
      `${vaiInquadrature}<button class="btn btn-rec" data-azione="gira">${s.clipVecchie ? "Rigira le clip" : mancanti === s.totale ? "Gira il film" : "Gira le clip mancanti"}</button>`);
  }
  if (!s.montato) {
    return b(`<strong>Le clip sono girate.</strong> ${configurazione.ffmpeg ? "Rigira una clip per rimontare il film." : "Installa ffmpeg (brew install ffmpeg) per montarle in un unico film, oppure scaricale."}`,
      `<a class="btn btn-primario" href="${esportazione("media")}" download>${icona("scarica")} Scarica le clip</a>`);
  }
  return b(`<strong>Il film è pronto.</strong>`, `${film.fase !== "film" ? `<a class="btn btn-testo" href="${rottaFilm("film")}">Guardalo</a>` : ""}
    ${film.fase !== "esporta" ? `<a class="btn btn-primario" href="${rottaFilm("esporta")}">Esporta</a>` : ""}`, "calmo");
}

/** Numeri delle inquadrature che non hanno ancora una clip (o una tavola). */
// senza tavola o clip, oppure con una fatta col prompt vecchio
const numeriSenza = (cosa) => film.bibbia.prompt.inquadrature
  .filter((i) => {
    const nome = `${cosa === "clip" ? "clip" : "storyboard"}_${String(i.numero).padStart(2, "0")}.${cosa === "clip" ? "mp4" : "jpg"}`;
    return !film.file.includes(nome) || film.superati?.includes(nome);
  })
  .map((i) => i.numero);

function stimaCrediti(numeri) {
  const cps = film.budget.crediti_per_secondo;
  if (!cps) return "";
  const secondi = film.bibbia.prompt.inquadrature.filter((i) => numeri.includes(i.numero)).reduce((t, i) => t + Number(i.durata_secondi), 0);
  return `, circa ${Math.round(secondi * cps)} crediti`;
}

function contenutoFase() {
  if (film.da_completare != null && PARTI[film.fase][0] !== "materiali") {
    return `<p class="vuoto">Questa parte si riempie quando la troupe ha finito di scrivere.</p>`;
  }
  const schede = { film: schedaFilm, copione: schedaCopione, cast: schedaCast, look: schedaLook, materiali: faseMateriali, musica: faseMusica, note: faseNote, esporta: schedaEsporta };
  return schede[film.fase]();
}

/** In cima a ogni parte: le parti sorelle, a cosa serve quella aperta, cosa ci si può fare. */
function testaFase(spiegazione, azioni = "") {
  const sorelle = Object.entries(PARTI).filter(([, [scheda]]) => scheda === PARTI[film.fase][0]);
  return `<div class="testa-fase"><div><nav class="segmenti" aria-label="Cosa guardare">${sorelle.map(([id, [, nome]]) => `<a href="${rottaFilm(id)}" ${id === film.fase ? 'aria-current="page"' : ""}><span>${nome}</span></a>`).join("")}</nav>
    <p class="sottotitolo">${spiegazione}</p></div>
    ${azioni ? `<div class="azioni">${azioni}</div>` : ""}</div>`;
}
const chiediBottone = `<button class="btn" data-azione="modifica">Chiedi una modifica</button>`;

// --- Testi che si cambiano sul posto ---------------------------------------------

const testi = new Map();   // dove -> com'è scritto adesso e come si presenta: per aprirlo e richiuderlo senza ridisegnare la pagina
const bozze = new Map();   // dove -> quello che si sta scrivendo: sopravvive se la pagina si ridisegna
let nuovo = null;          // cosa si sta aggiungendo: {cosa, scena, personaggio}

/** Un testo del film. `nome` completa «Cambia …»; `mostra` lo veste senza toccare quello che si salva; `scelte` lo fa scegliere da un elenco. */
function testo(dove, valore, nome, { mostra = (v) => v, scelte = null, corto = false, tipo = "" } = {}) {
  testi.set(dove, { valore: String(valore ?? ""), nome, mostra, scelte, corto, tipo });
  return `<span class="vivo" data-testo="${esc(dove)}">${dentroTesto(dove)}</span>`;
}

function dentroTesto(dove) {
  const t = testi.get(dove);
  if (!bozze.has(dove)) {
    return t.valore ? `<span class="toccabile" data-tocca="${esc(dove)}">${esc(t.mostra(t.valore))}</span><button class="matitina" data-tocca="${esc(dove)}" aria-label="Cambia ${esc(t.nome)}" title="Cambia ${esc(t.nome)}">${icona("scrittura", "piccola")}</button>`
      : `<button class="btn btn-testo btn-piccolo scrivi" data-tocca="${esc(dove)}">Scrivi ${esc(t.nome)}</button>`;
  }
  const bozza = bozze.get(dove), attributi = `data-bozza="${esc(dove)}" aria-label="${esc(maiuscola(t.nome))}"`;
  const campo = t.scelte ? `<select ${attributi}>${t.scelte.map((s) => `<option value="${esc(s)}" ${s === bozza ? "selected" : ""}>${esc(s)}</option>`).join("")}</select>`
    : t.corto ? `<input ${attributi} value="${esc(bozza)}" ${t.tipo === "numero" ? 'type="number" min="1" max="60"' : ""}>`
      : `<textarea ${attributi} rows="${Math.min(14, Math.max(2, Math.ceil(bozza.length / 62)))}">${esc(bozza)}</textarea>`;
  return `<span class="ritocco">${campo}<span class="azioni-inq"><button class="btn btn-primario btn-piccolo" data-salva-testo="${esc(dove)}">Salva</button><button class="btn btn-testo btn-piccolo" data-lascia-testo="${esc(dove)}">Lascia com'era</button></span></span>`;
}

const boxTesto = (dove) => $(`[data-testo="${CSS.escape(dove)}"]`);
function toccaTesto(dove) {
  if (lavoroCorrente) return avvisa("La troupe sta lavorando su questo film: riprova quando ha finito.");
  if (!bozze.has(dove)) bozze.set(dove, testi.get(dove).valore);
  const box = boxTesto(dove);
  box.innerHTML = dentroTesto(dove);
  const campo = $("[data-bozza]", box);
  campo.focus();
  if (campo.setSelectionRange && campo.type !== "number") campo.setSelectionRange(campo.value.length, campo.value.length);
}
function lasciaTesto(dove) {
  bozze.delete(dove);
  const box = boxTesto(dove);
  box.innerHTML = dentroTesto(dove);
  $("button", box)?.focus({ preventScroll: true });
}

/** Il film arrivato dal server prende il posto di quello sulla pagina, che resta dov'era. */
function ridisegnaFilm(arrivato) {
  const y = scrollY;
  film = { ...arrivato, fase: film.fase };
  disegnaFilm();
  window.scrollTo(0, y);
  if (film.lavoro && lavoroCorrente !== film.lavoro) seguiInFilm(film.lavoro); // sono cambiate le clip: il film si rimonta
}

async function salvaTesto(dove) {
  const campo = $("[data-bozza]", boxTesto(dove)), valore = campo.value.trim(), t = testi.get(dove);
  if (valore === t.valore.trim()) return lasciaTesto(dove);
  await conAttesa($("[data-salva-testo]", boxTesto(dove)), async () => {
    const arrivato = dove.startsWith("materiale:")
      ? await api(urlFilm(`/materiali/${encodeURIComponent(dove.slice(10))}`), { method: "PATCH", body: { nota: valore } })
      : await api(urlFilm("/testi"), { method: "PUT", body: { ritocchi: [{ dove, valore, prima: t.valore }] } });
    bozze.delete(dove);
    ridisegnaFilm(arrivato);
    $("button", boxTesto(dove) || document.createElement("i"))?.focus({ preventScroll: true });
  });
}

/** Aggiungere e togliere spostano i testi nell'elenco: prima si chiude quello che si sta scrivendo. */
function bozzeChiuse() {
  for (const [dove, bozza] of bozze) if (bozza.trim() === testi.get(dove)?.valore.trim()) bozze.delete(dove);
  if (!bozze.size) return true;
  avvisa("Hai un testo ancora aperto: salvalo o lascialo com'era, poi riprova.");
  boxTesto([...bozze.keys()][0])?.scrollIntoView({ block: "center" });
  return false;
}

const chiParla = () => [...film.bibbia.sceneggiatura.personaggi.map((p) => p.nome), "Voce narrante"];
const MODULI = {
  battuta: { conferma: "Aggiungi la battuta", campi: () => `<label class="campo">Chi parla<select name="personaggio">${chiParla().map((n) => `<option>${esc(n)}</option>`).join("")}</select></label>
    <label class="campo">Battuta<textarea name="battuta" rows="2" required></textarea></label><label class="campo">Tono, se serve<input name="tono"></label>` },
  scena: { conferma: "Aggiungi la scena", campi: () => `<label class="campo">Luogo<input name="luogo" required></label><label class="campo">Momento<input name="momento" placeholder="Per esempio: notte"></label>
    <label class="campo">Cosa succede<textarea name="cosa_succede" rows="3" required></textarea></label>` },
  inquadratura: { conferma: "Aggiungi l'inquadratura", campi: () => `<label class="campo">Cosa si vede<textarea name="azione" rows="3" required></textarea></label>` },
  personaggio: { conferma: "Aggiungi il personaggio", campi: () => `<label class="campo">Nome<input name="nome" maxlength="60" required></label>` },
  costume: { conferma: "Aggiungi il costume", campi: () => `<label class="campo">Com'è vestito, in inglese<textarea name="costume_en" rows="3" required></textarea></label>` },
};
const stesso = (a, b) => a && a.cosa === b.cosa && a.scena === b.scena && a.personaggio === b.personaggio;
/** Il posto dove compare il modulo per aggiungere qualcosa, se è quello aperto. */
const posto = (cosa, altro = {}) => stesso(nuovo, { cosa, ...altro }) ? `<form class="modulo-nuovo" id="modulo-nuovo">${MODULI[cosa].campi()}
  <div class="azioni-inq"><button class="btn btn-primario btn-piccolo">${MODULI[cosa].conferma}</button><button type="button" class="btn btn-testo btn-piccolo" data-lascia-nuovo>Annulla</button></div></form>` : "";
const apriNuovo = (cosa, altro = "") => `data-nuovo="${cosa}" ${altro}`;

function mostraNuovo(d) {
  if (!bozzeChiuse()) return;
  nuovo = { cosa: d.nuovo, ...(d.inScena ? { scena: Number(d.inScena) } : {}), ...(d.di ? { personaggio: d.di } : {}) };
  ridisegnaFilm(film);
  $("#modulo-nuovo :is(input, textarea, select)")?.focus();
  $("#modulo-nuovo")?.scrollIntoView({ block: "nearest" });
}

async function aggiungiNuovo(modulo) {
  const { cosa, ...dove } = nuovo, erano = film.bibbia.regia.inquadrature.map((i) => i.numero);
  await conAttesa($("button", modulo), async () => {
    const arrivato = await api(urlFilm("/parti"), { method: "POST", body: { cosa, dati: { ...dove, ...Object.fromEntries(new FormData(modulo)) } } });
    nuovo = null;
    if (cosa === "inquadratura") { aperta = arrivato.bibbia.regia.inquadrature.find((i) => !erano.includes(i.numero)).numero; dettagliAperti = true; scena = null; versioneMedia = Date.now(); }
    ridisegnaFilm(arrivato);
  });
}

const DOMANDE_TOGLI = {
  battuta: () => ["Togliere questa battuta?", "Sparisce dal copione e dall'inquadratura che la dice."],
  scena: (n) => { const sue = film.bibbia.regia.inquadrature.filter((i) => i.scena === n).length; return [`Togliere la scena ${n}?`, sue ? `Con lei ${sue === 1 ? "esce dal film anche la sua inquadratura" : `escono dal film anche le sue ${sue} inquadrature`}.` : "Le altre scene si rinumerano."]; },
  personaggio: (nome) => [`Togliere ${nome} dal cast?`, "Spariscono la scheda, i costumi e la voce. Le sue foto restano nei Materiali."],
  costume: () => ["Togliere questo costume?", "I prompt lo descrivono finché non li aggiorni."],
  inquadratura: (n) => [`Togliere l'inquadratura ${n}?`, "Tavola e clip escono dal film. Se annulli tornano anche loro."],
};
async function togliParte(cosa, quale) {
  if (!bozzeChiuse()) return;
  const [titolo, testo] = DOMANDE_TOGLI[cosa](quale);
  if (!await chiedi({ titolo, testo: `${testo} Puoi annullare subito dopo.`, conferma: "Togli", pericolo: true })) return;
  try {
    const arrivato = await api(urlFilm("/parti/togli"), { method: "POST", body: { cosa, quale } });
    versioneMedia = Date.now();
    ridisegnaFilm(arrivato);
  } catch (e) { avvisa(e.message); }
}

/** Dopo un ritocco: cosa resta indietro, chi può riportarlo nel film e come tornare a prima. */
function barraRitocchi() {
  const indietro = film.bibbia.da_riportare || [], m = film.bibbia.ultima_modifica;
  const fresca = m?.a_mano && Date.now() / 1000 - m.quando < 3600;
  if (!indietro.length && !fresca) return "";
  const cose = indietro.map((r) => minuscola(r.cosa)), elenco = cose.length > 4 ? `${cose.slice(0, 3).join(", ")} e altre ${cose.length - 3} cose` : cose.join(", ");
  return `<section class="ritocchi" aria-live="polite">
    <p>${indietro.length ? `<strong>Da riportare nelle inquadrature:</strong> ${esc(elenco)}.` : `<strong>Salvato:</strong> ${esc(minuscola(m.richiesta))}.`}</p>
    <div class="azioni-inq">${fresca ? `<button class="btn btn-testo btn-piccolo" data-azione="annulla-modifica">Annulla l'ultimo ritocco</button>` : ""}
      ${!indietro.length ? "" : configurazione.cervello ? `<button class="btn btn-piccolo" data-azione="riporta">Riporta nel film</button>` : `<a class="btn btn-piccolo" href="#/modelli/scrittura">Scegli chi scrive per riportarli</a>`}</div>
  </section>`;
}
async function riporta() {
  if (!bozzeChiuse()) return;
  if (await chiedi({ titolo: "Riportare i tuoi ritocchi nel film?", conferma: "Riporta",
    testo: "La troupe aggiorna regia e prompt dove serve, usando il modello di scrittura. Tavole e clip non si rifanno da sole: quelle col prompt cambiato restano segnate." })) avvia("/riporta");
}
window.addEventListener("beforeunload", (e) => { if ([...bozze].some(([dove, b]) => b.trim() !== testi.get(dove)?.valore.trim())) e.preventDefault(); });

// --- Copione -------------------------------------------------------------------

function schedaCopione() {
  return `
    ${testaFase("Premi un testo per cambiarlo. Le righe colorate sono le inquadrature e la parte di scena che coprono.", chiediBottone)}
    <div class="con-lato">${vistaCopione()}<div>${riquadroModifica()}</div></div>`;
}

/** Cosa ha fatto l'ultima modifica della troupe, con il bottone per annullarla. */
function riquadroModifica() {
  const m = film.bibbia.ultima_modifica;
  if (!m || m.a_mano) return "";
  const ora = new Date(m.quando * 1000).toLocaleString(LOCALE, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  const cosa = m.copione_cambiato
    ? `Nel copione ${m.scene.length + m.battute.length === 1 ? "è evidenziata la parte cambiata" : m.scene.length + m.battute.length ? "sono evidenziate le parti cambiate" : "non ci sono righe nuove"}${m.battute_tolte ? ` (${m.battute_tolte === 1 ? "tolta una battuta" : `tolte ${m.battute_tolte} battute`})` : ""}.`
    : m.cambiati.length ? "Il copione è rimasto uguale: la modifica ha toccato solo il lavoro che viene dopo." : "Nessuno ha cambiato niente: prova a dirlo in un altro modo o scegli tu l'agente.";
  return `<section class="ultima-modifica ${m.copione_cambiato ? "" : "invariata"}" aria-live="polite">
    <div>
      <p><strong>Ultima modifica</strong>, ${esc(ora)}, fatta da ${esc(m.affidata_a)}</p>
      <p class="richiesta">«${esc(m.richiesta)}»</p>
      <p class="aiuto">${esc(cosa)}${m.cambiati.length ? ` Hanno cambiato qualcosa: ${esc(m.cambiati.join(", "))}.` : ""}</p>
    </div>
    <button class="btn btn-piccolo" data-azione="annulla-modifica">Annulla la modifica</button>
  </section>`;
}

function vistaCopione() {
  const b = film.bibbia;
  const m = b.ultima_modifica || { scene: [], battute: [] };
  const battute = b.dialoghi?.battute || [];
  // le righe della segretaria di edizione: ogni inquadratura scende lungo la scena che copre
  const riga = (i) => {
    const { tavola, stato } = catena(i.numero);
    const parola = { fatta: "clip pronta", vecchia: "clip da rigirare", manca: "clip da girare" }[stato.clip];
    return `<a class="riga-copione ${stato.clip}" style="${matita(i.numero)}" href="${rottaFilm("film")}" data-vai-inq="${i.numero}" aria-label="Inquadratura ${i.numero}, ${parola}" title="Inquadratura ${i.numero}, ${parola}">
      <b>${i.numero}</b>${tavola ? `<img src="${media(tavola)}" alt="" loading="lazy">` : ""}<i></i></a>`;
  };
  return `<article class="copione">
    <header><p class="titolo-copione">${testo("brief.titolo", b.brief.titolo, "il titolo", { corto: true })}</p>
    <p class="sotto-copione">${testo("brief.logline", b.brief.logline, "la frase che riassume il film")}</p></header>
    ${b.sceneggiatura.scene.map((s, k) => `<section class="scena">
      <div class="testo-scena">
      <p class="intestazione">${s.numero}. ${testo(`sceneggiatura.scene.${k}.luogo`, s.luogo, "il luogo", { corto: true })}, ${testo(`sceneggiatura.scene.${k}.momento`, s.momento, "il momento", { corto: true })}</p>
      <p class="azione ${m.scene.includes(s.numero) ? "rev" : ""}">${testo(`sceneggiatura.scene.${k}.cosa_succede`, s.cosa_succede, "cosa succede")}</p>
      ${battute.map((d, n) => [d, n]).filter(([d]) => d.scena === s.numero).map(([d, n]) => `
        <div class="battuta ${m.battute.includes(n) ? "rev" : ""}">
          <p class="personaggio">${testo(`dialoghi.battute.${n}.personaggio`, d.personaggio, "chi parla", { scelte: chiParla() })}
            <button class="matitina via" data-togli-parte="battuta" data-quale="${n}" aria-label="Togli la battuta di ${esc(d.personaggio)}" title="Togli la battuta">${icona("cestino", "piccola")}</button></p>
          ${d.tono ? `<p class="tono">${testo(`dialoghi.battute.${n}.tono`, d.tono, "il tono", { mostra: (v) => `(${v})`, corto: true })}</p>` : ""}
          <p>${testo(`dialoghi.battute.${n}.battuta`, d.battuta, "la battuta")}</p>
        </div>`).join("")}
      ${posto("battuta", { scena: s.numero })}${posto("inquadratura", { scena: s.numero })}
      <details class="menu cambia-scena"><summary class="btn btn-testo btn-piccolo">Aggiungi o togli</summary><div class="tendina">
        <button ${apriNuovo("battuta", `data-in-scena="${s.numero}"`)}>${icona("piu", "piccola")} Una battuta</button>
        <button ${apriNuovo("inquadratura", `data-in-scena="${s.numero}"`)}>${icona("piu", "piccola")} Un'inquadratura</button>
        <button ${apriNuovo("scena", `data-in-scena="${s.numero}"`)}>${icona("piu", "piccola")} Una scena dopo questa</button>
        ${b.sceneggiatura.scene.length > 1 ? `<button class="pericolo" data-togli-parte="scena" data-quale="${s.numero}">${icona("cestino", "piccola")} Togli questa scena</button>` : ""}
      </div></details>
      ${posto("scena", { scena: s.numero })}
      </div>
      <div class="righe">${(b.regia?.inquadrature || []).filter((i) => i.scena === s.numero).map(riga).join("")}</div>
    </section>`).join("")}
  </article>`;
}

// --- Cast e look -----------------------------------------------------------------

const schedaCast = () => `${testaFase(`Volti, costumi e voci che restano gli stessi per tutto il film. Premi un testo per cambiarlo.`, chiediBottone)}${vistaCast()}`;
const schedaLook = () => `${testaFase(`Stile, luce e ambienti, uguali per tutto il film. Premi un testo per cambiarlo.`, chiediBottone)}${vistaMondo()}`;

function vistaCast() {
  const b = film.bibbia, schede = b.casting?.personaggi || [], costumi = b.art_department?.costumi || [];
  return `<section class="blocco"><h3 class="titoletto">Personaggi</h3>${b.sceneggiatura.personaggi.map((p, k) => {
    const n = schede.findIndex((s) => s.nome === p.nome), scheda = schede[n], suo = `sceneggiatura.personaggi.${k}`;
    return `
    <article class="scheda-testo">
      <header><h4>${testo(`${suo}.nome`, p.nome, "il nome", { corto: true })}</h4><p>${testo(`${suo}.ruolo`, p.ruolo, "il ruolo")}</p>
        ${sceltaVoce(p.nome)}</header>
      ${fotoDi(p.nome)}
      <dl>
        <dt>Carattere</dt><dd>${testo(`${suo}.carattere`, p.carattere, "il carattere")}</dd>
        ${scheda ? `<dt>Recitazione</dt><dd>${testo(`casting.personaggi.${n}.recitazione`, scheda.recitazione, "la recitazione")}</dd>
        <dt>Aspetto</dt><dd class="en" lang="en">${testo(`casting.personaggi.${n}.scheda_visiva_en`, scheda.scheda_visiva_en, "l'aspetto")}</dd>` : ""}
        ${costumi.map((c, m) => c.personaggio !== p.nome ? "" : `<dt>Costume${/\d/.test(c.scene) ? `, scene ${esc(c.scene)}` : ""}
          <button class="matitina via" data-togli-parte="costume" data-quale="${m}" aria-label="Togli questo costume di ${esc(p.nome)}" title="Togli il costume">${icona("cestino", "piccola")}</button></dt><dd class="en" lang="en">${testo(`art_department.costumi.${m}.costume_en`, c.costume_en, "il costume")}</dd>`).join("")}
      </dl>
      ${posto("costume", { personaggio: p.nome })}
      <div class="azioni-inq fondo-scheda"><button class="btn btn-testo btn-piccolo" ${apriNuovo("costume", `data-di="${esc(p.nome)}"`)}>Aggiungi un costume</button>
        <button class="btn btn-testo btn-piccolo" data-togli-parte="personaggio" data-quale="${esc(p.nome)}">Togli dal cast</button></div>
    </article>`; }).join("")}
    ${narratore() ? `<article class="scheda-testo"><header><h4>Voce narrante</h4><p>Dice le battute senza un personaggio</p>${sceltaVoce("Voce narrante")}</header></article>` : ""}
    ${posto("personaggio")}
    ${nuovo?.cosa === "personaggio" ? "" : `<button class="btn spazio-sopra" ${apriNuovo("personaggio")}>${icona("piu", "piccola")} Aggiungi un personaggio</button>`}</section>`;
}

/** Le foto di un personaggio: quante se ne vuole, viso e figura intera, da più lati. */
function fotoDi(nome) {
  const sue = film.materiali.filter((m) => m.personaggi?.includes(nome));
  return `<div class="foto-cast" data-zona="foto:${esc(nome)}">
    ${sue.map((m, n) => `<figure>${m.anteprima ? `<a href="${media(m.anteprima)}" target="_blank" rel="noopener"><img src="${media(m.anteprima)}" alt="${esc(nome)}, foto ${n + 1}" loading="lazy"></a>` : `<span class="aiuto">${esc(m.file)}</span>`}
      <button class="btn-icona" data-elimina-materiale="${esc(m.file)}" aria-label="Togli la foto ${n + 1} di ${esc(nome)}">${icona("chiudi", "piccola")}</button></figure>`).join("")}
    <label class="aggiungi-foto">${icona("piu")}<span>${sue.length ? "Altre foto" : "Aggiungi foto"}</span><input type="file" class="nascosto" multiple accept="image/*,.heic" data-foto-di="${esc(nome)}" aria-label="Aggiungi foto di ${esc(nome)}"></label>
    ${sue.length ? "" : `<p class="aiuto">Viso e figura intera, anche da più lati. Se il modello sa guardare le foto, tavole e clip le copiano.</p>`}
  </div>`;
}

const narratore = () => (film.bibbia.regia?.inquadrature || []).some((i) => i.battuta && !String(i.battuta).slice(0, 40).includes(":"));
const sceltaVoce = (nome) => configurazione.audio.voci ? `<div class="voce-cast"><label class="campo">Voce
    <select data-voce="${esc(nome)}">${opzioniVoce(film.bibbia.voci?.[nome])}</select></label>
    <button class="btn btn-piccolo suono" data-azione="assaggia" data-chi="${esc(nome)}">${icona("audio", "piccola")} <span>Ascolta</span></button></div>` : "";

async function assaggia(bottone) {
  const voce = $(`select[data-voce="${CSS.escape(bottone.dataset.chi)}"]`).value;
  if (!voce) return avvisa("Scegli prima una voce dall'elenco.");
  if (bottone.dataset.per !== voce) {
    await conAttesa(bottone, async () => {
      bottone.dataset.ascolta = (await api(urlFilm("/voci/assaggio"), { method: "POST", body: { personaggio: bottone.dataset.chi, voce } })).url;
      bottone.dataset.per = voce;
    });
    if (bottone.dataset.per !== voce) return;
  }
  ascolta(bottone);
}

// Le voci arrivano dal motore una volta sola; finché non ci sono, i menu dicono che le stanno caricando.
let vociDisponibili = null;
function opzioniVoce(scelta) {
  if (!vociDisponibili) {
    caricaVoci();
    return `<option value="">Carico le voci…</option>`;
  }
  return `<option value="" ${scelta ? "" : "selected"}>La sceglie la troupe</option>` + vociDisponibili
    .map((v) => `<option value="${esc(v.id)}" ${v.id === scelta ? "selected" : ""}>${esc(v.nome)}</option>`).join("");
}
let vociInArrivo = null;
const scordaVoci = () => { vociDisponibili = vociInArrivo = null; };
function caricaVoci() {
  vociInArrivo ||= api("/api/voci").then((r) => {
    vociDisponibili = r.voci;
    document.querySelectorAll("select[data-voce]").forEach((el) => {
      el.innerHTML = opzioniVoce(film?.bibbia?.voci?.[el.dataset.voce]);
    });
  }).catch((e) => { vociInArrivo = null; avvisa(e.message); });
}

function vistaMondo() {
  const b = film.bibbia, f = b.fotografia || {};
  const riga = (nome, dove, valore, altro = "") => `<dt>${nome}</dt><dd ${altro}>${testo(dove, valore, dove.includes("ambienti") ? "l'ambiente" : minuscola(nome))}</dd>`;
  return `
    <section class="blocco"><h3 class="titoletto">Look</h3>
      <div class="scheda-testo"><dl>${riga("Stile", "fotografia.stile_generale", f.stile_generale)}${riga("Palette", "fotografia.palette", f.palette)}${riga("Pellicola", "fotografia.pellicola_o_look", f.pellicola_o_look)}
        ${riga("Color grading", "fotografia.color_grading", f.color_grading)}${riga("Luci", "luci.schema_generale", b.luci?.schema_generale)}</dl></div>
    </section>
    <section class="blocco"><h3 class="titoletto">Ambienti</h3>
      <div class="scheda-testo"><dl>${(b.art_department?.ambienti || []).map((a, n) => riga(`Scena ${esc(a.scena)}`, `art_department.ambienti.${n}.ambiente_en`, a.ambiente_en, 'class="en" lang="en"')).join("")}</dl></div>
    </section>`;
}

// --- Il banco di montaggio: uno schermo, la striscia delle inquadrature, quella aperta -----

/** I file di un'inquadratura e lo stato di ogni anello: fatta, vecchia (il prompt è cambiato dopo) o manca. */
function catena(numero) {
  const n = String(numero).padStart(2, "0");
  const c = (nome) => (film.file.includes(nome) ? nome : null);
  const file = { tavola: c(`storyboard_${n}.jpg`), clip: c(`clip_${n}.mp4`), suono: c(`suono_${n}.mp3`), voce: c(`voce_${n}.mp3`), registrata: c(`registrata_${n}.mp3`) };
  const di = (nome) => (!nome ? "manca" : film.superati?.includes(nome) ? "vecchia" : "fatta");
  return { ...file, stato: { tavola: di(file.tavola), clip: di(file.clip), audio: di(file.registrata || file.voce || file.suono) } };
}

const verticali = () => /^(9:16|4:5)$/.test(String(film.bibbia.brief.formato));
const montato = () => film.file.includes("film.mp4"); // si guarda e si scarica anche se è di prima delle ultime modifiche

/** Ogni inquadratura col secondo in cui comincia nel film. */
function tempi() {
  let inizio = 0;
  return film.bibbia.prompt.inquadrature.map((i) => { const da = inizio, dura = Number(i.durata_secondi) || 1; inizio += dura; return { numero: i.numero, da, dura }; });
}

function schedaFilm() {
  const inq = film.bibbia.regia.inquadrature;
  // si parte da quella che ha bisogno di qualcosa
  if (!inq.some((i) => i.numero === aperta)) aperta = numeriSenza("tavola").find((n) => numeriSenza("clip").includes(n)) ?? numeriSenza("clip")[0] ?? inq[0].numero;
  return `
    <div class="banco ${verticali() ? "verticale" : ""}">
      <div class="palco" id="palco">${palco()}</div>
      ${striscia()}
      <section class="aperta" id="aperta" aria-label="Inquadratura aperta" style="${matita(aperta)}">${inquadraturaAperta()}</section>
    </div>`;
}

const schedaEsporta = () => `<div class="uscite">${esportazioni()}${bloccoLingue(montato())}</div>`;

/** Cosa si vede sullo schermo: la scelta di chi guarda, oppure il film, la clip o la tavola, il primo che c'è. */
function inScena() {
  const c = catena(aperta);
  if (scena === "tavola" || scena === "clip") { if (c[scena]) return scena; } else if (scena && film.file.includes(scena)) return scena;
  return montato() ? "film.mp4" : c.clip ? "clip" : c.tavola ? "tavola" : null;
}

function palco() {
  const che = inScena(), c = catena(aperta), delFilm = che?.startsWith("film");
  const nome = delFilm ? "Il film" : `${che === "clip" ? "Clip" : "Tavola"} dell'inquadratura ${aperta}`;
  const dice = !che ? "" : che === "film.mp4" ? (statoFilm(film).montato ? "" : "Questo montaggio è di prima delle ultime modifiche.")
    : delFilm ? `Doppiato in ${LINGUE[che.slice(5, -4)] || "un'altra lingua"}.` : `${nome}.`;
  // «#t=» apre il film già sull'inquadratura scelta
  return `${!che ? `<p class="schermo posto">Inquadratura ${aperta}: ancora da disegnare</p>`
    : che === "tavola" ? `<a class="schermo" href="${media(c.tavola)}" target="_blank" rel="noopener" title="Apri a grandezza piena"><img src="${media(c.tavola)}" alt="${nome}"></a>`
      : `<video class="schermo" id="schermo" data-che="${che}" src="${media(delFilm ? che : c.clip)}#t=${delFilm ? tempi().find((t) => t.numero === aperta).da + 0.15 : 0.01}" controls playsinline preload="metadata" aria-label="${nome}"></video>`}
    ${dice ? `<p class="didascalia"><span>${dice}</span>${che !== "film.mp4" && montato() ? `<button class="btn btn-testo btn-piccolo" data-scena="film.mp4">Torna al film</button>` : ""}</p>` : ""}`;
}

/** Le clip vere durano un filo più del previsto: i tempi si adattano alla durata del montato. */
function scala(video) {
  const t = tempi().at(-1);
  return video.duration ? video.duration / (t.da + t.dura) : 1;
}

const PAROLE = { tavola: { fatta: "fatta", vecchia: "col prompt vecchio", manca: "da fare" }, clip: { fatta: "girata", vecchia: "col prompt vecchio", manca: "da girare" } };

function striscia() {
  const s = statoFilm(film), stati = new Set();
  const pezzi = tempi().map((t) => {
    const c = catena(t.numero), stato = c.stato.clip;
    stati.add(stato);
    const dice = `Inquadratura ${t.numero}, clip ${PAROLE.clip[stato]}, tavola ${PAROLE.tavola[c.stato.tavola]}`;
    return `<button class="fotogramma ${stato}" style="${matita(t.numero)};flex-grow:${t.dura}" data-apri="${t.numero}" ${t.numero === aperta ? 'aria-current="true"' : ""} aria-label="${dice}" title="${dice}">
      <i class="filo"></i>${c.tavola ? `<img src="${media(c.tavola)}" alt="" loading="lazy">` : ""}<b>${t.numero}</b></button>`;
  });
  const tutto = [
    tavolePronte() && s.tavole ? ["storyboard-tutto", "tavola", "Rifai tutte le tavole"] : null,
    pronto() && s.clip ? ["gira-tutto", "ripresa", "Rigira tutte le clip"] : null,
    configurazione.audio_a_parte && film.file.some((n) => n.startsWith("clip_")) ? ["rifai-audio", "audio", "Rifai voci e suoni"] : null].filter(Boolean);
  return `<div class="striscia-banco">
    <div class="fotogrammi" id="fotogrammi" role="group" aria-label="Inquadrature">${pezzi.join("")}<i class="ago" id="ago" hidden></i></div>
    <div class="sotto-striscia"><p class="aiuto">${s.tavole} di ${s.totale} tavole, ${s.clip} di ${s.totale} clip</p>
      ${stati.size > 1 || !stati.has("fatta") ? `<p class="legenda aiuto">${[["fatta", "girata"], ["vecchia", "col prompt vecchio"], ["manca", "da girare"]].filter(([id]) => stati.has(id)).map(([id, nome]) => `<span class="${id}">${nome}</span>`).join("")}</p>` : ""}
      <button class="btn btn-testo btn-piccolo" ${apriNuovo("inquadratura", `data-in-scena="${film.bibbia.regia.inquadrature.find((i) => i.numero === aperta).scena}"`)}>Aggiungi un'inquadratura</button>
      ${tutto.length ? `<details class="menu"><summary class="btn btn-testo btn-piccolo">Rifai tutto</summary><div class="tendina">${tutto.map(([azione, segno, testo]) => `<button data-azione="${azione}">${icona(segno, "piccola")} ${testo}</button>`).join("")}</div></details>` : ""}</div>
    ${nuovo?.cosa === "inquadratura" ? posto("inquadratura", { scena: nuovo.scena }) : ""}
  </div>`;
}

/** La catena dell'inquadratura scelta: prompt, tavola, clip, suono. La matita scende lungo gli anelli. */
function inquadraturaAperta() {
  const b = film.bibbia, i = b.regia.inquadrature.find((x) => x.numero === aperta), c = catena(aperta), n = aperta;
  const cerca = (dove) => dove?.inquadrature?.find((x) => x.numero === n);
  const prompt = cerca(b.prompt), luce = cerca(b.luci), foto = cerca(b.fotografia);
  const mia = `regia.inquadrature.${b.regia.inquadrature.indexOf(i)}`, di = (parte, x) => `${parte}.inquadrature.${b[parte].inquadrature.indexOf(x)}`;
  const note = (righe) => righe.map(([nome, dove, valore]) => `<dt>${nome}</dt><dd>${testo(dove, valore, minuscola(nome))}</dd>`).join("");
  const aMano = configurazione.motore_manuale, vista = inScena();
  const conAudio = configurazione.audio_a_parte || i.battuta || c.stato.audio !== "manca";

  const esito = (controlli, tipo) => {
    const stato = c.stato[tipo], r = stato === "fatta" ? (controlli || []).filter((x) => x.inquadratura === n).at(-1) : null;
    if (stato === "vecchia") return `<p class="qc vecchia">Il prompt è cambiato dopo</p>`;
    if (!r) return `<p class="aiuto">${maiuscola(PAROLE[tipo][stato])}</p>`;
    return r.ok ? `<p class="qc approvata">${icona("fatto", "piccola")} Controllata</p>`
      : `<details class="qc bocciata"><summary>${icona("avviso", "piccola")} Bocciata al controllo</summary><p>${esc((r.problemi || []).join("; "))}</p></details>`;
  };
  const carica = (tipo, testo, formati) => `<label class="btn btn-testo btn-piccolo">${testo}<input type="file" class="nascosto" accept="${formati}" data-carica-file="${tipo}:${n}"></label>`;
  const anello = (nome, stato, sotto, azioni, miniatura = "") => `<div class="anello ${stato}"><i class="filo" aria-hidden="true"></i>${miniatura}<div class="cosa"><h4>${nome}</h4>${sotto}</div><div class="azioni-inq">${azioni}</div></div>`;
  const miniatura = (tipo, dentro) => c[tipo] ? `<button class="miniatura" data-scena="${tipo}" aria-pressed="${vista === tipo}" aria-label="Guarda la ${tipo} sullo schermo">${dentro}</button>` : `<span class="miniatura vuota"></span>`;
  const suoni = [["Tua voce", c.registrata], ["Voce", c.registrata ? null : c.voce], ["Ambiente", c.suono]].filter(([, f]) => f);

  return `
    <header><b class="numero">${n}</b><div><h3>${testo(`${mia}.durata_secondi`, i.durata_secondi, "la durata", { mostra: (v) => `${v} secondi`, corto: true, tipo: "numero" })}, scena ${esc(i.scena)}</h3>
      <p>${testo(`${mia}.azione`, i.azione, "cosa si vede")}</p>
      ${i.battuta ? `<p class="battuta-inq">${testo(`${mia}.battuta`, i.battuta, "la battuta", { mostra: (v) => (/[«"“]/.test(v) ? v : `«${v}»`) })}</p>` : ""}</div></header>
    ${anello("Prompt", prompt?.prompt ? "fatta" : "manca", `<p class="aiuto">E le note di regia</p>`,
      `<button class="btn btn-piccolo" data-apri-inq="${n}" aria-expanded="${dettagliAperti}" aria-controls="dettagli-${n}">${dettagliAperti ? "Chiudi" : "Apri"}</button><button class="btn btn-testo btn-piccolo" data-copia-prompt="${n}">Copia</button>`)}
    <div class="dettagli-inq" id="dettagli-${n}" ${dettagliAperti ? "" : "hidden"}>
      <dl>
        ${prompt ? `<dt>Prompt della clip</dt><dd class="en" lang="en">${testo(`${di("prompt", prompt)}.prompt`, prompt.prompt, "il prompt della clip")}</dd>
        <dt>Primo fotogramma, per la tavola</dt><dd class="en" lang="en">${testo(`${di("prompt", prompt)}.primo_fotogramma`, prompt.primo_fotogramma, "il primo fotogramma")}</dd>` : ""}
      </dl>
      <p class="aiuto">Se cambi un prompt, tavola e clip restano ma segnate come vecchie finché non le rifai.</p>
      <dl>
        ${note([...(i.battuta ? [] : [["Battuta", `${mia}.battuta`, ""]]), ["Piano", `${mia}.piano`, i.piano], ["Camera", `${mia}.movimento_camera`, i.movimento_camera], ["Recitazione", `${mia}.recitazione`, i.recitazione],
          ...(foto ? [["Ottica", `${di("fotografia", foto)}.ottica`, foto.ottica], ["Composizione", `${di("fotografia", foto)}.composizione`, foto.composizione]] : []),
          ...(luce ? [["Luce", `${di("luci", luce)}.luce`, luce.luce]] : [])])}
      </dl>
      ${b.regia.inquadrature.length > 1 ? `<div><button class="btn btn-testo btn-piccolo" data-togli-parte="inquadratura" data-quale="${n}">Togli questa inquadratura</button></div>` : ""}
    </div>
    ${anello("Tavola", c.stato.tavola, esito(film.controllo_tavole, "tavola"),
      `${aMano ? "" : `<button class="btn btn-piccolo" data-tavola="${n}" ${tavolePronte() ? "" : "disabled"}>${c.tavola ? "Rifai" : "Fai la tavola"}</button>`}${carica("tavola", "Carica", "image/jpeg,image/png,image/webp")}`,
      miniatura("tavola", `<img src="${media(c.tavola)}" alt="">`))}
    ${anello("Clip", c.stato.clip, esito(film.controllo_qualita, "clip"),
      `${aMano ? "" : `<button class="btn btn-piccolo" data-gira="${n}" ${pronto() ? "" : "disabled"}>${c.clip ? "Rigira" : "Gira"}</button>`}${carica("clip", "Carica", "video/mp4,video/quicktime,video/webm")}`,
      miniatura("clip", `<video src="${media(c.clip)}#t=0.5" muted playsinline preload="metadata" tabindex="-1"></video>`))}
    ${conAudio ? anello("Suono", c.stato.audio, suoni.length ? `<div class="suoni">${suoni.map(([nome, f]) => `<button class="btn btn-piccolo suono" data-ascolta="${esc(media(f))}">${icona("audio", "piccola")} <span>${nome}</span></button>`).join("")}</div>`
      : `<p class="aiuto">${c.clip ? "Nessun suono a parte" : "Arriva con la clip"}</p>`,
      !i.battuta ? "" : c.registrata ? `<button class="btn btn-testo btn-piccolo" data-azione="togli-registrata" data-numero="${n}">Togli la tua voce</button>` : carica("voce", "Carica la tua voce", "audio/*")) : ""}`;
}

/** Cambia lo schermo senza ridisegnare il resto. */
function mostraInScena(che, parti = false) {
  scena = che;
  $("#palco").innerHTML = palco();
  const vista = inScena();
  document.querySelectorAll(".miniatura[data-scena]").forEach((m) => m.setAttribute("aria-pressed", m.dataset.scena === vista));
  document.querySelectorAll('[data-azione="guarda"]').forEach((b) => { const suo = b.dataset.file === vista; b.setAttribute("aria-pressed", suo); b.textContent = suo ? "Torna all'originale" : "Guarda"; });
  $("#ago").hidden = true;
  if (parti) $("#schermo")?.play().catch(() => {});
}

/** Apre un'inquadratura: il film va al suo punto, oppure lo schermo mostra la sua clip o la sua tavola. */
function apri(numero) {
  aperta = numero;
  document.querySelectorAll(".fotogramma").forEach((f) => Number(f.dataset.apri) === numero ? f.setAttribute("aria-current", "true") : f.removeAttribute("aria-current"));
  const v = $("#schermo"), delFilm = inScena()?.startsWith("film");
  if (delFilm && v?.dataset.che === inScena()) v.currentTime = tempi().find((t) => t.numero === numero).da * scala(v) + 0.05;
  else mostraInScena(scena);
  const box = $("#aperta");
  box.innerHTML = inquadraturaAperta();
  box.style.cssText = matita(numero);
  if (lavoroCorrente) blocca();
}

// l'ago segue il film lungo la striscia (gli eventi dei video non risalgono: si ascoltano in discesa)
for (const evento of ["timeupdate", "seeked"]) document.addEventListener(evento, (e) => {
  if (e.target.id !== "schermo" || !e.target.dataset.che.startsWith("film")) return;
  const ora = e.target.currentTime / scala(e.target), t = tempi().findLast((x) => x.da <= ora), pezzo = t && $(`.fotogramma[data-apri="${t.numero}"]`);
  if (!pezzo) return;
  $("#ago").hidden = false;
  $("#ago").style.transform = `translateX(${pezzo.offsetLeft + pezzo.offsetWidth * Math.min((ora - t.da) / t.dura, 1)}px)`;
}, true);

function esportazioni() {
  const parla = film.bibbia.regia.inquadrature.some((i) => String(i.battuta || "").trim());
  const immagine = film.file.find((n) => n.startsWith("storyboard_"));
  const vecchio = montato() && !statoFilm(film).montato;
  const file = (segno, nome, cosa, come, azione) => `<li>${azione ? `<button type="button" data-azione="${azione}">` : `<a href="${esportazione(come)}" download>`}
      ${icona(segno)}<span><strong>${nome}</strong><small>${cosa}</small></span>${icona(azione ? "stampa" : "scarica", "piccola")}${azione ? "</button>" : "</a>"}</li>`;
  return `<section class="esportazioni">
      <div class="uscita">
        ${immagine ? `<img src="${media(immagine)}" alt="">` : ""}
        <div>
          <p>${montato() ? `<strong>${vecchio ? "Questo montaggio è di prima delle ultime modifiche" : "Il film è pronto da pubblicare"}</strong><span>${durataFilm()} secondi, in mp4</span>`
            : `<strong>Il film non è ancora montato</strong><span>Si monta da solo appena ci sono le clip</span>`}</p>
          <div class="azioni">${montato() ? `<a class="btn btn-primario" href="${esportazione("film")}" download>${icona("scarica")} Scarica il film</a>` : ""}
            ${montato() && parla ? `<a class="btn btn-testo" href="${esportazione("srt")}" download>Sottotitoli</a>` : ""}</div>
        </div>
      </div>
      <ul class="file">
        ${film.file.some((n) => /^(clip|storyboard)_/.test(n)) ? file("pellicola", "Clip e tavole", "Separate, per montarle altrove", "media") : ""}
        ${file("note", "Prompt", "Uno per inquadratura, da usare in altri programmi", "prompt")}
        ${file("documento", "Script completo", "Copione, cast, look e prompt in un testo", "script")}
        ${file("scrittura", "Copione", "Da stampare o salvare in PDF", "", "stampa")}
        ${file("cartella", "Progetto intero", "Si riapre in Troupe su un altro computer", "pacchetto")}
      </ul></section>`;
}

// Un solo lettore per tutti i suoni: ne parte uno alla volta, ripremendo si ferma.
const lettore = new Audio();
function ascolta(bottone) {
  const mio = lettore.dataset?.di === bottone.dataset.ascolta && !lettore.paused;
  lettore.pause();
  if (mio) return;
  lettore.src = bottone.dataset.ascolta;
  lettore.dataset.di = bottone.dataset.ascolta;
  lettore.play().catch(() => avvisa("Non riesco a riprodurre questo suono."));
}
lettore.addEventListener("play", () => document.querySelectorAll("[data-ascolta]").forEach((b) => b.dataset.ascolta === lettore.dataset.di && b.setAttribute("aria-pressed", "true")));
for (const evento of ["pause", "ended"]) {
  lettore.addEventListener(evento, () => document.querySelectorAll("[data-ascolta][aria-pressed=true]").forEach((b) => b.removeAttribute("aria-pressed")));
}

// --- Musica e lingue ---------------------------------------------------------------

const VOLUMI = [["bassa", "Basso"], ["media", "Medio"], ["alta", "Alto"]];

function faseMusica() {
  const m = film.bibbia.musica || {}, c_e = film.file.includes("musica.mp3"), sa = configurazione.audio.musica;
  const caricaBrano = `<label class="btn btn-piccolo ${sa ? "btn-testo" : ""}">Carica un brano<input type="file" class="nascosto" accept="audio/*" data-carica-file="musica:0"></label>`;
  return `${testaFase("Un brano sotto tutto il film. Si abbassa da solo quando qualcuno parla.")}
    ${film.da_completare != null ? `<p class="vuoto">Si sceglie quando la troupe ha finito di scrivere.</p>` : `<section class="colonna">
    ${c_e ? `<div class="brano"><button class="btn btn-piccolo suono" data-ascolta="${esc(media("musica.mp3"))}">${icona("audio", "piccola")} <span>Ascolta</span></button>
        <p>${m.caricata ? esc(m.caricata) : `<span class="en" lang="en">${esc(m.prompt)}</span>`}</p>
        <button class="btn btn-testo btn-piccolo btn-pericolo" data-azione="togli-musica">Togli</button></div>
      <div class="volume"><span class="campo" id="nome-volume">Volume</span><div class="segmenti" role="group" aria-labelledby="nome-volume">${VOLUMI.map(([id, nome]) =>
        `<button type="button" data-azione="volume" data-volume="${id}" aria-pressed="${id === (m.volume || "media")}">${nome}</button>`).join("")}</div></div>` : ""}
    ${sa ? `<label class="campo">Che musica vuoi <input id="richiesta-musica" value="${esc(m.richiesta)}" placeholder="Se resta vuoto decide la troupe"></label>` : ""}
    <div class="azioni-inq">${sa ? `<button class="btn btn-piccolo" data-azione="musica">${c_e ? "Componi un altro brano" : "Componi"}</button>` : ""}${caricaBrano}</div>
    ${sa ? "" : `<p class="aiuto">Per farla comporre alla troupe scegli un modello in <a href="#/modelli/musica">Modelli</a>.</p>`}</section>`}`;
}


function bloccoLingue(montato) {
  if (!film.bibbia.regia?.inquadrature.some((i) => i.battuta)) return "";
  const fatte = film.doppiaggi || [], mia = (film.bibbia.impostazioni?.lingua_dialoghi || film.bibbia.brief?.lingua_dialoghi || "italiano").toLowerCase();
  const restano = Object.entries(LINGUE).filter(([codice, nome]) => !mia.includes(nome) && !fatte.some((f) => f.codice === codice));
  const link = (tipo, codice, testo) => `<a class="btn btn-testo btn-piccolo" href="${esportazione(tipo)}?lingua=${codice}" download>${testo}</a>`;
  return `<section class="colonna"><h2 class="titoletto">Altre lingue</h2>
    <p class="aiuto">Rifà solo le voci, tradotte. Le labbra restano quelle dell'originale.</p>
    ${fatte.length ? `<ul class="lingue">${fatte.map((f) => `<li><div><strong>${maiuscola(f.nome)}</strong>${f.vecchio ? `<span class="qc vecchia">Le battute sono cambiate dopo</span>` : f.pronto ? "" : `<span class="qc bocciata">Mancano delle battute: premi Rifai</span>`}</div>
      <div>${f.pronto ? `<button class="btn btn-piccolo" data-azione="guarda" data-file="film_${f.codice}.mp4" aria-pressed="false">Guarda</button>${link("film", f.codice, "Scarica")}${link("srt", f.codice, "Sottotitoli")}` : ""}
        ${configurazione.audio.voci ? `<button class="btn btn-testo btn-piccolo" data-azione="doppia" data-lingua="${f.codice}">Rifai</button>` : ""}
        <button class="btn btn-testo btn-piccolo btn-pericolo" data-azione="togli-lingua" data-lingua="${f.codice}" data-nome="${esc(f.nome)}" aria-label="Togli il doppiaggio in ${esc(f.nome)}">${icona("cestino", "piccola")}</button></div></li>`).join("")}</ul>` : ""}
    ${!configurazione.audio.voci ? `<p class="aiuto">Per doppiarlo scegli chi fa le voci in <a href="#/modelli/voci">Modelli</a>.</p>`
      : !montato ? `<p class="aiuto">Si può fare quando il film è montato.</p>`
      : `<div class="azioni-inq"><select id="nuova-lingua" aria-label="Lingua del doppiaggio">${restano.map(([codice, nome]) => `<option value="${codice}">${maiuscola(nome)}</option>`).join("")}</select>
        <button class="btn btn-piccolo" data-azione="doppia">Doppia</button></div>`}</section>`;
}

/** Il lettore passa al film doppiato, e ripremendo torna all'originale. */
function guarda(bottone) {
  if (film.fase !== "film") { scena = bottone.dataset.file; return vai(rottaFilm("film")); }
  mostraInScena(bottone.getAttribute("aria-pressed") === "true" ? "film.mp4" : bottone.dataset.file, true);
}

async function avviaCon(metodo, percorso, corpo) {
  try { seguiInFilm((await api(urlFilm(percorso), { method: metodo, ...(corpo ? { body: corpo } : {}) })).id); } catch (e) { avvisa(e.message); }
}

async function togliMusica() {
  if (await chiedi({ titolo: "Togliere la musica?", testo: "Il brano si cancella e il film si rimonta senza.", conferma: "Togli", pericolo: true })) avviaCon("DELETE", "/musica");
}

async function togliRegistrata(numero) {
  if (await chiedi({ titolo: "Togliere la tua voce?", testo: `La registrazione dell'inquadratura ${numero} si cancella. Torna la voce generata, se c'è.`, conferma: "Togli", pericolo: true })) avviaCon("DELETE", `/registrata/${numero}`);
}

async function togliLingua(codice, nome) {
  if (!await chiedi({ titolo: `Togliere il doppiaggio in ${nome}?`, testo: "Si cancellano le sue voci e il suo film. L'originale resta.", conferma: "Togli", pericolo: true })) return;
  try {
    const fase = film.fase;
    film = await api(urlFilm(`/doppiaggio/${codice}`), { method: "DELETE" });
    film.fase = fase;
    disegnaFilm();
  } catch (e) { avvisa(e.message); }
}

// --- Materiali e note ---------------------------------------------------------

function faseMateriali() {
  const usi = configurazione.usi_materiale;
  return `
    ${testaFase("Foto, moodboard, prodotto e documenti che la troupe usa come riferimento.")}
    ${materialiDaApplicare && film.da_completare == null ? `<section class="prossimo"><p class="testo"><strong>Materiali nuovi aggiunti.</strong> La troupe non li ha ancora usati.</p>
      <div class="azioni"><button class="btn btn-primario" data-azione="applica-materiali">Fai rifare il lavoro con i nuovi materiali</button></div></section>` : ""}
    ${film.materiali.length ? `<div class="griglia-materiali">${film.materiali.map((m) => `
      <article class="scheda-materiale">
        <div class="anteprima" ${m.anteprima ? `style="background-image:url('${media(m.anteprima)}')"` : ""}>${m.anteprima ? "" : icona(ICONE_USO[m.uso] || "documento")}</div>
        <div class="corpo">
          <div class="riga"><span class="uso">${icona(ICONE_USO[m.uso] || "documento", "piccola")} ${esc([usi[m.uso] || m.uso, m.personaggio].filter(Boolean).join(", "))}</span>
            <button class="btn-icona" data-elimina-materiale="${esc(m.file)}" aria-label="Togli ${esc(m.file)}">${icona("cestino", "piccola")}</button></div>
          <p>${testo(`materiale:${m.file}`, m.nota, "una nota per la troupe")}</p>
          ${m.tipo === "altro" ? `<p class="qc bocciata">${icona("avviso", "piccola")} Formato non leggibile dagli agenti</p>` : ""}
        </div>
      </article>`).join("")}</div>` : `<p class="vuoto spazio-sotto">Questo film non ha ancora materiali.</p>`}
    <section class="blocco"><h3 class="titoletto">Aggiungi materiali</h3>
      ${zonaMateriali("film", materialiInArrivo)}
      <div class="spazio-sopra"><button class="btn btn-primario" id="carica-materiali" data-azione="carica-materiali" ${materialiInArrivo.length ? "" : "hidden"}>Aggiungi al film</button></div>
    </section>`;
}

function faseNote() {
  const b = film.bibbia;
  const elenco = (note) => note?.length ? `<ul class="note">${note.map((n) => `<li>${esc(n)}</li>`).join("")}</ul>` : `<p class="vuoto">Nessuna nota.</p>`;
  const nomi = { tipo_video: "Tipo di video", durata_secondi: "Durata (s)", formato: "Formato", piattaforma: "Piattaforma", parlato: "Parole", lingua_dialoghi: "Lingua", lingua_testi: "Lingua dei testi",
    stile: "Stile", tono: "Tono", note: "Note" };
  return `
    ${testaFase("Cosa hanno corretto i revisori e cosa avevi chiesto tu.")}
    <section class="blocco"><h3 class="titoletto">Script doctor</h3>${elenco(b.script_doctor?.note)}</section>
    <section class="blocco"><h3 class="titoletto">Continuity</h3>${elenco(b.continuity?.note)}</section>
    <section class="blocco"><h3 class="titoletto">Controllo delle tavole</h3>
      ${elenco((film.controllo_tavole || []).map((r) => `Tavola ${r.inquadratura}, tentativo ${r.tentativo}: ${r.ok ? "approvata" : "bocciata. " + (r.problemi || []).join("; ")}`))}</section>
    <section class="blocco"><h3 class="titoletto">Controllo qualità</h3>
      ${elenco((film.controllo_qualita || []).map((r) => `Inquadratura ${r.inquadratura}, tentativo ${r.tentativo}: ${r.ok ? "approvata" : "bocciata. " + (r.problemi || []).join("; ")}`))}</section>
    <section class="blocco"><h3 class="titoletto">La tua idea</h3><ul class="note"><li>${esc(b.idea)}</li></ul></section>
    ${Object.keys(b.impostazioni || {}).length ? `<section class="blocco"><h3 class="titoletto">Le tue scelte</h3>
      ${elenco(Object.entries(b.impostazioni).map(([k, v]) => `${nomi[k] || k}: ${v}`))}</section>` : ""}`;
}

// --- Tutti i lavori, da ogni pagina ---------------------------------------------

let sondaggioLavori = null;

/** «circa 12 minuti»: più è lontano, meno si finge di sapere il minuto. */
function quantoManca(secondi, almeno = false) {
  if (secondi == null) return "";
  const minuti = Math.ceil(secondi / 60), prima = almeno ? "almeno" : "circa";
  if (secondi < 60) return almeno ? "circa un minuto" : "meno di un minuto";
  if (minuti < 60) return `${prima} ${minuti === 1 ? "un minuto" : `${minuti > 20 ? Math.round(minuti / 5) * 5 : minuti} minuti`}`;
  const ore = Math.floor(minuti / 60), resto = Math.round((minuti % 60) / 10) * 10;
  return `${prima} ${ore === 1 ? "un'ora" : `${ore} ore`}${resto && resto < 60 ? ` e ${resto} minuti` : ""}`;
}
const durata = (s) => s < 1.5 ? "1 secondo" : s < 60 ? `${Math.round(s)} secondi` : s < 3600 ? `${Math.round(s / 60)} min` : `${Math.floor(s / 3600)} h ${Math.round(s % 3600 / 60)} min`;

const percento = (q) => `${Math.round(q * 100)}%`;

/** La barra con la percentuale, quanto manca e a che ora finisce. */
function avanzamento(a) {
  if (a?.quota == null) return "";
  const manca = quantoManca(a.mancano, a.almeno);
  const alle = a.mancano > 300 ? new Date(Date.now() + a.mancano * 1000).toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" }) : "";
  const tempo = manca ? `Manca ${manca}${alle ? `, ${a.almeno ? "non prima" : "finisce verso"} ${a.almeno ? "delle" : "le"} ${alle}` : ""}` : a.finale ? "Ultima fase, quanto dura dipende dal computer" : a.quota > 0.9 ? "Ci siamo quasi" : "È la prima volta con questo modello: il tempo arriva strada facendo";
  return `<div class="avanzamento"><div class="barra-grande" role="progressbar" aria-label="Avanzamento" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(a.quota * 100)}"><i style="width:${percento(a.quota)}"></i></div>
    <strong>${percento(a.quota)}</strong><p>${tempo}</p></div>`;
}

/** «Tavola 2 di 4, circa 6 minuti»: a che punto è, in poche parole. */
function aChePunto(l) {
  const a = l.adesso;
  if (!a?.passo) return a?.cosa || "In lavorazione";
  const pezzo = a.pezzi.find((p) => p.stato === "ora");
  const dove = a.passo[1] > 1 ? `${pezzo?.nome || "Pezzo"}, ${a.passo[0]} di ${a.passo[1]}` : a.cosa;
  return [dove, a.quota ? percento(a.quota) : "", a.finale && a.mancano == null ? "ultima fase" : quantoManca(a.mancano, a.almeno)].filter(Boolean).join(", ");
}

const STATI = { fatto: "Fatto", ora: "In lavorazione", dopo: "In attesa", fallito: "Non riuscito" };

/** Una riga per tavola, clip o agente: cosa, stato, tempo. */
function tabellaLavoro(a) {
  if (!(a?.pezzi.length > 1)) return ""; // con un pezzo solo dice già tutto la riga sopra
  const tempo = (p) => p.stato === "fatto" ? durata(p.secondi) : p.previsti ? `${p.stato === "ora" && a.almeno ? "almeno" : "circa"} ${durata(p.previsti)}` : "";
  return `<div class="scorri-lavoro"><table class="tabella-lavoro"><thead class="solo-voce"><tr><th>Cosa</th><th>Stato</th><th>Tempo</th></tr></thead><tbody>
    ${a.pezzi.map((p) => `<tr class="${p.stato}"><th scope="row">${esc(p.nome)}${p.stato === "ora" && a.cosa ? `<small>${esc(a.cosa)}</small>` : ""}</th>
      <td><span class="segno">${p.stato === "fatto" ? icona("fatto", "piccola") : p.stato === "fallito" ? icona("avviso", "piccola") : p.stato === "ora" ? `<span class="gira" aria-hidden="true"></span>` : ""}</span>${STATI[p.stato]}${p.quota ? `, ${percento(p.quota)}` : ""}</td>
      <td>${tempo(p)}</td></tr>`).join("")}</tbody></table></div>`;
}

/** Un servizio a pagamento non si può richiamare indietro: si aspetta il pezzo già chiesto, che così resta. */
const staFermandosi = (tipo) => tipo === "troupe" ? "Mi fermo appena arriva la risposta…" : "Mi fermo appena finisce questo pezzo…";

function bottoneFerma(l, dove) {
  if (l.tipo === "montaggio") return ""; // dura pochi secondi
  return `<button class="btn btn-piccolo" id="ferma-${dove}-${esc(l.id)}" data-ferma="${esc(l.id)}" ${l.ferma ? "disabled" : ""}>${l.ferma ? "Mi fermo…" : "Ferma"}</button>`;
}

async function aggiornaLavori() {
  clearTimeout(sondaggioLavori);
  let attivi = 0;
  if (!document.hidden) {
    try {
      const { film: suiFilm, modelli } = await api("/api/lavori");
      clearTimeout(sondaggioLavori);
      attivi = suiFilm.length + modelli.length;
      disegnaLavori(suiFilm, modelli);
      aggiornaElenco(suiFilm);
    } catch { /* Troupe riparte: si riprova da soli */ }
  }
  sondaggioLavori = setTimeout(aggiornaLavori, attivi ? 2000 : 8000);
}
document.addEventListener("visibilitychange", () => { if (!document.hidden && configurazione) aggiornaLavori(); });

function disegnaLavori(suiFilm, modelli) {
  const box = $("#lavori"), quanti = suiFilm.length + modelli.length;
  box.hidden = !quanti;
  if (!quanti) { box.open = false; return; }
  metti($("#lavori-conto"), `<span class="gira" aria-hidden="true"></span><span class="quanti">${quanti}</span><span class="parole">${quanti === 1 ? "lavoro in corso" : "lavori in corso"}</span>`);
  const riga = (titolo, dove, testo, quota, bottone) => `<li><a href="${dove}">${esc(titolo)}</a>${bottone}
    <span class="punto">${esc(testo)}</span>
    ${quota == null ? "" : `<div class="barra-grande" aria-hidden="true"><i style="width:${Math.round(quota * 100)}%"></i></div>`}</li>`;
  metti($("#lavori-elenco"), `<ul>${suiFilm.map((l) => riga(l.titolo || "Film nuovo", l.progetto ? `#/film/${encodeURIComponent(l.progetto)}` : `#/lavoro/${l.id}`,
      l.ferma ? staFermandosi(l.tipo) : aChePunto(l), l.adesso?.quota ?? null, bottoneFerma(l, "alto"))).join("")}
    ${modelli.map((s) => riga(s.nome, "#/modelli", testoScaricamento(s), s.fatti / s.byte,
      `<button class="btn btn-piccolo" id="ferma-alto-${esc(s.id)}" data-ferma="${esc(s.id)}" data-modello-in-arrivo ${s.ferma ? "disabled" : ""}>${s.stato === "in_coda" ? "Togli" : "Ferma"}</button>`)).join("")}</ul>`);
}

document.addEventListener("click", async (e) => {
  const b = e.target.closest("[data-ferma]");
  if (!b) return;
  b.disabled = true;
  try {
    if ("modelloInArrivo" in b.dataset) await api("/api/archivio/ferma", { method: "POST", body: { id: b.dataset.ferma } });
    else await api(`/api/lavori/${b.dataset.ferma}/ferma`, { method: "POST" });
  } catch (err) { b.disabled = false; avvisa(err.message); }
  aggiornaLavori();
});

// --- Lavori in corso dentro un film ---------------------------------------------

/** Finché si lavora non si può avviare altro. Guardare e ascoltare sì. */
function blocca() {
  document.querySelectorAll("#fase [data-azione]:not([data-azione=guarda], [data-azione=assaggia], [data-azione=stampa]), #fase [data-tavola], #fase [data-gira], #fase :is([data-tocca], [data-salva-testo], [data-nuovo], [data-togli-parte], [data-elimina-materiale]), .ritocchi button, #modulo-nuovo button, .gestisci .tendina button").forEach((el) => (el.disabled = true));
}

let lavoroVisto = null; // l'ultima risposta: cambiando scheda il riquadro si ridisegna subito com'era

function disegnaLavoroFilm(stato) {
  const box = $("#prossimo"), a = stato.adesso;
  if (!box) return;
  const scorso = $(".scorri-lavoro", box)?.scrollTop, primo = !$(".scorri-lavoro", box);
  metti(box, `<section class="prossimo in-corso">
    <div class="testa-lavoro"><p class="testo"><strong>${TITOLI_LAVORO[stato.tipo] || "Lavoro in corso"}</strong>
      <span>${esc(stato.ferma ? staFermandosi(stato.tipo) : a?.pezzi.length > 1 ? "" : a?.cosa || "")}</span></p>
    ${bottoneFerma(stato, "qui")}</div>
    ${avanzamento(a)}
    ${tabellaLavoro(a)}
  </section>`);
  const lista = $(".scorri-lavoro", box), ora = lista && $("tr.ora", lista);
  if (primo && ora) lista.scrollTop = (ora.previousElementSibling || ora).offsetTop;
  else if (lista) lista.scrollTop = scorso;
  blocca();
}

function seguiInFilm(id) {
  aggiornaLavori();
  segui(id, (stato) => {
    lavoroVisto = stato;
    if (stato.stato === "in_corso") disegnaLavoroFilm(stato);
  }, (stato) => {
    // Un lavoro può finire senza risultati (filtro di Higgsfield, richiesta rifiutata): lo diciamo, col motivo.
    const motivo = [...stato.log].reverse().find((r) => r.includes("⚠️"))?.replace(/^[^\p{L}]+/u, "");
    aggiornaLavori();
    if (stato.stato === "errore") avvisa(`Qualcosa è andato storto: ${stato.errore}`);
    else if (stato.stato === "fermato") avvisa(stato.tutto_o_niente ? "Fermato: il film è rimasto com'era." : "Fermato: quello che era già pronto resta.", "info");
    else if (stato.fatti === 0) avvisa(`${{ video: "Nessuna clip è arrivata", audio: "Nessun suono è arrivato", musica: "La musica non è arrivata", doppiaggio: "Nessuna battuta è arrivata" }[stato.tipo] || "Nessuna tavola è arrivata"}. ${motivo || "Riprova: se succede ancora, scegli un altro modello in Modelli."}`);
    else if (stato.fatti < stato.richiesti) {
      // qualcuna è arrivata e qualcuna no: diciamo quali mancano e perché
      const mancanti = stato.log.map((r) => r.match(/❌ \D*#(\d+)/)?.[1]).filter(Boolean);
      const cosa = { video: "clip", audio: "inquadrature con l'audio", doppiaggio: "battute" }[stato.tipo] || "tavole";
      avvisa(`Arrivate ${stato.fatti} ${cosa} su ${stato.richiesti}${mancanti.length ? `: manca la #${mancanti.join(", #")}` : ""}. ${motivo || "Riprova: se succede ancora, scegli un altro modello in Modelli."}`);
    }
    else avvisa({ troupe: "La troupe ha finito.", storyboard: `Storyboard: ${stato.fatti} ${stato.fatti === 1 ? "tavola fatta" : "tavole fatte"}.`, video: `Riprese: ${stato.fatti} ${stato.fatti === 1 ? "clip girata" : "clip girate"}.`, audio: "Voci e suoni pronti: il film è rimontato.", musica: "La musica è pronta.", doppiaggio: "Il film doppiato è pronto.", montaggio: "Il film è aggiornato." }[stato.tipo] || "Fatto.", "info");
    if (stato.tipo === "troupe") materialiDaApplicare = false;
    scena = { storyboard: "tavola", video: "clip" }[stato.tipo] || null; // si guarda subito quello che è appena arrivato
    caricaConsumi();
    if (film?.id === stato.progetto) fattePrima = statoFilm(film).fatte;
    if (film?.id === stato.progetto && location.hash.startsWith(`#/film/${encodeURIComponent(stato.progetto)}`)) {
      // dopo una modifica della troupe si torna al copione, dove sono evidenziate le parti cambiate
      const fase = stato.tipo === "troupe" && stato.stato === "finito" && PARTI[film.fase][0] !== "materiali" ? "copione" : film.fase;
      if (fase !== film.fase) history.replaceState(null, "", rottaFilm(fase));
      mostraFilm(stato.progetto, fase);
    }
  });
}

async function avvia(percorso, corpo = {}) {
  try {
    const lavoro = await api(urlFilm(percorso), { method: "POST", body: corpo });
    seguiInFilm(lavoro.id);
  } catch (e) { avvisa(e.message); }
}

function chiediModifica() {
  $("#modifica-nota").value = "";
  $('input[name="modifica-agente"][value="-1"]').checked = true;
  $("#dialogo-modifica").showModal();
}

$("#dialogo-modifica").addEventListener("close", () => {
  if ($("#dialogo-modifica").returnValue === "ok") {
    avvia("/modifica", { agente: Number($('input[name="modifica-agente"]:checked')?.value ?? -1), nota: $("#modifica-nota").value });
  }
});

async function chiediConferma(numeri) {
  numeriDaGirare = numeri;
  const scelte = film.bibbia.prompt.inquadrature.filter((i) => numeri.includes(i.numero));
  $("#genera-titolo").textContent = scelte.length === 1 ? `Gira l'inquadratura ${scelte[0].numero}` : "Prima di girare";
  $("#budget").innerHTML = `<div class="scheletro"></div>`;
  $("#dialogo-genera").showModal();
  let b;
  try {
    b = await api(urlFilm("/stima"), { method: "POST", body: { numeri } });
  } catch (e) {
    b = { clip: scelte.length, secondi: scelte.reduce((t, i) => t + Number(i.durata_secondi), 0), crediti: null, ritentativi: 0 };
  }
  const numero = (n) => n == null ? "?" : `${b.esatta ? "" : "~"}${Number(n).toLocaleString(LOCALE, { maximumFractionDigits: 2 })}`;
  const basta = b.saldo == null || b.crediti == null || b.saldo >= b.crediti;
  $("#budget").innerHTML = `
    <div class="cifre">
      <div class="cifra"><b>${b.clip}</b><span>clip</span></div>
      <div class="cifra"><b>${b.secondi}s</b><span>di video</span></div>
      <div class="cifra"><b>${numero(b.crediti)}</b><span>${b.esatta ? "crediti, stima del motore" : "crediti stimati"}</span></div>
    </div>
    ${b.saldo != null ? `<p class="${basta ? "aiuto" : "qc bocciata"}">${basta ? "" : icona("avviso", "piccola")} Saldo attuale: ${numero(b.saldo).replace("~", "")} crediti${basta ? "" : ": non bastano per tutte le clip"}.</p>` : ""}
    <p class="sottotitolo">${b.crediti != null
      ? (b.ritentativi ? `Fino a ${numero(b.crediti_max)} crediti se il controllo qualità rigira tutto (${b.ritentativi} ${b.ritentativi === 1 ? "tentativo extra" : "tentativi extra"}).` : "")
      : `Per avere la stima, scrivi in <a href="#/impostazioni">Impostazioni</a> quanti crediti costa un secondo di video.`}
      ${configurazione.ffmpeg ? "" : " Senza ffmpeg il controllo qualità e il montaggio vengono saltati."}</p>`;
}

$("#dialogo-genera").addEventListener("close", () => {
  if ($("#dialogo-genera").returnValue === "ok") avvia("/genera", { numeri: numeriDaGirare });
});

async function annullaModifica() {
  const aMano = film.bibbia.ultima_modifica?.a_mano;
  if (!bozzeChiuse()) return;
  if (!aMano && !await chiedi({ titolo: "Annullare l'ultima modifica?", conferma: "Annulla la modifica",
    testo: "Il film torna com'era prima: copione, cast, regia e prompt. Tavole e clip già fatte restano." })) return;
  try {
    const arrivato = await api(urlFilm("/annulla"), { method: "POST" });
    versioneMedia = Date.now();
    ridisegnaFilm(arrivato);
    avvisa(aMano ? "Ritocco annullato." : "Modifica annullata: il film è tornato com'era.", "info");
  } catch (e) { avvisa(e.message); }
}

async function rinomina() {
  const titolo = await chiedi({ titolo: "Rinomina il film", campo: film.bibbia.brief.titolo, conferma: "Rinomina" });
  if (!titolo) return;
  try {
    await api(urlFilm(), { method: "PATCH", body: { titolo } });
    mostraFilm(film.id, film.fase);
  } catch (e) { avvisa(e.message); }
}

async function duplica() {
  try {
    const { id } = await api(urlFilm("/duplica"), { method: "POST" });
    avvisa("Copia creata: puoi cambiarla senza toccare l'originale.", "info");
    vai(`#/film/${encodeURIComponent(id)}/${film.fase}`);
  } catch (e) { avvisa(e.message); }
}

async function elimina() {
  const titolo = film.bibbia.brief.titolo;
  const ok = await chiedi({ titolo: `Eliminare «${titolo}»?`, conferma: "Elimina", pericolo: true,
    testo: "Il film sparisce dall'elenco e finisce nel cestino (cartella output/.cestino), da dove puoi ancora recuperarlo a mano." });
  if (!ok) return;
  try {
    await api(urlFilm(), { method: "DELETE" });
    avvisa(`«${titolo}» spostato nel cestino.`, "info");
    film = null;
    vai("#/");
  } catch (e) { avvisa(e.message); }
}

function stampa() {
  if (film.fase !== "copione") {
    film.fase = "copione";
    history.replaceState(null, "", rottaFilm("copione"));
  }
  disegnaFilm();
  setTimeout(() => window.print(), 100);
}

async function caricaMateriali(bottone) {
  await conAttesa(bottone, async () => {
    const fase = film.fase;
    film = await api(urlFilm("/materiali"), { method: "POST", body: { materiali: materialiInArrivo.map(perServer) } });
    film.fase = fase;
    materialiInArrivo = [];
    materialiDaApplicare = true;
    disegnaFilm();
  });
}

async function togliMateriale(nome) {
  const ok = await chiedi({ titolo: "Togliere questo materiale?", testo: "Il file viene cancellato dal film e la troupe non lo userà più nelle prossime modifiche.", conferma: "Togli", pericolo: true });
  if (!ok) return;
  try {
    ridisegnaFilm(await api(urlFilm(`/materiali/${encodeURIComponent(nome)}`), { method: "DELETE" }));
  } catch (e) { avvisa(e.message); }
}

// ---------------------------------------------------------------------------
// Impostazioni: solo come si lavora. Chi scrive, disegna e gira si sceglie in Modelli.
// ---------------------------------------------------------------------------

let motori = [];

// --- Avanzate: le istruzioni degli agenti ---
let istruzioni = [];
let avanzateAperte = false;
const istruzioniInBozza = new Map(); // chiave -> testo scritto e non ancora salvato

const quanteCambiate = () => { const n = istruzioni.filter((v) => v.cambiata).length; return n ? `${n} ${n === 1 ? "modificata" : "modificate"}` : "originali"; };

function segnoIstruzione(v) {
  return istruzioniInBozza.has(v.chiave) ? "Da salvare" : v.cambiata ? "Modificata" : "";
}

function bloccoAvanzate() {
  if (!istruzioni.length) return "";
  return `<details class="gruppo fisarmonica" id="gruppo-avanzate" ${avanzateAperte ? "open" : ""}>
    <summary><h2 class="titoletto">Avanzate</h2><span class="aiuto">Le istruzioni che riceve ogni agente. Riscrivile come vuoi: valgono dal prossimo lavoro.</span></summary>
    <div class="istruzioni">${Object.entries(Object.groupBy(istruzioni, (v) => v.gruppo)).map(([gruppo, voci]) => `
      <section><h3 class="etichetta">${esc(gruppo)}</h3>${voci.map((v) => `
        <details class="istruzione" data-istruzione="${v.chiave}"><summary><span>${esc(v.nome)}</span><small>${segnoIstruzione(v)}</small></summary>
          <div class="corpo-istruzione">
            <textarea id="istruzione-${v.chiave}" aria-label="Istruzioni: ${esc(v.nome)}" spellcheck="false" maxlength="20000">${esc(istruzioniInBozza.get(v.chiave) ?? v.testo)}</textarea>
            <div class="azioni"><button type="button" class="btn btn-piccolo" data-salva-istruzione ${istruzioniInBozza.has(v.chiave) ? "" : "disabled"}>Salva</button>
              <button type="button" class="btn btn-testo btn-piccolo" data-originale ${v.cambiata || istruzioniInBozza.has(v.chiave) ? "" : "hidden"}>Rimetti l'originale</button></div>
            ${v.fisso ? `<div class="fisso"><p class="aiuto">In fondo Troupe aggiunge sempre questo, per poter leggere la risposta:</p><pre>${esc(v.fisso)}</pre></div>` : ""}
          </div></details>`).join("")}</section>`).join("")}</div></details>`;
}

/** Aggiorna solo la voce toccata: le altre aperte restano come sono. */
function aggiornaIstruzione(box) {
  const v = istruzioni.find((x) => x.chiave === box.dataset.istruzione), bozza = istruzioniInBozza.has(v.chiave);
  $("summary small", box).textContent = segnoIstruzione(v);
  $("[data-salva-istruzione]", box).disabled = !bozza;
  $("[data-originale]", box).hidden = !v.cambiata && !bozza;
  $("#indice [data-sezione='gruppo-avanzate'] small").textContent = quanteCambiate();
}

document.addEventListener("toggle", (e) => { if (e.target.id === "gruppo-avanzate") avanzateAperte = e.target.open; }, true);
document.addEventListener("input", (e) => {
  const box = e.target.closest("[data-istruzione]");
  if (!box) return;
  const v = istruzioni.find((x) => x.chiave === box.dataset.istruzione);
  if (e.target.value === v.testo) istruzioniInBozza.delete(v.chiave); else istruzioniInBozza.set(v.chiave, e.target.value);
  aggiornaIstruzione(box);
});
document.addEventListener("click", async (e) => {
  const b = e.target.closest("[data-salva-istruzione], [data-originale]"), box = b?.closest("[data-istruzione]");
  if (!box) return;
  const campo = $("textarea", box), v = istruzioni.find((x) => x.chiave === box.dataset.istruzione), originale = "originale" in b.dataset;
  if (originale && !v.cambiata) { // non era mai stata salvata: basta togliere la bozza
    istruzioniInBozza.delete(v.chiave);
    campo.value = v.testo;
    return aggiornaIstruzione(box);
  }
  if (originale && !await chiedi({ titolo: "Rimettere le istruzioni originali?", testo: `Quelle che hai scritto per «${v.nome}» si perdono.`, conferma: "Rimetti l'originale" })) return;
  await conAttesa(b, async () => {
    Object.assign(v, await api(`/api/istruzioni/${v.chiave}`, { method: "PUT", body: { testo: originale ? "" : campo.value } }));
    istruzioniInBozza.delete(v.chiave);
    campo.value = v.testo;
    avvisa(v.cambiata ? "Istruzioni salvate: valgono dal prossimo lavoro." : "Rimesse le istruzioni originali.", "info");
  });
  aggiornaIstruzione(box);
});

async function mostraImpostazioni() {
  mostraVista("vista-impostazioni");
  try {
    let campi;
    [campi, motori, istruzioni] = await Promise.all([api("/api/impostazioni"), api("/api/motori"), api("/api/istruzioni").catch(() => [])]);
    disegnaImpostazioni(campi);
  } catch (e) { avvisa(e.message); }
}

const SEGNAPOSTO = { TROUPE_LOCALE_URL: "http://localhost:11434", TROUPE_COMFYUI_URL: "http://127.0.0.1:8188" };

function campoImpostazione(c) {
  return `
    <div class="impostazione">
      <label class="campo" for="campo-${c.chiave}">${esc(c.etichetta)}</label>
      <input ${c.segreta ? 'type="password"' : ""} id="campo-${c.chiave}" name="${c.chiave}" value="${esc(c.valore || "")}" placeholder="${esc(c.segreta && c.impostata ? "Lascia vuoto per tenere quella attuale" : SEGNAPOSTO[c.chiave] || "")}" autocomplete="off" spellcheck="false">
      <span class="aiuto">${esc(c.aiuto)}</span>
    </div>`;
}

/** Pulsanti a scelta unica: per le impostazioni che hanno poche risposte possibili. */
function sceltaUnica(c, opzioni, aiuto = c.aiuto) {
  return `
    <div class="impostazione">
      <span class="campo">${esc(c.etichetta)}</span>
      <div class="segmenti" role="radiogroup" aria-label="${esc(c.etichetta)}" ${c.chiave === "TROUPE_LINGUA" ? 'translate="no"' : ""}>
        ${opzioni.map(([valore, testo, nota]) => `<label><input type="radio" name="${c.chiave}" value="${esc(valore)}" ${String(c.valore) === String(valore) ? "checked" : ""}>
          <span>${esc(testo)}${nota ? `<small class="aiuto">${esc(nota)}</small>` : ""}</span></label>`).join("")}
      </div>
      <span class="aiuto">${esc(aiuto)}</span>
    </div>`;
}

/** Ogni voce compare solo se cambia qualcosa coi modelli scelti adesso. */
function disegnaImpostazioni(campi) {
  const per = Object.fromEntries(campi.map((c) => [c.chiave, c]));
  const con = (chiave, predefinito = "") => ({ ...per[chiave], valore: per[chiave].valore || predefinito });
  const motore = motori.find((m) => m.id === configurazione.motore_video);
  const volte = [["0", "Mai"], ["1", "1 volta"], ["2", "2 volte"], ["3", "3 volte"]];
  const riprese = [
    sceltaUnica(con("TROUPE_PARTI_DA_STORYBOARD", "si"), [["si", "Sì"], ["no", "No"]]),
    configurazione.audio.voci || configurazione.audio.suoni ? sceltaUnica(con("TROUPE_AUDIO", "a-parte"), [["a-parte", "A parte", "consigliato"], ["modello", "Dal modello video", "più veloce, meno controllo"]]) : "",
    motore?.audio ? sceltaUnica(con("TROUPE_QUALITA_VIDEO", "pro"), [["std", "Std", "la più economica"], ["pro", "Pro", "consigliata"], ["4k", "4K", "la più cara"]]) : "",
    motore?.audio ? `<div class="impostazione"><label class="campo" for="campo-labiale">${esc(per.TROUPE_MODELLO_LABIALE.etichetta)}</label>
      <select id="campo-labiale" disabled><option>Leggo i modelli…</option></select><span class="aiuto">${esc(per.TROUPE_MODELLO_LABIALE.aiuto)}</span></div>` : "",
    motore?.id === "troupe" ? sceltaUnica(per.TROUPE_LOCALE_RISOLUZIONE, [["", "Decide Troupe"], ["svelta", "Svelta", "480p"], ["piena", "Piena", "720p"]]) : "",
  ];
  const crediti = per.TROUPE_CREDITI_PER_SECONDO, aPagamento = motore && !motore.stima && !["troupe", "comfyui"].includes(motore.id);
  const gruppi = [
    ["lingua", "Lingua", "", [sceltaUnica({ ...per.TROUPE_LINGUA, valore: LINGUA }, [["it", "Italiano"], ["en", "English"], ["fr", "Français"], ["de", "Deutsch"], ["es", "Español"]])]],
    ["riprese", "Riprese", "Come nascono le clip.", riprese],
    ["controlli", "Controlli", "Quante volte rifare da sola quello che non viene bene. Ogni volta si paga di nuovo.",
      [sceltaUnica(con("TROUPE_RITENTATIVI_TAVOLE", "0"), volte, "Una tavola costa molto meno di una clip."), sceltaUnica(con("TROUPE_RITENTATIVI", "1"), volte)]],
    configurazione.fornitore === "locale" ? ["scrittura", "Scrittura", "Per il modello che gira sul tuo computer.",
      [sceltaUnica(con("TROUPE_LOCALE_CONTESTO", "32768"), [["16384", "16.000", "film corti"], ["32768", "32.000", "consigliata"], ["65536", "64.000"], ["131072", "128.000"]])]] : null,
    ["budget", "Budget", "Quanto puoi spendere al mese per gli agenti che usano una chiave.", [
      sceltaUnica({ ...per.TROUPE_BUDGET_MENSILE, etichetta: "Limite mensile" }, [["", "Nessuno"], ...["5", "10", "20", "50", "100", "200", "500"].map((d) => [d, `$${d}`])], "Serve ad avvisarti: la percentuale in alto si calcola su questo."),
      aPagamento ? `<div class="impostazione"><label class="campo" for="campo-crediti">${esc(crediti.etichetta)}</label>
        <input id="campo-crediti" name="${crediti.chiave}" type="number" inputmode="decimal" min="0" step="0.1" value="${esc(crediti.valore)}"><span class="aiuto">${esc(crediti.aiuto)}</span></div>` : ""]],
  ].filter(Boolean);
  // sotto ogni sezione c'è la scelta attuale: si legge tutto senza scorrere
  const rifa = con("TROUPE_RITENTATIVI", "1").valore, limite = per.TROUPE_BUDGET_MENSILE.valore;
  const ora = {
    lingua: { it: "Italiano", en: "English", fr: "Français", de: "Deutsch", es: "Español" }[LINGUA],
    riprese: con("TROUPE_PARTI_DA_STORYBOARD", "si").valore === "si" ? "dalle tavole" : "senza tavole",
    controlli: rifa === "0" ? "spenti" : rifa === "1" ? "1 volta" : `${rifa} volte`,
    scrittura: `${Math.round(con("TROUPE_LOCALE_CONTESTO", "32768").valore / 1024)}k token`,
    budget: limite ? `$${limite} al mese` : "senza limite",
  };
  $("#vista-impostazioni").innerHTML = `
    <div class="impostazioni">
      <div class="testa-impostazioni">
        <h1 class="titolone">Impostazioni</h1>
        <p class="sottotitolo">Come lavora la troupe. Account e chiavi stanno in <a href="#/modelli">Modelli</a>.</p>
        <nav class="schede piene" id="indice" data-scorre="impostazioni" aria-label="Sezioni">${[...gruppi.map(([id, nome]) => [`gruppo-${id}`, nome, ora[id]]), ["riepilogo-consumi", "Spesa", ""], ...(istruzioni.length ? [["gruppo-avanzate", "Avanzate", quanteCambiate()]] : [])]
          .map(([id, nome, valore]) => `<button type="button" class="scheda" data-sezione="${id}"><span>${nome}</span><small>${esc(valore)}</small></button>`).join("")}</nav>
      </div>
      <div class="corpo-impostazioni">
        <form id="form-impostazioni">
          ${gruppi.map(([id, nome, spiega, voci]) => `
            <section class="gruppo" id="gruppo-${id}">
              <div><h2 class="titoletto">${nome}</h2>${spiega ? `<p class="aiuto">${spiega}</p>` : ""}</div>
              ${voci.join("")}
            </section>`).join("")}
          <div class="salva"><button class="btn btn-primario" type="submit">Salva le impostazioni</button></div>
        </form>
        <section class="gruppo" id="riepilogo-consumi" aria-live="polite"></section>
        ${bloccoAvanzate()}
      </div>
    </div>`;
  if (motore?.audio) caricaLabiale(motore.id, per.TROUPE_MODELLO_LABIALE.valore || "seedance_2_0_mini");
  caricaConsumi();
  segnaSezione();
}

/** L'indice segna la sezione che si sta leggendo; in fondo alla pagina è sempre l'ultima. */
function segnaSezione(scelta) {
  const voci = [...document.querySelectorAll("#indice [data-sezione]")];
  if (!voci.length || $("#vista-impostazioni").hidden) return;
  const soglia = parseFloat(getComputedStyle(document.documentElement).scrollPaddingTop) + 40;
  const inFondo = scrollY > 0 && innerHeight + scrollY >= document.documentElement.scrollHeight - 2;
  const ora = scelta || (inFondo ? voci.at(-1) : voci.findLast((v) => { const r = document.getElementById(v.dataset.sezione).getBoundingClientRect(); return r.height && r.top <= soglia; }) || voci[0]);
  if (ora.hasAttribute("aria-current")) return;
  voci.forEach((v) => v === ora ? v.setAttribute("aria-current", "true") : v.removeAttribute("aria-current"));
  scorri($("#indice"));
}
let arrivo = 0; // mentre si va alla sezione premuta, l'indice resta su quella
const rilegge = () => { if (Date.now() > arrivo) segnaSezione(); };
addEventListener("scroll", rilegge, { passive: true });
new ResizeObserver(rilegge).observe(document.body); // la pagina si allunga mentre arrivano i dati

async function caricaLabiale(motore, attuale) {
  const campo = $("#campo-labiale");
  try {
    const voci = (await api(`/api/motori/${motore}/modelli`)).video.filter((m) => m.voce);
    campo.innerHTML = `<option value="no">Nessuno: voce sopra la clip</option>${voci.map((m) => `<option value="${esc(m.id)}">${esc(m.nome)}</option>`).join("")}`;
    campo.value = attuale;
    campo.name = "TROUPE_MODELLO_LABIALE"; // senza elenco non si salva niente
    campo.disabled = false;
  } catch (e) { campo.innerHTML = `<option>${esc(e.message)}</option>`; }
}

document.addEventListener("submit", async (e) => {
  if (e.target.id !== "form-impostazioni") return;
  e.preventDefault();
  const valori = Object.fromEntries(new FormData(e.target));
  await conAttesa(e.submitter, async () => {
    await api("/api/impostazioni", { method: "PUT", body: { valori } });
    if (valori.TROUPE_LINGUA !== LINGUA) return location.reload();
    await caricaStato();
    const y = scrollY;
    disegnaImpostazioni(await api("/api/impostazioni")); // l'indice mostra le scelte nuove
    scrollTo({ top: y });
    avvisa("Impostazioni salvate.", "info");
  });
});

// ---------------------------------------------------------------------------
// Modelli: tre scelte in fila. Il mestiere, come ci si accede, di chi è il modello.
// La cornice si disegna una volta sola: cambiando scheda cambia solo quello che c'è dentro.
// ---------------------------------------------------------------------------

const MESTIERI = {
  scrittura: { nome: "Scrittura", nessuno: "Gli agenti non hanno ancora un modello.", usa: "Lo usano gli agenti", fatto: "Da adesso gli agenti scrivono con questo modello.", qualita: "meglio scrive",
    vuoto: "Nessun modello con questo nome nel formato giusto (GGUF). Prova con meno parole, per esempio «qwen»." },
  immagini: { nome: "Immagini", nessuno: "Nessuno disegna ancora le tavole.", usa: "Disegna le tavole", fatto: "Da adesso le tavole le disegna questo modello.", qualita: "più è fedele",
    vuoto: "Niente che Troupe sappia far girare. Per le immagini funzionano FLUX.2 klein e Z-Image Turbo, anche nelle varianti di altri autori." },
  video: { nome: "Video", nessuno: "Nessuno gira ancora le clip.", usa: "Gira le clip", fatto: "Da adesso le clip le gira questo modello.", qualita: "più è fedele",
    vuoto: "Niente che Troupe sappia far girare. Per i video funzionano LTX-2.5, Wan 2.2, FastWan 2.2 e AniSora 3.2, anche nelle varianti di altri autori." },
  voci: { audio: true, nome: "Voci", nessuno: "Nessuno dà la voce ai personaggi: resta quella della clip, se il modello video la fa.", usa: "Fa le voci", fatto: "Da adesso le voci le fa questo modello.", spento: "Le voci a parte sono spente." },
  suoni: { audio: true, nome: "Suoni", nessuno: "Nessuno fa i suoni d'ambiente: restano quelli della clip, se il modello video li fa.", usa: "Fa i suoni", fatto: "Da adesso i suoni li fa questo modello.", spento: "I suoni a parte sono spenti." },
  musica: { audio: true, nome: "Musica", nessuno: "Nessuno compone ancora la musica.", usa: "Compone la musica", fatto: "Da adesso la musica la compone questo modello.", spento: "Nessuno compone più la musica.",
    senza: "Nessun abbonamento offre ancora la musica qui. Falla sul tuo computer o con una API." },
};
let ultimoAudio = "voci"; // Audio è una scheda sola con dentro tre mestieri
const suonaMestiere = () => Boolean(MESTIERI[mestiere].audio);
const ACCESSI = {
  locale: { nome: "Sul tuo computer", spiega: () => `Gratis, si scaricano e girano qui.${archivio ? ` Hai ${archivio.memoria ? `${Math.round(archivio.memoria / 2 ** 30)} GB di memoria e ` : ""}${gb(archivio.libero)} liberi sul disco.` : ""}` },
  abbonamento: { nome: "Abbonamento", spiega: () => mestiere === "scrittura" ? "Usi il piano che paghi già, senza chiavi." : "Entri col tuo account e usi i crediti del piano che hai già." },
  api: { nome: "API", spiega: () => "Incolli una chiave e paghi solo quello che usi." },
};
const POCHI = 6; // quanti modelli si vedono prima di «Mostra tutti»

let mestiere = "scrittura", accesso = "locale";
let archivio = null;
const servizi = {};         // "video/api" -> servizi con i loro modelli
const popolari = {};        // mestiere -> i più scaricati
const marcaAperta = {};          // "video/api" -> la marca che si sta guardando
let trovati = null;         // { testo, voci } della ricerca su Hugging Face
let versioniAperte = {};    // repo -> dettagli, oppure "attesa"
let tutti = false, filtro = "";
let campiProgrammi = null;  // indirizzi di Ollama e ComfyUI
let archivioMuto = false;
let sondaggioModelli = null, sondaggioAccesso = null;

const dove = () => `${mestiere}/${accesso}`;
const gb = (byte) => `${(byte / 1e9).toLocaleString(LOCALE, { maximumFractionDigits: byte < 1e10 ? 1 : 0 })} GB`;
const CI_STA = { si: "ci sta comodo", limite: "al limite della memoria", no: "troppo grande per questo computer" };
const adatto = (v) => v ? `<span class="adatto ${v}">${CI_STA[v]}</span>` : "";
const fatto = (testo) => `<span class="gia">${icona("fatto", "piccola")} ${testo}</span>`;

/** Ridisegna solo se è cambiato qualcosa: niente sfarfallii, e il fuoco resta dov'era. */
function metti(el, html) {
  if (!el || el.dataset.html === html) return;
  const chi = el.contains(document.activeElement) ? document.activeElement : null;
  const segno = chi?.id ? `#${CSS.escape(chi.id)}` : chi?.dataset.marca ? `[data-marca="${CSS.escape(chi.dataset.marca)}"]` : null;
  const scritto = chi?.matches("input") ? [chi.value, chi.selectionStart] : null;
  el.innerHTML = html;
  el.dataset.html = html;
  const nuovo = segno && $(segno, el);
  nuovo?.focus({ preventScroll: true });
  if (nuovo && scritto) { nuovo.value = scritto[0]; if (scritto[1] != null) nuovo.setSelectionRange(scritto[1], scritto[1]); }
}

async function mostraModelli(quale, come) {
  if ($("#vista-modelli").hidden) mostraVista("vista-modelli");
  if (!$("#marche")) $("#vista-modelli").innerHTML = `
    <div class="testa-modelli">
      <h1 class="titolone">Modelli</h1>
      <p class="sottotitolo">Scegli chi scrive, chi disegna, chi gira e chi dà voce e musica. Ogni mestiere può avere un modello diverso.</p>
    </div>
    <section id="modelli-scaricamenti" aria-label="Scaricamenti"></section>
    <div class="barra-schede"><nav class="schede piene" id="mestieri" data-scorre="modelli" aria-label="Mestiere"></nav><nav class="segmenti" id="mestieri-audio" aria-label="Che audio"></nav></div>
    <p class="adesso" id="modello-adesso"></p>
    <div class="accessi"><nav class="segmenti" id="accessi" aria-label="Come accedere ai modelli"></nav><p class="aiuto" id="accesso-spiega"></p></div>
    <div class="scelta"><nav class="marche" id="marche" aria-label="Di chi è il modello"></nav><div class="pannello" id="pannello" aria-live="polite"></div></div>`;
  const primo = !archivio;
  if (primo) await aggiornaArchivio();
  const nuovo = MESTIERI[quale] ? quale : mestiere;
  const nuovoAccesso = ACCESSI[come] ? come : quale ? accesso : archivio?.adesso[nuovo]?.accesso || accesso;
  if (nuovo !== mestiere || nuovoAccesso !== accesso) { tutti = false; filtro = ""; trovati = null; }
  mestiere = nuovo;
  if (suonaMestiere()) ultimoAudio = mestiere;
  accesso = nuovoAccesso;
  disegnaModelli();
  aggiornaArchivio();
  await caricaScelta(mestiere, accesso);
  // il resto si prepara intanto, così passare da una scheda all'altra è immediato
  if (primo) for (const m of Object.keys(MESTIERI)) for (const a of Object.keys(ACCESSI)) await caricaScelta(m, a);
}

/** Senza `forza` quello già letto resta valido. */
async function caricaScelta(m, a, forza = false) {
  const qui = `${m}/${a}`;
  const lavori = [];
  if (forza || !servizi[qui]) lavori.push(api(`/api/archivio/servizi?tipo=${m}&accesso=${a}`).then((v) => { servizi[qui] = v; }));
  if (a === "locale" && !popolari[m]) lavori.push(api(`/api/archivio/cerca?tipo=${m}`).then((v) => { popolari[m] = v; }));
  if (!lavori.length) return;
  for (const esito of await Promise.allSettled(lavori)) if (esito.status === "rejected" && qui === dove()) avvisa(esito.reason.message);
  servizi[qui] ||= [];
  if (a === "locale") popolari[m] ||= [];
  if (qui === dove()) disegnaModelli();
}

async function aggiornaArchivio() {
  clearTimeout(sondaggioModelli);
  try { archivio = await api("/api/archivio"); archivioMuto = false; } catch (e) {
    // il Mac in stop o Troupe che riparte: si riprova da soli, se no gli scaricamenti sembrano fermi per sempre
    if (!archivioMuto) avvisa("Troupe non risponde: riprovo da solo.");
    archivioMuto = true;
    if (!$("#vista-modelli").hidden) sondaggioModelli = setTimeout(aggiornaArchivio, 3000);
    return;
  }
  if ($("#vista-modelli").hidden) return;
  disegnaModelli();
  if (archivio.scaricamenti.some((s) => ["in_corso", "in_coda"].includes(s.stato))) sondaggioModelli = setTimeout(aggiornaArchivio, 1000);
}

function disegnaModelli() {
  if (!$("#marche")) return;
  const link = (id, nome, attivo, percorso, classe = "") => `<a ${classe} href="#/modelli/${percorso}" ${attivo ? 'aria-current="page"' : ""}>${nome}</a>`;
  // sotto ogni mestiere c'è chi lo fa adesso
  const chi = (id) => !archivio ? "" : `<small>${esc(archivio.adesso[id]?.nome || "nessuno")}</small>`;
  metti($("#mestieri"), Object.entries(MESTIERI).filter(([, m]) => !m.audio).map(([id, m]) => link(id, `<span>${m.nome}</span>${chi(id)}`, id === mestiere, `${id}/${accesso}`, 'class="scheda"')).join("")
    + link("audio", `<span>Audio</span>${chi(suonaMestiere() ? mestiere : ultimoAudio)}`, suonaMestiere(), `${ultimoAudio}/${accesso}`, 'class="scheda"'));
  scorri($("#mestieri"));
  metti($("#mestieri-audio"), suonaMestiere() ? Object.entries(MESTIERI).filter(([, m]) => m.audio).map(([id, m]) => link(id, `<span>${m.nome}</span>`, id === mestiere, `${id}/${accesso}`)).join("") : "");
  metti($("#accessi"), Object.entries(ACCESSI).map(([id, a]) => link(id, `<span>${a.nome}</span>`, id === accesso, `${mestiere}/${id}`)).join(""));
  metti($("#accesso-spiega"), ACCESSI[accesso].spiega());
  const ora = archivio?.adesso[mestiere];
  metti($("#modello-adesso"), !archivio ? "" : ora ? `<span>In uso: <strong>${esc(ora.nome)}</strong>, ${esc(ora.dove)}.</span>${suonaMestiere() ? ` <button class="btn btn-testo btn-piccolo" data-modello="usa-servizio" data-motore="no" data-id="">Non usarlo più</button>` : ""}` : `${MESTIERI[mestiere].nessuno} Scegline uno e premi Usa.`);
  disegnaScaricamenti();

  const gruppi = archivio ? gruppiDi() : null;
  if (!gruppi) {
    metti($("#marche"), "");
    return metti($("#pannello"), `<p class="vuoto">Leggo i modelli disponibili…</p>`);
  }
  const scelto = gruppi.find((g) => g.id === marcaAperta[dove()]) || gruppi.find((g) => g.usato) || gruppi.find((g) => g.pronto) || gruppi[0];
  metti($("#marche"), gruppi.map((g) => `<button type="button" data-marca="${esc(g.id)}" ${!trovati && g === scelto ? 'aria-current="true"' : ""}>
      <span>${esc(g.nome)}</span><small>${g.usato ? `${icona("fatto", "piccola")} in uso` : esc(g.nota || "")}</small></button>`).join("")
    + (accesso === "locale" && !suonaMestiere() ? `<form id="form-modelli" role="search"><input type="search" id="cerca-modelli" placeholder="Cerca un modello" aria-label="Cerca un modello su Hugging Face"></form>` : ""));
  metti($("#pannello"), trovati ? risultati() : scelto ? scelto.disegna() : `<p class="vuoto">${MESTIERI[mestiere].senza || "Qui non c'è ancora niente."}</p>`);
}

// --- Le marche e cosa c'è dentro ------------------------------------------------

function gruppiDi() {
  const elenco = servizi[dove()];
  if (!elenco) return null;
  if (accesso === "locale") return gruppiLocali(elenco);
  if (mestiere === "scrittura" || suonaMestiere()) return elenco.map((s) => ({ id: s.motore, nome: s.nome, usato: Boolean(s.in_uso), pronto: s.collegato,
    nota: s.collegato ? "collegato" : "", disegna: () => testaServizio(s) + modelliServizio(s, s.modelli) }));
  const gruppi = elenco.flatMap((s) => {
    const marche = new Map();
    for (const m of s.modelli) {
      const nome = marcaDi(m.nome), chiave = nome.toLowerCase().replace(/[\s-]/g, "");
      if (!marche.has(chiave)) marche.set(chiave, { nome, voci: [] });
      marche.get(chiave).voci.push(m);
    }
    if (!marche.size) return [{ id: s.motore, nome: s.nome, disegna: () => testaServizio(s) }];
    return [...marche.values()].sort((a, b) => b.voci.length - a.voci.length).map(({ nome: marca, voci }) => {
      const nome = voci.length > 1 ? marca : voci[0].nome.split(" · ")[0]; // da solo, meglio il nome intero: «Z Image», non «Z»
      voci.sort((a, b) => (b.id === s.in_uso) - (a.id === s.in_uso) || versioneDi(b.nome) - versioneDi(a.nome));
      return { id: `${s.motore}/${nome}`, nome, usato: voci.some((m) => m.id === s.in_uso), nota: voci.length > 1 ? String(voci.length) : "",
        disegna: () => testaServizio(s) + modelliServizio(s, voci) };
    });
  });
  if (accesso === "abbonamento") gruppi.push({ id: "a-mano", nome: "A mano", usato: archivio.adesso[mestiere]?.motore === "manuale", disegna: () => `
    <h2>A mano</h2><p class="aiuto">Troupe prepara i prompt, tu generi dove vuoi (per esempio sul sito, dove valgono le generazioni illimitate del piano) e ricarichi i file.</p>
    <div>${archivio.adesso[mestiere]?.motore === "manuale" ? fatto("in uso") : `<button class="btn btn-piccolo btn-primario" data-modello="usa-servizio" data-motore="manuale" data-id="">Lavora a mano</button>`}</div>` });
  return gruppi;
}

function marcaDi(nome) {
  const parole = nome.split(" · ")[0].split(" ");
  return ["Google", "Happy", "Ad", "Property", "Nano"].includes(parole[0]) ? parole.slice(0, 2).join(" ") : parole[0];
}
const versioneDi = (nome) => parseFloat(nome.match(/\d+(\.\d+)?/)?.[0] || 0);

/** Cosa sa fare un modello di un servizio, per quanto lo dice il suo catalogo. */
function capacita(m) {
  if (mestiere === "scrittura" || suonaMestiere()) return m.nota || (m.id !== m.nome ? m.id : "");
  return [m.durate?.length ? `fino a ${m.durate.at(-1)} secondi` : "", mestiere === "video" && m.da_immagine ? "parte dalla tavola" : "",
    m.fine ? "arriva a un'immagine finale" : "", m.riferimenti ? "copia volti dalle foto" : "", m.voce ? "muove le labbra" : ""].filter(Boolean).join(", ");
}

function testaServizio(s) {
  const saldo = s.saldo != null ? `, ${Number(s.saldo).toLocaleString(LOCALE)} crediti` : "";
  const guida = s.guida ? `<a href="${esc(s.guida)}" target="_blank" rel="noopener">` : "";
  const chiavi = s.chiavi.map((c) => {
    const campo = `<form class="chiave" data-chiave="${esc(c.variabile)}">
      <label class="campo" for="chiave-${esc(c.variabile)}">${esc(c.etichetta)}</label>
      <div><input type="password" id="chiave-${esc(c.variabile)}" autocomplete="off" required placeholder="Incolla qui la chiave">
        <button class="btn ${s.collegato ? "" : "btn-primario"}">Salva</button></div>
      <span class="aiuto">${guida ? `La crei ${guida}sul sito di ${esc(s.nome)}</a>. Resta su questo computer.` : esc(c.aiuto)}</span></form>`;
    return s.collegato ? `<details ${s.errore ? "open" : ""}><summary>Cambia chiave</summary>${campo}
      <button class="btn btn-testo btn-piccolo btn-pericolo" data-cancella="${esc(c.variabile)}">Rimuovi la chiave</button></details>` : campo;
  }).join("");
  return `<div class="testa-servizio"><h2>${esc(s.nome)}</h2>${s.collegato ? fatto(`collegato${saldo}`) : ""}
      ${s.accedi ? `<button class="btn btn-piccolo ${s.collegato ? "btn-testo" : "btn-primario"}" data-accedi-motore="${esc(s.motore)}">${s.collegato ? "Cambia account" : "Collegati"}</button>` : ""}</div>
    ${s.testo && mestiere === "scrittura" ? `<p class="aiuto">${esc(s.testo)}</p>` : ""}
    ${s.installa ? `<p>Serve ${esc(s.installa)}, il programma ufficiale, che qui non c'è ancora. ${guida}Come si installa</a>. Poi torna qui e premi Collegati.</p>` : ""}
    ${s.errore ? `<p class="errore-servizio">${esc(s.errore)}</p>` : ""}${chiavi}`;
}

function modelliServizio(s, voci) {
  const cercate = voci.filter((m) => `${m.nome} ${m.id}`.toLowerCase().includes(filtro.toLowerCase()));
  const viste = tutti || filtro ? cercate.slice(0, 60) : [...cercate].sort((a, b) => (b.id === s.in_uso) - (a.id === s.in_uso)).slice(0, POCHI);
  if (!voci.length) return "";
  return `${voci.length > 12 ? `<input type="search" id="filtro-modelli" value="${esc(filtro)}" placeholder="Cerca fra ${voci.length} modelli" aria-label="Cerca fra i modelli">` : ""}
    <ul class="voci">${viste.map((m) => `<li>
      <div class="modello-dati"><strong>${esc(m.nome.replaceAll(" · ", ", "))}</strong><span>${esc(capacita(m))}</span></div>
      <div class="modello-azioni">${m.id === s.in_uso ? fatto(MESTIERI[mestiere].usa)
        : s.collegato ? `<button class="btn btn-piccolo" data-modello="usa-servizio" data-motore="${esc(s.motore)}" data-id="${esc(m.id)}" aria-label="Usa ${esc(m.nome)}">Usa</button>` : ""}</div></li>`).join("")}</ul>
    ${!cercate.length ? `<p class="vuoto">Nessun modello con questo nome.</p>` : ""}
    ${!tutti && !filtro && cercate.length > POCHI ? `<button class="btn btn-testo btn-piccolo" data-mostra-tutti>Mostra tutti e ${cercate.length}</button>` : ""}`;
}

function gruppiLocali(altriProgrammi) {
  const per = new Map();
  const gruppo = (nome) => per.get(nome) || per.set(nome, { miei: [], consigliati: [], altri: [] }).get(nome);
  for (const m of archivio.consigliati) if (m.tipo === mestiere && !archivio.modelli.some((x) => x.id === `${m.repo}/${m.file}`)) gruppo(m.gruppo).consigliati.push(m);
  for (const m of archivio.modelli) if (m.tipo === mestiere) gruppo(m.gruppo).miei.push(m);
  const noti = new Set(archivio.consigliati.map((m) => m.repo));
  for (const m of popolari[mestiere] || []) if (!noti.has(m.repo)) gruppo(m.gruppo).altri.push(m);
  const resto = per.get("Altri");
  per.delete("Altri");
  if (resto) per.set("Altri", resto);
  const gruppi = [...per].map(([nome, g]) => ({ id: nome, nome, usato: g.miei.some((m) => m.id === archivio.in_uso[mestiere]), pronto: g.miei.length, nota: g.miei.length ? "scaricato" : "",
    disegna: () => `<h2>${esc(nome)}</h2>
      ${g.miei.length ? `<h3>Già scaricati</h3><ul class="voci">${g.miei.map(rigaMia).join("")}</ul>` : ""}
      ${g.consigliati.length ? `${g.miei.length ? "<h3>Da scaricare</h3>" : ""}<ul class="voci">${g.consigliati.map(rigaConsigliata).join("")}</ul>` : ""}
      ${g.altri.length ? `<h3>${g.consigliati.length ? "Di altri autori" : "Da scaricare"}</h3><ul class="voci">${g.altri.slice(0, tutti ? 30 : 4).map(rigaTrovata).join("")}</ul>
        ${!tutti && g.altri.length > 4 ? `<button class="btn btn-testo btn-piccolo" data-mostra-tutti>Mostra tutti e ${g.altri.length}</button>` : ""}` : ""}
      ${mestiere === "video" ? `<p class="aiuto nota-chiusi">Kling, Veo e Seedance non si possono scaricare: chi li fa non pubblica i file. Si usano con un <a href="#/modelli/video/abbonamento">abbonamento</a> o una <a href="#/modelli/video/api">API</a>.</p>` : ""}` }));
  if (!suonaMestiere()) gruppi.push({ id: "programmi", nome: mestiere === "scrittura" ? "Ollama e altri" : "ComfyUI", usato: altriProgrammi.some((s) => s.in_uso), disegna: () => disegnaProgrammi(altriProgrammi) });
  return gruppi;
}

const rigaMia = (m) => `<li>
  <div class="modello-dati"><strong>${esc(m.nome)}</strong>
    <span>${[gb(m.byte), mestiere !== "scrittura" ? "" : m.vede ? "guarda le immagini" : "solo testo", esc(m.licenza)].filter(Boolean).join(", ")}</span>${adatto(m.ci_sta)}</div>
  <div class="modello-azioni">
    ${m.id === archivio.in_uso[mestiere] ? fatto(MESTIERI[mestiere].usa) : `<button class="btn btn-piccolo btn-primario" data-modello="usa" data-id="${esc(m.id)}">Usa</button>`}
    <button class="btn btn-testo btn-piccolo btn-pericolo" data-modello="elimina" data-id="${esc(m.id)}" data-nome="${esc(m.nome)}" aria-label="Elimina ${esc(m.nome)}">${icona("cestino", "piccola")}</button>
  </div></li>`;

const bottoneVersioni = (repo, testo) => {
  const v = versioniAperte[repo];
  return `<button class="btn btn-piccolo btn-testo ${v === "attesa" ? "attesa" : ""}" data-modello="versioni" data-repo="${esc(repo)}" aria-expanded="${Boolean(v && v !== "attesa")}">${v && v !== "attesa" ? "Chiudi" : testo}</button>`;
};
const versioniDi = (repo) => (versioniAperte[repo] && versioniAperte[repo] !== "attesa" ? elencoVersioni(versioniAperte[repo]) : "");

const rigaConsigliata = (m) => `<li>
  <div class="modello-dati"><strong>${esc(m.nome)}${m.ci_sta === "no" ? "" : ` <span class="consigliata">consigliato</span>`}</strong><span>${esc(m.nota)}${m.licenza ? ` Licenza ${esc(m.licenza)}.` : ""}</span>${adatto(m.ci_sta)}</div>
  <div class="modello-azioni">${bottoneScarica(m.repo, m.file, m.byte, m.ci_sta, m.ci_sta === "si", m.manca)}${suonaMestiere() ? "" : bottoneVersioni(m.repo, "Altre versioni")}</div>${suonaMestiere() ? "" : versioniDi(m.repo)}</li>`;

const rigaTrovata = (m) => {
  const [autore, nome] = m.repo.split("/");
  return `<li>
  <div class="modello-dati"><strong>${esc(nome.replace(/-GGUF$/i, ""))}</strong>
    <span>${[`di ${esc(autore)}`, m.vede ? "guarda le immagini" : "", `${token(m.scaricato)} scaricamenti`, m.riservato ? "chiede di accettare condizioni su Hugging Face" : ""].filter(Boolean).join(", ")}</span></div>
  <div class="modello-azioni">${bottoneVersioni(m.repo, "Scegli la versione")}</div>${versioniDi(m.repo)}</li>`;
};

function risultati() {
  return `<div class="testa-servizio"><h2>«${esc(trovati.testo)}» su Hugging Face</h2><button class="btn btn-testo btn-piccolo" data-chiudi-ricerca>Chiudi la ricerca</button></div>
    ${!trovati.voci ? `<p class="vuoto">Cerco…</p>` : trovati.voci.length ? `<ul class="voci">${trovati.voci.map(rigaTrovata).join("")}</ul>` : `<p class="vuoto">${MESTIERI[mestiere].vuoto}</p>`}`;
}

/** Ollama, LM Studio e ComfyUI: per chi li usa già. */
function disegnaProgrammi(elenco) {
  const scrive = mestiere === "scrittura";
  if (!campiProgrammi) {
    api("/api/impostazioni").then((c) => { campiProgrammi = Object.fromEntries(c.map((x) => [x.chiave, x])); disegnaModelli(); }).catch((e) => avvisa(e.message));
    return `<p class="vuoto">Un attimo…</p>`;
  }
  const campi = scrive ? ["TROUPE_LOCALE_URL", "TROUPE_LOCALE_CHIAVE"] : ["TROUPE_COMFYUI_URL"];
  const voci = elenco.map((s) => modelliServizio(s, s.modelli)).join("");
  if (!scrive) setTimeout(caricaFlussi);
  return `<h2>${scrive ? "Ollama, LM Studio e altri" : "ComfyUI"}</h2>
    <p class="aiuto">${scrive ? "Se hai già un programma che fa girare i modelli, Troupe può usare i suoi." : "Se lo usi già: esporta un flusso con «File → Export (API)» e aggiungilo qui. Ogni flusso diventa un modello."}</p>
    ${voci || `<p class="vuoto">${scrive ? "Non risponde nessun programma a questo indirizzo." : "Ancora nessun flusso pronto per questo mestiere."}</p>`}
    ${scrive ? "" : `<div class="impostazione"><div><label class="btn">${icona("carica")} Aggiungi un flusso<input type="file" class="nascosto" id="campo-flussi" accept=".json,application/json" multiple></label></div><div id="elenco-flussi"></div></div>`}
    <details><summary>Indirizzo del programma</summary><form id="form-programmi" class="chiave">${campi.map((c) => campoImpostazione(campiProgrammi[c])).join("")}<div><button class="btn">Salva</button></div></form></details>`;
}

async function caricaFlussi() {
  const elenco = $("#elenco-flussi");
  if (!elenco) return;
  try {
    const c = await api("/api/motori/comfyui/modelli");
    const riga = (nome, nota) => `<li><span><strong>${esc(nome)}</strong> <small class="aiuto">${esc(nota)}</small></span>
      <button type="button" class="btn btn-testo btn-piccolo btn-pericolo" data-togli-flusso="${esc(nome)}">Togli</button></li>`;
    const righe = [...c.video.map((m) => riga(m.nome, "video")), ...c.immagini.map((m) => riga(m.nome, "immagini")), ...c.scartati.map((f) => riga(f.nome, `non si può usare: ${f.errore}`))];
    metti(elenco, righe.length ? `<ul class="flussi">${righe.join("")}</ul>` : "");
  } catch (e) { elenco.textContent = e.message; }
}

async function aggiungiFlussi(campo) {
  for (const file of campo.files) {
    try {
      const { nome, tipo } = await api("/api/flussi", { method: "POST", body: { nome: file.name, contenuto: await file.text() } });
      avvisa(`Flusso «${nome}» aggiunto: lo trovi tra i modelli per ${tipo === "video" ? "le clip" : "lo storyboard"}.`, "info");
    } catch (e) { avvisa(e.message); }
  }
  campo.value = "";
  await flussiCambiati();
}

async function flussiCambiati() {
  await Promise.all([caricaScelta("immagini", "locale", true), caricaScelta("video", "locale", true)]);
  caricaFlussi();
}

// --- Scaricamenti e versioni -----------------------------------------------------

function disegnaScaricamenti() {
  const elenco = archivio?.scaricamenti || [];
  metti($("#modelli-scaricamenti"), elenco.length ? `
    <h2 class="titoletto">In arrivo</h2>
    <ul class="modelli">${elenco.map((s) => `
      <li data-scaricamento="${esc(s.id)}">
        <div class="modello-dati"><strong>${esc(s.nome)}</strong><span data-avanzamento></span>
          <div class="barra-grande" role="progressbar" aria-label="Scaricamento di ${esc(s.nome)}" aria-valuemin="0" aria-valuemax="100"><i></i></div></div>
        <div class="modello-azioni">${s.stato === "in_corso"
          ? `<button class="btn btn-piccolo" data-modello="ferma" data-id="${esc(s.id)}">Ferma</button>`
          : s.stato === "in_coda" ? `<button class="btn btn-piccolo" data-modello="anticipa" data-id="${esc(s.id)}">Scarica prima</button>
             <button class="btn btn-testo btn-piccolo" data-modello="ferma" data-id="${esc(s.id)}">Togli dalla coda</button>`
          : `<button class="btn btn-piccolo btn-primario" data-modello="scarica" data-repo="${esc(s.repo)}" data-file="${esc(s.file)}">Riprendi</button>
             <button class="btn btn-testo btn-piccolo btn-pericolo" data-modello="butta" data-id="${esc(s.id)}">Rinuncia</button>`}</div>
      </li>`).join("")}</ul>` : "");
  elenco.forEach(aggiornaBarra);
}

const passi = {}; // id -> quanto era arrivato negli ultimi secondi
/** «2,2 MB al secondo, circa 35 minuti»: un file grande sembra fermo, se si guarda solo quanti GB sono arrivati. */
function andatura(s) {
  const ora = Date.now(), p = passi[s.id] ||= [], prima = p.at(-1);
  if (prima && (s.fatti < prima.fatti || s.fatti - prima.fatti > 5e8 * Math.max(1, (ora - prima.ora) / 1000))) p.length = 0; // un file nuovo o una ripresa, non velocità
  if (ora - (p.at(-1)?.ora ?? 0) > 500) p.push({ ora, fatti: s.fatti });
  while (p.length > 2 && ora - p[0].ora > 20000) p.shift();
  const secondi = (ora - p[0].ora) / 1000, alSecondo = (s.fatti - p[0].fatti) / secondi;
  if (secondi < 4) return "";
  if (alSecondo < 1000) return secondi < 15 ? "" : ", in attesa della rete";
  const minuti = Math.ceil((s.byte - s.fatti) / alSecondo / 60);
  const manca = minuti < 60 ? `circa ${minuti} ${minuti === 1 ? "minuto" : "minuti"}` : `circa ${(minuti / 60).toLocaleString(LOCALE, { maximumFractionDigits: 1 })} ore`;
  return `, ${(alSecondo / 1e6).toLocaleString(LOCALE, { maximumFractionDigits: 1 })} MB al secondo, ${manca}`;
}

function aggiornaBarra(s) {
  const riga = $(`[data-scaricamento="${CSS.escape(s.id)}"]`);
  if (!riga) return;
  const quota = Math.min(100, (s.fatti / s.byte) * 100);
  $(".barra-grande i", riga).style.width = `${quota}%`;
  $(".barra-grande", riga).setAttribute("aria-valuenow", Math.round(quota));
  $("[data-avanzamento]", riga).textContent = testoScaricamento(s);
}

function testoScaricamento(s) {
  return s.stato === "errore" ? `Si è fermato: ${s.errore}`
    : s.stato === "fermo" ? `In pausa a ${gb(s.fatti)} su ${gb(s.byte)}`
    : s.stato === "in_coda" ? `In coda${s.fatti ? `, già arrivati ${gb(s.fatti)} su ${gb(s.byte)}` : `, ${gb(s.byte)}`}`
    : s.ferma ? (s.cede ? "Cedo il posto…" : "Mi fermo…")
    : s.fase === "motore" ? "Preparo il programma che lo fa girare…"
    : s.fase === "controllo" ? "Controllo che sia arrivato intero…"
    : `${(s.fatti / 1e9).toLocaleString(LOCALE, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} GB su ${gb(s.byte)}${andatura(s)}`;
}

function bottoneScarica(repo, file, byte, ciSta, principale, manca = byte) {
  const id = `${repo}/${file}`;
  if (archivio.modelli.some((m) => m.id === id)) return fatto("ce l'hai");
  if (archivio.scaricamenti.some((s) => s.id === id && s.stato === "in_coda")) return `<span class="aiuto">in coda</span>`;
  if (archivio.scaricamenti.some((s) => s.id === id)) return `<span class="aiuto">in arrivo</span>`;
  return `<button class="btn btn-piccolo ${principale ? "btn-primario" : ""}" data-modello="scarica" data-repo="${esc(repo)}" data-file="${esc(file)}" data-ci-sta="${ciSta}">${icona("scarica", "piccola")} Scarica ${gb(manca)}</button>`;
}

const PRINCIPALI = /^(UD-)?(Q3_K_M|Q4_K_M|Q5_K_M|Q6_K|Q8_0)$/i;

function elencoVersioni(d) {
  const riga = (v) => `<li><code>${esc(v.nome)}</code>${v.consigliata ? `<span class="consigliata">consigliata</span>` : ""}${adatto(v.ci_sta)}
      ${bottoneScarica(d.repo, v.file, v.byte, v.ci_sta, false, v.manca)}</li>`;
  const note = d.versioni.filter((v) => PRINCIPALI.test(v.nome) || v.consigliata);
  const principali = note.length ? note : d.versioni;
  const altre = note.length ? d.versioni.filter((v) => !note.includes(v)) : [];
  return `<div class="versioni">
    <p class="aiuto">Stesso modello, più o meno compresso: più pesa, ${MESTIERI[mestiere].qualita}. Licenza: ${esc(d.licenza === "other" ? "con condizioni sue" : d.licenza || "non dichiarata")}, <a href="${esc(d.pagina)}" target="_blank" rel="noopener">leggi la scheda</a>.</p>
    <ul>${principali.map(riga).join("")}</ul>
    ${altre.length ? `<details><summary>Altre ${altre.length} versioni</summary><ul>${altre.map(riga).join("")}</ul></details>` : ""}</div>`;
}

// --- Azioni ------------------------------------------------------------------------

async function azioneModello(azione, d, el) {
  const manda = (percorso, body) => api(`/api/archivio/${percorso}`, { method: "POST", body });
  if (azione === "versioni") {
    if (versioniAperte[d.repo]) delete versioniAperte[d.repo];
    else {
      versioniAperte[d.repo] = "attesa";
      disegnaModelli();
      try { versioniAperte[d.repo] = await api(`/api/archivio/versioni?repo=${encodeURIComponent(d.repo)}`); }
      catch (e) { delete versioniAperte[d.repo]; avvisa(e.message); }
    }
    disegnaModelli();
    return $(`[data-modello="versioni"][data-repo="${CSS.escape(d.repo)}"]`)?.focus({ preventScroll: true });
  }
  if (azione === "scarica" && d.ciSta === "no" && !await chiedi({ titolo: "È più grande della tua memoria", testo: "Potrebbe non accendersi, o rallentare tutto il computer. Meglio una versione più leggera.", conferma: "Scarica lo stesso" })) return;
  if (azione === "elimina" && !await chiedi({ titolo: `Eliminare ${d.nome}?`, testo: "Si cancella dal computer. Per riaverlo bisogna scaricarlo di nuovo.", conferma: "Elimina", pericolo: true })) return;
  if (azione === "butta" && !await chiedi({ titolo: "Rinunciare a questo modello?", testo: "La parte già scaricata si cancella.", conferma: "Rinuncia", pericolo: true })) return;
  const per = mestiere;
  scordaVoci();
  await conAttesa(el, async () => {
    if (azione === "scarica") await manda("scarica", { repo: d.repo, file: d.file }).then(aggiornaLavori);
    if (azione === "anticipa") await manda("anticipa", { id: d.id });
    if (azione === "ferma") await manda("ferma", { id: d.id });
    if (azione === "butta") await manda("butta", { id: d.id });
    if (azione === "elimina") await manda("elimina", { id: d.id });
    if (azione === "usa" || azione === "usa-servizio") {
      await manda("usa", azione === "usa" ? { id: d.id } : { id: d.id, motore: d.motore, tipo: per });
      avvisa(d.motore === "manuale" ? "Da adesso generi tu e ricarichi i file in Troupe." : d.motore === "no" ? MESTIERI[per].spento : MESTIERI[per].fatto, "info");
      // «in uso» si sposta: si rilegge questo mestiere, comunque ci si acceda
      await Promise.all(Object.keys(ACCESSI).filter((a) => servizi[`${per}/${a}`]).map((a) => caricaScelta(per, a, true)));
    }
    await Promise.all([aggiornaArchivio(), caricaStato()]);
  });
}

/** Dopo «Collegati» l'accesso avviene nel browser: si guarda ogni tanto se è riuscito, per tre minuti. */
function aspettaAccesso(giri = 18) {
  clearTimeout(sondaggioAccesso);
  const [m, a] = [mestiere, accesso], prima = JSON.stringify(servizi[dove()]?.map((s) => s.collegato));
  sondaggioAccesso = setTimeout(async () => {
    await caricaScelta(m, a, true);
    if (JSON.stringify(servizi[`${m}/${a}`]?.map((s) => s.collegato)) !== prima) return caricaStato();
    if (giri > 1 && !$("#vista-modelli").hidden) aspettaAccesso(giri - 1);
  }, 10000);
}

async function salvaChiavi(modulo, valori, messaggio) {
  await conAttesa($("button", modulo), async () => {
    await api("/api/impostazioni", { method: "PUT", body: { valori } });
    campiProgrammi = null;
    scordaVoci();
    await Promise.all([caricaScelta(mestiere, accesso, true), caricaStato(), aggiornaArchivio()]);
    avvisa(messaggio, "info");
  });
}

document.addEventListener("submit", async (e) => {
  if (e.target.id === "modulo-nuovo") { e.preventDefault(); return aggiungiNuovo(e.target); }
  if (e.target.dataset.chiave) {
    e.preventDefault();
    const campo = $("input", e.target), valore = campo.value.trim();
    campo.value = "";
    await salvaChiavi(e.target, { [e.target.dataset.chiave]: valore }, "Chiave salvata.");
    // la stessa chiave può servire anche agli altri mestieri
    for (const m of Object.keys(MESTIERI)) if (m !== mestiere && servizi[`${m}/${accesso}`]) caricaScelta(m, accesso, true);
  }
  if (e.target.id === "form-programmi") {
    e.preventDefault();
    await salvaChiavi(e.target, Object.fromEntries(new FormData(e.target)), "Indirizzo salvato.");
  }
  if (e.target.id === "form-modelli") {
    e.preventDefault();
    const testo = $("#cerca-modelli").value.trim();
    if (!testo) { trovati = null; return disegnaModelli(); }
    const questa = trovati = { testo, voci: null };
    disegnaModelli();
    try { questa.voci = await api(`/api/archivio/cerca?tipo=${mestiere}&q=${encodeURIComponent(testo)}`); }
    catch (errore) { questa.voci = []; avvisa(errore.message); }
    if (trovati === questa) disegnaModelli(); // se no è già partita un'altra ricerca
  }
});

document.addEventListener("change", (e) => {
  if (e.target.id === "campo-flussi") aggiungiFlussi(e.target);
});

document.addEventListener("input", (e) => {
  if (e.target.id === "filtro-modelli") { filtro = e.target.value.trim(); disegnaModelli(); }
  if (e.target.id === "cerca-modelli" && !e.target.value && trovati) { trovati = null; disegnaModelli(); }
});

// ---------------------------------------------------------------------------
// Clic
// ---------------------------------------------------------------------------

document.addEventListener("click", async (e) => {
  const el = e.target.closest("[data-azione], [data-passo], [data-apri-inq], [data-vai-inq], [data-ascolta], [data-apri], [data-scena], [data-togli], [data-tavola], [data-gira], [data-tocca], [data-salva-testo], [data-lascia-testo], [data-nuovo], [data-lascia-nuovo], [data-togli-parte], [data-elimina-materiale], [data-cancella], [data-marca], [data-mostra-tutti], [data-chiudi-ricerca], [data-copia-prompt], [data-accedi-motore], [data-togli-flusso], [data-suggerisci], [data-modello], [data-sezione]");
  if (!el || el.disabled) return;
  const d = el.dataset;

  if (d.modello) return azioneModello(d.modello, d, el);
  if (d.sezione) {
    if (d.sezione === "gruppo-avanzate") $("#gruppo-avanzate").open = true;
    const fermo = matchMedia("(prefers-reduced-motion: reduce)").matches;
    arrivo = Date.now() + 900;
    segnaSezione(el);
    return document.getElementById(d.sezione).scrollIntoView({ block: "start", behavior: fermo ? "auto" : "smooth" });
  }
  if (d.passo) { raccogliPasso(); procedura.passo = Number(d.passo); return disegnaProcedura(); }
  if (d.suggerisci) {
    const campo = $(`#campo-${d.suggerisci}`);
    const valori = campo.value.split(",").map((v) => v.trim()).filter(Boolean);
    if (d.suggerisci === "tono") {
      // i toni si sommano (e si tolgono ripremendo); lo stile si sostituisce
      const i = valori.findIndex((v) => v.toLowerCase() === d.valore.toLowerCase());
      i >= 0 ? valori.splice(i, 1) : valori.push(d.valore);
      campo.value = valori.join(", ");
    } else {
      campo.value = d.valore;
    }
    return segnaSuggerimenti();
  }
  if (d.apriInq) {
    const dettagli = $(`#dettagli-${d.apriInq}`);
    dettagli.hidden = !dettagli.hidden;
    dettagliAperti = !dettagli.hidden;
    el.setAttribute("aria-expanded", String(!dettagli.hidden));
    el.textContent = dettagli.hidden ? "Apri" : "Chiudi";
    return;
  }
  if (d.vaiInq) { aperta = Number(d.vaiInq); scena = null; return; } // il link porta al banco, con questa aperta
  if (d.apri) return apri(Number(d.apri));
  if (d.scena) return mostraInScena(d.scena, d.scena !== "tavola");
  if (d.ascolta && !d.azione) return ascolta(el);
  if (d.togli) {
    const [chi, n] = d.togli.split(":");
    listaDi(chi).splice(Number(n), 1);
    return ridisegnaElenco(chi);
  }
  if (d.tavola) return avvia("/storyboard", { numeri: [Number(d.tavola)] });
  if (d.gira) return chiediConferma([Number(d.gira)]);
  if (d.tocca) return el.tagName === "SPAN" && String(getSelection()) ? null : toccaTesto(d.tocca); // chi sta selezionando vuole copiare
  if (d.salvaTesto) return salvaTesto(d.salvaTesto);
  if (d.lasciaTesto) return lasciaTesto(d.lasciaTesto);
  if (d.nuovo) return mostraNuovo(d);
  if (el.hasAttribute("data-lascia-nuovo")) { nuovo = null; return ridisegnaFilm(film); }
  if (d.togliParte) return togliParte(d.togliParte, d.quale !== "" && !isNaN(d.quale) ? Number(d.quale) : d.quale);
  if (d.eliminaMateriale) return togliMateriale(d.eliminaMateriale);
  if (d.marca) {
    marcaAperta[dove()] = d.marca;
    trovati = null; tutti = false; filtro = "";
    return disegnaModelli();
  }
  if (el.hasAttribute("data-mostra-tutti")) { tutti = true; return disegnaModelli(); }
  if (el.hasAttribute("data-chiudi-ricerca")) { trovati = null; $("#cerca-modelli").value = ""; return disegnaModelli(); }
  if (d.copiaPrompt) {
    const testo = film.bibbia.prompt.inquadrature.find((i) => i.numero === Number(d.copiaPrompt))?.prompt || "";
    try { await navigator.clipboard.writeText(testo); avvisa(`Prompt dell'inquadratura ${d.copiaPrompt} copiato.`, "info"); }
    catch { avvisa("Non riesco a copiare: premi Modifica e copialo da lì."); }
    return;
  }
  if (d.togliFlusso) {
    const ok = await chiedi({ titolo: `Togliere «${d.togliFlusso}»?`, testo: "Sparisce da Troupe. In ComfyUI il flusso e il modello restano.", conferma: "Togli", pericolo: true });
    if (!ok) return;
    await api(`/api/flussi/${encodeURIComponent(d.togliFlusso)}`, { method: "DELETE" });
    return flussiCambiati();
  }
  if (d.accediMotore) {
    await api(`/api/motori/${d.accediMotore}/accedi`, { method: "POST" });
    avvisa("Si è aperta la pagina di accesso nel browser. Quando hai finito, torna qui.", "info");
    return aspettaAccesso();
  }
  if (d.cancella) {
    const ok = await chiedi({ titolo: "Rimuovere la chiave?", testo: "Troupe non potrà più usarla finché non ne inserisci una nuova.", conferma: "Rimuovi", pericolo: true });
    if (!ok) return;
    await api("/api/impostazioni", { method: "PUT", body: { cancella: [d.cancella] } });
    return Promise.all([caricaScelta(mestiere, accesso, true), aggiornaArchivio(), caricaStato()]);
  }

  const azioni = {
    modifica: chiediModifica, riporta,
    riprendi: () => avvia("/riprendi"),
    "annulla-modifica": annullaModifica,
    "storyboard-mancanti": () => avvia("/storyboard", { numeri: numeriSenza("tavola") }),
    "storyboard-tutto": () => avvia("/storyboard", { numeri: null }),
    gira: () => chiediConferma(numeriSenza("clip")),
    "rifai-audio": () => avvia("/audio"),
    musica: () => avvia("/musica", { richiesta: $("#richiesta-musica").value }),
    "togli-musica": togliMusica,
    volume: () => avviaCon("PUT", "/musica", { volume: d.volume }),
    doppia: () => avvia("/doppiaggio", { lingua: d.lingua || $("#nuova-lingua").value }),
    guarda: () => guarda(el),
    assaggia: () => assaggia(el),
    "togli-lingua": () => togliLingua(d.lingua, d.nome),
    "togli-registrata": () => togliRegistrata(d.numero),
    "gira-tutto": () => chiediConferma(film.bibbia.prompt.inquadrature.map((i) => i.numero)),
    rinomina, duplica, elimina, stampa,
    "carica-materiali": () => caricaMateriali(el),
    "applica-materiali": () => avvia("/modifica", { agente: 0,
      nota: "Il cliente ha aggiunto nuovi materiali (vedi «materiali» nella bibbia e le immagini allegate): usali in tutto il film." }),
  };
  if (azioni[d.azione]) {
    e.preventDefault();
    azioni[d.azione]();
  }
});

(async function avvio() {
  try {
    await caricaStato();
  } catch {
    return avvisa("Non riesco a parlare con il server di Troupe: è acceso?");
  }
  mostra();
  aggiornaLavori();
})();
