import type { ReactNode } from "react";
import type { Language } from "../settings";

/** The scenes a version's news can show (`WhatsNew.tsx`) */
export type Scene =
  | "macroTogether"
  | "ledsAtRest"
  | "displayOnScreen"
  | "knobTimes"
  | "pagesNoGaps"
  | "macroSelect"
  | "padPreview"
  | "ownSounds"
  | "instantReplay"
  | "padRecording"
  | "pcActions"
  | "wrapped"
  | "games";

export interface Highlight {
  scene: Scene;
  title: string;
  text: ReactNode;
}

/** What is new in a version, as the window tells it once the app updated itself */
interface Changelog {
  highlights: Highlight[];
  fixes: ReactNode[];
  /** The words drawn in its scenes, for a version with highlights */
  words?: SceneWords;
}

/** The news of one version or more, the newest first, as the dialog shows them */
export interface News {
  highlights: (Highlight & { words: SceneWords })[];
  fixes: ReactNode[];
}

export interface SceneWords {
  track: string;
  loop: string;
  stopsOthers: string;
  mutesOthers: string;
  overEachOther: string;
  putBack: string;
  solid: string;
  breathe: string;
  blink: string;
  never: string;
  always: string;
  withActions: string;
  seconds: (seconds: number) => string;
  untilNow: string;
  asYouSet: string;
  startFrom: string;
  /** From 1.3.0 */
  copies?: string;
  padVolume?: string;
}

type Shown = Exclude<Language, "system">;

