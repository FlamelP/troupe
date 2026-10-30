// Troupe: interfaccia web. Nessun framework: poche variabili di stato, viste ridisegnate a mano,
// percorsi nell'hash (#/, #/nuovo, #/film/<id>/<fase>, #/impostazioni) così il tasto Indietro funziona.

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
let schedaScrittura = "copione";
let numeriDaGirare = null;
let materialiDaApplicare = false;
const procedura = { passo: 1, idea: "", impostazioni: { lingua_dialoghi: "italiano" }, materiali: [], domande: null, risposte: {} };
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
  return new Date(secondi * 1000).toLocaleDateString("it-IT", { day: "numeric", month: "short" });
}

// Il motore video (oggi Higgsfield, domani magari un altro): collegato, pronto per lo storyboard, pronto per girare.
const motoreNome = () => configurazione.motore_nome;
const collegato = () => configurazione.video_collegato;
// col motore "a mano" Troupe non genera niente da sé
const tavolePronte = () => collegato() && configurazione.modello_immagini && !configurazione.motore_manuale;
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
  const nav = id === "vista-impostazioni" ? "impostazioni" : "home";
  document.querySelectorAll("[data-nav]").forEach((a) => a.classList.toggle("attivo", a.dataset.nav === nav));
  window.scrollTo({ top: 0 });
}

async function mostra() {
  const [, sezione, id, fase] = location.hash.replace(/^#/, "").split("/");
  if (sezione !== "film" && sezione !== "lavoro") {
    clearInterval(sondaggio);
    lavoroCorrente = null;
  }
  if (sezione === "nuovo") return mostraProcedura();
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
  const spia = (ok, testo, breve) => `<span class="spia ${ok ? "ok" : "ko"}"><span class="lungo">${esc(testo)}</span><span class="breve">${esc(breve)}</span></span>`;
  $("#stato").innerHTML = [
    spia(c.cervello, c.cervello ? `Agenti: ${c.cervello}` : "Agenti da collegare", "Agenti"),
    spia(pronto(), collegato() ? (c.modello_video ? motoreNome() : `${motoreNome()}: manca il modello`) : `${motoreNome()} da collegare`, motoreNome()),
    spia(c.ffmpeg, c.ffmpeg ? "ffmpeg" : "ffmpeg mancante", "ffmpeg"),
  ].join("");
  $("#stato").title = [
    c.cervello ? "Agenti pronti" : "Aggiungi una chiave Claude o OpenAI",
    pronto() ? `${motoreNome()} pronto` : `Collega ${motoreNome()} per storyboard e video`,
    c.ffmpeg ? "ffmpeg presente: controllo qualità e montaggio attivi" : "Installa ffmpeg (brew install ffmpeg) per controllo qualità e montaggio",
  ].join(" · ");
  caricaConsumi();
  const voce = (valore, nome) => `<label><input type="radio" name="modifica-agente" value="${valore}" ${valore === -1 ? "checked" : ""}><span>${esc(nome)}</span></label>`;
  $("#modifica-agente").innerHTML = voce(-1, "Decide il produttore") + c.agenti.slice(1).map((a, n) => voce(n, a.nome)).join("");
}

// ---------------------------------------------------------------------------
// Spesa degli agenti: indicatore nella barra e riepilogo in Impostazioni
// ---------------------------------------------------------------------------

let consumo = null;
const dollari = (n) => n == null ? "?" : n < 0.01 && n > 0 ? "< $0,01" : `$${n.toLocaleString("it-IT", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
const token = (n) => n >= 1e6 ? `${(n / 1e6).toLocaleString("it-IT", { maximumFractionDigits: 1 })} mln` : n >= 1e3 ? `${Math.round(n / 1e3)}k` : String(n);
const livello = (p) => p == null ? "" : p >= 100 ? "oltre" : p >= 80 ? "vicino" : "";

async function caricaConsumi() {
  try { consumo = await api("/api/consumi"); } catch { return; }
  const c = consumo, box = $("#consumo");
  if (!configurazione?.cervello && !c.chiamate) { box.hidden = true; return; }
  box.hidden = false;
  box.className = `consumo ${livello(c.percentuale)}`;
  box.title = c.budget ? `Spesa degli agenti questo mese: ${dollari(c.dollari)} su ${dollari(c.budget)}` : "Spesa degli agenti questo mese: scegli un budget in Impostazioni per vedere la percentuale";
  box.innerHTML = c.budget
    ? `<span class="etichetta-consumo">Agenti</span><span class="barra-consumo"><i style="width:${Math.min(c.percentuale, 100)}%"></i></span><strong>${Math.round(c.percentuale)}%</strong>`
    : `<span class="etichetta-consumo">Agenti</span><strong>${dollari(c.dollari)}</strong><span class="etichetta-consumo">questo mese</span>`;
  if (!$("#vista-impostazioni").hidden) disegnaConsumi();
}

function disegnaConsumi() {
  const box = $("#riepilogo-consumi");
  const c = consumo;
  if (!box || !c) return;
  const nomeMese = new Date(`${c.mese}-01`).toLocaleDateString("it-IT", { month: "long", year: "numeric" });
  const massimo = Math.max(...c.per_mese.map((m) => m.dollari), c.budget || 0, 0.01);
  box.innerHTML = `
    <div class="consumi-testa">
      <div>
        <h2 class="titoletto">Spesa degli agenti · ${esc(nomeMese)}</h2>
        <p class="aiuto">Stima fatta contando i token di ogni chiamata e moltiplicandoli per il listino ufficiale (in dollari, come fatturano Anthropic e OpenAI).</p>
      </div>
      <p class="cifra-grande ${livello(c.percentuale)}">${dollari(c.dollari)}${c.budget ? `<small> su ${dollari(c.budget)}</small>` : ""}</p>
    </div>
    ${c.budget ? `<div class="barra-grande ${livello(c.percentuale)}" role="meter" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(c.percentuale)}" aria-label="Budget usato">
        <i style="width:${Math.min(c.percentuale, 100)}%"></i></div>
      <p class="aiuto">${Math.round(c.percentuale)}% del budget mensile usato${c.percentuale >= 100 ? ": hai superato il budget. Troupe non blocca niente, il limite vero lo imposti sul sito del fornitore." : c.percentuale >= 80 ? ": ci sei vicino." : "."}</p>`
      : `<p class="aiuto">Scegli qui sotto un budget mensile per vedere la percentuale anche nella barra in alto.</p>`}
    <dl class="numeri-consumo">
      <div><dt>Token letti</dt><dd>${token(c.token_entrata)}</dd></div>
      <div><dt>Token scritti</dt><dd>${token(c.token_uscita)}</dd></div>
      <div><dt>Chiamate</dt><dd>${c.chiamate}</dd></div>
      ${c.modello ? `<div><dt>Prezzo di ${esc(c.modello.id)}</dt><dd>${c.modello.prezzo ? `$${c.modello.prezzo[0]} / $${c.modello.prezzo[1]}<small> per milione</small>` : "non nel listino"}</dd></div>` : ""}
    </dl>
    ${c.senza_prezzo.length ? `<p class="qc bocciata">${icona("avviso", "piccola")} Stima per difetto: ${c.senza_prezzo.map(esc).join(", ")} non ${c.senza_prezzo.length === 1 ? "è" : "sono"} nel listino (troupe/prezzi.json).</p>` : ""}
    ${c.per_film.length ? `<h3 class="etichetta">Per film, questo mese</h3>
      <ul class="per-film">${c.per_film.map((f) => `<li><span>${esc(f.titolo)}</span><span class="aiuto">${token(f.token)} token</span><strong>${dollari(f.dollari)}</strong></li>`).join("")}</ul>` : ""}
    ${c.per_mese.length > 1 ? `<h3 class="etichetta">Ultimi mesi</h3>
      <div class="mesi">${c.per_mese.map((m) => `<div class="mese"><span class="colonna" style="height:${Math.max(4, m.dollari / massimo * 100)}%" title="${dollari(m.dollari)}"></span>
        <span class="aiuto">${new Date(`${m.mese}-01`).toLocaleDateString("it-IT", { month: "short" })}</span></div>`).join("")}</div>` : ""}
    <p class="aiuto">Listino aggiornato al ${esc(c.listino.aggiornato)}. Il limite di spesa vero lo imposti sul sito del fornitore; i crediti video del motore non sono compresi.</p>`;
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
  return { totale, tavole, clip, montato, completo, fatte, corrente, dettagli };
}

/** Fase corrente e prossimo passo in breve, per le schede della home. */
function statoBreve(f) {
  const s = statoFilm(f);
  const n = FASI.findIndex((x) => x.id === s.corrente) + 1;
  const prossimo = !s.completo ? "la troupe deve finire di scrivere"
    : s.tavole < s.totale && s.clip < s.totale ? `${s.totale - s.tavole} ${s.totale - s.tavole === 1 ? "tavola" : "tavole"} da fare`
    : s.clip < s.totale ? `${s.totale - s.clip} clip da girare`
    : !s.montato ? "clip pronte da montare" : "";
  return { fatta: s.montato, segno: s.montato ? icona("fatto") : n, fase: s.montato ? "Film pronto" : FASI[n - 1].nome, prossimo };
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
        <h2 class="titoletto" id="titolo-passi">Primi passi</h2>
        <p class="sottotitolo">Tre cose e la troupe è pronta a girare.</p>
        <ol class="passi">
          <li class="${c.cervello ? "fatto" : ""}"><span class="segno-fase">${c.cervello ? icona("fatto") : 1}</span><strong>Collega gli agenti</strong>
            <p>Una chiave Claude oppure OpenAI: serve per scrivere il film.</p>
            ${c.cervello ? "" : `<a class="btn btn-primario btn-piccolo" href="#/impostazioni">Apri le impostazioni</a>`}</li>
          <li class="${pronto() ? "fatto" : ""}"><span class="segno-fase">${pronto() ? icona("fatto") : 2}</span><strong>Collega il motore video</strong>
            <p>${esc(motoreNome())}: chiave e modello video, per storyboard e riprese. Puoi farlo anche dopo aver scritto.</p>
            ${pronto() ? "" : `<a class="btn btn-piccolo" href="#/impostazioni">Collega ${esc(motoreNome())}</a>`}</li>
          <li class="${progetti.length ? "fatto" : ""}"><span class="segno-fase">${progetti.length ? icona("fatto") : 3}</span><strong>Crea il primo film</strong>
            <p>Racconta l'idea, scegli formato e durata, carica i tuoi materiali.</p>
            ${progetti.length ? "" : `<a class="btn btn-piccolo" href="#/nuovo">Nuovo film</a>`}</li>
        </ol>
      </section>` : ""}

    ${!progetti.length ? "" : visibili.length ? `<div class="galleria">${visibili.map(cartaFilm).join("")}</div>`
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

function cartaFilm(p) {
  const stato = statoBreve(p);
  const copertina = p.copertina
    ? `<div class="copertina" style="background-image:url('/media/${encodeURIComponent(p.id)}/${esc(p.copertina)}')">`
    : `<div class="copertina vuota">${esc(p.titolo)}`;
  return `
    <a class="film-carta" href="#/film/${encodeURIComponent(p.id)}">
      ${copertina}${p.in_lavorazione ? `<span class="in-corso">La troupe sta lavorando</span>` : ""}</div>
      <div class="corpo">
        <h2>${esc(p.titolo)}</h2>
        <p class="stato-film ${stato.fatta ? "fatta" : ""}"><span class="segno-fase">${stato.segno}</span>
          <span>${esc(stato.fase)}${stato.prossimo ? ` <small>· ${esc(stato.prossimo)}</small>` : ""}</span></p>
        <p class="logline">${esc(p.logline)}</p>
        <span class="aiuto">${esc(quando(p.modificato))}</span>
      </div>
    </a>`;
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
        <span class="aiuto">Immagini, .txt, .md, .pdf · fino a ${MAX_MB} MB l'uno</span>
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
  if (d.voce !== undefined && e.target.value) {
    try {
      film = { ...film, ...(await api(urlFilm("/voci"), { method: "PUT", body: { personaggio: d.voce, voce: e.target.value } })) };
      avvisa(`Voce di ${d.voce} salvata. Rifai voci e suoni nel Montaggio per sentirla.`, "info");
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
      disegnaFilm();
      avvisa(`${tipo === "tavola" ? "Tavola" : "Clip"} dell'inquadratura ${numero} caricata.`, "info");
    } catch (err) { avvisa(err.message); }
    return;
  }
  if (d.carica) { riceviFile(e.target.files, d.carica); e.target.value = ""; }
  if (d.uso) {
    const [chi, n] = d.uso.split(":");
    listaDi(chi)[n].uso = e.target.value;
    ridisegnaElenco(chi);
  }
});
document.addEventListener("input", (e) => {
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
  riceviFile(e.dataTransfer.files, zona.dataset.zona);
});

