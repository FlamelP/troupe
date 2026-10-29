// Troupe: interfaccia web. Nessun framework: stato in poche variabili, viste ridisegnate a mano.

const ICONE = ["🎩", "✍️", "💬", "🩺", "🎭", "🧵", "🎬", "📷", "💡", "🧠", "📋"];
const ICONE_USO = { personaggio: "🧑", ambiente: "🏙️", stile: "🎨", prodotto: "📦", documento: "📄" };
const MAX_MB = 25;

const $ = (sel) => document.querySelector(sel);
const esc = (testo) => String(testo ?? "").replace(/[&<>"']/g, (c) =>
  ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

let configurazione = null;
let progetti = [];
let progettoCorrente = null; // dettaglio dal server
let schedaCorrente = "copione";
let sondaggio = null;
let materialiNuovi = []; // materiali scelti per il film che si sta per creare
let materialiDaApplicare = false; // aggiunti a un film esistente ma non ancora usati dalla troupe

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

function mostraVista(id) {
  for (const vista of document.querySelectorAll(".vista")) vista.hidden = vista.id !== id;
  window.scrollTo({ top: 0 });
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

function ricorda(chiave, valore) {
  try {
    valore == null ? sessionStorage.removeItem(chiave) : sessionStorage.setItem(chiave, valore);
  } catch {}
}
function richiama(chiave) {
  try { return sessionStorage.getItem(chiave); } catch { return null; }
}

/** Finestra di conferma o di richiesta di un testo. Restituisce il testo (o true), oppure null. */
function chiedi({ titolo, testo = "", campo = null, conferma = "Conferma", pericolo = false }) {
  const dialogo = $("#dialogo-domanda");
  $("#domanda-titolo").textContent = titolo;
  $("#domanda-testo").textContent = testo;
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

function scarica(url) {
  const a = document.createElement("a");
  a.href = url;
  a.download = "";
  document.body.append(a);
  a.click();
  a.remove();
}

const leggiFile = (file, comeTesto = false) => new Promise((risolvi, rifiuta) => {
  const lettore = new FileReader();
  lettore.onload = () => risolvi(lettore.result);
  lettore.onerror = () => rifiuta(new Error(`Non riesco a leggere ${file.name}`));
  comeTesto ? lettore.readAsText(file) : lettore.readAsDataURL(file);
});

// ---------------------------------------------------------------------------
// Barra di stato e progetti
// ---------------------------------------------------------------------------

async function caricaStato() {
  configurazione = await api("/api/stato");
  const c = configurazione;
  const chip = (ok, testo, titolo) => `<span class="chip ${ok ? "ok" : "ko"}" title="${esc(titolo)}">${esc(testo)}</span>`;
  $("#stato").innerHTML = [
    chip(c.cervello, c.cervello ? `Agenti: ${c.cervello}` : "Agenti: manca la chiave",
      c.cervello ? "Gli agenti sono pronti" : "Aggiungi una chiave Claude o OpenAI in Impostazioni"),
    chip(c.higgsfield && c.modello_video, c.higgsfield ? (c.modello_video ? "Higgsfield pronto" : "Higgsfield: manca il modello") : "Higgsfield non collegato",
      c.higgsfield ? (c.modello_video || "Scegli il modello video in Impostazioni") : "Aggiungi la chiave Higgsfield in Impostazioni"),
    chip(c.ffmpeg, c.ffmpeg ? "ffmpeg" : "ffmpeg mancante", c.ffmpeg ? "Controllo qualità e montaggio attivi" : "Installa con: brew install ffmpeg"),
  ].join("");

  $("#modifica-agente").innerHTML = c.agenti.slice(1)
    .map((a, n) => `<option value="${n}">${ICONE[n + 1]} ${esc(a.nome)}</option>`).join("");
}

async function caricaProgetti() {
  progetti = await api("/api/progetti");
  disegnaProgetti();
}

function disegnaProgetti() {
  const filtro = $("#cerca").value.trim().toLowerCase();
  const visibili = progetti.filter((p) => !filtro || `${p.titolo} ${p.logline}`.toLowerCase().includes(filtro));
  const attivo = progettoCorrente?.id;
  $("#progetti").innerHTML = visibili.length
    ? visibili.map((p) => `
        <a class="progetto ${p.id === attivo ? "attivo" : ""}" href="#${esc(p.id)}" data-progetto="${esc(p.id)}">
          <span class="mini" ${p.copertina ? `style="background-image:url('/media/${encodeURIComponent(p.id)}/${esc(p.copertina)}')"` : ""}>${p.copertina ? "" : esc(p.titolo.slice(0, 1))}</span>
          <span class="testo-progetto">
            <strong>${esc(p.titolo)} ${p.film ? '<span class="segno">● FILM</span>' : ""}${p.in_lavorazione ? '<span class="segno"> ● SUL SET</span>' : ""}</strong>
            <small>${esc(p.logline)}</small>
          </span>
        </a>`).join("")
    : `<p class="vuoto">${progetti.length ? "Nessun film trovato." : "Ancora nessun film. Inizia da un'idea."}</p>`;
}

$("#cerca").addEventListener("input", disegnaProgetti);

$("#importa").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    const { id } = await api("/api/importa", { method: "POST", body: { nome: file.name, dati: await leggiFile(file) } });
    avvisa("Progetto importato.", "info");
    apriProgetto(id);
  } catch (err) { avvisa(err.message); }
});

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
    if (file.size > MAX_MB * 1024 * 1024) {
      avvisa(`${file.name} è troppo grande (massimo ${MAX_MB} MB).`);
      continue;
    }
    const tipo = tipoFile(file);
    if (tipo === "altro") {
      avvisa(`${file.name}: posso usare immagini, .txt, .md e .pdf.`);
      continue;
    }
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
    .map(([valore, nome]) => `<option value="${valore}" ${valore === scelto ? "selected" : ""}>${ICONE_USO[valore]} ${esc(nome)}</option>`).join("");
}