const V1_2_0: Record<Shown, Changelog> = {
  english: {
    highlights: [
      {
        scene: "macroTogether",
        title: "A macro's sounds play together",
        text: (
          <>
            Sounds on the time line now <strong>play over each other, once each</strong>, whatever you set for them in Voicemod:{" "}
            <em>loop</em>, <em>stop the other sounds</em> and <em>mute the other sounds</em> are set aside for the macro and{" "}
            <strong>put back</strong> right after. <strong>Stopping a macro stops its sounds</strong> too.
          </>
        ),
      },
      {
        scene: "ledsAtRest",
        title: "Pads that breathe or blink",
        text: (
          <>
            A pad of your pages and a macro can now <strong>breathe</strong> or <strong>blink</strong> at rest, in one of{" "}
            <strong>14 colours</strong>. A running macro breathes, or blinks if it already breathes. Pick it under{" "}
            <em>Movement</em>, from the <em>LED colour</em> button in the Pages editor or on the macro.
          </>
        ),
      },
      {
        scene: "displayOnScreen",
        title: "Drezimo's display on your screen",
        text: (
          <>
            From the <em>Overlay</em> page, Drezimo's display shows on the PC screen <strong>never</strong>,{" "}
            <strong>always</strong>, or <strong>with some actions</strong>: the soundboard menu, a volume, the knob held, a page
            change. It sits <strong>beside the overlay</strong>, or where you put it. <em>Show it now</em> shows it for a
            moment.
          </>
        ),
      },
      {
        scene: "knobTimes",
        title: "More time for the knob",
        text: (
          <>
            On the <em>Knob</em> tab you set how long a <strong>double tap</strong> waits for the second tap (<kbd>0.2</kbd> to{" "}
            <kbd>1 s</kbd>) and how long a <strong>long press</strong> lasts (<kbd>0.4</kbd> to <kbd>2 s</kbd>). The knob's
            explanations follow your times.
          </>
        ),
      },
      {
        scene: "pagesNoGaps",
        title: "Pages without gaps",
        text: (
          <>
            Turn on <em>No empty pads</em> in a page's <kbd>⋯</kbd> menu and the pads <strong>close up</strong> when you clear
            one. A page started from a long soundboard takes <strong>the part you pick</strong>, and the soundboard menu on the
            knob <strong>goes round</strong> past its ends.
          </>
        ),
      },
    ],
    fixes: [
      <>
        A volume point at <strong>0 %</strong> on a clip can be grabbed again.
      </>,
      <>
        Options a macro changed are <strong>put back reliably</strong>, even if the app closes halfway, and given up for a sound
        you deleted in Voicemod.
      </>,
      <>
        A sound that would <strong>mute the others</strong> no longer silences the macro's next sound for a moment.
      </>,
      <>
        The display's <strong>size and place</strong> on the Overlay page match what is drawn.
      </>,
    ],
    words: {
      track: "Track",
      loop: "loop",
      stopsOthers: "stops the others",
      mutesOthers: "mutes the others",
      overEachOther: "over each other, once each",
      putBack: "Voicemod's options back after",
      solid: "Steady",
      breathe: "Breathing",
      blink: "Blinking",
      never: "Never",
      always: "Always",
      withActions: "With some actions",
      seconds: (seconds) => `${seconds} s`,
      untilNow: "long press, until now",
      asYouSet: "long press, as you set it",
      startFrom: "Start from a soundboard:",
    },
  },
  italian: {
    highlights: [
      {
        scene: "macroTogether",
        title: "I suoni di una macro suonano insieme",
        text: (
          <>
            I suoni sulla linea del tempo ora <strong>suonano uno sopra l'altro, una volta ciascuno</strong>, qualunque cosa tu
            abbia impostato in Voicemod: <em>ripeti</em>, <em>ferma gli altri suoni</em> e <em>silenzia gli altri suoni</em>{" "}
            vengono messi da parte per la macro e <strong>rimessi</strong> subito dopo.{" "}
            <strong>Fermare una macro ferma anche i suoi suoni</strong>.
          </>
        ),
      },
      {
        scene: "ledsAtRest",
        title: "Pad che respirano o lampeggiano",
        text: (
          <>
            Un pad delle tue pagine e una macro ora possono <strong>respirare</strong> o <strong>lampeggiare</strong> a riposo,
            in uno di <strong>14 colori</strong>. Una macro in corso respira, o lampeggia se respira già. Lo scegli in{" "}
            <em>Animazione</em>, dal pulsante <em>Colore del LED</em> nell'editor delle pagine o sulla macro.
          </>
        ),
      },
      {
        scene: "displayOnScreen",
        title: "Il display di Drezimo sul tuo schermo",
        text: (
          <>
            Dalla pagina <em>Overlay</em>, il display di Drezimo compare sullo schermo del PC <strong>mai</strong>,{" "}
            <strong>sempre</strong>, oppure <strong>con alcune azioni</strong>: il menu delle soundboard, un volume, la manopola
            tenuta premuta, un cambio pagina. Sta <strong>accanto all'overlay</strong>, o dove lo metti tu.{" "}
            <em>Mostralo ora</em> lo mostra per un momento.
          </>
        ),
      },
      {
        scene: "knobTimes",
        title: "Più tempo per la manopola",
        text: (
          <>
            Nella scheda <em>Manopola</em> imposti quanto un <strong>doppio tocco</strong> aspetta il secondo tocco (da{" "}
            <kbd>0,2</kbd> a <kbd>1 s</kbd>) e quanto dura una <strong>pressione lunga</strong> (da <kbd>0,4</kbd> a{" "}
            <kbd>2 s</kbd>). Le spiegazioni della manopola seguono i tuoi tempi.
          </>
        ),
      },
      {
        scene: "pagesNoGaps",
        title: "Pagine senza buchi",
        text: (
          <>
            Attiva <em>Niente pad vuoti</em> nel menu <kbd>⋯</kbd> di una pagina e i pad <strong>si ricompattano</strong> quando
            ne svuoti uno. Una pagina creata da una soundboard lunga prende <strong>la parte che scegli</strong>, e il menu
            delle soundboard sulla manopola <strong>ricomincia dall'inizio</strong> dopo l'ultima.
          </>
        ),
      },
    ],
    fixes: [
      <>
        Un punto del volume a <strong>0 %</strong> su una clip si può di nuovo afferrare.
      </>,
      <>
        Le opzioni cambiate da una macro vengono <strong>rimesse in modo affidabile</strong>, anche se l'app si chiude a metà, e
        lasciate perdere per un suono che hai eliminato in Voicemod.
      </>,
      <>
        Un suono che <strong>silenzia gli altri</strong> non zittisce più per un momento il suono successivo della macro.
      </>,
      <>
        La <strong>dimensione e la posizione</strong> del display nella pagina Overlay corrispondono a quello che si vede.
      </>,
    ],
    words: {
      track: "Traccia",
      loop: "ripeti",
      stopsOthers: "ferma gli altri",
      mutesOthers: "silenzia gli altri",
      overEachOther: "uno sopra l'altro, una volta ciascuno",
      putBack: "opzioni di Voicemod rimesse dopo",
      solid: "Fissa",
      breathe: "Respiro",
      blink: "Lampeggio",
      never: "Mai",
      always: "Sempre",
      withActions: "Con alcune azioni",
      seconds: (seconds) => `${String(seconds).replace(".", ",")} s`,
      untilNow: "pressione lunga, finora",
      asYouSet: "pressione lunga, come la imposti",
      startFrom: "Parti da una soundboard:",
    },
  },
};