const perServer = (m) => ({ nome: m.nome, dati: m.dati, uso: m.uso, nota: m.nota });

// ---------------------------------------------------------------------------
// Nuovo film: procedura in quattro passi
// ---------------------------------------------------------------------------

const PASSI = ["Idea", "Il film", "Materiali", "Domande"];

function azzeraProcedura() {
  Object.assign(procedura, { passo: 1, idea: "", impostazioni: { lingua_dialoghi: "italiano" }, materiali: [], domande: null, risposte: {} });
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
          ${n + 1 < p ? `<button type="button" data-passo="${n + 1}">${n + 1}. ${nome}</button>` : `${n + 1}. ${nome}`}</li>`).join("")}
      </ol>
      <form id="form-procedura" novalidate>
        ${contenuti[p]()}
        <div class="piede-procedura">
          ${p > 1 ? `<button type="button" class="btn" data-passo="${p - 1}">${icona("indietro")} Indietro</button>` : `<a class="btn btn-testo" href="#/">Annulla</a>`}
          <span class="spazio"></span>
          ${p < 4 ? `<button class="btn btn-primario" type="submit">Avanti ${icona("avanti")}</button>`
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
  return `<div class="suggerimenti" role="group" aria-label="Suggerimenti">${voci.map((v) =>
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
    <p class="sottotitolo">Fissa solo quello che ti sta a cuore. Durata e formato che scegli qui vengono sempre rispettati.</p>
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
      <label class="campo">Piattaforma ${scelta("piattaforma", [["Instagram / TikTok"], ["YouTube"], ["Spot pubblicitario"], ["Sito web"],
        ["Presentazione"], ["Festival / cortometraggio"]], "Decide il produttore")}</label>
      <label class="campo">Parole ${scelta("parlato", [["Dialoghi"], ["Voce narrante"], ["Dialoghi e voce narrante"],
        ["Nessuna parola, solo immagini"]], "Decide lo sceneggiatore")}</label>
      <label class="campo">Lingua dei dialoghi ${scelta("lingua_dialoghi", [["italiano", "Italiano"], ["inglese", "Inglese"], ["spagnolo", "Spagnolo"],
        ["francese", "Francese"], ["tedesco", "Tedesco"], ["portoghese", "Portoghese"], ["giapponese", "Giapponese"]], "Decide il produttore")}</label>
      <div class="campo largo"><label for="campo-stile">Stile visivo</label>
        <input id="campo-stile" name="stile" value="${esc(i.stile ?? "")}" placeholder="Scrivi o scegli qui sotto" autocomplete="off">
        ${suggerimenti("stile", STILI)}</div>
      <div class="campo largo"><label for="campo-tono">Tono</label>
        <input id="campo-tono" name="tono" value="${esc(i.tono ?? "")}" placeholder="Scrivi o scegli qui sotto (anche più di uno)" autocomplete="off">
        ${suggerimenti("tono", TONI)}</div>
      <label class="campo largo">Note per la troupe
        <textarea name="note" rows="3" placeholder="Riferimenti, cose da evitare, obblighi (es. logo nell'ultima inquadratura)">${esc(i.note ?? "")}</textarea></label>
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
      <p class="nota-riquadro">Per far lavorare la troupe serve la chiave degli agenti. <a href="#/impostazioni">Aggiungila nelle impostazioni</a>: quello che hai scritto finora resta qui.</p>`;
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

function disegnaRuoli(agente, finito) {
  return configurazione.agenti.map((a, n) => {
    const stato = finito || n < agente ? "fatto" : n === agente ? "ora" : "";
    return `<li class="ruolo ${stato}"><span class="n">${stato === "fatto" ? icona("fatto", "piccola") : n + 1}</span>
      <span class="nome">${esc(a.nome)}</span><span class="fase">${stato === "fatto" ? "Fatto" : stato === "ora" ? "Al lavoro…" : "In attesa"}</span></li>`;
  }).join("");
}

function mostraLavoroNuovo(id) {
  mostraVista("vista-lavoro");
  $("#vista-lavoro").innerHTML = `
    <h1 class="titolone">La troupe è al lavoro</h1>
    <p class="sottotitolo">Ogni ruolo legge il lavoro di chi lo precede. Ci vuole qualche minuto: puoi restare qui o tornare ai tuoi film.</p>
    <ol class="ruoli" id="ruoli">${disegnaRuoli(0, false)}</ol>
    <pre class="registro" id="registro"></pre>
    <div class="errore" id="errore-lavoro" hidden></div>`;
  segui(id, (stato) => {
    $("#ruoli").innerHTML = disegnaRuoli(stato.agente ?? 0, stato.stato === "finito");
    $("#registro").textContent = stato.log.join("\n");
    $("#registro").scrollTop = 1e9;
  }, (stato) => {
    caricaConsumi();
    if (stato.stato === "finito") {
      avvisa("La troupe ha finito: ecco il tuo film.", "info");
      return vai(`#/film/${encodeURIComponent(stato.progetto)}/scrittura`);
    }
    if (stato.progetto) return vai(`#/film/${encodeURIComponent(stato.progetto)}`);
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

const media = (nome) => `/media/${encodeURIComponent(film.id)}/${nome}?v=${Date.now()}`;
const urlFilm = (dopo = "") => `/api/progetti/${encodeURIComponent(film.id)}${dopo}`;
const rottaFilm = (fase) => `#/film/${encodeURIComponent(film.id)}/${fase}`;
const esportazione = (tipo) => urlFilm(`/esporta/${tipo}`);

async function mostraFilm(id, fase) {
  mostraVista("vista-film");
  if (film?.id !== id) {
    materialiInArrivo = [];
    materialiDaApplicare = false;
    schedaScrittura = "copione";
  }
  try {
    film = await api(`/api/progetti/${encodeURIComponent(id)}`);
  } catch (e) {
    avvisa(e.message);
    return vai("#/");
  }
  film.fase = fase || statoFilm(film).corrente;
  disegnaFilm();
  if (film.lavoro && lavoroCorrente !== film.lavoro) seguiInFilm(film.lavoro);
}

function disegnaFilm() {
  const s = statoFilm(film);
  const appena = (id) => fattePrima && s.fatte[id] && !fattePrima[id];
  const cambiata = Boolean(fattePrima);
  fattePrima = null;
  const br = film.bibbia.brief || {};
  const voce = (id, nome, segno, stato, dettaglio = "") => `
    <a class="voce-rotaia ${stato} ${appena(id) ? "appena-fatta" : ""}" href="${rottaFilm(id)}" ${film.fase === id ? 'aria-current="page"' : ""}>
      <span class="segno-fase">${segno}</span><span>${nome}</span><small>${esc(dettaglio)}</small></a>`;

  $("#vista-film").innerHTML = `
    <nav class="rotaia" aria-label="Fasi del film">
      <a class="indietro" href="#/">${icona("indietro", "piccola")} Tutti i film</a>
      <h1 class="nome-film">${esc(br.titolo || "Senza titolo")}</h1>
      <p class="dati-film">${[(durataFilm() || br.durata_secondi) && `${durataFilm() || br.durata_secondi}s`, br.formato, br.piattaforma].filter(Boolean).map(esc).join(" · ")}</p>
      <div class="fasi">
        ${FASI.map((f, n) => voce(f.id, f.nome, s.fatte[f.id] ? icona("fatto") : n + 1,
          s.fatte[f.id] ? "fatta" : s.corrente === f.id ? "ora" : "", s.dettagli[f.id])).join("")}
        <span class="separatore"></span>
        ${voce("materiali", "Materiali", icona("cartella"), "secondaria", film.materiali.length ? String(film.materiali.length) : "")}
        ${voce("note", "Note della troupe", icona("note"), "secondaria")}
      </div>
      <div class="gestisci">
        <button class="btn btn-testo btn-piccolo" data-azione="rinomina">${icona("scrittura", "piccola")} Rinomina</button>
        <button class="btn btn-testo btn-piccolo" data-azione="duplica">${icona("copia", "piccola")} Duplica</button>
        <button class="btn btn-testo btn-piccolo btn-pericolo" data-azione="elimina">${icona("cestino", "piccola")} Elimina</button>
      </div>
    </nav>
    <div class="lavoro-film">
      <div id="prossimo">${bandaProssimo(s).replace('class="prossimo', `class="prossimo${cambiata ? " cambiata" : ""}`)}</div>
      <div id="fase">${contenutoFase()}</div>
    </div>`;
}

function bandaProssimo(s) {
  const b = (testo, azioni, classe = "") => `<section class="prossimo ${classe}" aria-live="polite"><p class="testo">${testo}</p>${azioni ? `<div class="azioni">${azioni}</div>` : ""}</section>`;
  const vaiImpostazioni = `<a class="btn btn-primario" href="#/impostazioni">Apri le impostazioni</a>`;

  if (!s.completo) {
    const chi = configurazione.agenti[film.da_completare + 1]?.nome;
    if (!configurazione.cervello) return b(`<strong>La troupe si è fermata a metà.</strong> Manca la chiave degli agenti.`, vaiImpostazioni);
    return b(`<strong>La troupe si è fermata prima di finire.</strong> Tocca a ${esc(chi)}. Succede se un agente va in errore o manca una chiave.`,
      `<button class="btn btn-primario" data-azione="riprendi">Fai ripartire la troupe</button>`);
  }
  if (configurazione.motore_manuale && s.clip < s.totale) {
    const faseUtile = s.tavole < s.totale ? "preproduzione" : "riprese";
    return b(`<strong>Modalità a mano.</strong> In ${faseUtile === "preproduzione" ? "Pre-produzione" : "Riprese"} copia il prompt di ogni inquadratura, generala sul sito o in ChatGPT e carica qui il file. Mancano ${s.totale - s.clip} clip.`,
      film.fase !== faseUtile ? `<a class="btn btn-primario" href="${rottaFilm(faseUtile)}">Vai a ${faseUtile === "preproduzione" ? "Pre-produzione" : "Riprese"}</a>` : "");
  }
  if (s.tavole < s.totale && s.clip < s.totale) {
    if (!collegato()) return b(`<strong>Il copione è pronto.</strong> Rileggilo, poi collega ${esc(motoreNome())} per lo storyboard e le riprese.`, vaiImpostazioni);
    if (!tavolePronte()) return b(`<strong>Il copione è pronto.</strong> Per lo storyboard scegli in Impostazioni il modello per le immagini.`,
      `${vaiImpostazioni}<a class="btn btn-testo" href="${rottaFilm("riprese")}">Salta e vai alle riprese</a>`);
    const mancanti = s.totale - s.tavole;
    return b(`<strong>Prossimo passo: lo storyboard.</strong> ${mancanti} ${mancanti === 1 ? "tavola da fare" : "tavole da fare"}: costano molto meno dei video e mostrano subito il look.`,
      `<button class="btn btn-primario" data-azione="storyboard-mancanti">${icona("tavola")} Fai le tavole</button>
       <a class="btn btn-testo" href="${rottaFilm("riprese")}">Salta e vai alle riprese</a>`);
  }
  if (s.clip < s.totale) {
    if (!pronto()) return b(`<strong>Lo storyboard è pronto.</strong> Per girare manca ${collegato() ? "il modello video" : `il collegamento a ${esc(motoreNome())}`}.`, vaiImpostazioni);
    const mancanti = s.totale - s.clip;
    return b(`<strong>Prossimo passo: le riprese.</strong> ${mancanti} clip da girare${stimaCrediti(numeriSenza("clip"))}. Prima di partire vedi la stima.`,
      `<button class="btn btn-primario" data-azione="gira">${icona("ripresa")} ${mancanti === s.totale ? "Gira il film" : "Gira le clip mancanti"}</button>`);
  }
  if (!s.montato) {
    return b(`<strong>Le clip sono girate.</strong> ${configurazione.ffmpeg ? "Rigira una clip per rimontare il film." : "Installa ffmpeg (brew install ffmpeg) per montarle in un unico film, oppure scaricale."}`,
      `<a class="btn btn-primario" href="${esportazione("media")}" download>${icona("scarica")} Scarica le clip</a>`);
  }
  return b(`<strong>Il film è pronto.</strong> Scaricalo o esporta sottotitoli, prompt e copione.`,
    `<a class="btn" href="${esportazione("film")}" download>${icona("scarica")} Scarica il film</a>
     ${film.fase !== "montaggio" ? `<a class="btn btn-testo" href="${rottaFilm("montaggio")}">Vai al montaggio</a>` : ""}`, "calmo");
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
  if (film.da_completare != null && !["materiali", "note"].includes(film.fase)) {
    return `<p class="vuoto">Questa fase si apre quando la troupe ha finito di scrivere.</p>`;
  }
  const fasi = { scrittura: faseScrittura, preproduzione: fasePreproduzione, riprese: faseRiprese, montaggio: faseMontaggio,
    materiali: faseMateriali, note: faseNote };
  return (fasi[film.fase] || faseScrittura)();
}

function testaFase(titolo, spiegazione, azioni = "") {
  return `<div class="testa-fase"><div><h2 class="titolone">${titolo}</h2><p class="sottotitolo">${spiegazione}</p></div>
    ${azioni ? `<div class="azioni">${azioni}</div>` : ""}</div>`;
}

// --- Scrittura ---------------------------------------------------------------

function faseScrittura() {
  const schede = [["copione", "Copione"], ["cast", "Cast"], ["mondo", "Ambienti e look"]];
  const viste = { copione: vistaCopione, cast: vistaCast, mondo: vistaMondo };
  return `
    ${testaFase("Scrittura", "Copione, personaggi e mondo scritti dalla troupe. Correggi qui, prima di spendere crediti.",
      `<button class="btn" data-azione="modifica">${icona("scrittura")} Chiedi una modifica</button>
       <button class="btn btn-testo" data-azione="stampa">${icona("stampa")} Stampa</button>`)}
    ${riquadroModifica()}
    <div class="schede" role="tablist" aria-label="Scrittura">
      ${schede.map(([id, nome]) => `<button class="scheda" role="tab" aria-selected="${id === schedaScrittura}" data-scheda="${id}">${nome}</button>`).join("")}
    </div>
    <div role="tabpanel">${viste[schedaScrittura]()}</div>`;
}

/** Cosa ha fatto l'ultima modifica della troupe, con il bottone per annullarla. */
function riquadroModifica() {
  const m = film.bibbia.ultima_modifica;
  if (!m) return "";
  const ora = new Date(m.quando * 1000).toLocaleString("it-IT", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  const cosa = m.copione_cambiato
    ? `Nel copione ${m.scene.length + m.battute.length === 1 ? "è evidenziata la parte cambiata" : m.scene.length + m.battute.length ? "sono evidenziate le parti cambiate" : "non ci sono righe nuove"}${m.battute_tolte ? ` (${m.battute_tolte === 1 ? "tolta una battuta" : `tolte ${m.battute_tolte} battute`})` : ""}.`
    : m.cambiati.length ? "Il copione è rimasto uguale: la modifica ha toccato solo il lavoro che viene dopo." : "Nessuno ha cambiato niente: prova a dirlo in un altro modo o scegli tu l'agente.";
  return `<section class="ultima-modifica ${m.copione_cambiato ? "" : "invariata"}" aria-live="polite">
    <div>
      <p><strong>Ultima modifica</strong> · ${esc(ora)} · l'ha fatta ${esc(m.affidata_a)}</p>
      <p class="richiesta">«${esc(m.richiesta)}»</p>
      <p class="aiuto">${esc(cosa)}${m.cambiati.length ? ` Hanno cambiato qualcosa: ${esc(m.cambiati.join(", "))}.` : ""}</p>
    </div>
    <button class="btn btn-piccolo" data-azione="annulla-modifica">${icona("rifai", "piccola")} Annulla la modifica</button>
  </section>`;
}

function vistaCopione() {
  const b = film.bibbia;
  const m = b.ultima_modifica || { scene: [], battute: [] };
  const ambienti = Object.fromEntries((b.art_department?.ambienti || []).map((a) => [a.scena, a.ambiente_en]));
  const battute = b.dialoghi?.battute || [];
  return `<article class="copione">
    <p class="titolo-copione">${esc(b.brief.titolo)}</p>
    <p class="sotto-copione">${esc(b.brief.logline)}</p>
    ${b.sceneggiatura.scene.map((s) => `
      <p class="intestazione">${s.numero}. ${esc(s.luogo)} — ${esc(s.momento)}</p>
      ${ambienti[s.numero] ? `<p class="ambiente">${esc(ambienti[s.numero])}</p>` : ""}
      <p class="azione ${m.scene.includes(s.numero) ? "rev" : ""}">${esc(s.cosa_succede)}</p>
      ${battute.filter((d) => d.scena === s.numero).map((d) => `
        <div class="battuta ${m.battute.includes(battute.indexOf(d)) ? "rev" : ""}">
          <p class="personaggio">${esc(d.personaggio)}</p>
          ${d.tono ? `<p class="tono">(${esc(d.tono)})</p>` : ""}
          <p>${esc(d.battuta)}</p>
        </div>`).join("")}`).join("")}
    <p class="fine">Dissolvenza in nero.</p>
  </article>`;
}

function vistaCast() {
  const b = film.bibbia;
  const schede = Object.fromEntries((b.casting?.personaggi || []).map((p) => [p.nome, p]));
  const costumi = b.art_department?.costumi || [];
  return `<div class="griglia">${b.sceneggiatura.personaggi.map((p) => `
    <article class="carta">
      <h3>${esc(p.nome)}</h3>
      <p class="ruolo-pers">${esc(p.ruolo)}</p>
      <p>${esc(p.carattere)}</p>
      <div><span class="etichetta">Aspetto, copiato in ogni prompt</span><p class="en">${esc(schede[p.nome]?.scheda_visiva_en)}</p></div>
      ${costumi.filter((c) => c.personaggio === p.nome).map((c) => `<div><span class="etichetta">Costume · scene ${esc(c.scene)}</span><p class="en">${esc(c.costume_en)}</p></div>`).join("")}
      ${schede[p.nome]?.recitazione ? `<div><span class="etichetta">Recitazione</span><p>${esc(schede[p.nome].recitazione)}</p></div>` : ""}
      ${configurazione.audio_a_parte ? `<label class="campo">Voce
        <select data-voce="${esc(p.nome)}">${opzioniVoce(b.voci?.[p.nome])}</select></label>` : ""}
    </article>`).join("")}</div>`;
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
function caricaVoci() {
  vociInArrivo ||= api("/api/voci").then((r) => {
    vociDisponibili = r.voci;
    document.querySelectorAll("select[data-voce]").forEach((el) => {
      el.innerHTML = opzioniVoce(film?.bibbia?.voci?.[el.dataset.voce]);
    });
  }).catch((e) => { vociInArrivo = null; avvisa(e.message); });
}

function vistaMondo() {
  const b = film.bibbia;
  const f = b.fotografia || {};
  return `
    <section class="blocco"><h3 class="titoletto">Ambienti</h3>
      <div class="griglia">${(b.art_department?.ambienti || []).map((a) => `
        <article class="carta"><span class="etichetta">Scena ${esc(a.scena)}</span><p class="en">${esc(a.ambiente_en)}</p></article>`).join("")}</div>
    </section>
    <section class="blocco"><h3 class="titoletto">Look</h3>
      <div class="griglia">
        <article class="carta"><div><span class="etichetta">Stile</span><p>${esc(f.stile_generale)}</p></div><div><span class="etichetta">Palette</span><p>${esc(f.palette)}</p></div></article>
        <article class="carta"><div><span class="etichetta">Pellicola e look</span><p>${esc(f.pellicola_o_look)}</p></div><div><span class="etichetta">Color grading</span><p>${esc(f.color_grading)}</p></div></article>
        <article class="carta"><div><span class="etichetta">Luci</span><p>${esc(b.luci?.schema_generale)}</p></div></article>
      </div>
    </section>`;
}

// --- Inquadrature (pre-produzione e riprese) ----------------------------------

function inquadratura(i, modo) {
  const b = film.bibbia;
  const n = String(i.numero).padStart(2, "0");
  const prompt = b.prompt.inquadrature.find((p) => p.numero === i.numero);
  const luce = b.luci?.inquadrature?.find((x) => x.numero === i.numero);
  const foto = b.fotografia?.inquadrature?.find((x) => x.numero === i.numero);
  const clip = film.file.includes(`clip_${n}.mp4`), tavola = film.file.includes(`storyboard_${n}.jpg`);
  const verticale = verticali();
  // fatte prima che il prompt cambiasse: si vedono ancora, ma non mostrano le modifiche
  const superata = film.superati?.includes(modo === "riprese" && clip ? `clip_${n}.mp4` : `storyboard_${n}.jpg`);
  const controlli = modo === "riprese" ? film.controllo_qualita : film.controllo_tavole;
  const esito = superata ? null : (controlli || []).filter((r) => r.inquadratura === i.numero).at(-1);

  const visivo = modo === "riprese" && clip
    ? `<video src="${media(`clip_${n}.mp4`)}" controls playsinline preload="metadata" ${tavola ? `poster="${media(`storyboard_${n}.jpg`)}"` : ""}></video><span class="stato-media">Clip</span>`
    : tavola ? `<img src="${media(`storyboard_${n}.jpg`)}" alt="Storyboard dell'inquadratura ${i.numero}" loading="lazy"><span class="stato-media">Tavola</span>`
    : `<span class="numero">${i.numero}</span>`;

  const aMano = configurazione.motore_manuale;
  const tipo = modo === "preproduzione" ? "tavola" : "clip";
  const genera = aMano ? "" : modo === "preproduzione"
    ? `<button class="btn btn-piccolo" data-tavola="${i.numero}" ${tavolePronte() ? "" : "disabled"}>${icona(tavola ? "rifai" : "tavola", "piccola")} ${tavola ? "Rifai la tavola" : "Fai la tavola"}</button>`
    : `<button class="btn btn-piccolo" data-gira="${i.numero}" ${pronto() ? "" : "disabled"}>${icona(clip ? "rifai" : "ripresa", "piccola")} ${clip ? "Rigira" : "Gira"} questa</button>`;
  // Copia e carica: per generare altrove (sito di Higgsfield, ChatGPT) e riportare qui il risultato.
  const azioni = `${genera}
    <button class="btn btn-piccolo ${aMano ? "" : "btn-testo"}" data-copia-prompt="${i.numero}">${icona("copia", "piccola")} Copia il prompt</button>
    <label class="btn btn-piccolo ${aMano ? "" : "btn-testo"}">${icona("carica", "piccola")} Carica ${tipo === "tavola" ? "la tua tavola" : "la tua clip"}
      <input type="file" hidden accept="${tipo === "tavola" ? "image/jpeg,image/png,image/webp" : "video/mp4,video/quicktime,video/webm"}" data-carica-file="${tipo}:${i.numero}"></label>`;

  return `
    <article class="inq">
      <div class="media ${verticale ? "verticale" : ""}">${visivo}</div>
      <div class="info">
        <h3>Inquadratura ${i.numero}<small>scena ${esc(i.scena)} · ${esc(i.durata_secondi)}s · ${esc(i.piano)}</small></h3>
        <p class="azione-inq">${esc(i.azione)}</p>
        ${i.battuta ? `<p class="battuta-inq">“${esc(i.battuta)}”</p>` : ""}
        ${esito && (modo === "riprese" ? clip : tavola) ? `<p class="qc ${esito.ok ? "approvata" : "bocciata"}">${icona(esito.ok ? "fatto" : "avviso", "piccola")}
          ${esito.ok ? (modo === "riprese" ? "Approvata dal controllo qualità" : "Approvata dal controllo delle tavole") : `Bocciata: ${esc((esito.problemi || []).join("; "))}`}${esito.tentativo > 1 ? ` · tentativo ${esito.tentativo}` : ""}</p>` : ""}
        ${superata ? `<p class="qc bocciata">${icona("avviso", "piccola")} ${modo === "riprese" && clip ? "Clip girata" : "Tavola fatta"} col prompt vecchio: ${modo === "riprese" && clip ? "rigirala" : "rifalla"} per vedere le modifiche</p>` : ""}
        <div class="azioni-inq">${azioni}</div>
        <details>
          <summary>Regia, luce e prompt</summary>
          <dl>
            <dt>Camera</dt><dd>${esc(i.movimento_camera)}</dd>
            ${i.recitazione ? `<dt>Recitazione</dt><dd>${esc(i.recitazione)}</dd>` : ""}
            ${foto ? `<dt>Ottica</dt><dd>${esc([foto.ottica, foto.composizione].filter(Boolean).join(", "))}</dd>` : ""}
            ${luce ? `<dt>Luce</dt><dd>${esc(luce.luce)}</dd>` : ""}
          </dl>
          <label class="campo spazio-sopra">Prompt per ${esc(motoreNome())}
            <textarea id="prompt-${i.numero}">${esc(prompt?.prompt)}</textarea></label>
          <label class="campo spazio-sopra">Primo fotogramma, usato per la tavola
            <textarea id="fotogramma-${i.numero}" placeholder="Se resta vuoto, la tavola mostra l'inizio del prompt video">${esc(prompt?.primo_fotogramma)}</textarea></label>
          <div class="riga-prompt"><button class="btn btn-piccolo" data-salva-prompt="${i.numero}">Salva il ritocco</button></div>
        </details>
      </div>
    </article>`;
}

const verticali = () => /^(9:16|4:5)$/.test(String(film.bibbia.brief.formato));

function fasePreproduzione() {
  const s = statoFilm(film);
  return `
    ${testaFase("Pre-produzione", "Lo storyboard: un'immagine per inquadratura, per vedere il look prima di spendere crediti video. Rifai le tavole che non ti convincono.",
      tavolePronte() && s.tavole ? `<button class="btn" data-azione="storyboard-tutto">${icona("rifai")} Rifai tutte le tavole</button>` : "")}
    <div class="inquadrature ${verticali() ? "verticali" : ""}">${film.bibbia.regia.inquadrature.map((i) => inquadratura(i, "preproduzione")).join("")}</div>`;
}

function faseRiprese() {
  const s = statoFilm(film);
  return `
    ${testaFase("Riprese", `Le clip video, una per inquadratura. ${configurazione.ffmpeg ? "Il controllo qualità guarda ogni clip e rigira quelle venute male." : "Con ffmpeg installato, il controllo qualità guarderebbe ogni clip."}`,
      pronto() && s.clip ? `<button class="btn" data-azione="gira-tutto">${icona("rifai")} Rigira tutto</button>` : "")}
    <div class="inquadrature ${verticali() ? "verticali" : ""}">${film.bibbia.regia.inquadrature.map((i) => inquadratura(i, "riprese")).join("")}</div>`;
}

// --- Montaggio ed export ------------------------------------------------------

function faseMontaggio() {
  const s = statoFilm(film);
  const riga = (nomeIcona, titolo, descrizione, azione) => `
    <div class="esportazione"><span class="icona-riquadro">${icona(nomeIcona)}</span>
      <div><strong>${titolo}</strong><span>${descrizione}</span></div>${azione}</div>`;
  const scarica = (tipo, attivo = true) => `<a class="btn btn-piccolo" href="${esportazione(tipo)}" download ${attivo ? "" : 'aria-disabled="true" tabindex="-1"'}>${icona("scarica", "piccola")} Scarica</a>`;
  return `
    ${testaFase("Montaggio ed export", "Il film montato e tutto quello che ti serve per pubblicarlo o portarlo altrove.")}
    ${s.montato ? `<div class="film-finale"><video src="${media("film.mp4")}" controls playsinline></video></div>`
      : s.clip < s.totale ? `<p class="nota-riquadro spazio-sotto">Il film montato comparirà qui quando tutte le clip saranno girate.</p>` : ""}
    <div class="esportazioni">
      ${configurazione.audio_a_parte ? riga("audio", "Voci e suoni", "Rifà battute e suoni d'ambiente (meno di 2 crediti a inquadratura) e rimonta il film, senza rigirare le clip",
        `<button class="btn btn-piccolo" data-azione="rifai-audio" ${s.clip ? "" : "disabled"}>${icona("rifai", "piccola")} Rifai</button>`) : ""}
      ${riga("pellicola", "Film", s.montato ? "Il film finale in .mp4" : "Disponibile dopo il montaggio", scarica("film", s.montato))}
      ${riga("ripresa", "Clip e storyboard", s.clip || s.tavole ? "Tutte le clip e le tavole in un .zip" : "Ancora niente da scaricare", scarica("media", s.clip || s.tavole))}
      ${riga("documento", `Prompt per ${esc(motoreNome())}`, "Un .txt con un prompt per inquadratura, da incollare anche a mano nel motore video", scarica("prompt"))}
      ${riga("note", "Sottotitoli", "Le battute con i tempi delle inquadrature, in .srt", scarica("srt"))}
      ${riga("scrittura", "Script completo", "Copione, cast, look e prompt in un .md", scarica("script"))}
      ${riga("stampa", "Copione da stampare", "Si apre la stampa: scegli «Salva come PDF» per averlo in PDF", `<button class="btn btn-piccolo" data-azione="stampa">${icona("stampa", "piccola")} Stampa</button>`)}
      ${riga("cartella", "Pacchetto completo", "Tutto il progetto in un .troupe.zip, da reimportare anche su un altro computer", scarica("pacchetto"))}
    </div>`;
}

// --- Materiali e note ---------------------------------------------------------

function faseMateriali() {
  const usi = configurazione.usi_materiale;
  return `
    ${testaFase("Materiali", "Foto, moodboard, prodotto e documenti che la troupe usa come riferimento.")}
    ${materialiDaApplicare && film.da_completare == null ? `<section class="prossimo"><p class="testo"><strong>Materiali nuovi aggiunti.</strong> La troupe non li ha ancora usati.</p>
      <div class="azioni"><button class="btn btn-primario" data-azione="applica-materiali">Fai rifare il lavoro con i nuovi materiali</button></div></section>` : ""}
    ${film.materiali.length ? `<div class="griglia-materiali">${film.materiali.map((m) => `
      <article class="scheda-materiale">
        <div class="anteprima" ${m.anteprima ? `style="background-image:url('${media(m.anteprima)}')"` : ""}>${m.anteprima ? "" : icona(ICONE_USO[m.uso] || "documento")}</div>
        <div class="corpo">
          <div class="riga"><span class="uso">${icona(ICONE_USO[m.uso] || "documento", "piccola")} ${esc(usi[m.uso] || m.uso)}</span>
            <button class="btn-icona" data-elimina-materiale="${esc(m.file)}" aria-label="Togli ${esc(m.file)}">${icona("cestino", "piccola")}</button></div>
          <p>${esc(m.nota || m.file)}</p>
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
  const nomi = { tipo_video: "Tipo di video", durata_secondi: "Durata (s)", formato: "Formato", piattaforma: "Piattaforma", parlato: "Parole", lingua_dialoghi: "Lingua",
    stile: "Stile", tono: "Tono", note: "Note" };
  return `
    ${testaFase("Note della troupe", "Cosa hanno corretto i revisori e cosa avevi chiesto tu.")}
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

// --- Lavori in corso dentro un film ---------------------------------------------

function seguiInFilm(id) {
  const titoli = { troupe: "La troupe sta lavorando", storyboard: "Sto facendo lo storyboard", video: "Si gira", audio: "Faccio voci e suoni" };
  segui(id, (stato) => {
    const corrente = stato.tipo === "troupe" ? configurazione.agenti[stato.agente]?.nome : null;
    const box = $("#prossimo");
    if (!box) return;
    const aperto = box.querySelector("details")?.open;
    box.innerHTML = `<section class="prossimo in-corso" aria-live="polite">
      <p class="testo"><strong>${titoli[stato.tipo] || "Lavoro in corso"}</strong>${corrente ? ` · ora: ${esc(corrente)}` : ""}
        <br>${esc((stato.log.at(-1) || "").replace(/^[^\p{L}\p{N}]+/u, ""))}</p>
      <details ${aperto ? "open" : ""}><summary>Registro dei lavori</summary><pre class="registro">${esc(stato.log.join("\n"))}</pre></details>
    </section>`;
    document.querySelectorAll("#fase button, .rotaia .gestisci button").forEach((el) => (el.disabled = true));
  }, (stato) => {
    // Un lavoro può finire senza risultati (filtro di Higgsfield, richiesta rifiutata): lo diciamo, col motivo.
    const motivo = [...stato.log].reverse().find((r) => r.includes("⚠️"))?.replace(/^[^\p{L}]+/u, "");
    if (stato.stato === "errore") avvisa(`Qualcosa è andato storto: ${stato.errore}`);
    else if (stato.fatti === 0) avvisa(`${stato.tipo === "video" ? "Nessuna clip" : "Nessuna tavola"} è arrivata. ${motivo || "Guarda il registro dei lavori."}`);
    else if (stato.fatti < stato.richiesti) {
      // qualcuna è arrivata e qualcuna no: diciamo quali mancano e perché
      const mancanti = stato.log.map((r) => r.match(/❌ \D*#(\d+)/)?.[1]).filter(Boolean);
      const cosa = { video: "clip", audio: "inquadrature con l'audio" }[stato.tipo] || "tavole";
      avvisa(`Arrivate ${stato.fatti} ${cosa} su ${stato.richiesti}${mancanti.length ? `: manca la #${mancanti.join(", #")}` : ""}. ${motivo || "Guarda il registro dei lavori."}`);
    }
    else avvisa({ troupe: "La troupe ha finito.", storyboard: `Storyboard: ${stato.fatti} ${stato.fatti === 1 ? "tavola fatta" : "tavole fatte"}.`, video: `Riprese: ${stato.fatti} ${stato.fatti === 1 ? "clip girata" : "clip girate"}.`, audio: "Voci e suoni pronti: il film è rimontato." }[stato.tipo] || "Fatto.", "info");
    if (stato.tipo === "troupe") materialiDaApplicare = false;
    caricaConsumi();
    if (film?.id === stato.progetto) fattePrima = statoFilm(film).fatte;
    if (film?.id === stato.progetto && location.hash.startsWith(`#/film/${encodeURIComponent(stato.progetto)}`)) {
      // dopo una modifica della troupe si torna al copione, dove sono evidenziate le parti cambiate
      const fase = stato.tipo === "troupe" && stato.stato === "finito" && film.fase !== "materiali" ? "scrittura" : film.fase;
      if (fase !== film.fase) { schedaScrittura = "copione"; history.replaceState(null, "", rottaFilm(fase)); }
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
  const numero = (n) => n == null ? "?" : `${b.esatta ? "" : "~"}${Number(n).toLocaleString("it-IT", { maximumFractionDigits: 2 })}`;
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

async function salvaPrompt(numero, bottone) {
  await conAttesa(bottone, async () => {
    const prompt = $(`#prompt-${numero}`).value;
    const primo_fotogramma = $(`#fotogramma-${numero}`).value;
    await api(urlFilm(`/prompt/${numero}`), { method: "PUT", body: { prompt, primo_fotogramma } });
    const voce = film.bibbia.prompt.inquadrature.find((i) => i.numero === numero);
    if (voce) Object.assign(voce, { prompt, primo_fotogramma });
    avvisa(`Prompt dell'inquadratura ${numero} salvato.`, "info");
  });
}

async function annullaModifica() {
  const ok = await chiedi({ titolo: "Annullare l'ultima modifica?", conferma: "Annulla la modifica",
    testo: "Il film torna com'era prima: copione, cast, regia e prompt. Tavole e clip già fatte restano." });
  if (!ok) return;
  try {
    const fase = film.fase;
    film = await api(urlFilm("/annulla"), { method: "POST" });
    film.fase = fase;
    disegnaFilm();
    avvisa("Modifica annullata: il film è tornato com'era.", "info");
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
  schedaScrittura = "copione";
  if (film.fase !== "scrittura") {
    film.fase = "scrittura";
    history.replaceState(null, "", rottaFilm("scrittura"));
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
    const fase = film.fase;
    film = await api(urlFilm(`/materiali/${encodeURIComponent(nome)}`), { method: "DELETE" });
    film.fase = fase;
    disegnaFilm();
  } catch (e) { avvisa(e.message); }
}

// ---------------------------------------------------------------------------
// Impostazioni
// ---------------------------------------------------------------------------

let motori = [];

async function mostraImpostazioni() {
  mostraVista("vista-impostazioni");
  try {
    let campi;
    [campi, motori] = await Promise.all([api("/api/impostazioni"), api("/api/motori")]);
    disegnaImpostazioni(campi);
  } catch (e) { avvisa(e.message); }
}

// [id, nome, variabile della chiave, variabile del modello]
const FORNITORI = [
  ["anthropic", "Claude", "ANTHROPIC_API_KEY", "TROUPE_CLAUDE_MODEL"],
  ["openai", "OpenAI", "OPENAI_API_KEY", "TROUPE_OPENAI_MODEL"],
];

function campoImpostazione(c) {
  return `
    <div class="impostazione">
      <label class="campo" for="campo-${c.chiave}">${esc(c.etichetta)}</label>
      ${c.segreta ? `<div class="riga-segreta">
          <input type="password" id="campo-${c.chiave}" name="${c.chiave}" autocomplete="off" placeholder="${c.impostata ? "Lascia vuoto per tenere quella attuale" : "Incolla qui la chiave"}">
          ${c.impostata ? `<span class="gia">${icona("fatto", "piccola")} impostata ${esc(c.anteprima)}</span>` : ""}</div>`
        : `<input id="campo-${c.chiave}" name="${c.chiave}" value="${esc(c.valore)}" autocomplete="off">`}
      <span class="aiuto">${esc(c.aiuto)}${c.segreta && c.impostata ? ` <button type="button" class="btn btn-testo btn-piccolo btn-pericolo" data-cancella="${c.chiave}">Rimuovi</button>` : ""}</span>
    </div>`;
}

/** Il campo del modello parte con il valore salvato; l'elenco vero arriva dal fornitore. */
function campoModello(c, fornitore) {
  return `
    <div class="impostazione">
      <label class="campo" for="campo-${c.chiave}">${esc(c.etichetta)}</label>
      <div class="riga-segreta" id="scelta-${fornitore}">
        <select id="campo-${c.chiave}" name="${c.chiave}" data-attuale="${esc(c.valore)}">
          <option value="${esc(c.valore)}">${esc(c.valore || "Predefinito")}</option></select>
        <button type="button" class="btn btn-piccolo" data-ricarica-modelli="${fornitore}">${icona("rifai", "piccola")} Aggiorna</button>
      </div>
      <span class="aiuto" id="aiuto-${fornitore}">${esc(c.aiuto)}</span>
    </div>`;
}

function gruppoAgenti(campi) {
  const per = Object.fromEntries(campi.map((c) => [c.chiave, c]));
  const scelto = per.TROUPE_PROVIDER?.valore || configurazione.fornitore || "anthropic";
  return `
    <div class="impostazione">
      <span class="campo">${esc(per.TROUPE_PROVIDER.etichetta)}</span>
      <div class="segmenti" role="radiogroup" aria-label="${esc(per.TROUPE_PROVIDER.etichetta)}">
        ${FORNITORI.map(([id, nome, chiave]) => `<label><input type="radio" name="TROUPE_PROVIDER" value="${id}" ${id === scelto ? "checked" : ""}>
          <span>${nome}<small class="aiuto">${per[chiave].impostata ? "chiave pronta" : "manca la chiave"}</small></span></label>`).join("")}
      </div>
      <span class="aiuto">${esc(per.TROUPE_PROVIDER.aiuto)}</span>
    </div>
    ${FORNITORI.map(([id, , chiave, modello]) => `
      <div class="fornitore" data-fornitore="${id}" ${id === scelto ? "" : "hidden"}>
        ${campoImpostazione(per[chiave])}
        ${campoModello(per[modello], id)}
      </div>`).join("")}`;
}

/** Pulsanti a scelta unica: per le impostazioni che hanno poche risposte possibili. */
function sceltaUnica(c, opzioni, aiuto = c.aiuto) {
  return `
    <div class="impostazione">
      <span class="campo">${esc(c.etichetta)}</span>
      <div class="segmenti" role="radiogroup" aria-label="${esc(c.etichetta)}">
        ${opzioni.map(([valore, testo, nota]) => `<label><input type="radio" name="${c.chiave}" value="${esc(valore)}" ${String(c.valore) === String(valore) ? "checked" : ""}>
          <span>${esc(testo)}${nota ? `<small class="aiuto">${esc(nota)}</small>` : ""}</span></label>`).join("")}
      </div>
      <span class="aiuto" id="aiuto-${c.chiave}">${esc(aiuto)}</span>
    </div>`;
}

/** Menu che parte dal valore salvato; l'elenco vero arriva dal catalogo del motore. */
function menuCatalogo(c) {
  return `
    <div class="impostazione">
      <label class="campo" for="campo-${c.chiave}">${esc(c.etichetta)}</label>
      <select id="campo-${c.chiave}" name="${c.chiave}" data-attuale="${esc(c.valore)}">
        <option value="${esc(c.valore)}">${esc(c.valore || "Da scegliere")}</option></select>
      <span class="aiuto" id="aiuto-${c.chiave}">${esc(c.aiuto)}</span>
    </div>`;
}

function gruppoVideo(campi) {
  const per = Object.fromEntries(campi.map((c) => [c.chiave, c]));
  const scelto = per.TROUPE_MOTORE_VIDEO.valore || configurazione.motore_video;
  per.TROUPE_MOTORE_VIDEO.valore = scelto;
  per.TROUPE_PARTI_DA_STORYBOARD.valore ||= "si";
  per.TROUPE_QUALITA_VIDEO.valore ||= "pro";
  per.TROUPE_AUDIO.valore ||= "a-parte";
  return `
    ${sceltaUnica(per.TROUPE_MOTORE_VIDEO, motori.map((m) => [m.id, m.nome, m.manuale ? "" : m.collegato ? "collegato" : "da collegare"]))}
    ${motori.map((m) => `
      <div class="fornitore" data-motore="${m.id}" ${m.id === scelto ? "" : "hidden"}>
        <p class="aiuto">${esc(m.descrizione)}</p>
        ${m.con_chiavi ? campi.filter((c) => c.motore === m.id).map(campoImpostazione).join("") : `
          <div class="stato-motore ${m.collegato ? "ok" : ""}">
            <span>${icona(m.collegato ? "fatto" : "avviso", "piccola")} ${esc(m.testo)}${m.saldo != null ? ` · <strong>${Number(m.saldo).toLocaleString("it-IT")} crediti</strong>` : ""}</span>
            ${m.manuale ? "" : `<button type="button" class="btn btn-piccolo ${m.collegato ? "btn-testo" : "btn-primario"}" data-accedi-motore="${m.id}">${m.collegato ? "Cambia account" : "Collegati"}</button>`}
          </div>`}
      </div>`).join("")}
    <div class="riga-catalogo">
      <span class="aiuto" id="stato-catalogo">Leggo il catalogo dei modelli…</span>
      <button type="button" class="btn btn-piccolo" data-aggiorna-catalogo>${icona("rifai", "piccola")} Aggiorna il catalogo</button>
    </div>
    ${menuCatalogo(per.TROUPE_MODELLO_VIDEO)}
    ${menuCatalogo(per.TROUPE_MODELLO_IMMAGINI)}
    ${menuCatalogo({ ...per.TROUPE_MODELLO_LABIALE, valore: per.TROUPE_MODELLO_LABIALE.valore || "seedance_2_0_mini" })}
    ${sceltaUnica(per.TROUPE_PARTI_DA_STORYBOARD, [["si", "Sì"], ["no", "No"]])}
    ${sceltaUnica(per.TROUPE_QUALITA_VIDEO, [["std", "Std", "la più economica"], ["pro", "Pro", "consigliata"], ["4k", "4K", "la più cara"]])}
    ${sceltaUnica(per.TROUPE_AUDIO, [["a-parte", "A parte", "voci e suoni veri, consigliato"], ["modello", "Dal modello video", "più veloce, audio scadente"]])}`;
}

function gruppoBudget(campi) {
  const per = Object.fromEntries(campi.map((c) => [c.chiave, c]));
  per.TROUPE_RITENTATIVI.valore ||= "1";
  per.TROUPE_RITENTATIVI_TAVOLE.valore ||= "0";
  const crediti = per.TROUPE_CREDITI_PER_SECONDO;
  const stimaDalMotore = motori.find((m) => m.id === configurazione.motore_video)?.stima;
  return `
    ${sceltaUnica(per.TROUPE_BUDGET_MENSILE, [["", "Nessuno"], ...["5", "10", "20", "50", "100", "200", "500"].map((d) => [d, `$${d}`])])}
    <div class="impostazione">
      <label class="campo" for="campo-${crediti.chiave}">${esc(crediti.etichetta)}</label>
      ${stimaDalMotore ? `<p class="aiuto">Non serve con ${esc(motoreNome())}: il costo di ogni clip lo calcola il motore, esatto.</p>` : ""}
      <input ${stimaDalMotore ? "hidden" : ""} id="campo-${crediti.chiave}" name="${crediti.chiave}" type="number" inputmode="decimal" min="0" step="0.1" value="${esc(crediti.valore)}" placeholder="Es. 2">
      <span class="aiuto">${esc(crediti.aiuto)}</span>
    </div>
    ${sceltaUnica(per.TROUPE_RITENTATIVI_TAVOLE, [["0", "Mai"], ["1", "1 volta"], ["2", "2 volte"], ["3", "3 volte"]])}
    ${sceltaUnica(per.TROUPE_RITENTATIVI, [["0", "Mai"], ["1", "1 volta"], ["2", "2 volte"], ["3", "3 volte"]])}`;
}

function disegnaImpostazioni(campi) {
  const gruppi = [...new Set(campi.map((c) => c.gruppo))];
  const titoli = { Agenti: ["Agenti", "Il cervello della troupe."],
    Video: ["Video", "Il motore che disegna lo storyboard e gira le clip."],
    Budget: ["Budget e qualità", "Per la stima dei crediti e i controlli sulle clip."] };
  const disegna = { Agenti: gruppoAgenti, Video: gruppoVideo, Budget: gruppoBudget };
  $("#vista-impostazioni").innerHTML = `
    <div class="impostazioni">
      <h1 class="titolone">Impostazioni</h1>
      <p class="sottotitolo">Le chiavi restano solo su questo Mac, nel file <code>troupe/.env</code>, e valgono subito, senza riavviare.</p>
      <section class="gruppo" id="riepilogo-consumi" aria-live="polite"></section>
      <form id="form-impostazioni">
        ${gruppi.map((g) => `
          <section class="gruppo">
            <div><h2 class="titoletto">${esc(titoli[g]?.[0] || g)}</h2><p class="aiuto">${esc(titoli[g]?.[1] || "")}</p></div>
            ${disegna[g] ? disegna[g](campi.filter((c) => c.gruppo === g)) : campi.filter((c) => c.gruppo === g).map(campoImpostazione).join("")}
          </section>`).join("")}
        <button class="btn btn-primario" type="submit">Salva le impostazioni</button>
      </form>
    </div>`;
  const scelto = $('input[name="TROUPE_PROVIDER"]:checked')?.value;
  if (scelto) caricaModelli(scelto);
  caricaCatalogo();
  caricaConsumi();
}

// --- Catalogo del motore video -------------------------------------------------

let catalogo = null;

const durateTesto = (d) => !d.length ? "" : d.length > 2 && d.at(-1) - d[0] === d.length - 1 ? `${d[0]}–${d.at(-1)} s` : `${d.join(" o ")} s`;

/** Opzioni raggruppate per famiglia (Kling 3.0, Seedance 2.5...), con il valore salvato sempre presente. */
function opzioniCatalogo(modelli, attuale, mostraDurate, vuota = ["", "Da scegliere"]) {
  // "Kling 3.0 · Pro · Text to video" si raggruppa per famiglia; "Kling v3.0" (senza ·) per marca.
  const famiglie = {};
  for (const m of modelli) {
    const [famiglia, ...resto] = m.nome.split(" · ");
    const parole = famiglia.split(" ");
    const marca = resto.length ? famiglia : ["Google", "Happy", "Ad"].includes(parole[0]) ? parole.slice(0, 2).join(" ") : parole[0];
    const gruppo = Object.keys(famiglie).find((k) => k.toLowerCase() === marca.toLowerCase()) || marca;
    (famiglie[gruppo] ||= []).push({ ...m, etichetta: m.nome });
  }
  const dettagli = (m) => [mostraDurate && durateTesto(m.durate), m.formati.filter((f) => /^\d/.test(f)).slice(0, 4).join(" ")].filter(Boolean).join(" · ");
  return `<option value="${vuota[0]}"><span>${esc(vuota[1])}</span></option>`
    + (attuale && attuale !== vuota[0] && !modelli.some((m) => m.id === attuale) ? `<option value="${esc(attuale)}"><span>${esc(attuale)}</span><small>non più in catalogo</small></option>` : "")
    + Object.entries(famiglie).map(([famiglia, voci]) => `<optgroup label="${esc(famiglia)}">${voci.map((m) =>
      `<option value="${esc(m.id)}"><span>${esc(m.etichetta)}</span><small>${esc(dettagli(m))}</small></option>`).join("")}</optgroup>`).join("");
}

async function caricaCatalogo(aggiorna = false) {
  const motore = $('input[name="TROUPE_MOTORE_VIDEO"]:checked')?.value;
  const stato = $("#stato-catalogo");
  if (!motore || !stato) return;
  const menu = ["TROUPE_MODELLO_VIDEO", "TROUPE_MODELLO_IMMAGINI", "TROUPE_MODELLO_LABIALE"].map((k) => $(`#campo-${k}`));
  menu.forEach((m) => (m.disabled = true));
  stato.textContent = aggiorna ? "Rileggo il catalogo dal motore…" : "Leggo il catalogo dei modelli…";
  try {
    catalogo = await api(`/api/motori/${motore}/modelli${aggiorna ? "?aggiorna=1" : ""}`);
    const [video, immagini, labiale] = menu;
    // "<button><selectedcontent>" mostra nel campo chiuso nome e dettagli del modello scelto.
    const testa = `<button type="button"><selectedcontent></selectedcontent></button>`;
    video.innerHTML = testa + opzioniCatalogo(catalogo.video, video.dataset.attuale, true);
    immagini.innerHTML = testa + opzioniCatalogo(catalogo.immagini, immagini.dataset.attuale, false);
    video.value = video.dataset.attuale;
    immagini.value = immagini.dataset.attuale;
    labiale.innerHTML = testa + opzioniCatalogo(catalogo.video.filter((m) => m.voce), labiale.dataset.attuale, true, ["no", "Nessuno: voce sopra la clip"]);
    labiale.value = labiale.dataset.attuale;
    const quando = new Date(catalogo.aggiornato * 1000).toLocaleString("it-IT", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
    stato.textContent = `${catalogo.video.length} modelli video e ${catalogo.immagini.length} per le immagini · catalogo del ${quando}`;
  } catch (e) {
    stato.textContent = e.message;
  } finally {
    menu.forEach((m) => (m.disabled = false));
    descriviModelloVideo();
  }
}

/** Sotto il menu: cosa sa fare il modello scelto, e se può partire dallo storyboard. */
function descriviModelloVideo() {
  const id = $("#campo-TROUPE_MODELLO_VIDEO")?.value;
  const m = catalogo?.video.find((x) => x.id === id);
  const aiuto = $("#aiuto-TROUPE_MODELLO_VIDEO");
  const parti = document.querySelectorAll('input[name="TROUPE_PARTI_DA_STORYBOARD"]');
  if (!aiuto) return;
  if (!m) {
    aiuto.textContent = "L'elenco arriva dal motore, con durate e formati che ogni modello accetta.";
    return;
  }
  const formati = m.formati.filter((f) => /^\d/.test(f));
  aiuto.textContent = [durateTesto(m.durate) && `Durate: ${durateTesto(m.durate)}`, formati.length && `formati: ${formati.join(", ")}`,
    m.da_immagine ? "può partire dallo storyboard" : "non può partire dallo storyboard"].filter(Boolean).join(" · ");
  parti.forEach((r) => (r.disabled = !m.da_immagine));
  $("#aiuto-TROUPE_PARTI_DA_STORYBOARD").textContent = m.da_immagine
    ? "Ogni clip parte dalla sua tavola, se c'è: i personaggi restano più uguali."
    : "Questo modello parte solo dal testo: lo storyboard serve a te per approvare il look.";
}

document.addEventListener("change", (e) => {
  if (e.target.name === "TROUPE_MODELLO_VIDEO") return descriviModelloVideo();
  if (e.target.name !== "TROUPE_MOTORE_VIDEO") return;
  document.querySelectorAll("[data-motore]").forEach((blocco) => (blocco.hidden = blocco.dataset.motore !== e.target.value));
  caricaCatalogo();
});

async function caricaModelli(fornitore) {
  const [, , , variabile] = FORNITORI.find(([id]) => id === fornitore);
  const campo = $(`#campo-${variabile}`);
  const aiuto = $(`#aiuto-${fornitore}`);
  if (!campo) return;
  const attuale = campo.dataset.attuale;
  campo.disabled = true;
  aiuto.textContent = "Chiedo l'elenco dei modelli…";
  try {
    const { modelli, predefinito } = await api(`/api/modelli/${fornitore}`);
    const ids = modelli.map((m) => m.id);
    // <button><selectedcontent> mostra nel campo chiuso la stessa riga dell'elenco (nome e codice).
    campo.innerHTML = `<button type="button"><selectedcontent></selectedcontent></button>`
      + `<option value=""><span>Predefinito</span><small>${esc(predefinito)}</small></option>`
      + (attuale && !ids.includes(attuale) ? `<option value="${esc(attuale)}"><span>${esc(attuale)}</span><small>non più in elenco</small></option>` : "")
      + modelli.map((m) => `<option value="${esc(m.id)}"><span>${esc(m.nome)}</span><small>${[m.nome !== m.id && m.id, m.prezzo && `$${m.prezzo[0]} / $${m.prezzo[1]} per milione`].filter(Boolean).map(esc).join(" · ")}</small></option>`).join("");
    campo.value = attuale;
    aiuto.textContent = `${modelli.length} modelli disponibili con la tua chiave.`;
  } catch (e) {
    aiuto.textContent = e.message;
  } finally {
    campo.disabled = false;
  }
}

document.addEventListener("change", (e) => {
  if (e.target.name !== "TROUPE_PROVIDER") return;
  document.querySelectorAll("[data-fornitore]").forEach((blocco) => (blocco.hidden = blocco.dataset.fornitore !== e.target.value));
  caricaModelli(e.target.value);
});

document.addEventListener("submit", async (e) => {
  if (e.target.id !== "form-impostazioni") return;
  e.preventDefault();
  const valori = Object.fromEntries(new FormData(e.target));
  await conAttesa(e.submitter, async () => {
    disegnaImpostazioni(await api("/api/impostazioni", { method: "PUT", body: { valori } }));
    await caricaStato();
    avvisa("Impostazioni salvate.", "info");
  });
});

// ---------------------------------------------------------------------------
// Clic
// ---------------------------------------------------------------------------

document.addEventListener("click", async (e) => {
  const el = e.target.closest("[data-azione], [data-passo], [data-scheda], [data-togli], [data-tavola], [data-gira], [data-salva-prompt], [data-elimina-materiale], [data-cancella], [data-ricarica-modelli], [data-aggiorna-catalogo], [data-copia-prompt], [data-accedi-motore], [data-suggerisci]");
  if (!el || el.disabled) return;
  const d = el.dataset;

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
  if (d.scheda) { schedaScrittura = d.scheda; $("#fase").innerHTML = contenutoFase(); return $(`[data-scheda="${d.scheda}"]`)?.focus(); }
  if (d.togli) {
    const [chi, n] = d.togli.split(":");
    listaDi(chi).splice(Number(n), 1);
    return ridisegnaElenco(chi);
  }
  if (d.tavola) return avvia("/storyboard", { numeri: [Number(d.tavola)] });
  if (d.gira) return chiediConferma([Number(d.gira)]);
  if (d.salvaPrompt) return salvaPrompt(Number(d.salvaPrompt), el);
  if (d.eliminaMateriale) return togliMateriale(d.eliminaMateriale);
  if (d.ricaricaModelli) return caricaModelli(d.ricaricaModelli);
  if (d.copiaPrompt) {
    const testo = film.bibbia.prompt.inquadrature.find((i) => i.numero === Number(d.copiaPrompt))?.prompt || "";
    try { await navigator.clipboard.writeText(testo); avvisa(`Prompt dell'inquadratura ${d.copiaPrompt} copiato.`, "info"); }
    catch { avvisa("Non riesco a copiare: apri «Regia, luce e prompt» e copialo da lì."); }
    return;
  }
  if (d.accediMotore) {
    await api(`/api/motori/${d.accediMotore}/accedi`, { method: "POST" });
    avvisa("Si è aperta la pagina di accesso nel browser. Quando hai finito, torna qui.", "info");
    setTimeout(mostraImpostazioni, 8000);
    return;
  }
  if (el.hasAttribute("data-aggiorna-catalogo")) return caricaCatalogo(true);
  if (d.cancella) {
    const ok = await chiedi({ titolo: "Rimuovere la chiave?", testo: "Troupe non potrà più usarla finché non ne inserisci una nuova.", conferma: "Rimuovi", pericolo: true });
    if (!ok) return;
    disegnaImpostazioni(await api("/api/impostazioni", { method: "PUT", body: { cancella: [d.cancella] } }));
    return caricaStato();
  }

  const azioni = {
    modifica: chiediModifica,
    riprendi: () => avvia("/riprendi"),
    "annulla-modifica": annullaModifica,
    "storyboard-mancanti": () => avvia("/storyboard", { numeri: numeriSenza("tavola") }),
    "storyboard-tutto": () => avvia("/storyboard", { numeri: null }),
    gira: () => chiediConferma(numeriSenza("clip")),
    "rifai-audio": () => avvia("/audio"),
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
})();
