/* Le pagine sono scritte in italiano. Qui si traducono mentre compaiono, prima che si vedano: vale allo stesso modo
   per i testi della pagina e per i messaggi che arrivano dal programma. LINGUA e TESTI arrivano da lingua.js.

   Nei dizionari (web/lingue/*.json) {n} è un numero e {0}, {1}… un pezzo qualunque, che a sua volta si traduce. */
const LOCALE = { it: "it-IT", en: "en-US", fr: "fr-FR", de: "de-DE", es: "es-ES" }[LINGUA];

const traduci = (() => {
  if (LINGUA === "it") return (testo) => testo;
  const NUMERO = "([~<]?\\s?\\$?\\d[\\d.,:]*|\\?)";
  const cambia = (t, come) => t && t[0][come]() + t.slice(1);
  const modelli = Object.entries(TESTI).filter(([it]) => /\{\w\}/.test(it)).map(([it, suo]) => {
    const posti = [];
    const forma = it.split(/(\{\w\})/).map((p) => {
      const posto = /^\{(\w)\}$/.exec(p)?.[1];
      if (!posto) return p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      posti.push(posto);
      return posto === "n" ? NUMERO : "([^]+?)";
    }).join("");
    const inizio = /^\p{L}/u.test(it) ? it[0] : "";
    // la prima lettera può essere maiuscola o minuscola: lo stesso testo apre una frase o ci sta in mezzo
    const re = new RegExp(`^${inizio ? `[${inizio.toLowerCase()}${inizio.toUpperCase()}]${forma.slice(1)}` : forma}$`);
    return { re, suo, posti, inizio, peso: it.replace(/\{\w\}/g, "").length };
  }).filter((m) => m.peso > 1).sort((a, b) => b.peso - a.peso);

  function esatto(t) {
    if (Object.hasOwn(TESTI, t)) return TESTI[t];
    const basso = cambia(t, "toLowerCase"), alto = cambia(t, "toUpperCase");
    if (basso !== t && Object.hasOwn(TESTI, basso)) return cambia(TESTI[basso], "toUpperCase");
    if (alto !== t && Object.hasOwn(TESTI, alto)) return LINGUA === "de" ? TESTI[alto] : cambia(TESTI[alto], "toLowerCase");
    return null;
  }

  function frase(t, livello) {
    if (!/\p{L}/u.test(t)) return t;
    let suo = esatto(t);
    if (suo != null) return suo;
    const punto = /^([^]+?)([.:]|\.\.\.|…)$/.exec(t);
    if (punto && (suo = esatto(punto[1])) != null) return suo + punto[2];
    if (!punto && (suo = esatto(`${t}.`)) != null) return suo.replace(/\.$/, "");
    if (livello > 3) return null;
    for (const m of modelli) {
      const trovati = m.re.exec(t);
      if (!trovati) continue;
      const pezzi = {}, numeri = [];
      m.posti.forEach((p, i) => {
        if (p === "n") numeri.push(trovati[i + 1]);
        else pezzi[p] = frase(trovati[i + 1], livello + 1) ?? trovati[i + 1];
      });
      suo = m.suo.replace(/( de )?\{(\w)\}/g, (_, di = "", p) => {
        const pezzo = p === "n" ? numeri.shift() : pezzi[p];
        return (LINGUA === "fr" && di && /^[aeiouhàâéèêîôû]/i.test(pezzo) ? " d'" : di) + pezzo;
      });
      return m.inizio && m.inizio !== t[0] && LINGUA !== "de" ? cambia(suo, t[0] === t[0].toUpperCase() ? "toUpperCase" : "toLowerCase") : suo;
    }
    if (punto && (suo = frase(punto[1], livello + 1)) != null) return suo + punto[2];
    for (const taglio of [". ", ": ", "; ", ", "]) {
      if (!t.includes(taglio)) continue;
      const parti = t.split(taglio).map((p) => frase(p, livello + 1));
      if (parti.every((p) => p != null)) return parti.join(LINGUA === "fr" && /[:;]/.test(taglio) ? `\u00a0${taglio}` : taglio);
    }
    return null;
  }

  const pronti = new Map();
  const mancanti = new Set();
  function traduci(testo) {
    if (!testo || testo.length > 900 || !/\p{L}/u.test(testo)) return testo;
    let suo = pronti.get(testo);
    if (suo !== undefined) return suo;
    const [, prima, cuore, dopo] = /^(\s*(?:[^\p{L}\p{N}\s«"“'~<$(#?+]+\s+)?)([^]*?)(\s*)$/u.exec(testo);
    suo = frase(cuore.replace(/\s+/g, " "), 0);
    if (suo == null) mancanti.add(cuore);
    else if (/^\p{Lu}/u.test(cuore)) suo = cambia(suo, "toUpperCase"); // «Manca un minuto» può cominciare con un pezzo minuscolo
    suo = suo == null ? testo : prima + suo + dopo;
    if (pronti.size > 4000) pronti.clear(); // tempi e percentuali cambiano di continuo
    pronti.set(testo, suo);
    return suo;
  }
  Object.assign(traduci, { mancanti, pronti }); // per vedere dalla console cosa manca

  // Quello che ha scritto il cliente, o la troupe per il suo film, resta com'è.
  const SUOI = '[translate="no"], script, style, pre, code, textarea, .toccabile, .nome-film, .logline, .en';
  const ATTRIBUTI = ["title", "aria-label", "placeholder", "alt"];

  function testo(nodo) {
    const padre = nodo.parentElement;
    if (padre?.closest(SUOI)) return;
    // la stessa parola può volerne due diverse: «Film» nel menu sono tanti, nella scheda è uno
    const suo = padre?.dataset.voce ? TESTI[padre.dataset.voce] : traduci(nodo.data);
    if (suo !== nodo.data) nodo.data = suo;
  }
  function attributi(el) {
    if (el.closest('[translate="no"]')) return;
    for (const a of ATTRIBUTI) {
      const ora = el.getAttribute(a);
      if (!ora) continue;
      const suo = traduci(ora);
      if (suo !== ora) el.setAttribute(a, suo);
    }
  }
  function tutto(radice) {
    if (radice.nodeType === Node.TEXT_NODE) return testo(radice);
    if (radice.nodeType !== Node.ELEMENT_NODE) return;
    attributi(radice);
    const giro = document.createTreeWalker(radice, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
    while (giro.nextNode()) giro.currentNode.nodeType === Node.TEXT_NODE ? testo(giro.currentNode) : attributi(giro.currentNode);
  }

  document.documentElement.lang = LINGUA;
  tutto(document.documentElement);
  const guarda = new MutationObserver((cambi) => {
    for (const c of cambi) {
      if (c.type === "childList") c.addedNodes.forEach(tutto);
      else if (c.type === "characterData") testo(c.target);
      else attributi(c.target);
    }
    guarda.takeRecords(); // le scritture appena fatte da qui non vanno rilette
  });
  guarda.observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRIBUTI });
  return traduci;
})();
