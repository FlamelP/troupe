"""Le modifiche a mano: ogni testo del film si cambia dalla pagina, senza passare dagli agenti e senza spendere.

Un ritocco arriva dappertutto dove si può fare con certezza (un nome cambia in tutto il film, una battuta anche
nell'inquadratura e nel prompt che la contengono). Quello che resta indietro finisce in bibbia["da_riportare"]:
la pagina lo dice, e la troupe lo sistema solo se il cliente lo chiede.
"""

import re

import studio

# campo: (come si chiama, chi deve adeguarsi, si può lasciare vuoto). «#» è la posizione nell'elenco.
CAMPI = {
    "brief.titolo": ("Il titolo", None, False),
    "brief.logline": ("La frase che riassume il film", None, True),
    "sceneggiatura.scene.#.luogo": ("Il luogo", "regia", False),
    "sceneggiatura.scene.#.momento": ("Il momento", "regia", True),
    "sceneggiatura.scene.#.cosa_succede": ("Cosa succede", "regia", False),
    "sceneggiatura.personaggi.#.nome": ("Il nome", None, False),
    "sceneggiatura.personaggi.#.ruolo": ("Il ruolo", None, True),
    "sceneggiatura.personaggi.#.carattere": ("Il carattere", "prompt", True),
    "dialoghi.battute.#.personaggio": ("Chi parla", None, False),
    "dialoghi.battute.#.battuta": ("La battuta", None, False),
    "dialoghi.battute.#.tono": ("Il tono", "prompt", True),
    "casting.personaggi.#.scheda_visiva_en": ("L'aspetto", "prompt", True),
    "casting.personaggi.#.recitazione": ("La recitazione", "prompt", True),
    "art_department.ambienti.#.ambiente_en": ("L'ambiente", "prompt", True),
    "art_department.costumi.#.costume_en": ("Il costume", "prompt", True),
    "fotografia.stile_generale": ("Lo stile", "prompt", True),
    "fotografia.palette": ("La palette", "prompt", True),
    "fotografia.pellicola_o_look": ("La pellicola", "prompt", True),
    "fotografia.color_grading": ("Il color grading", "prompt", True),
    "luci.schema_generale": ("Le luci", "prompt", True),
    "regia.inquadrature.#.azione": ("L'azione", "prompt", False),
    "regia.inquadrature.#.battuta": ("La battuta", None, True),
    "regia.inquadrature.#.durata_secondi": ("La durata", None, False),
    "regia.inquadrature.#.piano": ("Il piano", "prompt", True),
    "regia.inquadrature.#.movimento_camera": ("La camera", "prompt", True),
    "regia.inquadrature.#.recitazione": ("La recitazione", "prompt", True),
    "fotografia.inquadrature.#.ottica": ("L'ottica", "prompt", True),
    "fotografia.inquadrature.#.composizione": ("La composizione", "prompt", True),
    "luci.inquadrature.#.luce": ("La luce", "prompt", True),
    "prompt.inquadrature.#.prompt": ("Il prompt", None, False),
    "prompt.inquadrature.#.primo_fotogramma": ("Il primo fotogramma", None, True),
}
# chi lavora per riportare un ritocco: dalla scena in giù cambia la regia, da un costume in giù bastano i prompt
CHI_ADEGUA = {
    "casting": ["casting", "prompt", "supervisione", "continuity"],
    "regia": ["regia", "fotografia", "luci", "prompt", "supervisione", "continuity"],
    "prompt": ["prompt", "supervisione", "continuity"],
}
PER_INQUADRATURA = ("regia", "fotografia", "luci", "prompt")
DURATA_MASSIMA = 60


class Rifiuto(ValueError):
    """Un ritocco che non si può fare, col motivo da dire al cliente."""


def _lista(bibbia: dict, parte: str, elenco: str) -> list[dict]:
    return bibbia.get(parte, {}).get(elenco, [])


def minuscola(testo: str) -> str:
    return testo[0].lower() + testo[1:]


def _pulita(battuta) -> str:
    return re.sub(r"[^\w]+", " ", str(battuta or "")).strip().lower()


def da_riportare(bibbia: dict, cosa: str, a: str) -> None:
    elenco = bibbia.setdefault("da_riportare", [])
    if {"cosa": cosa, "a": a} not in elenco:
        elenco.append({"cosa": cosa, "a": a})