const V1_2_1: Record<Shown, Changelog> = {
  english: {
    highlights: [],
    fixes: [
      <>
        A sound on more than one clip of a macro now <strong>plays over itself</strong>: its second play no longer stops the
        first, whatever its mode in Voicemod, which comes back after the macro.
      </>,
    ],
  },
  italian: {
    highlights: [],
    fixes: [
      <>
        Un suono su più clip di una macro ora <strong>si sovrappone a sé stesso</strong>: la seconda volta non ferma più la
        prima, qualunque sia la sua modalità in Voicemod, che torna com'era dopo la macro.
      </>,
    ],
  },
};

const MAC = navigator.userAgent.includes("Mac");
const KEY = MAC ? "⌘" : "Ctrl+";

const V1_3_0: Record<Shown, Changelog> = {
  english: {
    highlights: [
      {
        scene: "macroSelect",
        title: "The Macro time line, by the keys",
        text: (
          <>
            Drag a <strong>rectangle</strong> from an empty spot of a track to select what it touches. <kbd>{KEY}D</kbd> puts a
            copy <strong>right after</strong>, <kbd>{KEY}C</kbd>, <kbd>{KEY}X</kbd> and <kbd>{KEY}V</kbd> copy, cut and paste on
            the amber line, even into another macro, <kbd>{KEY}A</kbd> selects everything and <kbd>Space</kbd> plays the macro
            or stops it.
          </>
        ),
      },
      {
        scene: "padPreview",
        title: "Hear a pad while you set it",
        text: (
          <>
            In the Pages editor a sound pad has a <strong>▶</strong> beside its <kbd>⋯</kbd>: it plays the sound as the pad
            would, <strong>at the pad's volume</strong>, which you can move while it plays. It goes through Voicemod, so in a
            call <strong>the others hear it too</strong>.
          </>
        ),
      },
      {
        scene: "displayOnScreen",
        title: "Overlay and wheel in tabs",
        text: (
          <>
            The <em>Overlay</em> page has a tab for the <strong>page's sounds</strong> and one for{" "}
            <strong>Drezimo's display</strong>, now also at <kbd>1×</kbd>, each with its own <em>Preview</em>. The{" "}
            <strong>action wheel</strong> has its own tab on the Drezimo page, and says which knob gesture opens it.
          </>
        ),
      },
    ],
    fixes: [],
    words: {
      track: "Track",
      loop: "",
      stopsOthers: "",
      mutesOthers: "",
      overEachOther: "",
      putBack: "",
      solid: "",
      breathe: "",
      blink: "",
      never: "Sounds",
      always: "Display",
      withActions: "1× 2× 3×",
      seconds: (seconds) => `${seconds} s`,
      untilNow: "",
      asYouSet: "",
      startFrom: "",
      copies: "copies right after",
      padVolume: "Volume 60%",
    },
  },
  italian: {
    highlights: [
      {
        scene: "macroSelect",
        title: "La linea del tempo Macro, con i tasti",
        text: (
          <>
            Trascina un <strong>rettangolo</strong> da un punto vuoto di una traccia per selezionare quello che tocca.{" "}
            <kbd>{KEY}D</kbd> mette una copia <strong>subito dopo</strong>, <kbd>{KEY}C</kbd>, <kbd>{KEY}X</kbd> e{" "}
            <kbd>{KEY}V</kbd> copiano, tagliano e incollano sulla linea ambra, anche in un'altra macro, <kbd>{KEY}A</kbd>{" "}
            seleziona tutto e <kbd>Spazio</kbd> fa partire la macro o la ferma.
          </>
        ),
      },
      {
        scene: "padPreview",
        title: "Senti un pad mentre lo imposti",
        text: (
          <>
            Nell'editor delle Pagine un pad suono ha un <strong>▶</strong> accanto ai <kbd>⋯</kbd>: suona il suono come farebbe
            il pad, <strong>al suo volume</strong>, che puoi cambiare mentre suona. Passa da Voicemod, quindi in chiamata{" "}
            <strong>lo sentono anche gli altri</strong>.
          </>
        ),
      },
      {
        scene: "displayOnScreen",
        title: "Overlay e ruota in tab",
        text: (
          <>
            La pagina <em>Overlay</em> ha una tab per i <strong>suoni della pagina</strong> e una per il{" "}
            <strong>display di Drezimo</strong>, ora anche a <kbd>1×</kbd>, ognuna con la sua <em>Anteprima</em>. La{" "}
            <strong>ruota delle azioni</strong> ha una tab sua nella pagina Drezimo, e dice quale gesto della manopola la apre.
          </>
        ),
      },
    ],
    fixes: [],
    words: {
      track: "Traccia",
      loop: "",
      stopsOthers: "",
      mutesOthers: "",
      overEachOther: "",
      putBack: "",
      solid: "",
      breathe: "",
      blink: "",
      never: "Suoni",
      always: "Display",
      withActions: "1× 2× 3×",
      seconds: (seconds) => `${seconds} s`,
      untilNow: "",
      asYouSet: "",
      startFrom: "",
      copies: "copie subito dopo",
      padVolume: "Volume 60%",
    },
  },
};