function disegnaMaterialiNuovi(contenitore = $("#materiali-nuovi")) {
  contenitore.innerHTML = materialiNuovi.map((m, n) => `
    <div class="materiale">
      <span class="anteprima" ${m.anteprima ? `style="background-image:url('${m.anteprima}')"` : ""}>${m.anteprima ? "" : ICONE_USO[m.uso]}</span>
      <span class="nome-file">${esc(m.nome)}<small>${m.tipo === "immagine" ? "Immagine" : "Documento"}</small></span>
      <select data-materiale-uso="${n}" aria-label="A cosa serve">${opzioniUso(m.uso)}</select>
      <input data-materiale-nota="${n}" value="${esc(m.nota)}" placeholder="${m.uso === "personaggio" ? "Chi è? Es. Gennaro, il barista" : "Nota per la troupe (facoltativa)"}" aria-label="Nota">
      <button type="button" class="togli" data-materiale-togli="${n}" aria-label="Togli ${esc(m.nome)}">×</button>
    </div>`).join("");
}

document.addEventListener("change", (e) => {
  const n = e.target.dataset.materialeUso;
  if (n != null) {
    materialiNuovi[n].uso = e.target.value;
    disegnaMaterialiNuovi(e.target.closest(".materiali-elenco"));
  }
});
document.addEventListener("input", (e) => {
  const n = e.target.dataset.materialeNota;
  if (n != null) materialiNuovi[n].nota = e.target.value;
});

async function riceviFile(files, zona) {
  const pronti = await preparaMateriali([...files]);
  if (!pronti.length) return;
  materialiNuovi.push(...pronti);
  disegnaMaterialiNuovi(zona === "nuovo" ? $("#materiali-nuovi") : $("#materiali-in-arrivo"));
  if (zona === "progetto") $("#carica-materiali").hidden = false;
}