def _scorda(bibbia: dict, *fine: str) -> None:
    """Quello che non c'è più non va riportato da nessuna parte."""
    if "da_riportare" in bibbia:
        bibbia["da_riportare"] = [r for r in bibbia["da_riportare"] if not r["cosa"].endswith(fine)]


def riportato(bibbia: dict, fatti: list[str]) -> None:
    """Gli agenti che hanno appena lavorato hanno letto i testi nuovi: quelli non sono più indietro."""
    resto = [r for r in bibbia.get("da_riportare", []) if not set(CHI_ADEGUA[r["a"]]) <= set(fatti)]
    bibbia.pop("da_riportare", None)
    if resto:
        bibbia["da_riportare"] = resto


def chi_adegua(bibbia: dict) -> list[str]:
    servono = {chi for r in bibbia.get("da_riportare", []) for chi in CHI_ADEGUA[r["a"]]}
    return [a["chiave"] for a in studio.AGENTI if a["chiave"] in servono]


def _trova(bibbia: dict, dove: str) -> tuple[str, dict, str]:
    """«dialoghi.battute.2.battuta» → (il campo, l'oggetto che lo contiene, la chiave)."""
    campo = re.sub(r"\.\d+\.", ".#.", dove)
    if campo not in CAMPI:
        raise Rifiuto("Questo testo non si può cambiare da qui.")
    *strada, chiave = dove.split(".")
    oggetto = bibbia
    try:
        for passo in strada:
            oggetto = oggetto[int(passo)] if isinstance(oggetto, list) else oggetto[passo]
    except (KeyError, IndexError):
        raise Rifiuto("Questo testo non c'è più: ricarica la pagina.") from None
    return campo, oggetto, chiave


def _di_chi(campo: str, oggetto: dict) -> str:
    """A cosa appartiene un testo: serve a dire «L'aspetto di Iside», non «scheda_visiva_en»."""
    if campo.startswith(("sceneggiatura.personaggi", "casting")):
        return f" di {oggetto['nome']}"
    if ".costumi." in campo:
        return f" di {oggetto['personaggio']}"
    if ".scene." in campo:
        return f" nella scena {oggetto['numero']}"
    if ".ambienti." in campo or campo.startswith("dialoghi"):
        return f" nella scena {oggetto['scena']}"
    return f" dell'inquadratura {oggetto['numero']}" if ".inquadrature." in campo else ""


def cambia(bibbia: dict, dove: str, valore: str, prima: str | None = None) -> str:
    """Cambia un testo e quello che ne dipende. Restituisce cosa è cambiato, in parole. `prima` è il testo che il cliente
    aveva davanti: se nel frattempo è diventato un altro, il ritocco si rifiuta invece di finire nel posto sbagliato."""
    campo, oggetto, chiave = _trova(bibbia, dove)
    nome, a, vuoto = CAMPI[campo]
    vecchio, nuovo = str(oggetto.get(chiave) or ""), str(valore).strip()
    if prima is not None and prima.strip() != vecchio.strip():
        raise Rifiuto("Questo testo è cambiato mentre lo scrivevi: ricarica la pagina e riprova.")
    if not nuovo and not vuoto:
        raise Rifiuto(f"{nome}: qui un testo serve, non può restare vuoto.")
    cosa = nome + _di_chi(campo, oggetto)
    if nuovo == vecchio:
        return cosa
    if chiave == "nome":
        _rinomina(bibbia, vecchio, nuovo)
        return f"Il nome di {vecchio}, che ora è {nuovo}"
    if chiave == "durata_secondi":
        _durata(bibbia, oggetto, nuovo)
        return cosa
    if campo == "dialoghi.battute.#.personaggio" and nuovo not in [*(p["nome"] for p in _lista(bibbia, "sceneggiatura", "personaggi")), studio.NARRATORE]:
        raise Rifiuto(f"{nuovo} non è nel cast: prima aggiungi il personaggio.")

    era = dict(oggetto)
    oggetto[chiave] = nuovo
    if campo.startswith("dialoghi") and chiave != "tono":
        _battuta_dal_copione(bibbia, era, oggetto, cosa)
    elif campo == "regia.inquadrature.#.battuta":
        _battuta_dalla_regia(bibbia, era, oggetto, cosa)
    elif a and not (a == "prompt" and vecchio and _nei_prompt(bibbia, campo, oggetto, vecchio, nuovo)):
        da_riportare(bibbia, cosa, a)
    return cosa


