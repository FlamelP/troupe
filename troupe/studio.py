"""Troupe: una squadra di agenti AI che trasforma un'idea in un video con Higgsfield.

Uso:
    python studio.py                 # chiede l'idea e parte
    python studio.py --riprendi output/mio-progetto   # riparte da un progetto salvato
"""

import argparse
import base64
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import audio
import consumi
import fermate
import fornitori
import istruzioni
import tempi
import testo_locale
from motori import MOTORI, motore_predefinito

try:
    from dotenv import load_dotenv

    load_dotenv(Path(__file__).with_name(".env"))
except ImportError:
    pass

# I messaggi di avanzamento vanno sul terminale, oppure all'interfaccia web: ogni lavoro gira
# nel suo thread e sceglie dove scrivere con usa_log().
_locale = threading.local()


def usa_log(funzione) -> None:
    _locale.log = funzione


def usa_progetto(nome: str | None) -> None:
    """Il film a cui attribuire i token spesi da questo thread."""
    _locale.progetto = nome


def log(messaggio: str) -> None:
    getattr(_locale, "log", print)(messaggio)


# ---------------------------------------------------------------------------
# Modello linguistico: Claude, OpenAI o uno locale (vedi testo_locale.py)
# ---------------------------------------------------------------------------

def ricarica_impostazioni() -> None:
    """Rilegge le impostazioni dall'ambiente: l'interfaccia web le cambia senza riavviare."""
    global FORNITORE, MOTORE_VIDEO, MODELLO_VIDEO, MODELLO_IMMAGINI, PARTI_DA_STORYBOARD
    global MOTORE_IMMAGINI, CREDITI_PER_SECONDO, RITENTATIVI, RITENTATIVI_TAVOLE, AUDIO_A_PARTE, QUALITA_VIDEO, MODELLO_LABIALE
    # uno di fornitori.NOMI; vuoto = la prima che ha una chiave
    FORNITORE = (os.getenv("TROUPE_PROVIDER") or "").strip().lower()
    # I nomi HIGGSFIELD_* sono quelli delle prime versioni: li leggiamo ancora se ci sono.
    MOTORE_VIDEO = os.getenv("TROUPE_MOTORE_VIDEO") or motore_predefinito()
    # Vuoto = lo stesso delle clip. Separati, si possono fare le tavole gratis sul proprio computer e girare altrove.
    MOTORE_IMMAGINI = os.getenv("TROUPE_MOTORE_IMMAGINI") or MOTORE_VIDEO
    MODELLO_VIDEO = os.getenv("TROUPE_MODELLO_VIDEO") or os.getenv("HIGGSFIELD_VIDEO_MODEL") or ""
    MODELLO_IMMAGINI = os.getenv("TROUPE_MODELLO_IMMAGINI") or os.getenv("HIGGSFIELD_IMAGE_MODEL") or ""
    # Se il modello lo permette, la tavola dello storyboard diventa il primo fotogramma della clip.
    PARTI_DA_STORYBOARD = (os.getenv("TROUPE_PARTI_DA_STORYBOARD") or "si") == "si"
    CREDITI_PER_SECONDO = float(os.getenv("TROUPE_CREDITI_PER_SECONDO") or os.getenv("HIGGSFIELD_CREDITI_PER_SECONDO") or 0)
    RITENTATIVI = int(os.getenv("TROUPE_RITENTATIVI") or 1)
    # Una tavola sbagliata diventa una clip sbagliata: il controllo lo segnala prima di girare; rifarla da solo è facoltativo.
    RITENTATIVI_TAVOLE = int(os.getenv("TROUPE_RITENTATIVI_TAVOLE") or 0)
    # "a-parte": clip mute, voci e suoni generati da soli e mixati al montaggio; "modello": l'audio del modello video
    AUDIO_A_PARTE = (os.getenv("TROUPE_AUDIO") or "a-parte") == "a-parte"
    QUALITA_VIDEO = os.getenv("TROUPE_QUALITA_VIDEO") or "pro"
    # Con l'audio a parte, le inquadrature con una battuta si girano con un modello che muove la bocca sulla voce.
    MODELLO_LABIALE = os.getenv("TROUPE_MODELLO_LABIALE") or "seedance_2_0_mini"
    MODELLO_LABIALE = "" if MODELLO_LABIALE == "no" else MODELLO_LABIALE


ricarica_impostazioni()

CHIAVI_FORNITORI = fornitori.CHIAVI
NOMI_FORNITORI = fornitori.NOMI


def fornitore_attivo() -> str | None:
    """L'AI scelta nella pagina Modelli, se ha la sua chiave; altrimenti la prima che ne ha una."""
    if FORNITORE == "locale":  # chi sceglie il locale non vuole che il film finisca, a pagamento, su un'altra AI
        return "locale" if testo_locale.modello() else None
    if FORNITORE in fornitori.ABBONAMENTI:
        return FORNITORE
    if FORNITORE in CHIAVI_FORNITORI and os.getenv(CHIAVI_FORNITORI[FORNITORE]):
        return FORNITORE
    return next((f for f, chiave in CHIAVI_FORNITORI.items() if os.getenv(chiave)), None)


TIPI_IMMAGINE = {".jpg": "image/jpeg", ".jpeg": "image/jpeg", ".png": "image/png", ".webp": "image/webp", ".gif": "image/gif"}


def chiedi_al_modello(sistema: str, messaggio: str, immagini: list[Path] = ()) -> str:
    """Le immagini servono al controllo qualità (fotogrammi) e agli agenti che guardano i materiali."""
    fermate.controlla()
    foto = [(TIPI_IMMAGINE.get(p.suffix.lower(), "image/jpeg"), base64.b64encode(p.read_bytes()).decode()) for p in immagini]

    fornitore = fornitore_attivo()
    if fornitore == "anthropic":
        import anthropic

        contenuto = [{"type": "image", "source": {"type": "base64", "media_type": t, "data": f}} for t, f in foto]
        contenuto.append({"type": "text", "text": messaggio})
        risposta = anthropic.Anthropic().messages.create(
            model=fornitori.modello("anthropic"),
            max_tokens=16000,
            system=sistema,
            messages=[{"role": "user", "content": contenuto}],
        )
        consumi.registra("anthropic", fornitori.modello("anthropic"), risposta.usage.input_tokens, risposta.usage.output_tokens,
                         getattr(_locale, "progetto", None))
        return "".join(b.text for b in risposta.content if b.type == "text")

    if fornitore in fornitori.API or fornitore in fornitori.ABBONAMENTI:
        chiedi = fornitori.chiedi_api if fornitore in fornitori.API else fornitori.chiedi_abbonamento
        testo, letti, scritti = chiedi(fornitore, sistema, messaggio, foto)
        consumi.registra(fornitore, fornitori.modello(fornitore), letti, scritti, getattr(_locale, "progetto", None))
        return testo

    if fornitore == "locale":
        testo, letti, scritti = testo_locale.chiedi(sistema, messaggio, foto)
        consumi.registra("locale", testo_locale.modello(), letti, scritti, getattr(_locale, "progetto", None))
        return testo

    raise RuntimeError("Gli agenti non sono collegati: scegli chi scrive dalla pagina Modelli.")


def estrai_json(testo: str):
    """I modelli a volte avvolgono il JSON in ```json ... ```: lo ripuliamo."""
    testo = re.sub(r"<think>.*?</think>", "", testo, flags=re.DOTALL)  # il ragionamento di alcuni modelli locali
    blocco = re.search(r"```(?:json)?\s*(.*?)```", testo, re.DOTALL)
    if blocco:
        testo = blocco.group(1)
    inizio = min((i for i in (testo.find("{"), testo.find("[")) if i != -1), default=0)
    return json.JSONDecoder(strict=False).raw_decode(testo[inizio:])[0]  # ignora i commenti dopo il JSON


def chiedi_json(sistema: str, messaggio: str, immagini: list[Path] = ()):
    """La risposta già letta. I modelli locali sbagliano più spesso il formato, e riprovare non costa niente."""
    tentativi = {"locale": 3, "anthropic": 1, "openai": 1}.get(fornitore_attivo(), 2)
    for n in range(tentativi):
        try:
            risposta = estrai_json(chiedi_al_modello(sistema, messaggio, immagini))
            if isinstance(risposta, dict):
                return risposta
            raise ValueError("la risposta non è un oggetto JSON")
        except ValueError:
            if n == tentativi - 1:
                raise
            log("   ↩️  Risposta scritta male: la richiedo")


# ---------------------------------------------------------------------------
# Gli agenti della troupe
# ---------------------------------------------------------------------------

REGOLE_COMUNI = """Lavori in una troupe che prepara un video generato con AI.
Ricevi la "bibbia di produzione" in JSON con il lavoro dei colleghi che ti precedono.
Rispetta le loro scelte, aggiungi solo la tua parte.
Le "impostazioni" e i "materiali" nella bibbia vengono dal cliente: rispettali, hanno la priorità sulle tue idee.
Se ricevi immagini allegate, sono materiali del cliente: usale come riferimento preciso.
Scrivi i contenuti in italiano, tranne dove ti viene chiesto l'inglese."""

# Tipi di video: regole che valgono per tutta la troupe. Il racconto con personaggi è il caso normale;
# gli altri tipi aggirano i punti deboli dei modelli video (volti da tenere uguali, dialoghi, interazioni).
TIPI_VIDEO = {
    "racconto": ("Racconto con personaggi", ""),
    "reportage": ("Reportage ritrovato", """TIPO DI VIDEO: REPORTAGE RITROVATO (found footage). Il video sembra materiale vero, girato
da una squadra di esplorazione o da civili davanti a un luogo che non dovrebbe esistere: strutture colossali, rovine impossibili,
fenomeni naturali enormi. Queste regole valgono più di ogni altra:
- Il protagonista è il LUOGO. Nessun personaggio con nome, volto riconoscibile o primo piano: solo piccole figure lontane e tutte
  uguali (es. una squadra in tute arancioni con casco), di spalle o in campo lungo, che danno la scala. Il casting descrive solo la
  squadra come gruppo; niente protagonisti.
- Niente dialoghi, niente labiale, niente voce narrante: i dialoghi sono una lista vuota. Si sente solo l'ambiente (vento, passi,
  radio che gracchia, respiro, eco, scricchiolii).
- Fotorealismo totale, look da camera vera: body-cam, drone, camera a mano, finestrino di un elicottero, teleobiettivo da lontano.
  Lieve mosso, grana e luce naturale sono benvenuti. Mai stile illustrato, cartoon o fantasy patinato.
- Ogni inquadratura sta in piedi da sola, una scena diversa per ognuna: un altro luogo o un altro punto di vista dello stesso
  luogo. Nessun raccordo d'azione tra le clip.
- Una sola azione semplice per clip: la squadra che cammina o sale, il drone che avanza o si alza, la camera che si alza e rivela la scala.
- Il gancio è la rivelazione della scala nei primi 2 secondi.
- La grandezza si ottiene con la composizione, non con le parole: "enorme", "un chilometro", "alto come un palazzo" i modelli
  li ignorano. Camera molto lontana o molto in alto, le persone ridotte a puntini arancioni in un angolo del quadro, la
  struttura che esce da tutti i bordi, nuvole o nebbia che ne tagliano una parte.
- Movimento di camera deciso e visibile in 5 secondi (il drone sale di decine di metri, la camera a mano gira di 90 gradi):
  le clip con camera quasi ferma sembrano foto."""),
}


def regole_tipo(bibbia_o_impostazioni: dict) -> str:
    impostazioni = bibbia_o_impostazioni.get("impostazioni", bibbia_o_impostazioni) or {}
    tipo = impostazioni.get("tipo_video") or "racconto"
    return istruzioni.testo(f"tipo_{tipo}") if TIPI_VIDEO.get(tipo, ("", ""))[1] else ""