document.addEventListener("change", (e) => {
  if (e.target.dataset.carica) {
    riceviFile(e.target.files, e.target.dataset.carica);
    e.target.value = "";
  }
});
for (const evento of ["dragenter", "dragover"]) {
  document.addEventListener(evento, (e) => {
    e.preventDefault(); // un file lasciato fuori dalla zona non deve aprirsi al posto della pagina
    const zona = e.target.closest?.("[data-zona]");
    if (!zona) return;
    zona.classList.add("sopra");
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
// Nuovo progetto
// ---------------------------------------------------------------------------

function nuovoProgetto() {
  progettoCorrente = null;
  materialiNuovi = [];
  history.replaceState(null, "", location.pathname);
  $("#idea").value = "";
  $("#domande").hidden = true;
  disegnaMaterialiNuovi();
  mostraVista("vista-nuovo");
  disegnaProgetti();
  $("#idea").focus();
}

function impostazioniFilm() {
  const valori = {};
  for (const campo of document.querySelectorAll("[data-impostazione]")) {
    if (campo.value.trim()) valori[campo.dataset.impostazione] = campo.value.trim();
  }
  if (valori.durata_secondi) valori.durata_secondi = Number(valori.durata_secondi);
  const formato = document.querySelector("input[name=formato]:checked").value;
  if (formato) valori.formato = formato;
  return valori;
}

function aggiornaPartenza() {
  $("#chiama-produttore").textContent = $("#salta-domande").checked ? "🎬 Ciak, si gira!" : "Chiama il produttore";
  if ($("#salta-domande").checked) $("#domande").hidden = true;
}
$("#salta-domande").addEventListener("change", aggiornaPartenza);

async function siGira(risposte) {
  const lavoro = await api("/api/progetti", {
    method: "POST",
    body: { idea: $("#idea").value.trim(), risposte, impostazioni: impostazioniFilm(), materiali: materialiNuovi.map(perServer) },
  });
  materialiNuovi = [];
  seguiLavoro(lavoro);
}

$("#chiama-produttore").addEventListener("click", (e) => conAttesa(e.currentTarget, async () => {
  const idea = $("#idea").value.trim();
  if (!idea) {
    $("#idea").focus();
    return avvisa("Scrivi prima la tua idea.");
  }
  if ($("#salta-domande").checked) return siGira([]);

  const { domande } = await api("/api/domande", {
    method: "POST",
    body: { idea, impostazioni: impostazioniFilm(),
      materiali: materialiNuovi.map((m) => ({ nome: m.nome, uso: m.uso, nota: m.nota, testo: m.testo })) },
  });
  if (!domande.length) return siGira([]);
  $("#elenco-domande").innerHTML = domande.map((d, n) => `
    <div class="domanda">
      <p>${esc(d)}</p>
      <input data-domanda="${esc(d)}" id="risposta-${n}" placeholder="La tua risposta (puoi anche lasciar decidere a lui)">
    </div>`).join("");
  $("#domande").hidden = false;
  $("#domande").scrollIntoView({ behavior: "smooth" });
  $("#risposta-0")?.focus();
}));

$("#si-gira").addEventListener("click", (e) => conAttesa(e.currentTarget, () => siGira(
  [...document.querySelectorAll("[data-domanda]")].map((campo) => [campo.dataset.domanda, campo.value.trim() || "Decidi tu."]),
)));

// ---------------------------------------------------------------------------
// Lavori in corso
// ---------------------------------------------------------------------------

function disegnaTroupe(agenteCorrente, primo = 0) {
  $("#troupe").innerHTML = configurazione.agenti.map((a, n) => {
    const stato = n < primo ? "" : n < agenteCorrente ? "fatto" : n === agenteCorrente ? "ora" : "";
    const fase = stato === "fatto" ? "✓ Fatto" : stato === "ora" ? "Al lavoro…" : n < primo ? "Invariato" : "In attesa";
    return `<div class="membro ${stato}"><span class="icona">${ICONE[n]}</span>
      <span class="nome">${esc(a.nome)}</span><span class="fase">${fase}</span></div>`;
  }).join("");
}

function seguiLavoro(lavoro, primoAgente = 0) {
  clearInterval(sondaggio);
  ricorda("lavoro", lavoro.id);
  const suSet = lavoro.tipo === "troupe" && !progettoCorrente;

  if (suSet) {
    mostraVista("vista-lavoro");
    $("#lavoro-errore").hidden = true;
    $("#registro").textContent = "";
    disegnaTroupe(0);
  }

  const aggiorna = async () => {
    let stato;
    try {
      stato = await api(`/api/lavori/${lavoro.id}`);
    } catch {
      clearInterval(sondaggio);
      ricorda("lavoro", null);
      return;
    }
    if (suSet) {
      disegnaTroupe(stato.stato === "finito" ? 99 : stato.agente ?? 0, primoAgente);
      $("#registro").textContent = stato.log.join("\n");
      $("#registro").scrollTop = 1e9;
    } else {
      disegnaLavoroInProgetto(stato);
    }

    if (stato.stato === "in_corso") return;
    clearInterval(sondaggio);
    ricorda("lavoro", null);
    if (stato.stato === "errore") {
      if (suSet && !stato.progetto) {
        $("#lavoro-errore").textContent = `Qualcosa è andato storto: ${stato.errore}`;
        $("#lavoro-errore").hidden = false;
      } else {
        avvisa(`Qualcosa è andato storto: ${stato.errore}`);
        apriProgetto(stato.progetto || progettoCorrente.id);
      }
      return;
    }
    const messaggi = { troupe: "La troupe ha finito.", storyboard: "Storyboard pronto.", video: "Video girato! 🎬" };
    avvisa(messaggi[stato.tipo], "info");
    if (stato.tipo === "troupe") materialiDaApplicare = false;
    apriProgetto(stato.progetto);
  };
  aggiorna();
  sondaggio = setInterval(aggiorna, 1200);
}

function disegnaLavoroInProgetto(stato) {
  const box = $("#lavoro-progetto");
  if (!box) return;
  const titoli = { troupe: "La troupe sta rifacendo il lavoro", storyboard: "Sto disegnando lo storyboard", video: "Si gira!" };
  const corrente = configurazione.agenti[stato.agente]?.nome;
  box.hidden = false;
  box.innerHTML = `
    <strong class="attesa">${titoli[stato.tipo]}</strong>
    ${stato.tipo === "troupe" && corrente ? `<span class="nota"> · ora: ${esc(corrente)}</span>` : ""}
    <pre class="registro">${esc(stato.log.join("\n"))}</pre>`;
  box.querySelector(".registro").scrollTop = 1e9;
  for (const b of document.querySelectorAll(".comandi .btn, .comandi summary, .azioni-inq .btn")) b.setAttribute("disabled", "");
}

// ---------------------------------------------------------------------------
// Progetto
// ---------------------------------------------------------------------------

async function apriProgetto(id) {
  if (progettoCorrente?.id !== id) {
    materialiNuovi = [];
    materialiDaApplicare = false;
  }
  try {
    progettoCorrente = await api(`/api/progetti/${encodeURIComponent(id)}`);
  } catch (e) {
    avvisa(e.message);
    return nuovoProgetto();
  }
  history.replaceState(null, "", `#${id}`);
  disegnaProgetto();
  mostraVista("vista-progetto");
  caricaProgetti();
  if (progettoCorrente.lavoro) seguiLavoro({ id: progettoCorrente.lavoro });
}

const media = (nome) => `/media/${encodeURIComponent(progettoCorrente.id)}/${nome}?v=${Date.now()}`;
const esportazione = (tipo) => `/api/progetti/${encodeURIComponent(progettoCorrente.id)}/esporta/${tipo}`;

function disegnaIncompleto() {
  const { bibbia: b, da_completare: da } = progettoCorrente;
  const nome = configurazione.agenti[da + 1]?.nome;
  $("#vista-progetto").innerHTML = `
    <div class="testata">
      <h1 class="titolone">${esc(b.brief?.titolo || "Film senza titolo")}</h1>
      <p class="logline">${esc(b.brief?.logline)}</p>
    </div>
    <div class="da-applicare">
      <span>La troupe si è fermata prima di finire: tocca a <b>${esc(nome)}</b>. Succede se manca una chiave o un agente va in errore.</span>
      <span class="spazio"></span>
      <button class="btn btn-primario" data-azione="riprendi">🎬 Fai ripartire la troupe</button>
    </div>
    <div class="comandi">
      <details class="menu">
        <summary class="btn">⋯ Gestisci</summary>
        <div class="voci">
          <button class="voce" data-azione="rinomina">✏️ Rinomina</button>
          <button class="voce pericolo" data-azione="elimina">🗑️ Elimina</button>
        </div>
      </details>
    </div>
    <div id="lavoro-progetto" class="lavoro-in-corso" hidden></div>`;
}

function disegnaProgetto() {
  if (progettoCorrente.da_completare != null) return disegnaIncompleto();
  const { bibbia: b, file, budget } = progettoCorrente;
  const br = b.brief;
  const pronto = configurazione.higgsfield && configurazione.modello_video;
  const haFilm = file.includes("film.mp4");
  const haMedia = file.some((f) => /^(clip|storyboard)_/.test(f));

  $("#vista-progetto").innerHTML = `
    <div class="testata">
      <h1 class="titolone">${esc(br.titolo)}</h1>
      <p class="logline">${esc(br.logline)}</p>
      <div class="dati">
        <span class="dato">Durata <b>${esc(br.durata_secondi)}s</b></span>
        <span class="dato">Formato <b>${esc(br.formato)}</b></span>
        ${br.stile ? `<span class="dato">Stile <b>${esc(br.stile)}</b></span>` : ""}
        ${br.tono ? `<span class="dato">Tono <b>${esc(br.tono)}</b></span>` : ""}
        ${br.piattaforma ? `<span class="dato">Per <b>${esc(br.piattaforma)}</b></span>` : ""}
        <span class="dato"><b>${budget.clip}</b> inquadrature</span>
        ${progettoCorrente.materiali.length ? `<span class="dato"><b>${progettoCorrente.materiali.length}</b> materiali</span>` : ""}
      </div>
    </div>

    ${haFilm ? `<div class="film"><video src="${media("film.mp4")}" controls playsinline></video></div>` : ""}

    <div class="comandi">
      <button class="btn" data-azione="modifica">✏️ Chiedi una modifica</button>
      <button class="btn" data-azione="storyboard" ${configurazione.higgsfield ? "" : "disabled"}
        title="${configurazione.higgsfield ? "Un'immagine per inquadratura, costa poco" : "Collega Higgsfield in Impostazioni"}">🖼️ Storyboard</button>
      <details class="menu">
        <summary class="btn">⤓ Esporta</summary>
        <div class="voci">
          <a class="voce" href="${esportazione("film")}" download ${haFilm ? "" : 'aria-disabled="true"'}>🎞️ Film <small>.mp4</small></a>
          <a class="voce" href="${esportazione("media")}" download ${haMedia ? "" : 'aria-disabled="true"'}>🗂️ Clip e storyboard <small>.zip</small></a>
          <a class="voce" href="${esportazione("prompt")}" download>🧠 Prompt per Higgsfield <small>.txt</small></a>
          <a class="voce" href="${esportazione("srt")}" download>💬 Sottotitoli <small>.srt</small></a>
          <a class="voce" href="${esportazione("script")}" download>📄 Script completo <small>.md</small></a>
          <button class="voce" data-azione="stampa">🖨️ Copione da stampare <small>PDF</small></button>
          <div class="separatore"></div>
          <a class="voce" href="${esportazione("pacchetto")}" download>📦 Pacchetto completo <small>.troupe.zip</small></a>
        </div>
      </details>
      <details class="menu">
        <summary class="btn">⋯ Gestisci</summary>
        <div class="voci">
          <button class="voce" data-azione="rinomina">✏️ Rinomina</button>
          <button class="voce" data-azione="duplica">⧉ Duplica</button>
          <div class="separatore"></div>
          <button class="voce pericolo" data-azione="elimina">🗑️ Elimina</button>
        </div>
      </details>
      <span class="spazio"></span>
      ${pronto ? "" : `<span class="nota">Collega Higgsfield in Impostazioni per girare</span>`}
      <button class="btn btn-rec" data-azione="genera" ${pronto ? "" : "disabled"}>● ${haFilm ? "Rigira tutto" : "Approva e gira"}</button>
    </div>

    <div id="lavoro-progetto" class="lavoro-in-corso" hidden></div>

    <div class="schede" role="tablist">
      ${[["copione", "Sceneggiatura"], ["inquadrature", "Inquadrature"], ["mondo", "Personaggi e mondo"], ["materiali", "Materiali"], ["note", "Note della troupe"]]
        .map(([id, nome]) => `<button class="scheda ${id === schedaCorrente ? "attiva" : ""}" data-scheda="${id}" role="tab">${nome}</button>`).join("")}
    </div>
    <div id="contenuto-scheda"></div>`;
  disegnaScheda();
}

function disegnaScheda() {
  const viste = { copione: vistaCopione, inquadrature: vistaInquadrature, mondo: vistaMondo, materiali: vistaMateriali, note: vistaNote };
  $("#contenuto-scheda").innerHTML = viste[schedaCorrente]();
  if (schedaCorrente === "materiali") disegnaMaterialiNuovi($("#materiali-in-arrivo"));
}

function vistaCopione() {
  const b = progettoCorrente.bibbia;
  const ambienti = Object.fromEntries((b.art_department?.ambienti || []).map((a) => [a.scena, a.ambiente_en]));
  const battute = b.dialoghi?.battute || [];
  return `<article class="copione">
    <p class="titolo-copione">${esc(b.brief.titolo)}</p>
    <p class="sotto-copione">${esc(b.brief.logline)}</p>
    ${b.sceneggiatura.scene.map((s) => `
      <p class="intestazione">${s.numero}. ${esc(s.luogo)} — ${esc(s.momento)}</p>
      ${ambienti[s.numero] ? `<p class="ambiente">${esc(ambienti[s.numero])}</p>` : ""}
      <p class="azione">${esc(s.cosa_succede)}</p>
      ${battute.filter((d) => d.scena === s.numero).map((d) => `
        <div class="battuta">
          <p class="personaggio">${esc(d.personaggio)}</p>
          ${d.tono ? `<p class="tono">(${esc(d.tono)})</p>` : ""}
          <p class="parole">${esc(d.battuta)}</p>
        </div>`).join("")}
    `).join("")}
    <p class="fine">Dissolvenza in nero.</p>
  </article>`;
}

function vistaInquadrature() {
  const { bibbia: b, file, controllo_qualita: qc } = progettoCorrente;
  const perNumero = (lista) => Object.fromEntries((lista || []).map((x) => [x.numero, x]));
  const luci = perNumero(b.luci?.inquadrature);
  const foto = perNumero(b.fotografia?.inquadrature);
  const prompt = perNumero(b.prompt?.inquadrature);
  const verticale = /^(9:16|4:5)$/.test(String(b.brief.formato));
  const pronto = configurazione.higgsfield && configurazione.modello_video;

  return `<div class="inquadrature">${b.regia.inquadrature.map((i) => {
    const n = String(i.numero).padStart(2, "0");
    const clip = file.includes(`clip_${n}.mp4`), tavola = file.includes(`storyboard_${n}.jpg`);
    const esito = (qc || []).filter((r) => r.inquadratura === i.numero).at(-1);
    const visivo = clip
      ? `<video src="${media(`clip_${n}.mp4`)}" controls playsinline preload="metadata" ${tavola ? `poster="${media(`storyboard_${n}.jpg`)}"` : ""}></video><span class="badge">CLIP</span>`
      : tavola ? `<img src="${media(`storyboard_${n}.jpg`)}" alt="Storyboard inquadratura ${i.numero}"><span class="badge">STORYBOARD</span>`
      : `<span class="numero">#${i.numero}</span>`;
    return `<div class="inq">
      <div class="media ${verticale ? "verticale" : ""}">${visivo}</div>
      <div>
        <h3>Inquadratura ${i.numero}<small>scena ${esc(i.scena)} · ${esc(i.durata_secondi)}s</small></h3>
        <p class="azione-inq">${esc(i.azione)}</p>
        ${i.battuta ? `<p class="battuta-inq">“${esc(i.battuta)}”</p>` : ""}
        <dl>
          <dt>Piano</dt><dd>${esc(i.piano)}, ${esc(i.movimento_camera)}</dd>
          ${i.recitazione ? `<dt>Recitazione</dt><dd>${esc(i.recitazione)}</dd>` : ""}
          ${foto[i.numero] ? `<dt>Ottica</dt><dd>${esc(foto[i.numero].ottica)} ${esc(foto[i.numero].composizione)}</dd>` : ""}
          ${luci[i.numero] ? `<dt>Luce</dt><dd>${esc(luci[i.numero].luce)}</dd>` : ""}
        </dl>
        <div class="riga-prompt"><span>Prompt per Higgsfield</span>
          <button class="btn btn-piccolo" data-salva-prompt="${i.numero}">Salva ritocco</button></div>
        <textarea id="prompt-${i.numero}">${esc(prompt[i.numero]?.prompt)}</textarea>
        <div class="azioni-inq">
          <button class="btn btn-piccolo" data-storyboard-una="${i.numero}" ${configurazione.higgsfield ? "" : "disabled"}>🖼️ ${tavola ? "Rifai" : "Fai"} lo storyboard</button>
          <button class="btn btn-piccolo" data-gira-una="${i.numero}" ${pronto ? "" : "disabled"}>● ${clip ? "Rigira" : "Gira"} solo questa</button>
        </div>
        ${esito ? `<div class="qc ${esito.ok ? "approvata" : "bocciata"}">${esito.ok ? "👍 Approvata dal controllo qualità" : `👎 Bocciata: ${esc((esito.problemi || []).join("; "))}`}${esito.tentativo > 1 ? ` (tentativo ${esito.tentativo})` : ""}</div>` : ""}
      </div>
    </div>`;
  }).join("")}</div>`;
}

function vistaMondo() {
  const b = progettoCorrente.bibbia;
  const schede = Object.fromEntries((b.casting?.personaggi || []).map((p) => [p.nome, p]));
  const costumi = b.art_department?.costumi || [];
  const f = b.fotografia || {};
  return `
    <h2 class="titoletto">Cast</h2>
    <div class="griglia">${b.sceneggiatura.personaggi.map((p) => `
      <div class="carta">
        <h3>${esc(p.nome)}</h3>
        <p class="ruolo">${esc(p.ruolo)}</p>
        <p>${esc(p.carattere)}</p>
        <p><span class="lbl">Aspetto</span><span class="en">${esc(schede[p.nome]?.scheda_visiva_en)}</span></p>
        ${costumi.filter((c) => c.personaggio === p.nome).map((c) => `<p><span class="lbl">Costume · scene ${esc(c.scene)}</span><span class="en">${esc(c.costume_en)}</span></p>`).join("")}
        ${schede[p.nome]?.recitazione ? `<p><span class="lbl">Recitazione</span>${esc(schede[p.nome].recitazione)}</p>` : ""}
      </div>`).join("")}
    </div>
    <h2 class="titoletto">Ambienti</h2>
    <div class="griglia">${(b.art_department?.ambienti || []).map((a) => `
      <div class="carta"><p class="ruolo">Scena ${esc(a.scena)}</p><p class="en">${esc(a.ambiente_en)}</p></div>`).join("")}
    </div>
    <h2 class="titoletto">Look</h2>
    <div class="griglia">
      <div class="carta"><span class="lbl">Stile</span><p>${esc(f.stile_generale)}</p><span class="lbl">Palette</span><p>${esc(f.palette)}</p></div>
      <div class="carta"><span class="lbl">Pellicola / look</span><p>${esc(f.pellicola_o_look)}</p><span class="lbl">Color grading</span><p>${esc(f.color_grading)}</p></div>
      <div class="carta"><span class="lbl">Luci</span><p>${esc(b.luci?.schema_generale)}</p></div>
    </div>`;
}

function vistaMateriali() {
  const materiali = progettoCorrente.materiali;
  const usi = configurazione.usi_materiale;
  return `
    ${materialiDaApplicare ? `<div class="da-applicare">
      <span>Hai aggiunto materiali nuovi: la troupe non li ha ancora usati.</span>
      <span class="spazio"></span>
      <button class="btn btn-primario btn-piccolo" data-azione="applica-materiali">🎬 Fai rifare il lavoro con i nuovi materiali</button>
    </div>` : ""}
    ${materiali.length ? `<div class="griglia-materiali">${materiali.map((m) => `
      <div class="scheda-materiale">
        <div class="anteprima" ${m.anteprima ? `style="background-image:url('${media(m.anteprima)}')"` : ""}>${m.anteprima ? "" : ICONE_USO[m.uso] || "📄"}</div>
        <div class="corpo">
          <div class="riga"><span class="uso">${esc(usi[m.uso] || m.uso)}</span>
            <button class="togli btn-piccolo btn" data-materiale-elimina="${esc(m.file)}" aria-label="Togli ${esc(m.file)}">Togli</button></div>
          <p>${esc(m.nota || m.file)}</p>
          ${m.tipo === "altro" ? `<p>⚠️ Formato non leggibile dagli agenti</p>` : ""}
        </div>
      </div>`).join("")}</div>` : `<p class="sottotitolo">Questo film non ha ancora materiali.</p>`}
    <h2 class="titoletto">Aggiungi materiali</h2>
    <div class="zona-materiali" data-zona="progetto">
      <div id="materiali-in-arrivo" class="materiali-elenco"></div>
      <label class="trascina">
        <input type="file" multiple accept="image/*,.heic,.txt,.md,.pdf" data-carica="progetto" hidden>
        <strong>Trascina qui i file</strong> oppure clicca per sceglierli
      </label>
      <div><button class="btn btn-primario" id="carica-materiali" data-azione="carica-materiali" ${materialiNuovi.length ? "" : "hidden"}>Aggiungi al film</button></div>
    </div>`;
}

function vistaNote() {
  const { bibbia: b, controllo_qualita: qc } = progettoCorrente;
  const elenco = (note) => note?.length ? `<ul class="note">${note.map((n) => `<li>${esc(n)}</li>`).join("")}</ul>` : `<p class="vuoto">Nessuna nota.</p>`;
  const impostazioni = Object.entries(b.impostazioni || {}).map(([k, v]) => `${k.replace(/_/g, " ")}: ${v}`);
  return `
    <h2 class="titoletto">🩺 Script doctor</h2>${elenco(b.script_doctor?.note)}
    <h2 class="titoletto">📋 Continuity</h2>${elenco(b.continuity?.note)}
    <h2 class="titoletto">🔍 Controllo qualità</h2>
    ${elenco((qc || []).map((r) => `#${r.inquadratura}, tentativo ${r.tentativo}: ${r.ok ? "approvata" : "bocciata. " + (r.problemi || []).join("; ")}`))}
    <h2 class="titoletto">💡 Idea di partenza</h2><ul class="note"><li>${esc(b.idea)}</li></ul>
    ${impostazioni.length ? `<h2 class="titoletto">⚙️ Le tue scelte</h2>${elenco(impostazioni)}` : ""}`;
}

// ---------------------------------------------------------------------------
// Azioni sul progetto
// ---------------------------------------------------------------------------

const urlProgetto = (dopo = "") => `/api/progetti/${encodeURIComponent(progettoCorrente.id)}${dopo}`;

function chiediModifica() {
  $("#modifica-nota").value = "";
  $("#dialogo-modifica").showModal();
}

$("#dialogo-modifica").addEventListener("close", async () => {
  if ($("#dialogo-modifica").returnValue !== "ok") return;
  avviaModifica(Number($("#modifica-agente").value), $("#modifica-nota").value);
});

async function avviaModifica(agente, nota) {
  try {
    seguiLavoro(await api(urlProgetto("/modifica"), { method: "POST", body: { agente, nota } }), agente + 1);
  } catch (e) { avvisa(e.message); }
}

let numeriDaGirare = null;

function chiediConferma(numeri = null) {
  numeriDaGirare = numeri;
  const b = progettoCorrente.budget;
  const scelte = progettoCorrente.bibbia.prompt.inquadrature.filter((i) => !numeri || numeri.includes(i.numero));
  const secondi = scelte.reduce((somma, i) => somma + Number(i.durata_secondi), 0);
  const crediti = b.crediti_per_secondo ? secondi * b.crediti_per_secondo : null;
  $("#genera-titolo").textContent = numeri ? `💰 Rigira l'inquadratura ${numeri[0]}` : "💰 Prima di girare";
  $("#budget").innerHTML = `
    <div class="cifre">
      <div class="cifra"><b>${scelte.length}</b><span>${scelte.length === 1 ? "clip" : "clip"}</span></div>
      <div class="cifra"><b>${secondi}s</b><span>di video</span></div>
      <div class="cifra"><b>${crediti != null ? "~" + Math.round(crediti) : "?"}</b><span>crediti stimati</span></div>
    </div>
    <p class="sottotitolo">${crediti != null
      ? `Fino a ~${Math.round(crediti * (1 + b.ritentativi))} crediti se il controllo qualità rigenera (${b.ritentativi} ${b.ritentativi === 1 ? "tentativo extra" : "tentativi extra"}).`
      : "Imposta i crediti per secondo in Impostazioni per avere la stima."}
      ${configurazione.ffmpeg ? "" : "<br>Senza ffmpeg il controllo qualità e il montaggio finale vengono saltati."}</p>`;
  $("#dialogo-genera").showModal();
}