def _nei_prompt(bibbia: dict, campo: str, oggetto: dict, vecchio: str, nuovo: str) -> bool:
    """Aspetto, costumi, ambienti e look stanno nei prompt parola per parola: dove ci sono si sostituiscono.
    Vero se così sono a posto tutte le inquadrature che riguardano."""
    regia = {i["numero"]: i for i in _lista(bibbia, "regia", "inquadrature")}
    chi, scena = oggetto.get("personaggio") or oggetto.get("nome"), oggetto.get("scena")
    if ".inquadrature." in campo:
        riguarda = lambda n: n == oggetto["numero"]
    elif ".ambienti." in campo:
        riguarda = lambda n: regia.get(n, {}).get("scena") == scena
    elif chi:
        riguarda = lambda n: studio.compare(bibbia, chi, n)
    else:
        riguarda = lambda n: True
    vecchio, nuovo, tutte = vecchio.strip().rstrip("."), nuovo.strip().rstrip("."), True
    if len(vecchio) < 12:
        return False  # troppo corto per sapere che è proprio lui
    for i in _lista(bibbia, "prompt", "inquadrature"):
        if not riguarda(i["numero"]):
            continue
        trovato = False
        for dove in ("prompt", "primo_fotogramma"):
            if vecchio in str(i.get(dove) or ""):
                i[dove], trovato = i[dove].replace(vecchio, nuovo), True
        tutte &= trovato
    return tutte


# --- Battute -----------------------------------------------------------------


def _stessa_voce(uno: str, altro: str) -> bool:
    return studio.primo_nome(uno) == studio.primo_nome(altro)


def _inquadrature_con(bibbia: dict, chi: str, battuta: str) -> list[dict]:
    return [i for i in _lista(bibbia, "regia", "inquadrature")
            if (b := studio.battuta_di(i)) and _stessa_voce(b[0], chi) and _pulita(b[1]) == _pulita(battuta)]


def _scrivi_battuta(inquadratura: dict, chi: str, battuta: str) -> None:
    inquadratura["battuta"] = f"«{battuta}»" if chi == studio.NARRATORE else f"{chi}: «{battuta}»"


def _parole_nel_prompt(bibbia: dict, numero: int, vecchia: str, nuova: str) -> bool:
    i = next((i for i in _lista(bibbia, "prompt", "inquadrature") if i["numero"] == numero), None)
    if not i or not vecchia or vecchia not in str(i.get("prompt") or ""):
        return False
    i["prompt"] = i["prompt"].replace(vecchia, nuova)
    return True


def _battuta_dal_copione(bibbia: dict, era: dict, ora: dict, cosa: str) -> None:
    inquadrature = _inquadrature_con(bibbia, era["personaggio"], era["battuta"])
    if not inquadrature:
        return da_riportare(bibbia, cosa, "regia")
    for i in inquadrature:
        dette = studio.battuta_di(i)[1]
        _scrivi_battuta(i, ora["personaggio"], ora["battuta"])
        if not _parole_nel_prompt(bibbia, i["numero"], dette, ora["battuta"]) or era["personaggio"] != ora["personaggio"]:
            da_riportare(bibbia, cosa, "prompt")


def _battuta_dalla_regia(bibbia: dict, era: dict, ora: dict, cosa: str) -> None:
    prima, dopo = studio.battuta_di(era), studio.battuta_di(ora)
    if prima and dopo:
        for d in _lista(bibbia, "dialoghi", "battute"):
            if d["scena"] == ora["scena"] and _stessa_voce(d["personaggio"], prima[0]) and _pulita(d["battuta"]) == _pulita(prima[1]):
                d["battuta"] = dopo[1]
    if not (prima and dopo and prima[0] == dopo[0] and _parole_nel_prompt(bibbia, ora["numero"], prima[1], dopo[1])):
        da_riportare(bibbia, cosa, "prompt")


def _durata(bibbia: dict, inquadratura: dict, valore: str) -> None:
    if not valore.isdigit() or not 1 <= int(valore) <= DURATA_MASSIMA:
        raise Rifiuto(f"La durata è un numero di secondi, da 1 a {DURATA_MASSIMA}.")
    for i in (inquadratura, *(p for p in _lista(bibbia, "prompt", "inquadrature") if p["numero"] == inquadratura["numero"])):
        i["durata_secondi"] = int(valore)


# --- Nomi --------------------------------------------------------------------