# "sostituisce": chiavi della bibbia che l'agente può riscrivere (revisori come script doctor e continuity).
AGENTI = [
    {
        "chiave": "sceneggiatura",
        "nome": "Sceneggiatore",
        "vede": ["prodotto"],
        "compito": """Scrivi la storia divisa in scene, adatta alla durata richiesta.
Video brevi: un'idea forte, un gancio nei primi secondi, un finale che resta in testa.
Formato: {"personaggi": [{"nome": "", "ruolo": "", "carattere": ""}],
"scene": [{"numero": 1, "luogo": "", "momento": "", "cosa_succede": ""}]}""",
    },
    {
        "chiave": "dialoghi",
        "nome": "Dialoghista",
        "compito": """Scrivi i dialoghi e l'eventuale voce narrante. Battute brevi: ogni clip dura pochi secondi.
Se il video funziona meglio senza parole, restituisci una lista vuota.
Formato: {"battute": [{"scena": 1, "personaggio": "", "battuta": "", "tono": ""}]}""",
    },
    {
        "chiave": "script_doctor",
        "nome": "Script doctor",
        "sostituisce": ["sceneggiatura", "dialoghi"],
        "compito": """Rileggi sceneggiatura e dialoghi con occhio critico: buchi di trama, ritmo lento,
gancio debole, finale piatto, battute troppo lunghe per clip di pochi secondi, durata non rispettata.
Correggi i problemi e restituisci le versioni COMPLETE di sceneggiatura e dialoghi
(identiche se vanno già bene), più le note su cosa hai cambiato e perché.
Formato: {"note": [""], "sceneggiatura": {...stesso formato...}, "dialoghi": {...stesso formato...}}""",
    },
    {
        "chiave": "casting",
        "nome": "Casting e character designer",
        "vede": ["personaggio"],
        "compito": """Per ogni personaggio crea una scheda visiva FISSA che verrà copiata identica in ogni
prompt, così il modello video lo disegna sempre uguale. Sii specifico e misurabile: età, etnia, forma del viso,
occhi, capelli (colore, lunghezza, taglio), corporatura, altezza, segni particolari. Se il cliente ha
fornito immagini di un personaggio, descrivi fedelmente quell'aspetto; altrimenti inventalo, senza
somiglianze con persone famose. La scheda in inglese, il resto in italiano.
Scrivi anche "descrizione_breve_en": 3-6 parole in inglese che lo distinguono dagli altri a colpo d'occhio
(es. "the elf woman with silver hair"): i prompt video la usano al posto del nome, che il modello non conosce.
Formato: {"personaggi": [{"nome": "", "scheda_visiva_en": "", "descrizione_breve_en": "", "recitazione": "come si muove e si esprime"}]}""",
    },
    {
        "chiave": "art_department",
        "nome": "Scenografo e costumista",
        "vede": ["ambiente", "prodotto", "stile"],
        "compito": """Definisci gli ambienti di ogni scena e i costumi dei personaggi (con trucco e acconciatura).
I costumi restano identici per tutto il film, salvo cambi voluti dalla storia. Niente marchi o loghi reali.
Descrizioni in inglese, pronte da inserire nei prompt.
Formato: {"ambienti": [{"scena": 1, "ambiente_en": ""}],
"costumi": [{"personaggio": "", "scene": "tutte", "costume_en": ""}]}""",
    },
    {
        "chiave": "regia",
        "nome": "Regista",
        "compito": """Sei il regista: decidi COSA si vede in ogni inquadratura e COME la camera lo racconta.
Dividi il film in inquadrature da 5 a 10 secondi (il limite dei modelli video); la somma rispetta la durata del brief.

Prima l'arco del film, poi le singole inquadrature:
- Gancio: la prima inquadratura ferma chi scorre il feed nei primi 2 secondi, con un'immagine mai vista o una domanda visiva.
- Progressione: ogni inquadratura alza la posta (più vicino, più grande, più strano, più rischioso). Due inquadrature di fila
  non hanno mai la stessa funzione né lo stesso piano.
- Finale: l'ultima inquadratura è la rivelazione più forte, o una chiusura che lascia una domanda.

Ogni inquadratura la progetti così:
- "funzione": a cosa serve nel racconto (gancio, rivelazione, escalation, reazione, chiusura).
- "inizio" e "fine": cosa si vede nel primo e nell'ultimo fotogramma (piano, punto di vista, dove sono i soggetti).
  La clip è il viaggio tra questi due. In una rivelazione l'inizio NASCONDE ciò che la fine mostra.
- "movimento_camera": UN movimento fisicamente possibile, deciso e misurabile, con direzione, distanza e velocità
  (es. "il drone sale di 40 metri in 5 secondi inclinando la camera verso il basso", "carrello in avanti di 3 metri",
  "panoramica lenta di 90° verso destra"). Il movimento serve a rivelare o ad avvicinare, mai a decorare.
  Camera quasi ferma solo se la tensione lo richiede, e al massimo in un'inquadratura.
- "riferimento_di_scala": cosa in quadro fa capire le dimensioni (una persona, un veicolo, una porta, alberi) e dove sta.
  Meglio se in primo piano: quando la camera si muove crea parallasse e profondità. Ogni inquadratura ne ha uno visibile
  già nel primo fotogramma, anche le vedute dall'alto, i dettagli e le rivelazioni: "nessuno in quadro" non è un riferimento
  (senza, una parete o una distesa di ghiaccio possono essere alte un metro o un chilometro). Se i personaggi non ci sono,
  usa un oggetto noto (una tenda, un veicolo, una bandierina, delle impronte).
- "azione": UNA azione chiara del soggetto, con un verbo fisico. I modelli video sbagliano quando succedono più cose.
- "recitazione": come si muove ed esprime chi è in scena.
- "battuta": la battuta detta in questa inquadratura, se c'è.
Un solo ambiente per inquadratura: niente passaggi attraverso oblò, serrature o muri, niente cambi di luogo dentro la stessa clip
(se servono, sono due inquadrature). Evita ciò che i modelli video fanno male: mani che manipolano oggetti piccoli o fanno gesti fini (tirare una
corda, sciogliere un nodo: si vedono appena), folle di volti in primo piano, scritte, trasformazioni. Se l'azione conta,
falla con tutto il corpo (cadere, alzarsi, voltarsi, correre) e inquadrala abbastanza larga da leggerla.
Le battute devono starci tutte: si parla a circa 2,5 parole al secondo, più un secondo di respiro, quindi
un'inquadratura con 15 parole dura almeno 7 secondi. Se una battuta non sta nella durata massima del modello,
dividila tra inquadrature consecutive. Per far stare le battute puoi superare la durata del brief.
Formato: {"inquadrature": [{"numero": 1, "scena": 1, "durata_secondi": 5, "funzione": "", "piano": "", "inizio": "", "fine": "",
"movimento_camera": "", "riferimento_di_scala": "", "azione": "", "recitazione": "", "battuta": ""}]}""",
    },
    {
        "chiave": "fotografia",
        "nome": "Direttore della fotografia",
        "vede": ["stile", "ambiente"],
        "compito": """Sei il direttore della fotografia: traduci le scelte del regista in immagini girate con una camera vera.
Scegli il look del film pensando a una macchina reale, perché i modelli imitano bene le camere che conoscono
(es. "ARRI Alexa, 35mm anamorfico", "drone DJI, 24mm", "body-cam GoPro grandangolare", "teleobiettivo 200mm compresso").
Per ogni inquadratura decidi:
- "camera_e_ottica": il corpo macchina o il dispositivo e la focale. Grandangolo vicino al soggetto per immersione e scala,
  teleobiettivo da lontano per schiacciare i piani e rendere enormi gli sfondi.
- "composizione": a strati, con primo piano, piano intermedio e fondo; dove sta il soggetto nel quadro (terzi, centro,
  basso con molto cielo) e dove guarda. Il riferimento di scala del regista deve stare in quadro.
- "profondita_di_campo": cosa è a fuoco e cosa no.
Il color grading è uno solo per tutto il film. Niente aggettivi vuoti ("cinematico", "epico", "mozzafiato"): descrivi cosa si vede.
Formato: {"stile_generale": "", "camera_di_riferimento": "", "palette": "", "pellicola_o_look": "", "color_grading": "",
"inquadrature": [{"numero": 1, "camera_e_ottica": "", "composizione": "", "profondita_di_campo": ""}]}""",
    },
    {
        "chiave": "luci",
        "nome": "Capo elettricista (luci)",
        "compito": """Progetta l'illuminazione: schema generale e luce di ogni inquadratura
(sorgenti, direzione, durezza, temperatura colore, atmosfera).
Formato: {"schema_generale": "", "inquadrature": [{"numero": 1, "luce": ""}]}""",
    },
    {
        "chiave": "prompt",
        "nome": "Prompt engineer",
        "vede": ["personaggio", "prodotto"],
        "compito": """Fondi tutto in UN prompt video per inquadratura, IN INGLESE, pronto per il modello video.
La clip parte dalla tavola (il primo fotogramma), che fissa già volti, costumi, luogo e luce: il prompt video racconta
solo cosa SUCCEDE e come si muove la camera. Scrivilo in quest'ordine, con frasi brevi e concrete:
1. Il tipo di ripresa, in poche parole (es. "Handheld body-cam footage", "Aerial drone shot, 24mm lens").
2. Il movimento di camera del regista, con direzione, distanza e velocità, e cosa rivela alla fine
   (es. "The drone rises 40 meters and slowly tilts down, revealing..."). Usa verbi di camera precisi: rises, descends,
   pushes in, pulls back, tracks alongside, orbits, pans left, tilts up.
3. L'azione del soggetto, con verbi fisici e il suo ritmo (slowly, suddenly, steadily).
4. Uno o due movimenti secondari che rendono viva la scena (neve sollevata dal vento, polvere nella luce, un telo che sbatte).
5. L'audio.
Chiama i personaggi con la loro "descrizione_breve_en" del casting, MAI coi nomi: il modello video non sa chi sono.
I nomi restano solo dentro le battute tra virgolette.
Solo azioni fisicamente possibili per come sono messi i personaggi (chi ha i polsi legati non gesticola con le mani).
Niente aggettivi vuoti (epic, stunning, cinematic, breathtaking, majestic, immense) e niente misure (a kilometer wide,
as tall as a building, 40 meters): i modelli ignorano gli uni e le altre. La grandezza la dà la tavola; nel prompt video
la mostra il movimento (the camera keeps rising and the orange figures shrink to specks).
Massimo ~90 parole, MAI oltre 1200 caratteri: i modelli tagliano i prompt lunghi e perdono la fine.
L'audio va sempre scritto. Con una battuta: "Only <chi> speaks, in <lingua>, slowly and clearly: «...». No other voices."
Senza battute: "No dialogue, no voices, no singing: only ambient sound (...)". Niente musica, salvo richiesta del cliente.
Raccordi: se l'inquadratura dopo è nella stessa scena, questa clip finisce esattamente sul primo_fotogramma della
successiva (stesse posizioni, stessa luce, stesso stile): scrivi l'azione in modo che ci arrivi.
Descrivi in positivo: i modelli ignorano i "no" sugli oggetti (invece di "no mast", scrivi cosa c'è al suo posto).
Niente persone reali, marchi, scritte, violenza esplicita o contenuti che i filtri dei modelli bloccherebbero.
Per ogni inquadratura scrivi anche "primo_fotogramma", IN INGLESE: il prompt di UNA immagine ferma che è esattamente
l'"inizio" deciso dal regista (la clip parte da lì). I modelli di immagini sbagliano sempre le stesse cose; evitale così:
- Punto di macchina per primo. La prima frase dice dove sta la camera, quanto è lontana e dove guarda ("Shot from far above,
  camera pointing straight down", "Eye-level shot from the first step, looking across"): le prime parole pesano di più, e
  senza questa frase il modello sceglie una vista obliqua qualsiasi. Poi cosa riempie il quadro, dal primo piano al fondo;
  poi luce e look.
- Grandezza con la composizione, mai con misure o paragoni ("a kilometer", "as tall as a three-story building",
  "1/20 of the frame" vengono ignorati). Per far sembrare enorme qualcosa: camera molto lontana o molto in alto, le persone
  ridotte a puntini in un angolo ("four tiny orange specks in the bottom-left corner"), la struttura che esce da tutti i
  bordi, un oggetto noto accanto (una tenda, una motoslitta) visibilmente minuscolo. Le persone non stanno mai al centro
  se devono sembrare piccole. Il riferimento di scala del regista è SEMPRE nel primo fotogramma, scritto con la sua
  posizione nel quadro; anche in una veduta dall'alto camera abbastanza lontana da mostrarlo ("from high above, a single
  tiny tent near the top-left corner of an endless ice plain"), mai un primo piano di superficie senza nulla di noto.
- Rivelazioni: descrivi cosa riempie il quadro, così ciò che verrà rivelato semplicemente non c'è ("a wall of wind-scoured
  ice fills the whole frame; a thin dark line runs along the bottom edge"). Mai nominarlo con una negazione: "the staircase
  is not yet visible" fa comparire proprio la scalinata. Chiudi il bordo dal lato in cui la camera si muoverà (panoramica
  o rotazione a sinistra: bordo sinistro; tilt in alto: bordo superiore; carrello in avanti: tutti) dicendo cosa lo tocca
  ("the wall runs past the left edge of the frame, no gap, no opening"); un bordo lasciato libero diventa uno spiraglio
  sul segreto. Mai "almost", "nearly", "mostly" per ciò che copre: quel "quasi" il modello lo riempie col segreto.
- Direzione con la posizione nel quadro: in una discesa "the steps drop away toward the bottom of the frame into darkness,
  daylight only at the top edge"; senza, il modello disegna spesso la scala che sale.
- Composizione propria: non riprendere la disposizione di un'altra inquadratura, anche se è nella stessa scena.
- La parte di composizione sta in ~80 parole; dopo vengono le schede dei personaggi.
Ogni personaggio in scena con la scheda visiva completa e il costume, nella posizione e nello stato di INIZIO azione
(chi è in piedi, chi è legato e come, cosa tiene in mano). Niente movimento né cose che succedono dopo.
Scrivi anche "suono", IN INGLESE: solo ambiente ed effetti dell'inquadratura per un generatore di suoni
(es. "wind over clouds, creaking ship timbers, soft magical hum"), senza voci, parole né musica.
Formato: {"inquadrature": [{"numero": 1, "durata_secondi": 5, "prompt": "", "primo_fotogramma": "", "suono": ""}]}""",
    },
    {
        "chiave": "supervisione",
        "nome": "Supervisore alla regia",
        "sostituisce": ["prompt"],
        "facoltativo": True,  # arrivato dopo: i film fatti prima non lo aspettano
        "compito": """Sei il supervisore alla regia: guardi ogni inquadratura come la vedrà il pubblico e come la capirà il modello
video, e alzi il livello di quelle deboli. Le inquadrature le ha scritte un collega: cercane i difetti. Sii severo, il 5 è raro
e vuol dire che non sapresti come migliorarla. Dai a ogni inquadratura un voto da 1 a 5 per ciascun controllo:
1. Gancio: la prima inquadratura colpisce nei primi 2 secondi; le altre aggiungono qualcosa di nuovo.
2. Movimento: la camera fa un movimento visibile in 5 secondi, con direzione e distanza, e serve a rivelare o avvicinare.
3. Scala e profondità: c'è un riferimento di scala ottenuto con la composizione (distanza, persone come puntini in un
   angolo, struttura che esce dai bordi), non con misure o paragoni scritti; la composizione ha più piani.
   Massimo 2 se il primo_fotogramma non ha nulla di dimensione nota (persona, veicolo, tenda...) in quadro, comprese
   vedute dall'alto, dettagli e inquadrature "vuote": senza, la grandezza non si legge.
4. Chiarezza: una sola azione, leggibile al primo sguardo, con verbi fisici.
5. Inizio e fine: il primo_fotogramma è davvero l'inizio del movimento, comincia col punto di macchina, e in una
   rivelazione descrive cosa riempie il quadro senza nominare (nemmeno per negarlo) ciò che verrà rivelato, e chiude il
   bordo verso cui si muove la camera (rotazione a sinistra: il sinistro, e così via), dicendo cosa lo tocca, senza
   aperture. Massimo 2 se quel bordo è lasciato libero o se ciò che copre lo fa "almost"/"nearly".
6. Varietà: piano e punto di vista diversi dall'inquadratura prima.
7. Fattibilità: niente che i modelli video sbagliano (mani su oggetti piccoli, folle di volti, scritte, trasformazioni,
   passaggi attraverso muri, cambi di luogo), niente aggettivi vuoti al posto delle descrizioni, e il prompt video non
   ripete aspetto e costumi che la tavola fissa già: quelle parole tolgono spazio al movimento.
Riscrivi prompt e primo_fotogramma delle inquadrature con almeno un voto sotto 4, finché sarebbero da 4 o 5. Lascia identiche
le altre. Rispetta durate, battute, schede dei personaggi, regole di audio, i limiti di lunghezza del prompt engineer
(prompt sotto i 1200 caratteri) e la lingua inglese dei prompt.
Formato: {"note": ["cosa hai cambiato e perché, in italiano"],
"valutazioni": [{"numero": 1, "voti": {"gancio": 4, "movimento": 3, "scala": 2, "chiarezza": 5, "inizio_fine": 4, "varieta": 5, "fattibilita": 4}, "riscritta": true}],
"prompt": {"inquadrature": [{"numero": 1, "durata_secondi": 5, "prompt": "", "primo_fotogramma": "", "suono": ""}]}}""",
    },
    {
        "chiave": "continuity",
        "nome": "Segretaria di edizione (continuity)",
        "sostituisce": ["prompt"],
        "compito": """Controlla i prompt finali uno dopo l'altro come se fossero già montati: stessi volti,
stessi costumi, stessi oggetti, luce coerente con l'ora del giorno, raccordi di posizione e di direzione
dello sguardo tra un'inquadratura e la successiva. Controlla che ogni "primo_fotogramma" contenga la scheda visiva
completa di chi compare (il prompt video no: l'aspetto lo fissa la tavola, lì basta la descrizione breve) e che ogni prompt
abbia la durata decisa dal regista (può superare il brief per far stare le battute).
Restituisci i prompt COMPLETI corretti (identici se vanno già bene), sempre IN INGLESE anche se li trovi
in un'altra lingua, e le note (in italiano) sugli errori trovati.
Correggi solo la coerenza: non togliere né ammorbidire i movimenti di camera, i riferimenti di scala e le rivelazioni
decisi da regista e supervisore alla regia. Le figure lontane, i veicoli o gli oggetti messi per dare la scala restano
anche se la regia dice "nessuno in quadro" o "niente corpi": sono più importanti, senza di loro la grandezza non si legge.
Non toccare la composizione dei primi fotogrammi (punto di vista, cosa riempie il quadro, bordi chiusi): aggiungi solo
le schede dei personaggi che mancano, in fondo.
Togli ogni nome proprio dei personaggi fuori dalle battute: al suo posto la "descrizione_breve_en" del casting.
Correggi azioni o movimenti di camera impossibili (attraverso muri o oblò, cambi di luogo, gesti con le mani legate).
Controlla anche che "primo_fotogramma" mostri l'inizio esatto della clip, con gli stessi personaggi e costumi,
e che ogni prompt video resti sotto i 1200 caratteri, con battuta e audio scritti come chiede il prompt engineer.
Formato: {"note": [""], "prompt": {"inquadrature": [{"numero": 1, "durata_secondi": 5, "prompt": "", "primo_fotogramma": "", "suono": ""}]}}""",
    },
]


