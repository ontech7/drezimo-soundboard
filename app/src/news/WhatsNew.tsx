import { type CSSProperties, type KeyboardEvent, useEffect, useRef, useState } from "react";
import { useTexts } from "../i18n";
import { CheckIcon, ChevronLeft, ChevronRight } from "../icons";
import { Stage } from "../tour/Tour";
import { Sounds } from "../tour/slides";
import { DEFAULT_REPLAY_KEYS, keyCaps } from "../ownSounds";
import { type Rgb, rgb } from "../customPages";
import { TASK_ICONS } from "../PadPicture";
import { TASK_COLOURS, TASKS } from "../tasks";
import { heat, type TrophyId } from "../wrapped/wrapped";
import { TrophyCard } from "../wrapped/WrappedDialog";
import type { News, Scene, SceneWords } from "./changelog";

/** What is new in the version just installed, page by page as the tour, the fixes last */
export function WhatsNew({ version, news: changelog, onClose }: { version: string; news: News; onClose: () => void }) {
  const texts = useTexts();
  const words = texts.news;
  const pages = changelog.highlights.length + (changelog.fixes.length > 0 ? 1 : 0);
  const [page, setPage] = useState(0);
  const dialog = useRef<HTMLDialogElement>(null);
  const next = useRef<HTMLButtonElement>(null);
  // The tour may hand over to it, its button going at once: then the page itself has the focus back
  const [opener] = useState(() => document.activeElement as HTMLElement | null);
  const last = page === pages - 1;
  const highlight = changelog.highlights[page];

  useEffect(() => {
    dialog.current?.showModal();
    next.current?.focus();
    return () => {
      if (opener?.isConnected) opener.focus();
      else document.querySelector<HTMLElement>("main")?.focus();
    };
  }, [opener]);

  useEffect(() => {
    if (!dialog.current?.contains(document.activeElement)) next.current?.focus();
  }, [page]);

  const go = (to: number) => setPage(Math.max(0, Math.min(pages - 1, to)));
  const onKeyDown = (event: KeyboardEvent<HTMLDialogElement>) => {
    if (event.key === "ArrowRight") go(page + 1);
    else if (event.key === "ArrowLeft") go(page - 1);
    else return;
    event.preventDefault();
  };

  return (
    <dialog
      ref={dialog}
      className="tour news-dialog"
      aria-labelledby="news-title"
      onKeyDown={onKeyDown}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <header>
        <span className="news-version">
          <span className="dot ok" />
          {words.updatedTo(version)}
        </span>
        <div className="tour-dots">
          {Array.from({ length: pages }, (_, i) => (
            <button
              key={i}
              type="button"
              className={i < page ? "seen" : undefined}
              aria-label={texts.tour.goTo(i + 1)}
              aria-current={i === page ? "step" : undefined}
              onClick={() => go(i)}
            >
              <span />
            </button>
          ))}
        </div>
        <button type="button" className="tour-skip" onClick={onClose}>
          {texts.close}
        </button>
      </header>

      {highlight ? (
        <Stage>
          <div key={page} className="tour-scene">
            <SceneOf scene={highlight.scene} words={highlight.words} />
          </div>
        </Stage>
      ) : (
        // Words to read, at their size whatever the window's
        <div className="tour-well news-fixes-well">
          <Fixes fixes={changelog.fixes} />
        </div>
      )}

      <div className="tour-text" aria-live="polite">
        <p className="tour-counter">{texts.tour.counter(page + 1, pages)}</p>
        <h2 id="news-title">{highlight ? highlight.title : changelog.highlights.length > 0 ? words.andFixes : words.fixes}</h2>
        {highlight && <p className="muted">{highlight.text}</p>}
      </div>

      <footer>
        {page > 0 && (
          <button type="button" className="button ghost" onClick={() => go(page - 1)}>
            <ChevronLeft />
            {texts.tour.back}
          </button>
        )}
        <button ref={next} type="button" className="button" onClick={() => (last ? onClose() : go(page + 1))}>
          {last ? words.done : texts.tour.next}
          {!last && <ChevronRight />}
        </button>
      </footer>
    </dialog>
  );
}