/** The 1.4.0 scene draws its own words, from the Sounds page's */
const NO_WORDS: SceneWords = {
  track: "",
  loop: "",
  stopsOthers: "",
  mutesOthers: "",
  overEachOther: "",
  putBack: "",
  solid: "",
  breathe: "",
  blink: "",
  never: "",
  always: "",
  withActions: "",
  seconds: () => "",
  untilNow: "",
  asYouSet: "",
  startFrom: "",
};

const V1_4_0: Record<Shown, Changelog> = {
  english: {
    highlights: [
      {
        scene: "ownSounds",
        title: "Make your own sounds",
        text: (
          <>
            The new <em>Sounds</em> page records <strong>what the computer plays</strong>, a YouTube video say, your{" "}
            <strong>microphone</strong> or both. Cut out the part you want with the yellow handles, listen to it (only you hear
            it) and save: it goes into <strong>your soundboard in Voicemod</strong> and onto a pad in a click.
          </>
        ),
      },
    ],
    fixes: [
      "On a page with No empty pads, a pad dragged onto another goes in its place and the others make room, instead of the two swapping.",
      "On a Mac, Voicemod no longer shows an error each time Drezimo starts.",
    ],
    words: NO_WORDS,
  },
  italian: {
    highlights: [
      {
        scene: "ownSounds",
        title: "Crea i tuoi suoni",
        text: (
          <>
            La nuova pagina <em>Suoni</em> registra <strong>l'audio del computer</strong>, per esempio un video di YouTube, il{" "}
            <strong>microfono</strong> o entrambi. Ritaglia il pezzo che vuoi con le maniglie gialle, ascoltalo (lo senti solo
            tu) e salva: finisce nella <strong>tua soundboard di Voicemod</strong> e su un pad con un clic.
          </>
        ),
      },
    ],
    fixes: [
      "In una pagina con Niente pad vuoti, un pad trascinato su un altro prende il suo posto e gli altri gli fanno spazio, invece di scambiarsi.",
      "Sul Mac, Voicemod non mostra più un errore a ogni avvio di Drezimo.",
    ],
    words: NO_WORDS,
  },
};