# Tutto quello che si può riscrivere da Impostazioni, Avanzate. Il formato della risposta resta fuori.
SOLO_JSON = "Rispondi SOLO con JSON valido, senza commenti."
istruzioni.registra("regole", "Per tutti", "Regole comuni", REGOLE_COMUNI, SOLO_JSON)
for _chiave, (_nome, _regole) in TIPI_VIDEO.items():
    if _regole:
        istruzioni.registra(f"tipo_{_chiave}", "Per tutti", f"Tipo di video: {_nome.lower()}", _regole)

istruzioni.registra("produttore_domande", "Chi scrive il film", "Produttore, le domande", """Leggi l'idea e fai al massimo 3 domande brevi su ciò che manca davvero
(durata, formato verticale/orizzontale, tono, pubblico, piattaforma...). Non chiedere ciò che il cliente
ha già deciso nelle impostazioni. Se non manca niente, nessuna domanda.""", """Formato: {"domande": ["..."]}""")
istruzioni.registra("produttore_brief", "Chi scrive il film", "Produttore, il brief", """Scrivi il brief del progetto. Se il cliente non ha indicato durata o formato,
scegli tu (default: 30 secondi, 16:9).""", """Formato: {"titolo": "", "logline": "", "durata_secondi": 30, "formato": "16:9", "stile": "",
"tono": "", "pubblico": "", "piattaforma": "", "lingua_dialoghi": "", "riferimenti_visivi": ""}""")
for _agente in AGENTI:
    _come, _, _formato = _agente["compito"].partition("\nFormato:")
    istruzioni.registra(_agente["chiave"], "Chi scrive il film", _agente["nome"], _come, "Formato:" + _formato)
istruzioni.registra("produttore_modifiche", "Chi scrive il film", "Produttore, a chi affidare una modifica", """Il cliente chiede una modifica al film. Scegli l'agente che deve rifare il suo lavoro
per primo: dopo di lui la catena si rifà da sola. Una modifica alla storia, alle azioni o alle scene va allo
sceneggiatore; una alle battute al dialoghista; aspetto dei personaggi al casting; luoghi e costumi allo
scenografo; inquadrature, durate e movimenti al regista; look e colori alla fotografia; luce alle luci;
solo la formulazione dei prompt al prompt engineer. Nel dubbio, scegli il più a monte.""", """Formato: {"agente": "<chiave>", "motivo": "una frase per il cliente"}""")

istruzioni.registra("controllo_tavole", "Chi controlla", "Controllo delle tavole", """Sei il controllo delle tavole di una troupe che genera video con AI. Ricevi la tavola (l'immagine da cui partirà
la clip), quello che il regista ha chiesto per l'inizio dell'inquadratura e il prompt usato per generarla.
La clip anima solo ciò che la tavola mostra: una tavola sbagliata diventa una clip sbagliata. Controlla, in quest'ordine:
1. Scala: i riferimenti di scala hanno le proporzioni richieste (es. figure minuscole rispetto alla struttura), non solo
   gli oggetti giusti. Senza nulla di dimensione nota in quadro la scala non si legge: è un difetto.
2. Inizio: la tavola mostra l'INIZIO del movimento; in una rivelazione ciò che verrà rivelato non è già in vista,
   nemmeno come spiraglio su un bordo.
3. Piano e punto di vista: il piano, l'angolazione e la composizione sono quelli richiesti.
4. Personaggi e luogo: quelli giusti, nello stato di inizio, con l'aspetto delle schede; niente scritte o artefatti.
Boccia solo per difetti che peggiorano davvero la clip. Se la bocci, riscrivi il prompt dell'immagine (in inglese) per
correggerli. I modelli di immagini ignorano misure e numeri ("a kilometer wide", "1/20 of the frame"): ottieni la scala
con la composizione (camera molto lontana o molto in alto, teleobiettivo, figure ridotte a puntini in un angolo, la struttura
che esce dai bordi del quadro, elementi noti accanto per confronto). Per nascondere, di' cosa tocca ogni bordo da cui
spunta il segreto ("the wall runs past the right edge, no gap"). Tieni lo stile e le schede dei personaggi.
""",
                    """Rispondi SOLO con JSON: {"ok": true, "problemi": [""], "primo_fotogramma_corretto": ""}""")
istruzioni.registra("controllo_clip", "Chi controlla", "Controllo delle clip", """Sei il controllo qualità di una troupe che genera video con AI. Ricevi alcuni fotogrammi di una
clip, il prompt usato e le schede dei personaggi. Giudica SOLO quello che chiede il prompt di questa inquadratura:
i personaggi che non vi compaiono non devono esserci. Boccia la clip solo per difetti seri: volti o corpi deformati,
mani sbagliate, personaggio diverso dalla scheda, azione non rispettata, testo illeggibile o artefatti evidenti.
Se la bocci, riscrivi il prompt (in inglese, sotto i 1200 caratteri, senza nomi propri) per evitare il problema.
""",
                    """Rispondi SOLO con JSON: {"ok": true, "problemi": [""], "prompt_corretto": ""}""")

istruzioni.registra("voci", "Chi fa voci e musica", "Casting delle voci", """Sei il casting delle voci. Per ogni personaggio scegli dall'elenco la voce più adatta per sesso, età e carattere
(i nomi delle voci aiutano a capire se sono maschili o femminili). Personaggi diversi, voci diverse.""",
                    """Rispondi SOLO con JSON: {"voci": {"<personaggio>": "<id della voce>"}}""")
istruzioni.registra("musica", "Chi fa voci e musica", "Compositore", """Sei il compositore della colonna sonora. Descrivi IN INGLESE, in due o tre frasi, un solo brano strumentale adatto a tutto il film: genere, strumenti,
ritmo in bpm, atmosfera e come cresce. Niente voci cantate, niente nomi di artisti, brani o personaggi. Se il cliente chiede qualcosa, comanda la sua richiesta.""",
                    """Rispondi SOLO con JSON: {"musica": ""}""")
istruzioni.registra("doppiaggio", "Chi fa voci e musica", "Adattatore dei dialoghi", """Sei l'adattatore dei dialoghi per il doppiaggio. Traduci ogni battuta come la direbbe davvero chi parla quella lingua, tenendo carattere e intenzione.
Deve durare quanto l'originale: stesso numero di sillabe, più o meno, e mai più lunga dei secondi indicati. I nomi propri restano.""",
                    """Rispondi SOLO con JSON: {"battute": [{"numero": 1, "testo": ""}]}""")


# ---------------------------------------------------------------------------
# Materiali del cliente: foto di personaggi e luoghi, moodboard, prodotto, documenti
# ---------------------------------------------------------------------------

USI_MATERIALE = {
    "personaggio": "Personaggio",
    "ambiente": "Ambiente / location",
    "stile": "Stile / moodboard",
    "prodotto": "Prodotto / logo",
    "documento": "Documento / testo",
}
MAX_IMMAGINI_PER_AGENTE = 8


def aggiungi_materiale(cartella: Path, nome: str, dati: bytes, uso: str, nota: str = "", personaggio: str = "") -> dict:
    """Salva il file in <progetto>/materiali e restituisce la voce da mettere nella bibbia."""
    materiali = cartella / "materiali"
    materiali.mkdir(parents=True, exist_ok=True)
    base = Path(nome)
    pulito = re.sub(r"[^A-Za-z0-9_-]+", "-", base.stem).strip("-") or "materiale"
    estensione = base.suffix.lower()
    file, n = materiali / f"{pulito}{estensione}", 2
    while file.exists():
        file, n = materiali / f"{pulito}-{n}{estensione}", n + 1
    file.write_bytes(dati)

    voce = {"file": file.name, "uso": uso if uso in USI_MATERIALE else "documento", "nota": nota, "tipo": "altro"}
    if personaggio:
        voce["personaggio"] = personaggio
    if estensione in TIPI_IMMAGINE or estensione in (".heic", ".heif"):
        voce["tipo"] = "immagine"
        # Copia leggera per gli agenti: le foto del telefono superano i limiti dei modelli.
        copia = materiali / ".ai" / f"{file.stem}.jpg"
        copia.parent.mkdir(exist_ok=True)
        if shutil.which("sips"):
            subprocess.run(["sips", "-Z", "1568", "-s", "format", "jpeg", str(file), "--out", str(copia)],
                           capture_output=True)
        if not copia.exists() and estensione not in TIPI_IMMAGINE:
            voce["tipo"] = "altro"
    elif estensione in (".txt", ".md"):
        voce["tipo"] = "testo"
        voce["testo"] = dati.decode("utf-8", errors="replace")[:30000]
    elif estensione == ".pdf":
        try:
            from pypdf import PdfReader

            voce["testo"] = "\n".join(pagina.extract_text() or "" for pagina in PdfReader(file).pages)[:30000]
            voce["tipo"] = "testo"
        except Exception as e:
            log(f"⚠️  Non riesco a leggere il PDF {file.name}: {e}")
    return voce


def immagine_per_agenti(cartella: Path, voce: dict) -> Path | None:
    copia = cartella / "materiali" / ".ai" / f"{Path(voce['file']).stem}.jpg"
    if copia.exists():
        return copia
    originale = cartella / "materiali" / voce["file"]
    if originale.suffix.lower() in TIPI_IMMAGINE and originale.exists() and originale.stat().st_size < 4_500_000:
        return originale
    return None


def contesto_cliente(impostazioni: dict | None, materiali: list[dict] | None) -> str:
    righe = []
    fisse = {k: v for k, v in (impostazioni or {}).items() if v not in ("", None)}
    if fisse:
        righe.append("IMPOSTAZIONI SCELTE DAL CLIENTE (sono decise, non chiederle):")
        righe += [f"- {k}: {v}" for k, v in fisse.items()]
    for voce in materiali or []:
        if voce.get("testo"):
            righe.append(f"\nDOCUMENTO DEL CLIENTE «{voce['file']}» {voce.get('nota', '')}:\n{voce['testo']}")
        elif voce["tipo"] == "immagine":
            righe.append(f"- Il cliente ha fornito un'immagine ({USI_MATERIALE[voce['uso']]}): {voce.get('nota', '')}")
    return "\n".join(righe)


# ---------------------------------------------------------------------------
# Esecuzione della troupe
# ---------------------------------------------------------------------------