function SceneOf({ scene, words }: { scene: Scene; words: SceneWords }) {
  switch (scene) {
    case "macroTogether":
      return <MacroTogether words={words} />;
    case "ledsAtRest":
      return <LedsAtRest words={words} />;
    case "displayOnScreen":
      return <DisplayOnScreen words={words} />;
    case "knobTimes":
      return <KnobTimes words={words} />;
    case "pagesNoGaps":
      return <PagesNoGaps words={words} />;
    case "macroSelect":
      return <MacroSelect words={words} />;
    case "padPreview":
      return <PadPreview words={words} />;
    case "ownSounds":
      return <Sounds />;
    case "instantReplay":
      return <InstantReplay />;
    case "padRecording":
      return <PadRecording />;
    case "pcActions":
      return <PcActions />;
    case "wrapped":
      return <WrappedScene />;
    case "games":
      return <GamesScene />;
  }
}

/** Where the hand goes on a sample month, and three trophies */
const SAMPLE_HEAT = [
  9, 21, 16, 7, 4, 2, 13, 12, 9, 5, 3, 1, 6, 7, 5, 3, 1, 0, 3, 2, 2, 1, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
];
const SAMPLE_TROPHIES: TrophyId[] = ["nightOwl", "rapidFire", "streak7"];

function WrappedScene() {
  return (
    <div className="news-wrapped" aria-hidden="true">
      <div className="wrapped-heat-grid">
        {SAMPLE_HEAT.map((presses, index) => {
          const colour = heat(presses, 21);
          return <span key={index} style={colour ? ({ "--heat": rgb(colour) } as CSSProperties) : undefined} />;
        })}
      </div>
      <div className="news-wrapped-trophies">
        {SAMPLE_TROPHIES.map((trophy) => (
          <TrophyCard key={trophy} trophy={trophy} won fresh />
        ))}
      </div>
    </div>
  );
}

/** Moles on the pads, and the display keeping the score */
const MOLES = new Map<number, Rgb>([
  [3, [34, 224, 90]],
  [8, [34, 224, 90]],
  [16, [255, 42, 42]],
  [21, [34, 224, 90]],
  [31, [34, 224, 90]],
]);

function GamesScene() {
  const name = useTexts().games.names.moles.toUpperCase();
  return (
    <div className="news-games" aria-hidden="true">
      <div className="news-games-pads">
        {Array.from({ length: 36 }, (_, index) => {
          const colour = MOLES.get(index);
          return <span key={index} style={colour ? ({ "--led": rgb(colour) } as CSSProperties) : undefined} />;
        })}
      </div>
      <div className="news-games-oled">
        <div>
          <span>{name}</span>
          <span>18s</span>
        </div>
        <b>12</b>
        <i />
      </div>
    </div>
  );
}

/** The five new pads, and the text one typing its message in a chat */
function PcActions() {
  const texts = useTexts();
  return (
    <div className="news-actions" aria-hidden="true">
      <div className="news-actions-pads">
        {TASKS.map((task) => (
          <div
            key={task}
            className={task === "type" ? "news-actions-pad pressed" : "news-actions-pad"}
            style={{ "--tint": rgb(TASK_COLOURS[task]) } as CSSProperties}
          >
            {TASK_ICONS[task]}
            <span>{texts.taskNames[task]}</span>
          </div>
        ))}
      </div>
      <div className="news-actions-chat">
        <span className="typed">{texts.task.textPlaceholder}</span>
      </div>
    </div>
  );
}

const KEY = navigator.userAgent.includes("Mac") ? "⌘" : "Ctrl+";

const MAC = navigator.userAgent.includes("Mac");
/** The replay's live strip, quiet then loud near its end */
const REPLAY_BARS = Array.from({ length: 48 }, (_, i) => Math.round(10 + (i > 33 ? 70 : 18) * Math.abs(Math.sin(i * 1.3))));

