// Troupe: interfaccia web. Nessun framework: stato in poche variabili, viste ridisegnate a mano.

const ICONE = ["🎩", "✍️", "💬", "🩺", "🎭", "🧵", "🎬", "📷", "💡", "🧠", "📋"];

const $ = (sel) => document.querySelector(sel);
const esc = (testo) => String(testo ?? "").replace(/[&<>"']/g, (c) =>
  ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

let configurazione = null;
let progettoCorrente = null; // dettaglio dal server
let schedaCorrente = "copione";
let sondaggio = null;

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
  if (!risposta.ok) throw new Error(dati.detail || `Errore ${risposta.status}`);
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

// ---------------------------------------------------------------------------
// Barra di stato e progetti
// ---------------------------------------------------------------------------

async function caricaStato() {
  configurazione = await api("/api/stato");
  const c = configurazione;
  const chip = (ok, testo, titolo) => `<span class="chip ${ok ? "ok" : "ko"}" title="${esc(titolo)}">${esc(testo)}</span>`;
  $("#stato").innerHTML = [
    chip(c.cervello, c.cervello ? `Agenti: ${c.cervello}` : "Agenti: manca la chiave",
      c.cervello ? "Gli agenti sono pronti" : "Aggiungi ANTHROPIC_API_KEY o OPENAI_API_KEY nel file .env"),
    chip(c.higgsfield && c.modello_video, c.higgsfield ? (c.modello_video ? "Higgsfield pronto" : "Higgsfield: manca il modello") : "Higgsfield non collegato",
      c.higgsfield ? (c.modello_video || "Imposta HIGGSFIELD_VIDEO_MODEL nel .env") : "Aggiungi HF_KEY nel .env"),
    chip(c.ffmpeg, c.ffmpeg ? "ffmpeg" : "ffmpeg mancante", c.ffmpeg ? "Controllo qualità e montaggio attivi" : "brew install ffmpeg"),
  ].join("");

  $("#modifica-agente").innerHTML = c.agenti.slice(1)
    .map((a, n) => `<option value="${n}">${ICONE[n + 1]} ${esc(a.nome)}</option>`).join("");
}

async function caricaProgetti() {
  const progetti = await api("/api/progetti");
  const attivo = progettoCorrente?.id;
  $("#progetti").innerHTML = progetti.length
    ? progetti.map((p) => `
        <a class="progetto ${p.id === attivo ? "attivo" : ""}" href="#${esc(p.id)}" data-progetto="${esc(p.id)}">
          <strong>${esc(p.titolo)} ${p.film ? '<span class="segno">● FILM</span>' : ""}${p.in_lavorazione ? '<span class="segno"> ● SUL SET</span>' : ""}</strong>
          <small>${esc(p.logline)}</small>
        </a>`).join("")
    : `<p class="vuoto">Ancora nessun film. Inizia da un'idea.</p>`;
}

// ---------------------------------------------------------------------------
// Nuovo progetto
// ---------------------------------------------------------------------------

function nuovoProgetto() {
  progettoCorrente = null;
  history.replaceState(null, "", location.pathname);
  $("#idea").value = "";
  $("#domande").hidden = true;
  mostraVista("vista-nuovo");
  caricaProgetti();
  $("#idea").focus();
}

$("#chiama-produttore").addEventListener("click", (e) => conAttesa(e.currentTarget, async () => {
  const idea = $("#idea").value.trim();
  if (!idea) return avvisa("Scrivi prima la tua idea.");
  const { domande } = await api("/api/domande", { method: "POST", body: { idea } });
  $("#elenco-domande").innerHTML = domande.length
    ? domande.map((d, n) => `
        <div class="domanda">
          <p>${esc(d)}</p>
          <input data-domanda="${esc(d)}" id="risposta-${n}" placeholder="La tua risposta (puoi anche lasciare decidere a lui)">
        </div>`).join("")
    : `<p class="sottotitolo">Il produttore ha tutto quello che gli serve.</p>`;
  $("#domande").hidden = false;
  $("#domande").scrollIntoView({ behavior: "smooth" });
  $("#risposta-0")?.focus();
}));

$("#si-gira").addEventListener("click", (e) => conAttesa(e.currentTarget, async () => {
  const risposte = [...document.querySelectorAll("[data-domanda]")]
    .map((campo) => [campo.dataset.domanda, campo.value.trim() || "Decidi tu."]);
  const lavoro = await api("/api/progetti", { method: "POST", body: { idea: $("#idea").value.trim(), risposte } });
  seguiLavoro(lavoro);
}));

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
      disegnaLavoroInProgetto(stato, primoAgente);
    }

    if (stato.stato === "in_corso") return;
    clearInterval(sondaggio);
    ricorda("lavoro", null);
    if (stato.stato === "errore") {
      if (suSet) {
        $("#lavoro-errore").textContent = `Qualcosa è andato storto: ${stato.errore}`;
        $("#lavoro-errore").hidden = false;
      } else {
        avvisa(`Qualcosa è andato storto: ${stato.errore}`);
        apriProgetto(progettoCorrente.id);
      }
      return;
    }
    const messaggi = { troupe: "La troupe ha finito.", storyboard: "Storyboard pronto.", video: "Video girato! 🎬" };
    avvisa(messaggi[stato.tipo], "info");
    apriProgetto(stato.progetto);
  };
  aggiorna();
  sondaggio = setInterval(aggiorna, 1200);
}