def esegui_agente(agente: dict, bibbia: dict, nota: str = "", cartella: Path | None = None) -> None:
    log(f"🎬 {agente['nome']} al lavoro...")
    lavoro = {k: v for k, v in bibbia.items() if k not in ("ultima_modifica", "da_riportare")}  # la cronologia non serve agli agenti
    messaggio = "BIBBIA DI PRODUZIONE:\n" + json.dumps(lavoro, ensure_ascii=False, indent=2)

    immagini, didascalie = [], []
    viste = [v for v in bibbia.get("materiali", []) if v["tipo"] == "immagine" and v["uso"] in agente.get("vede", [])]
    for voce in a_giro(viste, lambda v: v.get("personaggio") or v["file"]):
        if cartella:
            percorso = immagine_per_agenti(cartella, voce)
            if percorso and len(immagini) < MAX_IMMAGINI_PER_AGENTE:
                immagini.append(percorso)
                didascalie.append(f"Immagine {len(immagini)}: {USI_MATERIALE[voce['uso']]}"
                                  + (f" {voce['personaggio']}" if voce.get("personaggio") else "") + (f" – {voce['nota']}" if voce.get("nota") else ""))
    allegate = "\n\nIMMAGINI ALLEGATE DAL CLIENTE (nell'ordine):\n" + "\n".join(didascalie) if didascalie else ""
    messaggio += allegate

    if agente["chiave"] in ("regia", "prompt", "supervisione", "continuity") and (vincoli := vincoli_video()):
        messaggio += f"\n\n{vincoli}"
    if agente["chiave"] in ("dialoghi", "script_doctor", "prompt", "supervisione", "continuity") and (lingua := lingua_film(bibbia)):
        messaggio += (f"\n\nLINGUA DEL FILM: {lingua}. Tutto il parlato (battute e voce narrante) è in {lingua} e solo in {lingua}: "
                      "nessuna parola in altre lingue, nessun sottotitolo.")
    if nota:
        messaggio += f"\n\nRICHIESTA DI MODIFICA DEL CLIENTE (ha la priorità):\n{nota}"
    sistema = f"{istruzioni.completa('regole')}\n\nIl tuo ruolo: {agente['nome']}.\n{istruzioni.completa(agente['chiave'])}"
    if regole := regole_tipo(bibbia):
        sistema += f"\n\n{regole}"
    try:
        risultato = chiedi_json(sistema, messaggio, immagini)
    except testo_locale.SenzaVista as e:
        log(f"   🙈 {e}: {agente['nome']} lavora senza le foto del cliente")
        risultato = chiedi_json(sistema, messaggio.replace(allegate, ""))
    if list(risultato) == [agente["chiave"]] and isinstance(risultato[agente["chiave"]], dict):
        risultato = risultato[agente["chiave"]]  # a volte il modello incarta la risposta: {"regia": {...}}
    for chiave in agente.get("sostituisce", []):
        if chiave in risultato:
            bibbia[chiave] = risultato.pop(chiave)
    bibbia[agente["chiave"]] = risultato
    if agente["chiave"] in ("regia", "prompt", "supervisione", "continuity"):
        allunga_per_le_battute(bibbia)
    if agente["chiave"] in ("prompt", "supervisione", "continuity"):
        togli_nomi(bibbia)


PAROLE_AL_SECONDO = 2.5


def lingua_film(bibbia: dict) -> str:
    return (bibbia.get("impostazioni", {}).get("lingua_dialoghi") or bibbia.get("brief", {}).get("lingua_dialoghi") or "").strip()


def secondi_per_battuta(battuta: str) -> int:
    """Quanto serve per dire una battuta: parole a ritmo di dialogo, più un secondo di respiro."""
    testo = battuta.split(":", 1)[1] if ":" in battuta[:40] else battuta  # «Iside: ...» → solo la frase
    parole = len(testo.split())
    return math.ceil(parole / PAROLE_AL_SECONDO) + 1 if parole else 0


def allunga_per_le_battute(bibbia: dict) -> None:
    """Il regista a volte sbaglia i conti: ogni inquadratura dura almeno quanto le sue battute,
    arrotondando alla prima durata che il modello video sa fare."""
    regia = {i["numero"]: i for i in bibbia.get("regia", {}).get("inquadrature", [])}
    battute = {n: str(i.get("battuta") or "") for n, i in regia.items()}
    info = info_modello_video()
    durate = sorted(info["durate"]) if info and info.get("durate") else []
    for chiave in ("regia", "prompt"):
        for i in bibbia.get(chiave, {}).get("inquadrature", []):
            servono = secondi_per_battuta(battute.get(i["numero"], ""))
            if chiave == "prompt":  # le durate le decide il regista: i prompt non possono accorciarle
                servono = max(servono, int(regia.get(i["numero"], {}).get("durata_secondi") or 0))
            attuale = int(i.get("durata_secondi") or 0)
            if servono <= attuale:
                continue
            nuova = next((d for d in durate if d >= servono), durate[-1] if durate else servono)
            if nuova > attuale:
                if chiave == "regia":
                    log(f"   ⏱️  Inquadratura #{i['numero']}: {attuale}s → {nuova}s, per dire tutta la battuta")
                i["durata_secondi"] = nuova


def descrizioni_brevi(bibbia: dict) -> dict[str, str]:
    """Come chiamare ogni personaggio nei prompt video: «the elf woman with silver hair» al posto di «Iside».
    Se il casting non le ha scritte (film delle prime versioni), le chiediamo una volta e le salviamo."""
    personaggi = bibbia.get("casting", {}).get("personaggi", [])
    mancanti = [p for p in personaggi if not p.get("descrizione_breve_en")]
    if mancanti:
        sistema = ("Per ogni personaggio scrivi 3-6 parole in inglese che lo distinguono dagli altri a colpo d'occhio, "
                   'senza nomi propri (es. "the elf woman with silver hair"). Rispondi SOLO con JSON: {"<nome>": "<descrizione>"}')
        schede = {p["nome"]: p.get("scheda_visiva_en", "") for p in personaggi}
        risposta = chiedi_json(sistema, json.dumps(schede, ensure_ascii=False))
        for p in mancanti:
            if isinstance(risposta, dict) and risposta.get(p["nome"]):
                p["descrizione_breve_en"] = str(risposta[p["nome"]])
    return {p["nome"]: p["descrizione_breve_en"] for p in personaggi if p.get("descrizione_breve_en")}


def togli_nomi(bibbia: dict) -> None:
    """Gli agenti scappano spesso coi nomi dei personaggi, che il modello video non conosce: li sostituiamo
    con la descrizione breve. Le battute tra virgolette restano come sono."""
    inquadrature = bibbia.get("prompt", {}).get("inquadrature", [])
    nomi = [p["nome"] for p in bibbia.get("casting", {}).get("personaggi", [])]
    testi = " ".join(f"{i.get('prompt', '')} {i.get('primo_fotogramma', '')}" for i in inquadrature)
    parole = {n: [w for w in re.split(r"[\s,()]+", n) if len(w) > 2] for n in nomi}
    trovato = lambda w, s: re.search(rf"(?<![\w'’]){re.escape(w)}(?:['’]s)?(?![\w])", s, re.I)
    if not any(trovato(w, testi) for ws in parole.values() for w in ws):
        return
    descrizioni = descrizioni_brevi(bibbia)
    for i in inquadrature:
        for campo in ("prompt", "primo_fotogramma"):
            pezzi = re.split(r"(«[^»]*»|\"[^\"]*\")", str(i.get(campo) or ""))  # le battute non si toccano
            for k in range(0, len(pezzi), 2):
                for nome, ws in parole.items():
                    if nome not in descrizioni:
                        continue
                    for w in sorted(ws, key=len, reverse=True):
                        pezzi[k] = re.sub(rf"(?<![\w'’]){re.escape(w)}(['’]s)?(?![\w])",
                                          lambda m: descrizioni[nome] + (m.group(1) or ""), pezzi[k], flags=re.I)
            nuovo = "".join(pezzi)
            if nuovo != i.get(campo):
                log(f"   🏷️  Inquadratura #{i['numero']}: tolgo i nomi dei personaggi dal {campo.replace('_', ' ')}")
                i[campo] = nuovo


# Cosa sta facendo ognuno, detto a chi guarda
MESTIERE_IN_BREVE = {
    "sceneggiatura": "Lo sceneggiatore scrive la storia", "dialoghi": "Il dialoghista scrive le battute", "script_doctor": "Lo script doctor rilegge il copione",
    "casting": "Il casting descrive i personaggi", "art_department": "Lo scenografo prepara luoghi e costumi", "regia": "Il regista sceglie le inquadrature",
    "fotografia": "La fotografia decide look e colori", "luci": "Il capo elettricista mette le luci", "prompt": "Il prompt engineer scrive i prompt",
    "supervisione": "Il supervisore rivede la regia", "continuity": "La segretaria di edizione controlla che tutto torni",
}


def chi_scrive() -> str:
    """Il modello degli agenti, per ricordare quanto ci mette."""
    chi = fornitore_attivo()
    return f"{chi}|{testo_locale.modello() if chi == 'locale' else fornitori.modello(chi)}" if chi else ""


def lavora_troupe(bibbia: dict, da: int = 0, nota: str = "", on_agente=None, cartella: Path | None = None, solo: list[str] | None = None) -> None:
    """Esegue la catena dall'agente `da` in poi, o solo gli agenti di `solo`. Con una nota, chi viene dopo si adegua alla modifica."""
    chi_lavora = [(n, a) for n, a in enumerate(AGENTI) if n >= da and (not solo or a["chiave"] in solo)]
    pezzi = [(a["nome"], f"agente|{chi_scrive()}|{a['chiave']}") for _, a in chi_lavora]
    for quale, (n, agente) in enumerate(chi_lavora, 1):
        tempi.segna(quale, pezzi)
        tempi.fa(MESTIERE_IN_BREVE[agente["chiave"]])
        if on_agente:
            on_agente(n)
        if not nota:
            esegui_agente(agente, bibbia, cartella=cartella)
        elif n == da:
            esegui_agente(agente, bibbia, nota, cartella)
        else:
            esegui_agente(agente, bibbia, f"Un collega ha appena applicato questa modifica: {nota}", cartella)


def scegli_agente(nota: str, bibbia: dict) -> tuple[int, str]:
    """Il produttore legge la richiesta di modifica e la affida al primo agente che deve rifare il lavoro."""
    ruoli = "\n".join(f"- {a['chiave']}: {a['nome']}. {istruzioni.testo(a['chiave']).splitlines()[0]}" for a in AGENTI)
    sistema = (f"{istruzioni.completa('regole')}\n\nIl tuo ruolo: Produttore.\n{istruzioni.testo('produttore_modifiche')}\n"
               f"AGENTI:\n{ruoli}\n{istruzioni.fisso('produttore_modifiche')}")
    risposta = chiedi_json(sistema, f"RICHIESTA: {nota}\n\nTITOLO: {bibbia.get('brief', {}).get('titolo', '')}")
    chiavi = [a["chiave"] for a in AGENTI]
    indice = chiavi.index(risposta.get("agente")) if risposta.get("agente") in chiavi else 0
    return indice, str(risposta.get("motivo", ""))


def domande_produttore(idea: str, impostazioni: dict | None = None, materiali: list[dict] | None = None) -> list[str]:
    sistema = f"{istruzioni.completa('regole')}\n\nIl tuo ruolo: Produttore.\n{istruzioni.completa('produttore_domande')}"
    sistema += f"\n\n{regole_tipo(impostazioni or {})}"
    return chiedi_json(sistema, f"IDEA: {idea}\n\n{contesto_cliente(impostazioni, materiali)}").get("domande", [])


def brief_produttore(idea: str, risposte: list[tuple[str, str]], impostazioni: dict | None = None,
                     materiali: list[dict] | None = None) -> dict:
    sistema = f"{istruzioni.completa('regole')}\n\nIl tuo ruolo: Produttore.\n{istruzioni.completa('produttore_brief')}"
    sistema += f"\n\n{regole_tipo(impostazioni or {})}"
    domande_e_risposte = "\n".join(f"D: {d}\nR: {r}" for d, r in risposte)
    messaggio = f"IDEA: {idea}\n\n{contesto_cliente(impostazioni, materiali)}\n\n{domande_e_risposte}"
    brief = chiedi_json(sistema, messaggio)
    # Durata e formato decisi dal cliente non si discutono.
    for chiave in ("durata_secondi", "formato"):
        if (impostazioni or {}).get(chiave):
            brief[chiave] = impostazioni[chiave]
    return brief


# ---------------------------------------------------------------------------
# Script leggibile per l'approvazione
# ---------------------------------------------------------------------------