/** The last seconds going by, the keys pressed, and the replay saved */
function InstantReplay() {
  const texts = useTexts().sounds;
  return (
    <>
      <div className="news-replay" aria-hidden="true">
        <div className="news-replay-strip">
          {REPLAY_BARS.map((height, i) => (
            <span key={i} className={i > 42 ? "latest" : undefined} style={{ height: `${height}%` }} />
          ))}
        </div>
        <div className="news-replay-keys">
          {keyCaps(DEFAULT_REPLAY_KEYS, MAC, texts.replay.shift).map((cap) => (
            <kbd key={cap}>{cap}</kbd>
          ))}
        </div>
        <div className="news-replay-saved">
          <i />
          <span>{texts.toasts.replay(texts.seconds(5.2))}</span>
        </div>
      </div>
    </>
  );
}

/** An empty pad held: red and counting, then the sound on it */
function PadRecording() {
  const texts = useTexts();
  return (
    <div className="news-hold" aria-hidden="true">
      {Array.from({ length: 9 }, (_, i) =>
        i === 4 ? (
          <div key={i} className="news-hold-pad held">
            <span className="rec">REC 0:04</span>
            <span className="saved">Pad 5</span>
          </div>
        ) : (
          <div key={i} className={i < 3 ? "news-hold-pad full" : "news-hold-pad"} />
        )
      )}
      <p className="news-hold-hint">{texts.holdToRecord}</p>
    </div>
  );
}

/** A rectangle drawn over two sounds, then their copies right after them */
function MacroSelect({ words }: { words: SceneWords }) {
  return (
    <>
      <div className="news-lanes">
        {[0, 1].map((lane) => (
          <div key={lane} className="news-lane">
            <span className="news-lane-label">
              {words.track} {lane + 1}
            </span>
            <div className={`news-clip pick-${lane} picked`}>
              <span>{lane === 0 ? "Honk" : "Applause"}</span>
            </div>
            <div className={`news-clip pick-${lane} copy`}>
              <span>{lane === 0 ? "Honk" : "Applause"}</span>
            </div>
          </div>
        ))}
        <div className="news-marquee" />
      </div>
      <div className="news-chips at-right">
        <span className="news-chip on news-keys">{KEY}D</span>
        <span className="news-chip">{words.copies}</span>
      </div>
    </>
  );
}

/** A pad's ▶ turning to ■ while it plays, at the pad's volume */
function PadPreview({ words }: { words: SceneWords }) {
  return (
    <>
      <div className="news-preview">
        <div className="news-preview-pad">
          <span className="news-preview-picture" />
          <span>Sad Trombone</span>
          <span className="news-preview-button">
            <i className="play">▶</i>
            <i className="stop">■</i>
          </span>
        </div>
        <div className="news-waves">
          <i />
          <i />
          <i />
        </div>
      </div>
      <div className="news-chips at-bottom">
        <span className="news-chip on">{words.padVolume}</span>
      </div>
    </>
  );
}

function MacroTogether({ words }: { words: SceneWords }) {
  const clips = [
    { name: "Night Call", off: [words.loop, words.stopsOthers] },
    { name: "Hey DJ!", off: [words.stopsOthers] },
    { name: "Air horn", off: [words.mutesOthers] },
  ];
  return (
    <>
      <div className="news-lanes">
        {clips.map((clip, i) => (
          <div key={clip.name} className="news-lane">
            <span className="news-lane-label">
              {words.track} {i + 1}
            </span>
            <div className={`news-clip clip-${i}`}>
              <span>{clip.name}</span>
              <small>
                {clip.off.map((option, j) => (
                  <s key={option}>
                    {j > 0 && " · "}
                    {option}
                  </s>
                ))}
              </small>
            </div>
          </div>
        ))}
        <div className="news-playhead" />
      </div>
      <div className="news-chips at-right">
        <span className="news-chip ok">{words.overEachOther}</span>
        <span className="news-chip">{words.putBack}</span>
      </div>
    </>
  );
}

const LED_PADS: [string, "solid" | "breathe" | "blink"][] = [
  ["#ffb020", "breathe"],
  ["#22e05a", "solid"],
  ["#3a8bff", "blink"],
  ["#ff3ca0", "breathe"],
  ["#96e61e", "solid"],
  ["#dc28ff", "blink"],
  ["#00c896", "breathe"],
  ["#ff5a3c", "solid"],
  ["#b496ff", "breathe"],
  ["#ff2a2a", "blink"],
  ["#c8c8d2", "solid"],
  ["#ffd27a", "breathe"],
];