def _libero(bibbia: dict, nome: str, salvo: str = "") -> None:
    if len(nome) > 60 or ":" in nome:
        raise Rifiuto("Il nome deve essere corto e senza due punti.")
    altri = [p["nome"] for p in _lista(bibbia, "sceneggiatura", "personaggi") if p["nome"] != salvo] + [studio.NARRATORE]
    if any(studio.primo_nome(n) == studio.primo_nome(nome) for n in altri):
        raise Rifiuto(f"C'è già un personaggio che si chiama {nome.split()[0]}: scegli un nome che non si confonda.")


def _rinomina(bibbia: dict, vecchio: str, nuovo: str) -> None:
    _libero(bibbia, nuovo, vecchio)
    for voce in bibbia.get("materiali", []):  # le foto riconosciute dalla nota restano sue anche col nome nuovo
        if voce["uso"] == "personaggio" and studio.personaggi_della_foto(bibbia, voce) == [vecchio]:
            voce["personaggio"] = nuovo
    # «Fèixū (Fei)» nelle azioni è scritto anche «Fèixū»: cambiano tutte e due le forme
    corto = lambda n: n.split("(")[0].strip()
    forme = {vecchio: nuovo, corto(vecchio): corto(nuovo)}
    trova = re.compile("|".join(rf"(?<!\w){re.escape(f)}(?!\w)" for f in sorted(forme, key=len, reverse=True)))
    scambia = lambda testo: trova.sub(lambda m: forme[m[0]], testo)
    for parte, elenco, campi in (("sceneggiatura", "scene", ("cosa_succede",)), ("sceneggiatura", "personaggi", ("ruolo", "carattere")),
                                 ("regia", "inquadrature", ("azione", "recitazione", "piano", "movimento_camera", "inizio", "riferimento_di_scala")),
                                 ("casting", "personaggi", ("recitazione",))):
        for oggetto in _lista(bibbia, parte, elenco):
            for campo in campi:
                if isinstance(oggetto.get(campo), str):
                    oggetto[campo] = scambia(oggetto[campo])
    for i in _lista(bibbia, "regia", "inquadrature"):
        if (b := studio.battuta_di(i)) and _stessa_voce(b[0], vecchio):
            _scrivi_battuta(i, nuovo, b[1])
    for parte, elenco, campo in (("sceneggiatura", "personaggi", "nome"), ("casting", "personaggi", "nome"),
                                 ("dialoghi", "battute", "personaggio"), ("art_department", "costumi", "personaggio")):
        for oggetto in _lista(bibbia, parte, elenco):
            if oggetto.get(campo) and _stessa_voce(oggetto[campo], vecchio):
                oggetto[campo] = nuovo
    for r in bibbia.get("da_riportare", []):
        r["cosa"] = scambia(r["cosa"])
    if voci := bibbia.get("voci"):
        bibbia["voci"] = {nuovo if _stessa_voce(n, vecchio) else n: v for n, v in voci.items()}


# --- Aggiungere e togliere ----------------------------------------------------