const V1_4_1: Record<Shown, Changelog> = {
  english: {
    highlights: [
      {
        scene: "instantReplay",
        title: "Instant replay",
        text: (
          <>
            Something good just happened? Turn on the <em>Instant replay</em> tab in Sounds: it keeps the{" "}
            <strong>last 15 seconds to 5 minutes</strong> of the computer, the microphone or both, in memory only. Press{" "}
            <strong className="news-key">{MAC ? "⌃⌥F9" : "Ctrl+Alt+F9"}</strong> in any program, a pad, the knob, the wheel or
            the tray, and it's saved as a sound, trimmed to where it's heard. The keys can be changed.
          </>
        ),
      },
      {
        scene: "padRecording",
        title: "Hold an empty pad to record",
        text: (
          <>
            On your own pages, <strong>hold an empty pad and talk</strong>: it blinks red and counts, and when you let go the
            sound is saved, sent to Voicemod and <strong>put on that pad</strong>. A tap does nothing, as before. It can be
            turned off, or set to record the computer, in <em>Drezimo › Pads</em>.
          </>
        ),
      },
      {
        scene: "ownSounds",
        title: "Import, trim and share",
        text: (
          <>
            <strong>Import a file</strong> or drop one on Sounds: MP3, WAV, OGG, FLAC, M4A or a video's sound.{" "}
            <em>Trim the silence</em> finds where it's heard, <em>Save as a new sound</em> keeps the first. Give each sound a{" "}
            <strong>colour and a picture</strong>, record <strong>with your Voicemod voice</strong>, and{" "}
            <strong>export a pack</strong> of sounds for a friend.
          </>
        ),
      },
    ],
    fixes: ["In the list of sounds, the waves draw again when the window gets wider."],
    words: NO_WORDS,
  },
  italian: {
    highlights: [
      {
        scene: "instantReplay",
        title: "Replay istantaneo",
        text: (
          <>
            È appena successo qualcosa di bello? Accendi la scheda <em>Replay istantaneo</em> in Suoni: tiene gli{" "}
            <strong>ultimi secondi, da 15 a 5 minuti</strong>, del computer, del microfono o di entrambi, solo in memoria. Premi{" "}
            <strong className="news-key">{MAC ? "⌃⌥F9" : "Ctrl+Alt+F9"}</strong> in qualsiasi programma, un pad, la manopola, la
            ruota o l'icona vicino all'orologio, e diventa un suono, già senza i silenzi. I tasti si possono cambiare.
          </>
        ),
      },
      {
        scene: "padRecording",
        title: "Tieni premuto un pad vuoto per registrare",
        text: (
          <>
            Sulle tue pagine <strong>tieni premuto un pad vuoto e parla</strong>: lampeggia di rosso e conta, e quando lo lasci
            il suono viene salvato, mandato a Voicemod e <strong>messo su quel pad</strong>. Un tocco non fa niente, come prima.
            Si può spegnere, o fargli registrare il computer, in <em>Drezimo › Pad</em>.
          </>
        ),
      },
      {
        scene: "ownSounds",
        title: "Importa, ritaglia e condividi",
        text: (
          <>
            <strong>Importa un file</strong> o trascinalo su Suoni: MP3, WAV, OGG, FLAC, M4A o l'audio di un video.{" "}
            <em>Togli il silenzio</em> trova dove si sente, <em>Salva come nuovo suono</em> tiene il primo. Dai a ogni suono un{" "}
            <strong>colore e un'immagine</strong>, registra <strong>con la tua voce di Voicemod</strong> ed{" "}
            <strong>esporta un pacchetto</strong> di suoni per un amico.
          </>
        ),
      },
    ],
    fixes: ["Nell'elenco dei suoni, le onde si ridisegnano quando la finestra si allarga."],
    words: NO_WORDS,
  },
};
const V1_5_0: Record<Shown, Changelog> = {
  english: {
    highlights: [
      {
        scene: "pcActions",
        title: "Drezimo works the computer too",
        text: (
          <>
            Five new actions for pads, knob gestures, the action wheel and macros: a <strong>shortcut</strong> pressed in the
            program in front (held down too, for a push-to-talk) or a media key, a <strong>program or a link</strong> opened, a{" "}
            <strong>ready text</strong> typed where the cursor is, a <strong>random sound</strong> and the{" "}
            <strong>roulette</strong>, a light running over the page that plays the pad it stops on.
          </>
        ),
      },
      {
        scene: "wrapped",
        title: "Drezimo Wrapped",
        text: (
          <>
            On the 1st of each month, the month just ended: how many sounds, your <strong>top five</strong>, the days and hours,
            and a <strong>heat map</strong> of the pads that lights up on Drezimo itself. Plus <strong>53 trophies</strong> to
            win over the years. It counts on this computer only and sends nothing anywhere; Settings stops it opening by itself
            and opens past months.
          </>
        ),
      },
      {
        scene: "games",
        title: "A game room on Drezimo",
        text: (
          <>
            Five games on the pads, the knob and the display: <strong>Moles</strong>, <strong>Simon</strong>,{" "}
            <strong>Memory</strong>, <strong>Reflex</strong> and <strong>Snake</strong>, with records and ten more trophies, 63
            in all. Nothing reaches Voicemod: the short sounds play only on the computer. Open it from the new{" "}
            <strong>Games</strong> page, or put the Game room action on a pad, a knob gesture or the wheel.
          </>
        ),
      },
    ],
    fixes: [
      <>
        <strong>Settings</strong> are split into three tabs: General, Advanced and Trophies.
      </>,
      <>
        With <strong>Voicemod closed</strong>, the pads of your own pages that need no Voicemod still work: shortcuts, open,
        type text, go to a page, the game room and the instant replay. The others blink red until you open it.
      </>,
      <>
        <strong>Shortcuts</strong> press the keys you recorded on any keyboard layout, and show them as printed on your
        keyboard; the <strong>&lt;</strong> key and the keypad can be recorded too.
      </>,
      <>
        On the Mac, if an update takes away the <strong>Accessibility</strong> permission, a notice says how to give it back.
      </>,
      <>
        Every list to pick from can be <strong>searched</strong> by typing, and the pages and soundboards you turned off no
        longer show up in them.
      </>,
    ],
    words: NO_WORDS,
  },
  italian: {
    highlights: [
      {
        scene: "pcActions",
        title: "Drezimo comanda anche il computer",
        text: (
          <>
            Cinque nuove azioni per i pad, i gesti della manopola, la ruota delle azioni e le macro: una{" "}
            <strong>scorciatoia</strong> premuta nel programma davanti (anche tenuta premuta, per il push-to-talk) o un tasto
            multimediale, un <strong>programma o un link</strong> da aprire, un <strong>testo pronto</strong> scritto dove c'è
            il cursore, un <strong>suono a caso</strong> e la <strong>roulette</strong>, una luce che corre sulla pagina e suona
            il pad dove si ferma.
          </>
        ),
      },
      {
        scene: "wrapped",
        title: "Drezimo Wrapped",
        text: (
          <>
            Il primo di ogni mese, il mese appena finito: quanti suoni, i tuoi <strong>cinque preferiti</strong>, i giorni e le
            ore, e una <strong>mappa di calore</strong> dei pad che si accende sul Drezimo stesso. In più{" "}
            <strong>53 trofei</strong> da prendere negli anni. Conta solo su questo computer e non manda niente a nessuno; dalle
            Impostazioni smetti di farlo aprire da solo o rivedi i mesi passati.
          </>
        ),
      },
      {
        scene: "games",
        title: "Una sala giochi sul Drezimo",
        text: (
          <>
            Cinque giochi su pad, manopola e display: <strong>Talpe</strong>, <strong>Simon</strong>, <strong>Memory</strong>,{" "}
            <strong>Riflessi</strong> e <strong>Snake</strong>, con i record e dieci trofei in più, 63 in tutto. A Voicemod non
            arriva niente: i brevi suoni si sentono solo dal computer. Si apre dalla nuova pagina <strong>Giochi</strong>, o con
            l'azione Sala giochi su un pad, un gesto della manopola o la ruota.
          </>
        ),
      },
    ],
    fixes: [
      <>
        Le <strong>Impostazioni</strong> sono divise in tre tab: Generali, Avanzate e Trofei.
      </>,
      <>
        Con <strong>Voicemod chiuso</strong>, i pad delle tue pagine che non ne hanno bisogno funzionano lo stesso: scorciatoie,
        apri, scrivi testo, vai a una pagina, la sala giochi e il replay istantaneo. Gli altri lampeggiano di rosso finché non
        lo apri.
      </>,
      <>
        Le <strong>scorciatoie</strong> premono i tasti che hai registrato con qualsiasi disposizione della tastiera, e li
        mostrano come sono stampati sulla tua; si possono registrare anche il tasto <strong>&lt;</strong> e il tastierino
        numerico.
      </>,
      <>
        Sul Mac, se un aggiornamento toglie il permesso di <strong>Accessibilità</strong>, un avviso spiega come ridarlo.
      </>,
      <>
        In ogni elenco da cui scegliere si può <strong>cercare</strong> scrivendo, e le pagine e le soundboard che hai spento
        non compaiono più.
      </>,
    ],
    words: NO_WORDS,
  },
};