function LedsAtRest({ words }: { words: SceneWords }) {
  return (
    <>
      <div className="news-pads">
        {LED_PADS.map(([colour, effect], i) => (
          <div key={i} className={`news-pad ${effect}`} style={{ "--led": colour } as CSSProperties}>
            <i />
          </div>
        ))}
      </div>
      <div className="news-legend">
        <span className="solid">
          <i />
          {words.solid}
        </span>
        <span className="breathe">
          <i />
          {words.breathe}
        </span>
        <span className="blink">
          <i />
          {words.blink}
        </span>
      </div>
    </>
  );
}

function DisplayOnScreen({ words }: { words: SceneWords }) {
  return (
    <>
      <div className="news-screen">
        <div className="news-oled">
          SOUNDBOARD
          <br />
          VOL 78%
          <div className="news-oled-bar">
            <b />
          </div>
        </div>
        <div className="news-overlay">
          {Array.from({ length: 18 }, (_, i) => (
            <span key={i} />
          ))}
        </div>
        <div className="news-taskbar" />
      </div>
      <div className="news-chips at-bottom">
        <span className="news-chip">{words.never}</span>
        <span className="news-chip">{words.always}</span>
        <span className="news-chip on">{words.withActions}</span>
      </div>
    </>
  );
}

function KnobTimes({ words }: { words: SceneWords }) {
  const knob = (speed: "fast" | "slow", seconds: number, caption: string) => (
    <div className="news-knob">
      <div className={`news-dial ${speed}`}>
        <svg viewBox="0 0 120 120" aria-hidden="true">
          <circle className="track" cx="60" cy="60" r="54" pathLength={100} />
          <circle className="fill" cx="60" cy="60" r="54" pathLength={100} />
        </svg>
        <span className="news-cap" />
      </div>
      <p>
        <b>{words.seconds(seconds)}</b>
        {caption}
      </p>
    </div>
  );
  return (
    <div className="news-knobs">
      {knob("fast", 0.6, words.untilNow)}
      {knob("slow", 1.5, words.asYouSet)}
    </div>
  );
}

const SLOT = 54;

/** Where a tile comes from, as an offset from where it ends */
function offsetFrom(from: number, to: number) {
  const x = ((from % 6) - (to % 6)) * SLOT;
  const y = (Math.floor(from / 6) - Math.floor(to / 6)) * SLOT;
  return { "--from-x": `${x}px`, "--from-y": `${y}px` };
}

function PagesNoGaps({ words }: { words: SceneWords }) {
  const at = (slot: number): CSSProperties => ({ left: (slot % 6) * SLOT, top: Math.floor(slot / 6) * SLOT });
  // The pad at 3 cleared: those after it move back one
  const filled = [0, 1, 2, 4, 5, 6, 7, 8];
  return (
    <>
      <div className="news-grid">
        {Array.from({ length: 12 }, (_, i) => (
          <span key={i} className="news-cell" style={at(i)} />
        ))}
        {filled.map((from, to) => (
          <span
            key={from}
            className={from === 6 ? "news-tile picked" : "news-tile"}
            style={{ ...at(to), ...offsetFrom(from, to) } as CSSProperties}
          />
        ))}
        <span className="news-tile cleared" style={at(3)} />
      </div>
      <div className="news-chips at-bottom">
        <span className="news-chips-label">{words.startFrom}</span>
        <span className="news-chip">1/3</span>
        <span className="news-chip on">2/3</span>
        <span className="news-chip">3/3</span>
      </div>
    </>
  );
}

function Fixes({ fixes }: { fixes: News["fixes"] }) {
  return (
    <ul className="news-fixes">
      {fixes.map((fix, i) => (
        <li key={i} style={{ animationDelay: `${i * 60}ms` }}>
          <CheckIcon />
          <span>{fix}</span>
        </li>
      ))}
    </ul>
  );
}