def aggiungi(bibbia: dict, cosa: str, dati: dict) -> str:
    testo = lambda k: str(dati.get(k) or "").strip()
    if cosa == "personaggio":
        nome = testo("nome")
        if not nome:
            raise Rifiuto("Scrivi il nome del personaggio.")
        _libero(bibbia, nome)
        bibbia["sceneggiatura"].setdefault("personaggi", []).append({"nome": nome, "ruolo": "", "carattere": ""})
        if "casting" in bibbia:
            bibbia["casting"].setdefault("personaggi", []).append({"nome": nome, "scheda_visiva_en": "", "descrizione_breve_en": "", "recitazione": ""})
        return f"{nome} nel cast"
    if cosa == "costume":
        chi = testo("personaggio")
        if chi not in [p["nome"] for p in _lista(bibbia, "sceneggiatura", "personaggi")] or not testo("costume_en"):
            raise Rifiuto("Scrivi com'è vestito il personaggio.")
        bibbia.setdefault("art_department", {}).setdefault("costumi", []).append({"personaggio": chi, "scene": "tutte", "costume_en": testo("costume_en")})
        da_riportare(bibbia, f"Il costume di {chi}", "prompt")
        return f"Il costume di {chi}"
    numeri = [s["numero"] for s in _lista(bibbia, "sceneggiatura", "scene")]
    scena = dati.get("scena")
    if scena not in numeri:
        raise Rifiuto("Questa scena non c'è più: ricarica la pagina.")
    if cosa == "battuta":
        chi, battuta = testo("personaggio"), testo("battuta")
        if chi not in [*(p["nome"] for p in _lista(bibbia, "sceneggiatura", "personaggi")), studio.NARRATORE]:
            raise Rifiuto("Scegli chi dice la battuta.")
        if not battuta:
            raise Rifiuto("Scrivi la battuta.")
        battute = bibbia.setdefault("dialoghi", {}).setdefault("battute", [])
        posto = max((n + 1 for n, b in enumerate(battute) if b["scena"] <= scena), default=0)
        battute.insert(posto, {"scena": scena, "personaggio": chi, "battuta": battuta, "tono": testo("tono")})
        da_riportare(bibbia, f"Una battuta nuova nella scena {scena}", "regia")
        return f"Una battuta nuova nella scena {scena}"
    if cosa == "scena":
        if not testo("cosa_succede"):
            raise Rifiuto("Scrivi cosa succede nella scena.")
        nuova = scena + 1
        _sposta_scene(bibbia, lambda n: n + 1 if n > scena else n)
        bibbia["sceneggiatura"]["scene"].insert(numeri.index(scena) + 1, {
            "numero": nuova, "luogo": testo("luogo") or "Luogo da scrivere", "momento": testo("momento"), "cosa_succede": testo("cosa_succede")})
        da_riportare(bibbia, f"La scena {nuova} (nuova)", "regia")
        return f"La scena {nuova} (nuova)"
    if cosa == "inquadratura":
        if not testo("azione"):
            raise Rifiuto("Scrivi cosa si vede nell'inquadratura.")
        numero = int(dati["numero"])  # lo decide chi conosce i file: un numero già usato si porterebbe dietro la clip di prima
        prima = {i["numero"]: i.get("scena") for i in _lista(bibbia, "regia", "inquadrature")}
        ultima = next((n for n in reversed(prima) if (prima[n] or 0) <= scena), None)
        nuove = {"regia": {"scena": scena, "durata_secondi": 5, "piano": "", "movimento_camera": "", "azione": testo("azione"), "recitazione": "", "battuta": ""},
                 "fotografia": {"ottica": "", "composizione": "", "profondita_di_campo": ""}, "luci": {"luce": ""},
                 "prompt": {"durata_secondi": 5, "prompt": "", "primo_fotogramma": ""}}
        for parte in PER_INQUADRATURA:
            elenco = bibbia[parte]["inquadrature"]
            posto = next((n + 1 for n, i in enumerate(elenco) if i["numero"] == ultima), 0 if ultima is None else len(elenco))
            elenco.insert(posto, {"numero": numero, **nuove[parte]})
        da_riportare(bibbia, f"L'inquadratura {numero} (nuova)", "prompt")
        return f"L'inquadratura {numero} (nuova)"
    raise Rifiuto("Questo non si può aggiungere da qui.")


def _sposta_scene(bibbia: dict, nuovo) -> None:
    """Rinumera le scene ovunque siano citate: battute, ambienti, inquadrature e costumi («1, 3»)."""
    for parte, elenco, campo in (("sceneggiatura", "scene", "numero"), ("dialoghi", "battute", "scena"),
                                 ("art_department", "ambienti", "scena"), ("regia", "inquadrature", "scena")):
        for oggetto in _lista(bibbia, parte, elenco):
            if isinstance(oggetto.get(campo), int):
                oggetto[campo] = nuovo(oggetto[campo])
    for r in bibbia.get("da_riportare", []):
        r["cosa"] = re.sub(r"(?<=scena )\d+", lambda m: str(nuovo(int(m[0]))), r["cosa"])
    for costume in _lista(bibbia, "art_department", "costumi"):
        if isinstance(costume.get("scene"), str):
            costume["scene"] = re.sub(r"\d+", lambda m: str(nuovo(int(m[0]))), costume["scene"])