$("#dialogo-genera").addEventListener("close", () => {
  if ($("#dialogo-genera").returnValue === "ok") avviaLavoro("genera", numeriDaGirare);
});

async function avviaLavoro(tipo, numeri = null) {
  try {
    seguiLavoro(await api(urlProgetto(`/${tipo}`), { method: "POST", body: { numeri } }));
  } catch (e) { avvisa(e.message); }
}

async function salvaPrompt(numero, bottone) {
  await conAttesa(bottone, async () => {
    const prompt = $(`#prompt-${numero}`).value;
    await api(urlProgetto(`/prompt/${numero}`), { method: "PUT", body: { prompt } });
    const voce = progettoCorrente.bibbia.prompt.inquadrature.find((i) => i.numero === numero);
    if (voce) voce.prompt = prompt;
    avvisa(`Prompt dell'inquadratura ${numero} salvato.`, "info");
  });
}

async function rinomina() {
  const titolo = await chiedi({ titolo: "Rinomina il film", campo: progettoCorrente.bibbia.brief.titolo, conferma: "Rinomina" });
  if (!titolo) return;
  try {
    await api(urlProgetto(), { method: "PATCH", body: { titolo } });
    apriProgetto(progettoCorrente.id);
  } catch (e) { avvisa(e.message); }
}