def script_markdown(b: dict) -> str:
    br = b["brief"]
    righe = [f"# {br.get('titolo', 'Senza titolo')}", "", f"_{br.get('logline', '')}_", "",
             f"**Durata:** {br.get('durata_secondi')}s · **Formato:** {br.get('formato')} · **Tono:** {br.get('tono')}", ""]

    schede = {p["nome"]: p for p in b["casting"]["personaggi"]}
    costumi = {}
    for c in b["art_department"].get("costumi", []):
        costumi.setdefault(c["personaggio"], []).append(f"{c['costume_en']} _(scene: {c.get('scene', 'tutte')})_")
    righe += ["## Personaggi"]
    for p in b["sceneggiatura"]["personaggi"]:
        scheda = schede.get(p["nome"], {})
        righe.append(f"- **{p['nome']}**, {p.get('ruolo', '')}: {p.get('carattere', '')}")
        righe.append(f"  - Aspetto: {scheda.get('scheda_visiva_en', '')}")
        righe.append(f"  - Recitazione: {scheda.get('recitazione', '')}")
        for costume in costumi.get(p["nome"], []):
            righe.append(f"  - Costume: {costume}")

    ambienti = {a["scena"]: a["ambiente_en"] for a in b["art_department"].get("ambienti", [])}
    righe += ["", "## Scene"]
    for s in b["sceneggiatura"]["scene"]:
        righe.append(f"**{s['numero']}. {s['luogo']} — {s['momento']}**  \n{s['cosa_succede']}  \n_Ambiente: {ambienti.get(s['numero'], '')}_")

    battute = b["dialoghi"].get("battute", [])
    if battute:
        righe += ["", "## Dialoghi"]
        righe += [f"- (scena {d['scena']}) **{d['personaggio']}** _{d.get('tono', '')}_: \"{d['battuta']}\"" for d in battute]

    f = b["fotografia"]
    righe += ["", "## Look", f"- **Stile:** {f.get('stile_generale')}", f"- **Palette:** {f.get('palette')}",
              f"- **Look:** {f.get('pellicola_o_look')}", f"- **Grading:** {f.get('color_grading')}",
              f"- **Luci:** {b['luci'].get('schema_generale')}"]

    luci = {i["numero"]: i["luce"] for i in b["luci"]["inquadrature"]}
    prompt = {i["numero"]: i["prompt"] for i in b["prompt"]["inquadrature"]}
    righe += ["", "## Inquadrature"]
    for i in b["regia"]["inquadrature"]:
        n = i["numero"]
        righe.append(f"### #{n} · scena {i['scena']} · {i['durata_secondi']}s")
        righe.append(f"{i['piano']}, {i['movimento_camera']}: {i['azione']}")
        if i.get("recitazione"):
            righe.append(f"_Recitazione: {i['recitazione']}_")
        if i.get("battuta"):
            righe.append(f"> {i['battuta']}")
        righe.append(f"- **Luce:** {luci.get(n, '')}")
        righe.append(f"- **Prompt video:** `{prompt.get(n, '')}`")
        righe.append("")

    for chiave, titolo in (("script_doctor", "Note dello script doctor"), ("continuity", "Note di continuity")):
        note = b.get(chiave, {}).get("note", [])
        if note:
            righe += [f"## {titolo}"] + [f"- {n}" for n in note] + [""]
    return "\n".join(righe)


# ---------------------------------------------------------------------------
# Motore video (Higgsfield oggi, un altro domani: vedi motori.py)
# ---------------------------------------------------------------------------


def motore():
    return MOTORI.get(MOTORE_VIDEO) or MOTORI["higgsfield"]


def motore_immagini():
    return MOTORI.get(MOTORE_IMMAGINI) or motore()


def video_collegato() -> bool:
    return motore().configurato()


def info_modello_video() -> dict | None:
    return motore().modello(MODELLO_VIDEO) if MODELLO_VIDEO else None


def vincoli_video() -> str:
    """Cosa sa fare il modello video scelto: regista e prompt engineer devono restarci dentro."""
    info = info_modello_video()
    if not info:
        return ""
    durate = info["durate"]
    if not durate:
        testo_durate = ""
    elif durate == list(range(durate[0], durate[-1] + 1)) and len(durate) > 2:
        testo_durate = f"Ogni inquadratura deve durare tra {durate[0]} e {durate[-1]} secondi (numeri interi)."
    else:
        elenco = ", ".join(map(str, durate[:-1])) + f" o {durate[-1]}" if len(durate) > 1 else str(durate[0])
        testo_durate = f"Ogni inquadratura può durare solo {elenco} secondi."
    formati = f" Formati supportati: {', '.join(info['formati'])}." if info["formati"] else ""
    return f"MODELLO VIDEO SCELTO: {info['nome']}. {testo_durate}{formati}"


def configurazione() -> dict:
    return {
        "cervello": NOMI_FORNITORI.get(fornitore_attivo()),
        "fornitore": fornitore_attivo(),
        "motore_video": motore().id,
        "motore_nome": motore().nome,
        "video_collegato": video_collegato(),
        "motore_manuale": motore().manuale,
        "motore_immagini": motore_immagini().id,
        "motore_immagini_nome": motore_immagini().nome,
        "immagini_collegate": motore_immagini().configurato(),
        "motore_immagini_manuale": motore_immagini().manuale,
        "audio_a_parte": audio_a_parte(),
        "audio": {ruolo: audio.attivo(ruolo) for ruolo in audio.RUOLI},
        "audio_a_crediti": any(audio.attivo(r) and audio.scelto(r)[0].id == "higgsfield-abbonamento" for r in ("voci", "suoni")),
        "modello_video": MODELLO_VIDEO,
        "modello_immagini": MODELLO_IMMAGINI,
        "ffmpeg": bool(shutil.which("ffmpeg")),
    }


def testo_inquadratura(bibbia: dict, numero: int) -> str:
    """Tutto quello che si sa di un'inquadratura (regia e prompt), per capire chi ci compare."""
    regia = next((i for i in bibbia.get("regia", {}).get("inquadrature", []) if i["numero"] == numero), {})
    prompt = next((i for i in bibbia.get("prompt", {}).get("inquadrature", []) if i["numero"] == numero), {})
    return " ".join(str(regia.get(k, "")) for k in ("azione", "battuta", "recitazione")) + " " + prompt.get("prompt", "")


def primo_nome(nome: str) -> str:
    return re.split(r"[\s,(]", nome.strip())[0].lower()  # "Fèixū (Fei)" -> "fèixū"


def nomi_personaggi(bibbia: dict) -> list[str]:
    return [p["nome"] for p in bibbia.get("casting", {}).get("personaggi", []) or bibbia.get("sceneggiatura", {}).get("personaggi", [])]


def compare(bibbia: dict, nome: str, numero: int) -> bool:
    """Se un personaggio è in un'inquadratura: dal nome nella regia, o dalla descrizione breve che lo sostituisce nel prompt."""
    testo = testo_inquadratura(bibbia, numero).lower()
    breve = next((p.get("descrizione_breve_en") for p in bibbia.get("casting", {}).get("personaggi", []) if p["nome"] == nome), "")
    return primo_nome(nome) in testo or bool(breve) and breve.lower() in testo


def personaggi_della_foto(bibbia: dict, voce: dict) -> list[str]:
    """Di chi è una foto: quella caricata nella sua scheda lo dice, per le altre vale il nome scritto nella nota."""
    if voce["tipo"] != "immagine" or voce["uso"] != "personaggio":
        return []
    if voce.get("personaggio"):
        return [voce["personaggio"]]
    nota = (voce.get("nota") or "").lower()
    return [n for n in nomi_personaggi(bibbia) if primo_nome(n) and primo_nome(n) in nota]


def a_giro(voci: list[dict], di_chi) -> list[dict]:
    """Quando le foto sono più dei posti: prima una a testa, poi la seconda di ciascuno."""
    viste: dict = {}
    turni = []
    for voce in voci:
        chi = di_chi(voce)
        viste[chi] = viste.get(chi, 0) + 1
        turni.append(viste[chi])
    return [voce for _, _, voce in sorted(zip(turni, range(len(voci)), voci), key=lambda t: t[:2])]


def foto_di_scena(bibbia: dict, cartella: Path, numero: int, massimo: int = 4, tieni_un_posto: bool = False) -> list[tuple[Path, str]]:
    """Le foto caricate dal cliente da passare al motore, ognuna con chi mostra: il prodotto sempre, i personaggi solo se
    compaiono nell'inquadratura. Quelle della stessa persona stanno vicine. `tieni_un_posto`: ne lascia uno per lo stile,
    se c'è una foto in più dello stesso personaggio a cui rinunciare."""
    brevi = {p["nome"]: p.get("descrizione_breve_en") for p in bibbia.get("casting", {}).get("personaggi", [])}
    foto = []
    for voce in bibbia.get("materiali", []):
        if voce["tipo"] != "immagine" or voce["uso"] not in ("personaggio", "prodotto"):
            continue
        chi = "il prodotto"
        if voce["uso"] == "personaggio":
            chi = next((n for n in personaggi_della_foto(bibbia, voce) if compare(bibbia, n, numero)), None)
        if chi and (file := immagine_per_agenti(cartella, voce)):
            foto.append({"file": file, "chi": chi})
    foto = a_giro(foto, lambda f: f["chi"])[:massimo]
    persone = list(dict.fromkeys(f["chi"] for f in foto))
    if tieni_un_posto and len(foto) == massimo > len(persone):
        foto.pop()
    foto.sort(key=lambda f: persone.index(f["chi"]))
    return [(f["file"], "the product" if f["chi"] == "il prodotto" else brevi.get(f["chi"]) or f"character {persone.index(f['chi']) + 1}") for f in foto]


def riferimenti_visivi(bibbia: dict, cartella: Path, numero: int) -> list[Path]:
    return [file for file, _ in foto_di_scena(bibbia, cartella, numero)]


def legenda(foto: list[tuple[Path, str]]) -> str:
    """Quale foto mostra chi: con più foto della stessa persona il modello non deve disegnarne due."""
    righe = [f"Reference image {n}: {chi}." for n, (_, chi) in enumerate(foto, 1)]
    ripetuti = {chi for _, chi in foto if [c for _, c in foto].count(chi) > 1}
    return " ".join(righe) + "".join(f" All the images of {chi} show the SAME one subject from different angles: draw it only once." for chi in sorted(ripetuti))


def prompt_tavola(inquadratura: dict, formato: str, con_stile: bool = False, foto: str = "") -> str:
    """La tavola è il primo fotogramma della clip (il video parte da lì): non il momento clou, l'inizio."""
    regole = (f"A single cinematic film still, {formato} frame: no collage, no split panels, no character sheet, no text, "
              "no subtitles, no lettering, no names painted on objects, no signs. Reference images, if any, are only for the characters' faces, bodies and costumes: "
              "never copy their composition, pose or background.")
    if foto:
        regole += f" {foto}"
    if con_stile:
        regole += (" Exception: the LAST reference image is a frame from this same film. Match exactly its rendering style, "
                   "level of realism, color palette, textures and lighting quality, so the two frames look shot by the same camera; "
                   "do not copy its content or composition.")
    if inquadratura.get("primo_fotogramma"):
        return f"{regole}\n\nFRAME: {inquadratura['primo_fotogramma']}"
    return (f"{regole} Show the very FIRST frame of the shot described below, before any action happens: "
            f"characters in their starting position and state.\n\nSHOT: {inquadratura['prompt']}")


def scelte(bibbia: dict, numeri: list[int] | None) -> list[dict]:
    """Tutte le inquadrature, oppure solo quelle indicate (per rifarne una sola)."""
    return [i for i in bibbia["prompt"]["inquadrature"] if not numeri or i["numero"] in numeri]


def tavola_di_stile(bibbia: dict, cartella: Path, numero: int, foto: int) -> Path | None:
    """Una tavola già fatta (e aggiornata) fissa il look delle altre: un film, non quattro. Si prende la più vicina,
    che di solito è della stessa scena: stessi personaggi e stessa luce aiutano il modello a copiarne lo stile."""
    info = motore_immagini().modello(MODELLO_IMMAGINI) if MODELLO_IMMAGINI else None
    if not info or not info.get("riferimenti") or (info.get("max_riferimenti") is not None and foto + 1 > info["max_riferimenti"]):
        return None
    vecchie = superati(bibbia, cartella)
    fatte = [i["numero"] for i in bibbia["prompt"]["inquadrature"] if i["numero"] != numero
             and (cartella / f"storyboard_{i['numero']:02d}.jpg").exists() and f"storyboard_{i['numero']:02d}.jpg" not in vecchie]
    vicina = min(fatte, key=lambda n: (abs(n - numero), n > numero), default=None)
    return cartella / f"storyboard_{vicina:02d}.jpg" if vicina else None


def genera_storyboard(bibbia: dict, cartella: Path, numeri: list[int] | None = None) -> int:
    """Un'immagine per inquadratura: costa molto meno di un video e mostra subito se il look funziona.
    Restituisce quante tavole sono arrivate davvero."""
    if not motore_immagini().configurato() or not MODELLO_IMMAGINI:
        log(f"ℹ️  Per lo storyboard collega {motore_immagini().nome} e scegli il modello per le immagini.")
        return 0
    formato = bibbia["brief"].get("formato", "16:9")
    fatte = 0
    controllo_attivo = bool(shutil.which("ffmpeg"))
    file_controllo = cartella / "controllo_tavole.json"
    rifatte = {i["numero"] for i in scelte(bibbia, numeri)}
    rapporto = [r for r in (json.loads(file_controllo.read_text()) if file_controllo.exists() else []) if r["inquadratura"] not in rifatte]
    da_fare = scelte(bibbia, numeri)
    pezzi = [(f"Tavola {i['numero']}", f"tavola|{motore_immagini().id}|{MODELLO_IMMAGINI}|{os.getenv('TROUPE_LOCALE_RISOLUZIONE') or ''}") for i in da_fare]
    for quale, i in enumerate(da_fare, 1):
        tempi.segna(quale, pezzi)
        file = cartella / f"storyboard_{i['numero']:02d}.jpg"
        info = motore_immagini().modello(MODELLO_IMMAGINI) or {}
        posti = info.get("max_riferimenti")
        ritratti = foto_di_scena(bibbia, cartella, i["numero"], 6 if posti is None else min(6, posti), tieni_un_posto=True)
        foto, chi_sono = [f for f, _ in ritratti], legenda(ritratti)
        if foto:
            log(f"   🧑 Foto di riferimento per questa inquadratura: {len(foto)}")
        stile = tavola_di_stile(bibbia, cartella, i["numero"], len(foto))
        if stile:
            log(f"   🎨 Stile preso dalla tavola {stile.name}")
            foto = [*foto, stile]
        for tentativo in range(1 + RITENTATIVI_TAVOLE):
            fermate.controlla()
            tempi.fa(f"Rifaccio la tavola {i['numero']}, tentativo {tentativo + 1} di {1 + RITENTATIVI_TAVOLE}" if tentativo else f"Disegno la tavola {i['numero']}")
            log(f"🖼️  Storyboard #{i['numero']}" + (f" (tentativo {tentativo + 1})" if tentativo else "") + "...")
            if not motore_immagini().genera_immagine(MODELLO_IMMAGINI, prompt_tavola(i, formato, bool(stile), chi_sono), formato, file, log, foto):
                log(f"   ❌ Tavola #{i['numero']} non arrivata")
                tempi.fallito()
                break
            log(f"   ✅ {file.name}")
            fatte += tentativo == 0
            if not controllo_attivo:
                break
            log("   🔍 Controllo della tavola...")
            tempi.fa(f"Controllo la tavola {i['numero']}")
            try:
                esito = controllo_tavola(file, i, bibbia)
            except testo_locale.SenzaVista as e:
                log(f"   🙈 {e}: la tavola controllala tu")
                break
            rapporto.append({"inquadratura": i["numero"], "tentativo": tentativo + 1, **esito})
            file_controllo.write_text(json.dumps(rapporto, ensure_ascii=False, indent=2))
            if esito.get("ok"):
                log("   👍 La tavola è quella che chiede la regia")
                break
            log("   👎 " + "; ".join(esito.get("problemi", [])))
            if corretto := str(esito.get("primo_fotogramma_corretto") or ""):
                # il primo fotogramma corretto resta nella bibbia: «Rifai la tavola» parte da quello
                i["primo_fotogramma"] = corretto
                salva(bibbia, cartella)
                if tentativo == RITENTATIVI_TAVOLE:
                    log("   ✏️  Ho corretto il primo fotogramma: rifai la tavola per vederlo, prima di girare la clip")
    log(f"📁 Storyboard: {fatte} tavole fatte")
    return fatte