def togli(bibbia: dict, cosa: str, quale) -> str:
    if cosa == "battuta":
        battute = _lista(bibbia, "dialoghi", "battute")
        if not isinstance(quale, int) or not 0 <= quale < len(battute):
            raise Rifiuto("Questa battuta non c'è più: ricarica la pagina.")
        via = battute.pop(quale)
        dice = f"Una battuta tolta a {via['personaggio']}"
        for i in _inquadrature_con(bibbia, via["personaggio"], via["battuta"]):
            i["battuta"] = ""
            da_riportare(bibbia, dice, "prompt")
        return dice
    if cosa == "costume":
        costumi = _lista(bibbia, "art_department", "costumi")
        if not isinstance(quale, int) or not 0 <= quale < len(costumi):
            raise Rifiuto("Questo costume non c'è più: ricarica la pagina.")
        dice = f"Un costume tolto a {costumi.pop(quale)['personaggio']}"
        da_riportare(bibbia, dice, "prompt")
        return dice
    if cosa == "personaggio":
        personaggi = _lista(bibbia, "sceneggiatura", "personaggi")
        if quale not in [p["nome"] for p in personaggi]:
            raise Rifiuto("Questo personaggio non c'è più: ricarica la pagina.")
        sue = [d for d in _lista(bibbia, "dialoghi", "battute") if _stessa_voce(d["personaggio"], quale)]
        if sue or any((b := studio.battuta_di(i)) and _stessa_voce(b[0], quale) for i in _lista(bibbia, "regia", "inquadrature")):
            raise Rifiuto(f"{quale} ha ancora delle battute: prima toglile o dalle a un altro.")
        dice = f"{quale} fuori dal cast"
        _scorda(bibbia, f" di {quale}")
        if any(studio.compare(bibbia, quale, i["numero"]) for i in _lista(bibbia, "regia", "inquadrature")):
            da_riportare(bibbia, dice, "regia")
        for voce in bibbia.get("materiali", []):
            if voce.get("personaggio") == quale:
                del voce["personaggio"]
        for parte, elenco, campo in (("sceneggiatura", "personaggi", "nome"), ("casting", "personaggi", "nome"), ("art_department", "costumi", "personaggio")):
            if elenco in bibbia.get(parte, {}):
                bibbia[parte][elenco] = [o for o in bibbia[parte][elenco] if o.get(campo) != quale]
        bibbia.get("voci", {}).pop(quale, None)
        return dice
    if cosa == "inquadratura":
        regia = _lista(bibbia, "regia", "inquadrature")
        if quale not in [i["numero"] for i in regia]:
            raise Rifiuto("Questa inquadratura non c'è più: ricarica la pagina.")
        if len(regia) == 1:
            raise Rifiuto("È l'unica inquadratura: un film deve averne almeno una.")
        _scorda(bibbia, f"inquadratura {quale}", f"inquadratura {quale} (nuova)")
        for parte in PER_INQUADRATURA:
            bibbia[parte]["inquadrature"] = [i for i in _lista(bibbia, parte, "inquadrature") if i["numero"] != quale]
        return f"L'inquadratura {quale} (tolta)"
    if cosa == "scena":
        scene = _lista(bibbia, "sceneggiatura", "scene")
        if quale not in [s["numero"] for s in scene]:
            raise Rifiuto("Questa scena non c'è più: ricarica la pagina.")
        sue = [i["numero"] for i in _lista(bibbia, "regia", "inquadrature") if i.get("scena") == quale]
        if len(scene) == 1 or sue and len(sue) == len(_lista(bibbia, "regia", "inquadrature")):
            raise Rifiuto("È l'unica scena con delle inquadrature: un film deve averne almeno una.")
        for n in sue:
            togli(bibbia, "inquadratura", n)
        _scorda(bibbia, f" scena {quale}", f" scena {quale} (nuova)")
        for parte, elenco, campo in (("sceneggiatura", "scene", "numero"), ("dialoghi", "battute", "scena"), ("art_department", "ambienti", "scena")):
            if elenco in bibbia.get(parte, {}):
                bibbia[parte][elenco] = [o for o in bibbia[parte][elenco] if o.get(campo) != quale]
        _sposta_scene(bibbia, lambda n: n - 1 if n > quale else n)
        return f"La scena {quale} (tolta)"
    raise Rifiuto("Questo non si può togliere da qui.")


def richiesta(bibbia: dict) -> str:
    """Cosa dire agli agenti che riportano i ritocchi."""
    cose = "; ".join(minuscola(r["cosa"]) for r in bibbia.get("da_riportare", []))
    return (f"il cliente ha cambiato a mano questi testi, che nella bibbia trovi già nuovi: {cose}. "
            "Adegua il tuo lavoro a quei cambiamenti e solo a quelli. Tutto il resto lascialo identico, parola per parola, "
            "con le stesse inquadrature e gli stessi numeri: molti testi li ha scritti il cliente.")