function disegnaLavoroInProgetto(stato, primoAgente) {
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
  for (const b of document.querySelectorAll(".comandi .btn")) b.disabled = true;
}

// ---------------------------------------------------------------------------
// Progetto
// ---------------------------------------------------------------------------

async function apriProgetto(id) {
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

function disegnaProgetto() {
  const { bibbia: b, file, budget } = progettoCorrente;
  const br = b.brief;
  const pronto = configurazione.higgsfield && configurazione.modello_video;
  const haFilm = file.includes("film.mp4");

  $("#vista-progetto").innerHTML = `
    <div class="testata">
      <h1 class="titolone">${esc(br.titolo)}</h1>
      <p class="logline">${esc(br.logline)}</p>
      <div class="dati">
        <span class="dato">Durata <b>${esc(br.durata_secondi)}s</b></span>
        <span class="dato">Formato <b>${esc(br.formato)}</b></span>
        ${br.tono ? `<span class="dato">Tono <b>${esc(br.tono)}</b></span>` : ""}
        ${br.piattaforma ? `<span class="dato">Per <b>${esc(br.piattaforma)}</b></span>` : ""}
        <span class="dato"><b>${budget.clip}</b> inquadrature</span>
      </div>
    </div>

    ${haFilm ? `<div class="film"><video src="${media("film.mp4")}" controls playsinline></video></div>` : ""}

    <div class="comandi">
      <button class="btn" data-azione="modifica">✏️ Chiedi una modifica</button>
      <button class="btn" data-azione="storyboard" ${configurazione.higgsfield ? "" : "disabled"}
        title="${configurazione.higgsfield ? "Un'immagine per inquadratura, costa poco" : "Serve HF_KEY nel .env"}">🖼️ Storyboard</button>
      <span class="spazio"></span>
      ${pronto ? "" : `<span class="nota">Collega Higgsfield nel .env per girare</span>`}
      <button class="btn btn-rec" data-azione="genera" ${pronto ? "" : "disabled"}>● ${haFilm ? "Rigira" : "Approva e gira"}</button>
    </div>

    <div id="lavoro-progetto" class="lavoro-in-corso" hidden></div>

    <div class="schede" role="tablist">
      ${[["copione", "Sceneggiatura"], ["inquadrature", "Inquadrature"], ["mondo", "Personaggi e mondo"], ["note", "Note della troupe"]]
        .map(([id, nome]) => `<button class="scheda ${id === schedaCorrente ? "attiva" : ""}" data-scheda="${id}" role="tab">${nome}</button>`).join("")}
    </div>
    <div id="contenuto-scheda"></div>`;
  disegnaScheda();
}

function disegnaScheda() {
  const viste = { copione: vistaCopione, inquadrature: vistaInquadrature, mondo: vistaMondo, note: vistaNote };
  $("#contenuto-scheda").innerHTML = viste[schedaCorrente]();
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
  const perNumero = (lista, campo = "numero") => Object.fromEntries((lista || []).map((x) => [x[campo], x]));
  const luci = perNumero(b.luci?.inquadrature);
  const foto = perNumero(b.fotografia?.inquadrature);
  const prompt = perNumero(b.prompt?.inquadrature);
  const verticale = String(b.brief.formato).startsWith("9");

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

function vistaNote() {
  const { bibbia: b, controllo_qualita: qc } = progettoCorrente;
  const elenco = (note) => note?.length ? `<ul class="note">${note.map((n) => `<li>${esc(n)}</li>`).join("")}</ul>` : `<p class="vuoto">Nessuna nota.</p>`;
  return `
    <h2 class="titoletto">🩺 Script doctor</h2>${elenco(b.script_doctor?.note)}
    <h2 class="titoletto">📋 Continuity</h2>${elenco(b.continuity?.note)}
    <h2 class="titoletto">🔍 Controllo qualità</h2>
    ${elenco((qc || []).map((r) => `#${r.inquadratura}, tentativo ${r.tentativo}: ${r.ok ? "approvata" : "bocciata. " + (r.problemi || []).join("; ")}`))}
    <h2 class="titoletto">💡 Idea di partenza</h2><ul class="note"><li>${esc(b.idea)}</li></ul>`;
}

// ---------------------------------------------------------------------------
// Azioni sul progetto
// ---------------------------------------------------------------------------

function chiediModifica() {
  $("#modifica-nota").value = "";
  $("#dialogo-modifica").showModal();
}

$("#dialogo-modifica").addEventListener("close", async () => {
  if ($("#dialogo-modifica").returnValue !== "ok") return;
  const agente = Number($("#modifica-agente").value);
  try {
    const lavoro = await api(`/api/progetti/${encodeURIComponent(progettoCorrente.id)}/modifica`,
      { method: "POST", body: { agente, nota: $("#modifica-nota").value } });
    seguiLavoro(lavoro, agente + 1);
  } catch (e) { avvisa(e.message); }
});

function chiediConferma() {
  const b = progettoCorrente.budget;
  $("#budget").innerHTML = `
    <div class="cifre">
      <div class="cifra"><b>${b.clip}</b><span>clip</span></div>
      <div class="cifra"><b>${b.secondi}s</b><span>di video</span></div>
      <div class="cifra"><b>${b.crediti != null ? "~" + Math.round(b.crediti) : "?"}</b><span>crediti stimati</span></div>
    </div>
    <p class="sottotitolo">${b.crediti != null
      ? `Fino a ~${Math.round(b.crediti_max)} crediti se il controllo qualità rigenera tutte le clip (${b.ritentativi} ${b.ritentativi === 1 ? "tentativo extra" : "tentativi extra"}).`
      : "Imposta HIGGSFIELD_CREDITI_PER_SECONDO nel .env per avere la stima dei crediti."}
      ${configurazione.ffmpeg ? "" : "<br>Senza ffmpeg il controllo qualità e il montaggio finale vengono saltati."}</p>`;
  $("#dialogo-genera").showModal();
}

$("#dialogo-genera").addEventListener("close", () => {
  if ($("#dialogo-genera").returnValue === "ok") avviaLavoro("genera");
});

async function avviaLavoro(tipo) {
  try {
    seguiLavoro(await api(`/api/progetti/${encodeURIComponent(progettoCorrente.id)}/${tipo}`, { method: "POST" }));
  } catch (e) { avvisa(e.message); }
}

async function salvaPrompt(numero, bottone) {
  await conAttesa(bottone, async () => {
    const prompt = $(`#prompt-${numero}`).value;
    await api(`/api/progetti/${encodeURIComponent(progettoCorrente.id)}/prompt/${numero}`, { method: "PUT", body: { prompt } });
    const voce = progettoCorrente.bibbia.prompt.inquadrature.find((i) => i.numero === numero);
    if (voce) voce.prompt = prompt;
    avvisa(`Prompt dell'inquadratura ${numero} salvato.`, "info");
  });
}

// ---------------------------------------------------------------------------
// Eventi
// ---------------------------------------------------------------------------

document.addEventListener("click", (e) => {
  const el = e.target.closest("[data-azione], [data-progetto], [data-scheda], [data-salva-prompt]");
  if (!el) return;
  if (el.dataset.progetto) { e.preventDefault(); return apriProgetto(el.dataset.progetto); }
  if (el.dataset.scheda) {
    schedaCorrente = el.dataset.scheda;
    document.querySelectorAll(".scheda").forEach((s) => s.classList.toggle("attiva", s === el));
    return disegnaScheda();
  }
  if (el.dataset.salvaPrompt) return salvaPrompt(Number(el.dataset.salvaPrompt), el);
  const azioni = { nuovo: nuovoProgetto, modifica: chiediModifica, storyboard: () => avviaLavoro("storyboard"), genera: chiediConferma };
  e.preventDefault();
  azioni[el.dataset.azione]?.();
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
  const id = decodeURIComponent(location.hash.slice(1));
  const lavoroSospeso = richiama("lavoro");
  if (id) await apriProgetto(id);
  else if (lavoroSospeso) seguiLavoro({ id: lavoroSospeso, tipo: "troupe" });
  else nuovoProgetto();
  caricaProgetti();
})();