async function duplica() {
  try {
    const { id } = await api(urlProgetto("/duplica"), { method: "POST" });
    avvisa("Copia creata: puoi modificarla senza toccare l'originale.", "info");
    apriProgetto(id);
  } catch (e) { avvisa(e.message); }
}

async function elimina() {
  const titolo = progettoCorrente.bibbia.brief.titolo;
  const ok = await chiedi({ titolo: `Eliminare «${titolo}»?`, conferma: "Elimina", pericolo: true,
    testo: "Il film sparisce dall'elenco e finisce nel cestino (cartella output/.cestino), da dove puoi ancora recuperarlo a mano." });
  if (!ok) return;
  try {
    await api(urlProgetto(), { method: "DELETE" });
    avvisa(`«${titolo}» spostato nel cestino.`, "info");
    nuovoProgetto();
    caricaProgetti();
  } catch (e) { avvisa(e.message); }
}

function stampa() {
  schedaCorrente = "copione";
  disegnaProgetto();
  setTimeout(() => window.print(), 100);
}

async function caricaMateriali(bottone) {
  await conAttesa(bottone, async () => {
    progettoCorrente = await api(urlProgetto("/materiali"), { method: "POST", body: { materiali: materialiNuovi.map(perServer) } });
    materialiNuovi = [];
    materialiDaApplicare = true;
    disegnaProgetto();
  });
}