const V1_5_1: Record<Shown, Changelog> = {
  english: {
    highlights: [
      {
        scene: "padRecording",
        title: "Hold a pad: the computer's sound",
        text: (
          <>
            Holding an empty pad now records <strong>what the computer plays</strong>, a video, a game or a call, not your
            microphone. What it records and from which devices is chosen once, for it and the instant replay, in{" "}
            <em>Sounds › Quick recording</em>: computer audio, microphone or both.
          </>
        ),
      },
      {
        scene: "ownSounds",
        title: "Nothing gets lost",
        text: (
          <>
            Leaving the page while recording <strong>asks first</strong>, and a recording not saved yet waits for you in the
            editor, even after closing the app. <strong>Several files</strong> are imported at once. In Pages,{" "}
            <strong className="news-key">{KEY}Z</strong> takes back a change, a cleared pad or a deleted page too.
          </>
        ),
      },
    ],
    fixes: [
      <>
        With <strong>Voicemod closed</strong>, an <em>Open Voicemod</em> button; saving a setting no longer sends Drezimo back
        to the first page; macros of shortcuts, texts, programs and waits still work, Try included.
      </>,
      <>
        A macro's <strong>shortcuts in a row</strong> no longer press together: Ctrl+A then Delete was Ctrl+Delete.
      </>,
      <>
        The knob's <strong>long press</strong> opens the action wheel, also where it did nothing.
      </>,
      <>
        In the pad picker, <strong>▶ plays a sound</strong> before you choose it and a double click puts it on the pad;{" "}
        <em>Make a macro</em> puts the new macro on the pad you were filling; a pad not finished yet says what it needs.
      </>,
      <>
        New in <em>Drezimo › Pages</em>: <strong>only the sounds in your licence</strong>, without the dim red pads on
        Voicemod's soundboards.
      </>,
      <>
        One of your sounds cut again stays in the <strong>random sounds</strong>; two pads recorded one after the other are both
        saved; Settings shows Drezimo's firmware and Voicemod's version; importing is much faster.
      </>,
      <>
        On the Mac, a <strong>headset</strong> records what it plays, not its microphone, and Drezimo starts with the Mac.
      </>,
    ],
    words: NO_WORDS,
  },
  italian: {
    highlights: [
      {
        scene: "padRecording",
        title: "Tieni premuto un pad: l'audio del computer",
        text: (
          <>
            Tenendo premuto un pad vuoto ora registri <strong>quello che suona il computer</strong>, un video, un gioco o una
            chiamata, non il microfono. Cosa registra e da quali dispositivi si sceglie una volta sola, per lui e per il replay
            istantaneo, in <em>Suoni › Registrazione rapida</em>: audio del computer, microfono o entrambi.
          </>
        ),
      },
      {
        scene: "ownSounds",
        title: "Non si perde niente",
        text: (
          <>
            Se lasci la pagina mentre registri <strong>te lo chiede prima</strong>, e una registrazione non ancora salvata ti
            aspetta nell'editor, anche dopo aver chiuso l'app. Si importano <strong>più file insieme</strong>. Nelle Pagine,{" "}
            <strong className="news-key">{KEY}Z</strong> annulla una modifica, anche un pad svuotato o una pagina eliminata.
          </>
        ),
      },
    ],
    fixes: [
      <>
        Con <strong>Voicemod chiuso</strong>, un pulsante <em>Apri Voicemod</em>; salvare un'impostazione non riporta più
        Drezimo alla prima pagina; le macro di scorciatoie, testi, programmi e attese funzionano lo stesso, Prova compreso.
      </>,
      <>
        Le <strong>scorciatoie di fila</strong> in una macro non si premono più insieme: Ctrl+A e poi Canc diventava Ctrl+Canc.
      </>,
      <>
        La <strong>pressione lunga</strong> della manopola apre la ruota delle azioni, anche dove non faceva niente.
      </>,
      <>
        Nella scelta per un pad, <strong>▶ fa sentire un suono</strong> prima di sceglierlo e un doppio clic lo mette sul pad;{" "}
        <em>Crea una macro</em> mette la nuova macro sul pad che stavi riempiendo; un pad non ancora finito dice cosa gli manca.
      </>,
      <>
        Nuovo in <em>Drezimo › Pagine</em>: <strong>solo i suoni della tua licenza</strong>, senza i pad rosso tenue nelle
        soundboard di Voicemod.
      </>,
      <>
        Un tuo suono ritagliato di nuovo resta nei <strong>suoni a caso</strong>; due pad registrati uno dopo l'altro si salvano
        entrambi; le Impostazioni mostrano il firmware di Drezimo e la versione di Voicemod; l'importazione è molto più veloce.
      </>,
      <>
        Sul Mac, una <strong>cuffia</strong> registra quello che suona, non il suo microfono, e Drezimo parte con il Mac.
      </>,
    ],
    words: NO_WORDS,
  },
};