def controllo_tavola(tavola: Path, inquadratura: dict, bibbia: dict) -> dict:
    """Guarda la tavola prima di girare: se non è l'inizio che il regista ha chiesto, la clip lo erediterà.
    Restituisce l'esito e, se serve, un primo fotogramma riscritto per rifarla."""
    regia = next((r for r in bibbia.get("regia", {}).get("inquadrature", []) if r["numero"] == inquadratura["numero"]), {})
    richiesta = {k: regia.get(k) for k in ("funzione", "piano", "inizio", "movimento_camera", "riferimento_di_scala") if regia.get(k)}
    sistema = "\n".join(t for t in (istruzioni.testo("controllo_tavole"), regole_tipo(bibbia), istruzioni.fisso("controllo_tavole")) if t)
    messaggio = (f"RICHIESTA DEL REGISTA:\n{json.dumps(richiesta, ensure_ascii=False, indent=2)}\n\n"
                 f"PROMPT DELLA TAVOLA:\n{inquadratura.get('primo_fotogramma') or inquadratura.get('prompt', '')}")
    with tempfile.TemporaryDirectory() as tmp:
        piccola = Path(tmp) / "tavola.jpg"  # le tavole pesano diversi MB: agli agenti basta una copia ridotta
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(tavola), "-vf", "scale=-2:1024", str(piccola)], check=True)
        return chiedi_json(sistema, messaggio, [piccola])


def stima_budget(bibbia: dict, numeri: list[int] | None = None) -> dict:
    inquadrature = scelte(bibbia, numeri) if "prompt" in bibbia else []
    secondi = sum(i["durata_secondi"] for i in inquadrature)
    crediti = secondi * CREDITI_PER_SECONDO if CREDITI_PER_SECONDO else None
    return {"clip": len(inquadrature), "secondi": secondi, "crediti": crediti,
            "crediti_max": crediti * (1 + RITENTATIVI) if crediti else None, "ritentativi": RITENTATIVI,
            "crediti_per_secondo": CREDITI_PER_SECONDO or None}


def stima_esatta(bibbia: dict, numeri: list[int] | None = None) -> dict:
    """Come stima_budget, ma chiede al motore il costo di ogni clip (l'abbonamento Higgsfield lo sa dire)."""
    base = stima_budget(bibbia, numeri)
    formato = bibbia["brief"].get("formato", "16:9")
    regia = {r["numero"]: r for r in bibbia.get("regia", {}).get("inquadrature", [])}
    labiale = lambda i: MODELLO_LABIALE if audio_a_parte() and MODELLO_LABIALE and battuta_di(regia.get(i["numero"], {})) else MODELLO_VIDEO
    costi = [motore().stima_crediti(labiale(i), formato, int(i["durata_secondi"])) for i in scelte(bibbia, numeri)] if MODELLO_VIDEO else []
    if costi and all(c is not None for c in costi):
        crediti = round(sum(costi), 2)
        base.update(crediti=crediti, crediti_max=round(crediti * (1 + RITENTATIVI), 2), esatta=True)
    else:
        base["esatta"] = False
    base["saldo"] = motore().stato().get("saldo")
    return base


def budget_ok(bibbia: dict) -> bool:
    b = stima_budget(bibbia)
    print(f"\n💰 Budget: {b['clip']} clip, {b['secondi']} secondi di video.")
    if b["crediti"]:
        print(f"   Stima: ~{b['crediti']:.0f} crediti, fino a ~{b['crediti_max']:.0f} se il controllo qualità rigenera tutto.")
    else:
        print("   (Imposta TROUPE_CREDITI_PER_SECONDO nel .env per avere una stima dei crediti.)")
    return input("Procedo con la generazione? [s/n] > ").strip().lower() == "s"


def estrai_fotogrammi(clip: Path, cartella: Path) -> list[Path]:
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(clip), "-vf", "fps=1/2,scale=768:-2",
                    "-frames:v", "4", str(cartella / "f_%d.jpg")], check=True)
    return sorted(cartella.glob("f_*.jpg"))


LIMITE_PROMPT = 1500  # Kling taglia oltre i 2500 caratteri: teniamo margine


# ---------------------------------------------------------------------------
# Audio a parte: voci e suoni generati da soli, mixati al montaggio
# ---------------------------------------------------------------------------


def audio_a_parte() -> bool:
    return AUDIO_A_PARTE and (audio.attivo("voci") or audio.attivo("suoni"))


def suono_a_parte(bibbia: dict, cartella: Path, n: int) -> bool:
    """Se la clip va girata muta. Senza chi fa le voci, una clip parlata tiene l'audio del modello: muta perderebbe la battuta."""
    if not AUDIO_A_PARTE:
        return False
    if battuta_di(regia_di(bibbia, n)):
        return audio.attivo("voci") or registrata(cartella, n).exists()
    return audio.attivo("suoni")


def regia_di(bibbia: dict, n: int) -> dict:
    return next((i for i in bibbia.get("regia", {}).get("inquadrature", []) if i["numero"] == n), {})


def registrata(cartella: Path, n: int) -> Path:
    """La battuta recitata da una persona vera e caricata per questa inquadratura: vince sempre su quella generata."""
    return cartella / f"registrata_{n:02d}.mp3"


NARRATORE = "Voce narrante"


def battuta_di(inquadratura_regia: dict) -> tuple[str, str] | None:
    """«Iside: «Ottimo...»» → ("Iside", "Ottimo..."). Senza nome davanti è la voce narrante."""
    battuta = str(inquadratura_regia.get("battuta") or "").strip()
    if not battuta:
        return None
    chi, _, testo = battuta.partition(":") if ":" in battuta[:40] else ("", "", battuta)
    testo = testo.strip().strip("«»\"“”' ").strip()
    return (chi.strip() or NARRATORE, testo) if testo else None


def personaggi_che_parlano(bibbia: dict) -> list[str]:
    nomi = [p["nome"] for p in bibbia.get("casting", {}).get("personaggi", [])]
    chi = {b[0] for i in bibbia.get("regia", {}).get("inquadrature", []) if (b := battuta_di(i))}
    return [*nomi, *([NARRATORE] if NARRATORE in chi else [])]


def voce_di(bibbia: dict, chi: str) -> str | None:
    """La voce del personaggio: per nome intero o per il primo nome («Fèixū (Fei)» risponde anche a «Fèixū»)."""
    voci = bibbia.get("voci", {})
    return voci.get(chi) or next((v for n, v in voci.items() if primo_nome(n) == primo_nome(chi)), None)


def assegna_voci(bibbia: dict) -> None:
    """Il casting delle voci: ogni personaggio che parla ha una voce fissa per tutto il film. Le scelte del cliente restano,
    finché la voce esiste: cambiando servizio, chi aveva una voce dell'altro ne riceve una nuova."""
    parlano = personaggi_che_parlano(bibbia)
    if not parlano:
        return
    voci = audio.voci()
    valide = {v["id"] for v in voci}
    mancanti = [n for n in parlano if voce_di(bibbia, n) not in valide]
    if not voci or not mancanti:
        return
    schede = {p["nome"]: p.get("scheda_visiva_en", "") for p in bibbia.get("casting", {}).get("personaggi", [])}
    sistema = istruzioni.completa("voci")
    messaggio = (f"PERSONAGGI:\n{json.dumps({n: schede.get(n, 'narratore del film') for n in mancanti}, ensure_ascii=False)}\n\n"
                 f"VOCI DISPONIBILI:\n{json.dumps([{'id': v['id'], 'nome': v['nome']} for v in voci], ensure_ascii=False)}")
    scelte = chiedi_json(sistema, messaggio).get("voci", {})
    for nome in mancanti:
        if scelte.get(nome) in valide:
            bibbia.setdefault("voci", {})[nome] = scelte[nome]
            log(f"🎙️  Voce di {nome}: {next(v['nome'] for v in voci if v['id'] == scelte[nome])}")


def suono_di(inquadratura: dict) -> str:
    """Cosa si sente, senza voci: dal prompt engineer, oppure dalla parte «Audio:» del prompt."""
    if inquadratura.get("suono"):
        return inquadratura["suono"]
    audio = inquadratura.get("prompt", "").split("Audio:", 1)[-1] if "Audio:" in inquadratura.get("prompt", "") else ""
    frasi = [f for f in re.split(r"[.;]", audio) if f.strip() and not re.search(r"speak|voice|dialogue|music|subtitle|«", f, re.I)]
    return ", ".join(f.strip() for f in frasi) or "subtle room tone and ambient sound"


def girata_col_labiale(cartella: Path, n: int) -> bool:
    """La clip ha seguito questa voce: rifarla la scollerebbe dalla bocca."""
    clip, labiale = cartella / f"clip_{n:02d}.mp4", cartella / f"labiale_{n:02d}.wav"
    return clip.exists() and labiale.exists() and labiale.stat().st_mtime <= clip.stat().st_mtime


def genera_audio(bibbia: dict, cartella: Path, numeri: list[int] | None = None) -> int:
    """Voce (se c'è una battuta) e suoni d'ambiente per ogni inquadratura. Restituisce quante inquadrature hanno tutto."""
    if audio.attivo("voci"):
        assegna_voci(bibbia)
        salva(bibbia, cartella)
    fatti = 0
    da_fare = scelte(bibbia, numeri)
    pezzi = [(f"Audio {i['numero']}", "audio|" + "|".join(f"{getattr(chi, 'id', '')}:{quale}" for chi, quale in map(audio.scelto, ("voci", "suoni")))) for i in da_fare]
    for quale, i in enumerate(da_fare, 1):
        fermate.controlla()
        tempi.segna(quale, pezzi)
        n = i["numero"]
        tempi.fa(f"Faccio i suoni dell'inquadratura {n}")
        log(f"🔊 Audio #{n}...")
        if not suono_a_parte(bibbia, cartella, n):
            log("   ℹ️  Resta l'audio della clip")
            fatti += 1
            continue
        completa = not audio.attivo("suoni") or audio.genera_suono(suono_di(i), float(i["durata_secondi"]), cartella / f"suono_{n:02d}.mp3", log)
        if registrata(cartella, n).exists():
            log("   🎙️  La voce è quella che hai registrato tu")
        elif girata_col_labiale(cartella, n):
            log("   👄 La voce resta quella del labiale: per cambiarla si rigira la clip")
        elif battuta := battuta_di(regia_di(bibbia, n)):
            completa &= genera_battuta(bibbia, *battuta, cartella / f"voce_{n:02d}.mp3", codice_film(bibbia))
        if completa:
            log(f"   ✅ audio #{n}")
            fatti += 1
        else:
            log(f"   ❌ Audio #{n} non arrivato")
            tempi.fallito()
    return fatti


def codice_film(bibbia: dict) -> str:
    return audio.codice_lingua(lingua_film(bibbia)) or "it"


def genera_battuta(bibbia: dict, chi: str, testo: str, file: Path, lingua: str) -> bool:
    if not (voce := voce_di(bibbia, chi)):
        log(f"   ⚠️  {chi} non ha una voce: scegline una nel cast")
        return False
    fermate.controlla()
    log(f"   🎙️  {chi}: «{testo}»")
    tempi.fa(f"Registro la voce di {chi}")
    return audio.genera_voce(testo, voce, file, log, lingua)


def durata_file(file: Path) -> float:
    uscita = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(file)],
                            capture_output=True, text=True).stdout.strip()
    return float(uscita or 0)


def ha_audio(file: Path) -> bool:
    uscita = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0",
                             str(file)], capture_output=True, text=True).stdout
    return bool(uscita.strip())


def attacco_voce(durata: float, voce: float) -> float:
    """La battuta parte dopo mezzo secondo, o prima se no non ci sta."""
    return max(0.0, min(0.5, durata - voce - 0.2))


def voce_per_labiale(voce: Path, durata: float, uscita: Path) -> Path:
    """La voce già al suo posto nel tempo della clip: il modello muove la bocca proprio lì, e il mix la mette uguale."""
    ritardo = int(attacco_voce(durata, durata_file(voce)) * 1000)
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(voce), "-af", f"adelay={ritardo}:all=1,apad",
                    "-t", f"{durata:.3f}", "-ar", "48000", "-ac", "1", str(uscita)], check=True)
    return uscita


VELOCITA_MASSIMA = 1.35  # oltre, una voce accelerata si riconosce