async function togliMateriale(nome) {
  try {
    progettoCorrente = await api(urlProgetto(`/materiali/${encodeURIComponent(nome)}`), { method: "DELETE" });
    disegnaProgetto();
  } catch (e) { avvisa(e.message); }
}

// ---------------------------------------------------------------------------
// Impostazioni
// ---------------------------------------------------------------------------

async function apriImpostazioni() {
  progettoCorrente = null;
  history.replaceState(null, "", "#impostazioni");
  disegnaProgetti();
  const campi = await api("/api/impostazioni");
  disegnaImpostazioni(campi);
  mostraVista("vista-impostazioni");
}

function disegnaImpostazioni(campi) {
  const gruppi = [...new Set(campi.map((c) => c.gruppo))];
  const titoli = { Agenti: "🧠 Agenti", Higgsfield: "🎥 Higgsfield", Budget: "💰 Budget e qualità" };
  $("#form-impostazioni").innerHTML = gruppi.map((g) => `
    <section class="gruppo">
      <h2 class="titoletto">${titoli[g] || esc(g)}</h2>
      ${campi.filter((c) => c.gruppo === g).map((c) => `
        <div class="impostazione">
          <label>${esc(c.etichetta)}
            ${c.segreta ? `
              <span class="riga-segreta">
                <input type="password" name="${c.chiave}" autocomplete="off" placeholder="${c.impostata ? "Lascia vuoto per tenere quella attuale" : "Incolla qui la chiave"}">
                ${c.impostata ? `<span class="gia">✓ impostata ${esc(c.anteprima)}</span>` : ""}
              </span>`
            : `<input name="${c.chiave}" value="${esc(c.valore)}" autocomplete="off">`}
          </label>
          <span class="aiuto">${esc(c.aiuto)}
            ${c.segreta && c.impostata ? ` <button type="button" class="btn btn-piccolo" data-cancella="${c.chiave}">Rimuovi</button>` : ""}</span>
        </div>`).join("")}
    </section>`).join("") + `<button class="btn btn-primario btn-grande" type="submit">Salva le impostazioni</button>`;
}