/** By version, in each language the window speaks: a version without news shows only the line of its release */
const CHANGELOGS: Record<string, Record<Shown, Changelog>> = {
  "1.2.0": V1_2_0,
  "1.2.1": V1_2_1,
  "1.3.0": V1_3_0,
  "1.4.0": V1_4_0,
  "1.4.1": V1_4_1,
  "1.5.0": V1_5_0,
  "1.5.1": V1_5_1,
};

export function hasChangelog(version: string): boolean {
  return version in CHANGELOGS;
}

/** Newer than the other, by their numbers */
function newer(version: string, than: string): boolean {
  const parts = (text: string) => text.split(".").map(Number);
  const [a, b] = [parts(version), parts(than)];
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0);
  }
  return false;
}

/**
 * The news of the versions after `seen` up to `version`, the newest first: an app that skipped a version tells its news
 * too. Without `seen`, those of every version.
 */
export function newsSince(seen: string | null, version: string, language: Shown): News | null {
  const versions = Object.keys(CHANGELOGS)
    .filter((other) => !newer(other, version) && (seen === null || newer(other, seen)))
    .sort((a, b) => (newer(a, b) ? -1 : 1));
  const logs = versions.map((other) => CHANGELOGS[other][language]);
  const news: News = {
    highlights: logs.flatMap((log) => (log.words ? log.highlights.map((item) => ({ ...item, words: log.words! })) : [])),
    fixes: logs.flatMap((log) => log.fixes),
  };
  return news.highlights.length + news.fixes.length > 0 ? news : null;
}

/** The news of this version and of the others with the same first two numbers, as Settings shows them again */
export function newsOfLine(version: string, language: Shown): News | null {
  const [major, minor] = version.split(".");
  return newsSince(`${major}.${Number(minor) - 1}.999`, version, language);
}