def voce_nel_tempo(clip: Path, durata: float, lingua: str = "") -> dict | None:
    """Quale voce va su questa clip e quando: file, ritardo, velocità, e da quando a quando si parla."""
    n, cartella = int(clip.stem.split("_")[-1]), clip.parent
    mia, labiale = registrata(cartella, n), cartella / f"labiale_{n:02d}.wav"
    file = cartella / f"voce_{lingua}_{n:02d}.mp3" if lingua else mia if mia.exists() else cartella / f"voce_{n:02d}.mp3"
    # girata col labiale: la voce è quella già messa a tempo che il modello ha seguito, a meno di una registrazione arrivata dopo
    a_tempo = not lingua and girata_col_labiale(cartella, n) and not (mia.exists() and mia.stat().st_mtime > labiale.stat().st_mtime)
    if not file.exists():
        return {"file": labiale, "ritardo": 0.0, "velocita": 1.0, "parla": (0.0, durata)} if a_tempo else None
    lunga = durata_file(file)
    velocita = 1.0 if a_tempo else min(VELOCITA_MASSIMA, max(1.0, lunga / max(durata - 0.1, 0.1)))  # se non ci sta, si affretta un po'
    attacco = attacco_voce(durata, lunga / velocita)
    parla = (attacco, min(durata, attacco + lunga / velocita))
    return {"file": labiale if a_tempo else file, "ritardo": 0.0 if a_tempo else attacco, "velocita": velocita, "parla": parla}


def mixa(clip: Path, uscita: Path, lingua: str = "") -> None:
    """La clip con il suo audio finale: suoni d'ambiente sotto, voce sopra. Senza file a parte resta l'audio del modello."""
    suono = clip.with_name(f"suono_{clip.stem.split('_')[-1]}.mp3")
    durata = durata_file(clip)
    voce = voce_nel_tempo(clip, durata, lingua)
    ingressi, rami = ["-i", str(clip)], []
    if suono.exists():
        ingressi += ["-i", str(suono)]
        # i generatori danno volumi molto diversi: ambiente sempre allo stesso livello, sotto la voce
        rami.append(f"[{len(ingressi) // 2 - 1}:a]loudnorm=I=-27:TP=-3,aresample=48000[s]")
    if voce:
        ingressi += ["-i", str(voce["file"])]
        rami.append(f"[{len(ingressi) // 2 - 1}:a]atempo={voce['velocita']:.3f},loudnorm=I=-16:TP=-1.5,aresample=48000,adelay={int(voce['ritardo'] * 1000)}:all=1[v]")
    if not rami and ha_audio(clip):
        rami.append("[0:a]anull[m]")
    etichette = "".join(f"[{r[-2]}]" for r in rami)
    if rami:
        grafo = ";".join(rami) + f";{etichette}amix=inputs={len(rami)}:normalize=0,apad,atrim=0:{durata:.3f}[a]"
        mappa = ["-filter_complex", grafo, "-map", "0:v", "-map", "[a]"]
    else:  # muta e senza suoni: una traccia di silenzio, se no il montaggio non unisce le clip
        ingressi += ["-f", "lavfi", "-t", f"{durata:.3f}", "-i", "anullsrc=r=48000:cl=stereo"]
        mappa = ["-map", "0:v", "-map", "1:a"]
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", *ingressi, *mappa, "-c:v", "libx264", "-pix_fmt", "yuv420p",
                    "-r", "24", "-c:a", "aac", "-ar", "48000", "-ac", "2", "-t", f"{durata:.3f}", str(uscita)], check=True)


# --- Musica: un brano solo sotto tutto il film ---------------------------------

VOLUMI = {"bassa": -30, "media": -25, "alta": -20}  # l'ambiente sta a -27, le voci a -16
SOTTO_LE_VOCI = 0.35  # quanto resta della musica mentre qualcuno parla


def stendi_musica(film: Path, musica: Path, uscita: Path, parlato: list[tuple[float, float]], volume: str = "media") -> None:
    """La musica sotto il film: si abbassa mezzo secondo prima di una battuta, risale dopo, e sfuma alla fine."""
    durata = durata_file(film)
    rampe = "+".join(f"clip(min((t-{a - 0.4:.2f})/0.4,({b + 0.6:.2f}-t)/0.6),0,1)" for a, b in parlato)
    guadagno = f"1-{1 - SOTTO_LE_VOCI:.2f}*min(1,{rampe})" if rampe else "1"
    grafo = (f"[1:a]loudnorm=I={VOLUMI.get(volume, VOLUMI['media'])}:TP=-3,aresample=48000,volume=eval=frame:volume='{guadagno}',"
             f"afade=t=in:d=0.5,afade=t=out:st={max(durata - 2, 0):.2f}:d=2[m];"
             "[0:a][m]amix=inputs=2:normalize=0:duration=first,alimiter=limit=0.95:level=false[a]")
    subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(film), "-stream_loop", "-1", "-i", str(musica), "-filter_complex", grafo,
                    "-map", "0:v", "-map", "[a]", "-c:v", "copy", "-c:a", "aac", "-ar", "48000", "-ac", "2", "-t", f"{durata:.3f}",
                    "-movflags", "+faststart", str(uscita)], check=True)


def genera_musica(bibbia: dict, cartella: Path, richiesta: str = "") -> bool:
    """Un brano lungo quanto il film. La troupe traduce la storia, e la richiesta del cliente, in parole da compositore."""
    storia = {k: bibbia.get("brief", {}).get(k) for k in ("titolo", "logline", "tipo_video", "stile", "tono")}
    storia["scene"] = [s.get("cosa_succede") for s in bibbia.get("sceneggiatura", {}).get("scene", [])]
    sistema = istruzioni.completa("musica")
    log("🎼 Penso alla musica...")
    chi, quale = audio.scelto("musica")
    tempi.segna(1, [("Musica", f"musica|{getattr(chi, 'id', '')}|{quale}")])
    tempi.fa("Penso a che musica ci sta bene")
    prompt = str(chiedi_json(sistema, f"FILM:\n{json.dumps(storia, ensure_ascii=False)}\n\nRICHIESTA DEL CLIENTE: {richiesta.strip() or 'nessuna, decidi tu'}").get("musica") or "").strip()
    if not prompt:
        raise RuntimeError("la troupe non ha descritto nessuna musica: riprova")
    log(f"   🎵 {prompt}")
    tempi.fa("Compongo la musica")
    durata = sum(float(i.get("durata_secondi") or 0) for i in bibbia["prompt"]["inquadrature"])
    if not audio.genera_musica(prompt, durata, cartella / "musica.mp3", log):
        return False
    bibbia["musica"] = {"volume": "media", **bibbia.get("musica", {}), "richiesta": richiesta.strip(), "prompt": prompt, "caricata": ""}
    salva(bibbia, cartella)
    return True


# --- Doppiaggio: lo stesso film in un'altra lingua, rifacendo solo le voci ------


def battute_film(bibbia: dict) -> dict[int, tuple[str, str]]:
    return {i["numero"]: b for i in bibbia.get("prompt", {}).get("inquadrature", []) if (b := battuta_di(regia_di(bibbia, i["numero"])))}


def doppiaggio_vecchio(bibbia: dict, lingua: str) -> bool:
    fatte = bibbia["doppiaggi"][lingua]["battute"]
    return {str(n): testo for n, (_, testo) in battute_film(bibbia).items()} != {n: b["originale"] for n, b in fatte.items()}


def doppia(bibbia: dict, cartella: Path, lingua: str) -> int:
    """Traduce le battute, le fa dire alle stesse voci e monta film_<lingua>.mp4. Restituisce quante battute sono arrivate."""
    battute = battute_film(bibbia)
    assegna_voci(bibbia)
    prima = bibbia.get("doppiaggi", {}).get(lingua, {}).get("battute", {})
    invariata = lambda n: (b := prima.get(str(n))) and b["originale"] == battute[n][1] and b["voce"] == voce_di(bibbia, battute[n][0]) \
        and (cartella / f"voce_{lingua}_{n:02d}.mp3").exists()
    # dopo un ritocco si rifanno solo le battute cambiate; se non è cambiato niente, chi preme Rifai le vuole tutte nuove
    da_fare = [n for n in battute if not invariata(n)] or list(battute)
    nome = audio.LINGUE[lingua]
    log(f"🌍 Traduco {len(da_fare)} battute in {nome}...")
    tempi.fa(f"Traduco le battute in {nome}")
    voce, quale_voce = audio.scelto("voci")
    pezzi = [(f"Battuta {n}", f"battuta|{getattr(voce, 'id', '')}|{quale_voce}") for n in da_fare]
    durate = {i["numero"]: i.get("durata_secondi") for i in bibbia["prompt"]["inquadrature"]}
    sistema = f"Lingua del doppiaggio: {nome}.\n{istruzioni.completa('doppiaggio')}"
    elenco = [{"numero": n, "personaggio": battute[n][0], "testo": battute[n][1], "secondi": durate[n]} for n in da_fare]
    risposta = chiedi_json(sistema, json.dumps({"film": bibbia.get("brief", {}).get("logline"), "battute": elenco}, ensure_ascii=False)).get("battute", [])
    tradotte = {int(b["numero"]): str(b["testo"]).strip().strip("«»\"“” ") for b in risposta if str(b.get("testo") or "").strip() and str(b.get("numero")).isdigit()}
    fatte, buone = {str(n): prima[str(n)] for n in battute if n not in da_fare}, len(battute) - len(da_fare)
    for quale, n in enumerate(da_fare, 1):
        if fermate.richiesta():
            break
        tempi.segna(quale, pezzi)
        chi, originale = battute[n]
        if n not in tradotte:
            log(f"   ❌ La battuta #{n} non è stata tradotta")
            tempi.fallito()
        elif genera_battuta(bibbia, chi, tradotte[n], cartella / f"voce_{lingua}_{n:02d}.mp3", lingua):
            fatte[str(n)] = {"originale": originale, "testo": tradotte[n], "voce": voce_di(bibbia, chi)}
            buone += 1
        else:
            log(f"   ❌ Battuta #{n} non arrivata")
            tempi.fallito()
    bibbia.setdefault("doppiaggi", {})[lingua] = {"battute": fatte}  # le riuscite restano: ripremendo si rifanno solo le altre
    salva(bibbia, cartella)
    fermate.controlla()
    if buone == len(battute):
        monta(clip_girate(bibbia, cartella), cartella, lingua)
    return buone


def tavola_dopo(bibbia: dict, cartella: Path, inquadratura: dict) -> Path | None:
    """Se l'inquadratura dopo è nella stessa scena, la clip finisce sulla sua tavola: niente salti tra una e l'altra."""
    regia = {i["numero"]: i for i in bibbia.get("regia", {}).get("inquadrature", [])}
    numeri = [i["numero"] for i in bibbia.get("prompt", {}).get("inquadrature", [])]  # l'ordine è questo: una aggiunta dopo ha un numero più alto
    seguente = next((b for a, b in zip(numeri, numeri[1:]) if a == inquadratura["numero"]), None)
    dopo, adesso = regia.get(seguente), regia.get(inquadratura["numero"])
    if not dopo:
        return None
    file = cartella / f"storyboard_{seguente:02d}.jpg"
    if not (PARTI_DA_STORYBOARD and dopo and adesso and dopo.get("scena") == adesso.get("scena") and file.exists()):
        return None
    return None if file.name in superati(bibbia, cartella) else file


def accorcia_prompt(prompt: str, da_tavola: bool) -> str:
    """Un prompt troppo lungo viene tagliato dal modello video, e la fine (battuta, audio) si perde."""
    if len(prompt) <= LIMITE_PROMPT:
        return prompt
    log(f"   ✂️  Prompt di {len(prompt)} caratteri: lo accorcio, se no il modello ne taglia la fine")
    aspetto = ("La clip parte da un'immagine che mostra già aspetto dei personaggi, costumi e luogo: togli quelle descrizioni"
               if da_tavola else "Riassumi l'aspetto di personaggi e luogo in poche parole")
    sistema = (f"Riduci questo prompt video sotto i {LIMITE_PROMPT - 300} caratteri, in inglese. {aspetto} e tieni intere azione, "
               "recitazione, battuta tra virgolette con la lingua, audio e movimento di camera. Niente nomi propri. "
               'Rispondi SOLO con JSON: {"prompt": ""}')
    corto = str(chiedi_json(sistema, prompt).get("prompt") or "")
    return corto if 0 < len(corto) <= LIMITE_PROMPT else prompt[:LIMITE_PROMPT]


def controllo_qualita(clip: Path, inquadratura: dict, bibbia: dict) -> dict:
    """Guarda alcuni fotogrammi della clip e dice se è da rifare, proponendo un prompt corretto."""
    sistema = istruzioni.completa("controllo_clip")
    messaggio = (f"PROMPT USATO:\n{inquadratura['prompt']}\n\nSCHEDE PERSONAGGI:\n"
                 + json.dumps(bibbia["casting"]["personaggi"], ensure_ascii=False, indent=2))
    with tempfile.TemporaryDirectory() as tmp:
        fotogrammi = estrai_fotogrammi(clip, Path(tmp))
        if not fotogrammi:
            return {"ok": True, "problemi": ["nessun fotogramma estratto, controllo saltato"]}
        return chiedi_json(sistema, messaggio, fotogrammi)


def prepara_labiale(bibbia: dict, cartella: Path, inquadratura: dict) -> Path | None:
    """Per girare col labiale serve la voce prima della clip: la registriamo e la mettiamo a tempo."""
    n = inquadratura["numero"]
    voce = registrata(cartella, n)
    if voce.exists():
        log("   🎙️  Uso la voce che hai registrato tu, per il labiale")
    else:
        assegna_voci(bibbia)
        voce = cartella / f"voce_{n:02d}.mp3"
        if not genera_battuta(bibbia, *battuta_di(regia_di(bibbia, n)), voce, codice_film(bibbia)):
            log("   ⚠️  Voce non arrivata: giro senza labiale")
            return None
    return voce_per_labiale(voce, float(inquadratura["durata_secondi"]), cartella / f"labiale_{n:02d}.wav")