$("#form-impostazioni").addEventListener("submit", async (e) => {
  e.preventDefault();
  const valori = Object.fromEntries(new FormData(e.currentTarget));
  await conAttesa(e.submitter, async () => {
    disegnaImpostazioni(await api("/api/impostazioni", { method: "PUT", body: { valori } }));
    await caricaStato();
    avvisa("Impostazioni salvate.", "info");
  });
});

$("#form-impostazioni").addEventListener("click", async (e) => {
  const chiave = e.target.dataset.cancella;
  if (!chiave) return;
  const ok = await chiedi({ titolo: "Rimuovere la chiave?", testo: "Troupe non potrà più usarla finché non ne inserisci una nuova.", conferma: "Rimuovi", pericolo: true });
  if (!ok) return;
  disegnaImpostazioni(await api("/api/impostazioni", { method: "PUT", body: { cancella: [chiave] } }));
  await caricaStato();
});

// ---------------------------------------------------------------------------
// Eventi
// ---------------------------------------------------------------------------

document.addEventListener("click", (e) => {
  // I menu a tendina si chiudono cliccando fuori o scegliendo una voce.
  for (const menu of document.querySelectorAll("details.menu[open]")) {
    if (!menu.contains(e.target) || e.target.closest(".voce")) menu.open = false;
  }
  const el = e.target.closest("[data-azione], [data-progetto], [data-scheda], [data-salva-prompt], [data-storyboard-una], [data-gira-una], [data-materiale-togli], [data-materiale-elimina]");
  if (!el || el.hasAttribute("disabled")) return;
  const d = el.dataset;
  if (d.progetto) { e.preventDefault(); return apriProgetto(d.progetto); }
  if (d.scheda) {
    schedaCorrente = d.scheda;
    document.querySelectorAll(".scheda").forEach((s) => s.classList.toggle("attiva", s === el));
    return disegnaScheda();
  }
  if (d.salvaPrompt) return salvaPrompt(Number(d.salvaPrompt), el);
  if (d.storyboardUna) return avviaLavoro("storyboard", [Number(d.storyboardUna)]);
  if (d.giraUna) return chiediConferma([Number(d.giraUna)]);
  if (d.materialeTogli != null) {
    materialiNuovi.splice(Number(d.materialeTogli), 1);
    disegnaMaterialiNuovi(el.closest(".materiali-elenco"));
    if (!materialiNuovi.length && $("#carica-materiali")) $("#carica-materiali").hidden = true;
    return;
  }
  if (d.materialeElimina) return togliMateriale(d.materialeElimina);
  const azioni = {
    nuovo: nuovoProgetto, impostazioni: apriImpostazioni, modifica: chiediModifica,
    riprendi: async () => {
      try {
        seguiLavoro(await api(urlProgetto("/riprendi"), { method: "POST" }), progettoCorrente.da_completare + 1);
      } catch (err) { avvisa(err.message); }
    },
    storyboard: () => avviaLavoro("storyboard"), genera: () => chiediConferma(),
    rinomina, duplica, elimina, stampa,
    "carica-materiali": () => caricaMateriali(el),
    "applica-materiali": () => avviaModifica(0, "Il cliente ha aggiunto nuovi materiali (vedi «materiali» nella bibbia e le immagini allegate): usali in tutto il film."),
  };
  if (!azioni[d.azione]) return;
  e.preventDefault();
  azioni[d.azione]();
});

$("#idea").addEventListener("keydown", (e) => {
  if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) $("#chiama-produttore").click();
});

(async function avvio() {
  try {
    await caricaStato();
  } catch {
    return avvisa("Non riesco a parlare con il server di Troupe: è acceso?");
  }
  await caricaProgetti();
  const id = decodeURIComponent(location.hash.slice(1));
  const lavoroSospeso = richiama("lavoro");
  if (id === "impostazioni" || !configurazione.cervello) await apriImpostazioni();
  else if (id) await apriProgetto(id);
  else if (lavoroSospeso) seguiLavoro({ id: lavoroSospeso, tipo: "troupe" });
  else nuovoProgetto();
})();