def genera_video(bibbia: dict, cartella: Path, numeri: list[int] | None = None) -> int:
    """Gira le clip; restituisce quante sono arrivate davvero."""
    inquadrature = scelte(bibbia, numeri)
    girate, riuscite = 0, []
    formato = bibbia["brief"].get("formato", "16:9")

    qc_attivo = bool(shutil.which("ffmpeg"))
    if not qc_attivo:
        log("ℹ️  Senza ffmpeg salto il controllo qualità (brew install ffmpeg).")

    file_qc = cartella / "controllo_qualita.json"
    rifatte = {i["numero"] for i in inquadrature}
    precedente = json.loads(file_qc.read_text()) if file_qc.exists() else []
    rapporto = [r for r in precedente if r["inquadratura"] not in rifatte]
    pezzi = [(f"Clip {i['numero']}", f"clip|{motore().id}|{MODELLO_VIDEO}|{QUALITA_VIDEO}|{os.getenv('TROUPE_LOCALE_RISOLUZIONE') or ''}|{i['durata_secondi']}s") for i in inquadrature]
    for quale, i in enumerate(inquadrature, 1):
        fermate.controlla()
        tempi.segna(quale, pezzi)
        file = cartella / f"clip_{i['numero']:02d}.mp4"
        tavola = cartella / f"storyboard_{i['numero']:02d}.jpg"
        prompt = accorcia_prompt(i["prompt"], PARTI_DA_STORYBOARD and tavola.exists())
        modello, voce = MODELLO_VIDEO, None
        muto = suono_a_parte(bibbia, cartella, i["numero"])
        if muto and motore().audio and MODELLO_LABIALE and battuta_di(regia_di(bibbia, i["numero"])):
            voce = prepara_labiale(bibbia, cartella, i)
            if voce:
                modello = MODELLO_LABIALE
        for tentativo in range(1 + RITENTATIVI):
            fermate.controlla()
            tempi.fa(f"Rigiro la clip {i['numero']}, tentativo {tentativo + 1} di {1 + RITENTATIVI}" if tentativo else f"Giro la clip {i['numero']}")
            log(f"🎥 Inquadratura #{i['numero']}" + (f" (tentativo {tentativo + 1})" if tentativo else "") + "...")
            partenza = tavola if PARTI_DA_STORYBOARD and tavola.exists() else None
            if not motore().genera_video(modello, prompt, formato, int(i["durata_secondi"]), file, partenza, log,
                                         riferimenti_visivi(bibbia, cartella, i["numero"]), tavola_dopo(bibbia, cartella, i),
                                         muto=muto, qualita=QUALITA_VIDEO, voce=voce):
                log(f"   ❌ Clip #{i['numero']} non arrivata")
                tempi.fallito()
                break
            log(f"   ✅ {file.name}")
            if not muto:  # parla la clip: voci e suoni fatti per quella di prima non servono più
                for vecchio in ("suono", "voce"):
                    (cartella / f"{vecchio}_{i['numero']:02d}.mp3").unlink(missing_ok=True)
            girate += tentativo == 0
            riuscite.append(i["numero"])
            if not qc_attivo:
                break
            log("   🔍 Controllo qualità...")
            tempi.fa(f"Controllo la clip {i['numero']}")
            try:
                esito = controllo_qualita(file, {**i, "prompt": prompt}, bibbia)
            except testo_locale.SenzaVista as e:
                log(f"   🙈 {e}: la clip controllala tu")
                break
            rapporto.append({"inquadratura": i["numero"], "tentativo": tentativo + 1, "prompt": prompt, **esito})
            file_qc.write_text(json.dumps(rapporto, ensure_ascii=False, indent=2))
            if esito.get("ok"):
                log("   👍 Approvata")
                break
            log("   👎 " + "; ".join(esito.get("problemi", [])))
            prompt = esito.get("prompt_corretto") or prompt

    if rapporto:
        file_qc.write_text(json.dumps(rapporto, ensure_ascii=False, indent=2))
    if audio_a_parte() and riuscite:
        genera_audio(bibbia, cartella, sorted(set(riuscite)))
    # Si rimonta sempre tutto il film, anche quando si è rifatta una sola inquadratura.
    rimonta(bibbia, cartella)
    return girate


def stampa_prompt(bibbia: dict) -> None:
    formato = bibbia["brief"].get("formato", "16:9")
    print(f"\n🧪 Modalità prova: nessuna chiamata a {motore().nome}, nessun credito consumato.")
    for i in bibbia["prompt"]["inquadrature"]:
        print(f"\n#{i['numero']} ({i['durata_secondi']}s, {formato})\n{i['prompt']}")


def clip_girate(bibbia: dict, cartella: Path) -> list[Path]:
    tutte = [cartella / f"clip_{i['numero']:02d}.mp4" for i in bibbia["prompt"]["inquadrature"]]
    return [c for c in tutte if c.exists()]


def rimonta(bibbia: dict, cartella: Path) -> None:
    """Il film e le sue versioni doppiate, con le voci, i suoni e la musica che ci sono adesso. Non genera niente."""
    clip = clip_girate(bibbia, cartella)
    monta(clip, cartella)
    for lingua in bibbia.get("doppiaggi", {}):
        if (cartella / f"film_{lingua}.mp4").exists():
            monta(clip, cartella, lingua)


def monta(clip: list[Path], cartella: Path, lingua: str = "") -> None:
    if len(clip) < 2:
        return
    tempi.chiudi()
    tempi.fa("Monto il film")
    if not shutil.which("ffmpeg"):
        log("ℹ️  Installa ffmpeg (brew install ffmpeg) per unire le clip in automatico.")
        return
    finale, musica = cartella / (f"film_{lingua}.mp4" if lingua else "film.mp4"), cartella / "musica.mp3"
    file = cartella / "bibbia.json"
    bibbia = json.loads(file.read_text()) if file.exists() else {}
    with tempfile.TemporaryDirectory(dir=cartella, prefix=".montaggio-") as tmp:
        # Ogni clip col suo audio finale e tutte con gli stessi codec: poi si uniscono.
        pezzi, parlato, inizio = [], [], 0.0
        for c in clip:
            pezzo = Path(tmp) / c.name
            mixa(c, pezzo, lingua)
            pezzi.append(pezzo)
            durata, voce = durata_file(c), None
            if musica.exists():
                if voce := voce_nel_tempo(c, durata, lingua):
                    parlato.append((inizio + voce["parla"][0], inizio + voce["parla"][1]))
                elif battuta_di(regia_di(bibbia, int(c.stem.split("_")[-1]))):  # parla la clip, non si sa quando
                    parlato.append((inizio, inizio + durata))
            inizio += durata
        lista, unito = Path(tmp) / "clip.txt", Path(tmp) / "unito.mp4"
        lista.write_text("".join(f"file '{p.name}'\n" for p in pezzi))
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", str(lista),
                        "-c", "copy", "-movflags", "+faststart", str(unito)], check=True)
        if musica.exists():
            sotto = Path(tmp) / "con_musica.mp4"
            stendi_musica(unito, musica, sotto, parlato, bibbia.get("musica", {}).get("volume", "media"))
            unito = sotto
        unito.replace(finale)
    log(f"🎞️  Film montato: {finale}")


# ---------------------------------------------------------------------------
# Flusso principale
# ---------------------------------------------------------------------------


def salva_versione(bibbia: dict, cartella: Path) -> str:
    """Copia della bibbia prima di una modifica, in <film>/versioni: serve per annullarla."""
    versioni = cartella / "versioni"
    versioni.mkdir(exist_ok=True)
    nome = time.strftime("%Y%m%d-%H%M%S") + ".json"
    (versioni / nome).write_text(json.dumps({k: v for k, v in bibbia.items() if k != "ultima_modifica"}, ensure_ascii=False, indent=2))
    return nome


def confronta(prima: dict, dopo: dict) -> dict:
    """Cosa ha cambiato una modifica: quali parti del lavoro, quali scene e quali battute del copione."""
    cambiati = [a["nome"] for a in AGENTI if prima.get(a["chiave"]) != dopo.get(a["chiave"])]
    vecchie_scene = {s["numero"]: s for s in prima.get("sceneggiatura", {}).get("scene", [])}
    scene = [s["numero"] for s in dopo.get("sceneggiatura", {}).get("scene", []) if vecchie_scene.get(s["numero"]) != s]
    vecchie_battute = [(b.get("personaggio"), b.get("battuta")) for b in prima.get("dialoghi", {}).get("battute", [])]
    battute = [n for n, b in enumerate(dopo.get("dialoghi", {}).get("battute", [])) if (b.get("personaggio"), b.get("battuta")) not in vecchie_battute]
    tolte = len(vecchie_battute) - len(dopo.get("dialoghi", {}).get("battute", []))  # una battuta riscritta non è tolta
    return {"cambiati": cambiati, "scene": scene, "battute": battute, "battute_tolte": max(tolte, 0),
            "copione_cambiato": bool(scene or battute or tolte > 0)}


def primo_mancante(bibbia: dict) -> int | None:
    """Indice del primo agente che non ha ancora lavorato: None se il film è completo."""
    return next((n for n, a in enumerate(AGENTI) if a["chiave"] not in bibbia and not a.get("facoltativo")), None)


def segna_aggiornati(bibbia: dict, cartella: Path) -> None:
    """Ricorda quando è cambiato il prompt di ogni inquadratura: tavole e clip fatte prima sono superate.
    La tavola dipende solo dal primo fotogramma; la clip da tutto (e dalla tavola da cui parte)."""
    file = cartella / "bibbia.json"
    vecchie = {i["numero"]: i for i in json.loads(file.read_text()).get("prompt", {}).get("inquadrature", [])} if file.exists() else {}
    impronta = lambda i: (i.get("prompt"), i.get("primo_fotogramma"), i.get("durata_secondi"))
    for i in bibbia.get("prompt", {}).get("inquadrature", []):
        if not (prima := vecchie.get(i["numero"])):
            continue
        # gli agenti riscrivono le inquadrature e non sanno di questi campi: si portano avanti
        for campo in ("aggiornato", "aggiornato_tavola"):
            if campo in prima and campo not in i:
                i[campo] = prima[campo]
        if impronta(prima) != impronta(i):
            i["aggiornato"] = time.time()
            if prima.get("primo_fotogramma") != i.get("primo_fotogramma"):
                i["aggiornato_tavola"] = i["aggiornato"]
            elif "aggiornato_tavola" not in i:
                i["aggiornato_tavola"] = prima.get("aggiornato", 0)


def superati(bibbia: dict, cartella: Path) -> list[str]:
    """Tavole e clip più vecchie dell'ultimo cambio del loro prompt."""
    vecchi = []
    for i in bibbia.get("prompt", {}).get("inquadrature", []):
        cambi = {f"storyboard_{i['numero']:02d}.jpg": i.get("aggiornato_tavola", i.get("aggiornato")),
                 f"clip_{i['numero']:02d}.mp4": i.get("aggiornato")}
        for nome, quando in cambi.items():
            f = cartella / nome
            if quando and f.exists() and f.stat().st_mtime < quando:
                vecchi.append(nome)
    return vecchi


def salva(bibbia: dict, cartella: Path) -> None:
    cartella.mkdir(parents=True, exist_ok=True)
    segna_aggiornati(bibbia, cartella)
    (cartella / "bibbia.json").write_text(json.dumps(bibbia, ensure_ascii=False, indent=2))
    if primo_mancante(bibbia) is None:
        (cartella / "script.md").write_text(script_markdown(bibbia))


def nome_cartella(titolo: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", titolo.lower()).strip("-") or "progetto"


def ciclo_approvazione(bibbia: dict, cartella: Path) -> bool:
    while True:
        print("\n" + "=" * 70 + "\n" + script_markdown(bibbia) + "\n" + "=" * 70)
        print(f"\n📄 Script salvato in {cartella / 'script.md'}")
        print("\n[a] approva e genera   [m] chiedi una modifica   [s] storyboard (immagini di prova)"
              "   [q] esci (il progetto resta salvato)")
        scelta = input("> ").strip().lower()

        if scelta == "a":
            return True
        if scelta == "q":
            return False
        if scelta == "s":
            genera_storyboard(bibbia, cartella)
            if sys.platform == "darwin":
                subprocess.run(["open", str(cartella)])
            input("\nGuarda le immagini, poi premi Invio per tornare allo script...")
        if scelta == "m":
            for n, agente in enumerate(AGENTI, 1):
                print(f"  {n}. {agente['nome']}")
            try:
                da = int(input("A chi la chiedi? (numero) > ")) - 1
                assert 0 <= da < len(AGENTI)
            except (ValueError, AssertionError):
                print("Numero non valido.")
                continue
            lavora_troupe(bibbia, da, input("Cosa vuoi cambiare? > "))
            salva(bibbia, cartella)


def main() -> None:
    parser = argparse.ArgumentParser(description="Troupe di agenti AI per video Higgsfield")
    parser.add_argument("--riprendi", type=Path, help="cartella di un progetto già salvato")
    parser.add_argument("--prova", action="store_true", help="non chiama Higgsfield, stampa solo i prompt")
    args = parser.parse_args()

    prova = args.prova or not video_collegato() or not MODELLO_VIDEO
    if prova and not args.prova:
        print(f"ℹ️  {motore().nome} non configurato (chiave o modello video mancante): uso la modalità prova.")

    if args.riprendi:
        cartella = args.riprendi
        bibbia = json.loads((cartella / "bibbia.json").read_text())
    else:
        idea = input("💡 Raccontami la tua idea per il video:\n> ")
        print("\n🎩 Il produttore studia l'idea...")
        risposte = [(d, input(f"\n🎩 Produttore: {d}\n> ")) for d in domande_produttore(idea)]
        bibbia = {"idea": idea, "brief": brief_produttore(idea, risposte)}
        cartella = Path("output") / nome_cartella(bibbia["brief"].get("titolo", "progetto"))
        print("\n👥 La troupe si mette al lavoro:")
        lavora_troupe(bibbia)
        salva(bibbia, cartella)

    if not ciclo_approvazione(bibbia, cartella):
        return
    if prova:
        stampa_prompt(bibbia)
    elif budget_ok(bibbia):
        genera_video(bibbia, cartella)
    else:
        print("Generazione annullata: il progetto resta salvato, puoi riprenderlo con --riprendi.")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        print("\nCiak, si chiude. 👋")
    except RuntimeError as e:
        sys.exit(f"⚠️  {e}")
