import { type CSSProperties, type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { type Rgb, rgb } from "../customPages";
import { type Texts, useTexts } from "../i18n";
import { ChevronLeft, ChevronRight } from "../icons";
import { Stage } from "../tour/Tour";
import {
  type BoardShow,
  GROUP_LOOKS,
  groupOf,
  heat,
  monthName,
  showOnBoard,
  TROPHY_GROUPS,
  type TrophyId,
  type Wrapped,
} from "./wrapped";

const PADS = 36;
/** The board forgets the show after 10 s unless told again (src-tauri/src/controller/show.rs) */
const RENEW_EVERY = 5000;
const AMBER: Rgb = [255, 176, 32];
const PURPLE: Rgb = [155, 92, 255];
const GOLD: Rgb = [255, 210, 31];
const RANK_COLOURS: Rgb[] = [
  [255, 138, 31],
  [155, 92, 255],
  [47, 107, 255],
  [36, 200, 224],
  [123, 224, 74],
];
const ALL_TROPHIES = Object.values(TROPHY_GROUPS).reduce((count, group) => count + group.length, 0);

interface Slide {
  key: string;
  title: string;
  lead: string;
  scene: ReactNode;
  board: BoardShow;
}

const pads = (lit: (pad: number) => Rgb | null): (Rgb | null)[] => Array.from({ length: PADS }, (_, pad) => lit(pad));

function slidesOf(wrapped: Wrapped, texts: Texts): Slide[] {
  const words = texts.wrapped;
  const number = (value: number) => new Intl.NumberFormat(words.locale).format(value);
  const month = monthName(wrapped.month, words.locale, false);
  const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);
  const [year, monthNumber] = wrapped.month.split("-").map(Number);
  const before = monthName(monthNumber === 1 ? `${year - 1}-12` : `${year}-${monthNumber - 1}`, words.locale, false);
  const slides: Slide[] = [];

  const change = wrapped.previous ? Math.round(((wrapped.sounds - wrapped.previous) / wrapped.previous) * 100) : null;
  slides.push({
    key: "intro",
    title: words.introTitle(capital(month)),
    lead: `${number(wrapped.sounds)} ${words.soundsPlayed}.`,
    scene: (
      <div className="wrapped-intro">
        <p className="wrapped-big">{number(wrapped.sounds)}</p>
        <p className="wrapped-caption">{words.soundsPlayed}</p>
        <div className="wrapped-facts">
          <Fact value={number(wrapped.activeDays)} label={words.daysUsed} />
          <Fact value={number(wrapped.bestStreak)} label={words.longestRun} />
          {change !== null && <Fact value={`${change > 0 ? "+" : ""}${change}%`} label={words.versus(before)} />}
        </div>
      </div>
    ),
    board: {
      leds: pads((pad) => (((pad % 6) + Math.floor(pad / 6)) % 3 === 0 ? AMBER : null)),
      blink: [],
      heading: words.board.wrapped,
      name: capital(monthName(wrapped.month, words.locale)),
      detail: words.board.sounds(number(wrapped.sounds)),
    },
  });

  const top = wrapped.topSounds.filter((sound) => sound.name);
  if (top.length > 0) {
    slides.push({
      key: "top",
      title: words.topTitle,
      lead: words.topLead(top[0].name),
      scene: (
        <ol className="wrapped-top">
          {top.map((sound, rank) => (
            <li key={sound.id} style={{ "--tint": rgb(RANK_COLOURS[rank]) } as CSSProperties}>
              <span className="rank">{rank + 1}</span>
              <span className="bar">
                <i style={{ width: `${(sound.count / top[0].count) * 100}%` }} />
                <span className="name">{sound.name}</span>
              </span>
              <span className="count">{number(sound.count)}</span>
            </li>
          ))}
        </ol>
      ),
      board: {
        leds: pads((pad) => (pad < top.length ? RANK_COLOURS[pad] : null)),
        blink: [0],
        heading: words.board.top,
        name: top[0].name,
        detail: words.board.times(number(top[0].count)),
      },
    });
  }

  const most = Math.max(0, ...wrapped.pads);
  if (most > 0) {
    const pad = wrapped.pads.indexOf(most);
    slides.push({
      key: "heat",
      title: words.heatTitle,
      lead: words.heatLead(pad + 1, number(most)),
      scene: (
        <div className="wrapped-heat">
          <div className="wrapped-heat-grid">
            {wrapped.pads.map((presses, index) => {
              const colour = heat(presses, most);
              return (
                <span key={index} style={colour ? ({ "--heat": rgb(colour) } as CSSProperties) : undefined}>
                  {presses > 0 ? number(presses) : ""}
                </span>
              );
            })}
          </div>
          <div className="wrapped-heat-side">
            <p className="muted">{words.heatText}</p>
            <p className="wrapped-scale">
              {words.little} <i /> {words.aLot}
            </p>
          </div>
        </div>
      ),
      board: {
        leds: wrapped.pads.map((presses) => heat(presses, most)),
        blink: [pad],
        heading: words.board.heat,
        name: words.board.pad(pad + 1),
        detail: words.board.times(number(most)),
      },
    });
  }

  const loudest = Math.max(0, ...wrapped.days);
  if (loudest > 0) {
    const day = wrapped.days.indexOf(loudest);
    const hour = wrapped.hours.indexOf(Math.max(...wrapped.hours));
    const date = new Date(year, monthNumber - 1, day + 1);
    const dayName = capital(new Intl.DateTimeFormat(words.locale, { weekday: "long", day: "numeric" }).format(date));
    // Monday first
    const offset = (new Date(year, monthNumber - 1, 1).getDay() + 6) % 7;
    const peak = Math.max(...wrapped.hours);
    slides.push({
      key: "when",
      title: words.whenTitle,
      lead: words.whenLead(dayName, number(loudest), `${String(hour).padStart(2, "0")}:00`),
      scene: (
        <div className="wrapped-when">
          <div className="wrapped-calendar">
            {words.weekdays.map((name, index) => (
              <span key={`d${index}`} className="weekday">
                {name}
              </span>
            ))}
            {Array.from({ length: offset }, (_, index) => (
              <span key={`b${index}`} />
            ))}
            {wrapped.days.map((sounds, index) => (
              <span
                key={index}
                className={index === day ? "day best" : "day"}
                style={{ "--level": `${Math.round((sounds / loudest) * 100)}%` } as CSSProperties}
              >
                {index + 1}
              </span>
            ))}
          </div>
          <div className="wrapped-hours">
            <div className="bars">
              {wrapped.hours.map((sounds, index) => (
                <i
                  key={index}
                  className={sounds === peak ? "peak" : undefined}
                  style={{ height: `${Math.max(3, (sounds / peak) * 100)}%` }}
                />
              ))}
            </div>
            <div className="axis">
              {wrapped.hours.map((_, at) => (
                <span key={at}>{at % 6 === 0 || at === 23 ? at : ""}</span>
              ))}
            </div>
          </div>
        </div>
      ),
      board: {
        leds: pads((pad) => {
          const value = wrapped.days[pad] ?? 0;
          if (pad >= wrapped.days.length || value === 0) return null;
          const level = 0.15 + (value / loudest) * 0.85;
          return AMBER.map((channel) => Math.round(channel * level)) as Rgb;
        }),
        blink: [day],
        heading: words.board.day,
        name: dayName,
        detail: words.board.sounds(number(loudest)),
      },
    });
  }

  const rest: [number, string][] = [
    [wrapped.voices, words.voicesLoaded],
    [wrapped.macros, words.macrosRun],
    [wrapped.knobSteps, words.knobSteps],
    [wrapped.recorded, words.ownSounds],
    [wrapped.replays, words.replays],
    [wrapped.tasks, words.tasks],
    [wrapped.games, words.games],
  ];
  if (rest.some(([value]) => value > 0)) {
    const voice = wrapped.topVoices[0];
    slides.push({
      key: "rest",
      title: words.restTitle,
      lead: voice?.name ? words.restLead(voice.name) : words.restLeadNoVoice,
      scene: (
        <div className="wrapped-facts wide">
          {rest.map(([value, label]) => (
            <Fact key={label} value={number(value)} label={label} />
          ))}
        </div>
      ),
      board: {
        leds: pads((pad) => (pad < 18 ? (pad % 6 < 4 ? PURPLE : null) : pad % 6 < 3 ? AMBER : null)),
        blink: [],
        heading: voice?.name ? words.board.voice : words.board.rest,
        name: voice?.name ?? words.board.sounds(number(wrapped.sounds)),
        detail: voice?.name ? words.board.times(number(voice.count)) : "",
      },
    });
  }

  if (wrapped.newTrophies.length > 0) {
    const shown = wrapped.newTrophies.slice(0, 6);
    slides.push({
      key: "trophies",
      title: words.trophiesTitle,
      lead: words.trophiesLead(wrapped.newTrophies.length, wrapped.trophies, ALL_TROPHIES),
      scene: (
        <div className="wrapped-trophies">
          {shown.map((trophy) => (
            <TrophyCard key={trophy} trophy={trophy} won fresh />
          ))}
          {wrapped.newTrophies.length > shown.length && <p className="muted">+{wrapped.newTrophies.length - shown.length}</p>}
        </div>
      ),
      board: {
        leds: pads((pad) => (pad < wrapped.trophies ? GOLD : null)),
        blink: Array.from({ length: wrapped.newTrophies.length }, (_, index) => wrapped.trophies - 1 - index).filter(
          (pad) => pad >= 0 && pad < PADS
        ),
        heading: words.board.trophies,
        name: words.names[wrapped.newTrophies[0]][0],
        detail: `${wrapped.trophies}/${ALL_TROPHIES}`,
      },
    });
  }

  slides.push({
    key: "outro",
    title: words.outroTitle,
    lead: words.outroLead(number(wrapped.sounds), wrapped.activeDays),
    scene: (
      <div className="wrapped-intro">
        <p className="wrapped-big closing">{capital(month)}</p>
        <div className="wrapped-facts">
          <Fact value={number(wrapped.sounds)} label={words.soundsPlayed} />
          <Fact value={number(wrapped.activeDays)} label={words.daysUsed} />
          {wrapped.trophies > 0 && <Fact value={`${wrapped.trophies}/${ALL_TROPHIES}`} label={words.trophies} />}
        </div>
      </div>
    ),
    board: {
      leds: pads(() => AMBER),
      blink: [],
      heading: words.board.bye,
      name: capital(month),
      detail: words.board.sounds(number(wrapped.sounds)),
    },
  });
  return slides;
}

function Fact({ value, label }: { value: string; label: string }) {
  return (
    <div className="wrapped-fact">
      <b>{value}</b>
      <span>{label}</span>
    </div>
  );
}

export function TrophyCard({ trophy, won, fresh, note }: { trophy: TrophyId; won: boolean; fresh?: boolean; note?: string }) {
  const words = useTexts().wrapped;
  const look = GROUP_LOOKS[groupOf(trophy)];
  const [name, how] = words.names[trophy];
  const classes = ["trophy", won ? "won" : "locked", fresh ? "fresh" : ""].filter(Boolean).join(" ");
  return (
    <div className={classes} style={{ "--tint": rgb(look.colour) } as CSSProperties}>
      <span className="trophy-icon">{look.icon}</span>
      <span className="trophy-text">
        <b>{name}</b>
        <span>{how}</span>
        {note && <small>{note}</small>}
      </span>
    </div>
  );
}

/** The month's Wrapped, slide by slide as the news, with the board showing each of them meanwhile */
export function WrappedDialog({ wrapped, onClose }: { wrapped: Wrapped; onClose: () => void }) {
  const texts = useTexts();
  const words = texts.wrapped;
  const slides = slidesOf(wrapped, texts);
  const [page, setPage] = useState(0);
  const dialog = useRef<HTMLDialogElement>(null);
  const next = useRef<HTMLButtonElement>(null);
  const [opener] = useState(() => document.activeElement as HTMLElement | null);
  const slide = slides[Math.min(page, slides.length - 1)];
  const last = page >= slides.length - 1;

  useEffect(() => {
    dialog.current?.showModal();
    next.current?.focus();
    return () => {
      showOnBoard(null);
      if (opener?.isConnected) opener.focus();
      else document.querySelector<HTMLElement>("main")?.focus();
    };
  }, [opener]);

  // Hidden or minimised, the window gives the board back; shown again, it takes it again
  const [away, setAway] = useState(false);
  useEffect(() => {
    const seen = () => setAway(document.visibilityState !== "visible");
    const back = () => setAway(false);
    document.addEventListener("visibilitychange", seen);
    window.addEventListener("focus", back);
    return () => {
      document.removeEventListener("visibilitychange", seen);
      window.removeEventListener("focus", back);
    };
  }, []);

  // Told again and again: a window gone leaves the board as it was within seconds
  const board = JSON.stringify(slide.board);
  useEffect(() => {
    if (away) {
      showOnBoard(null);
      return;
    }
    const show = JSON.parse(board) as BoardShow;
    showOnBoard(show);
    const timer = window.setInterval(() => showOnBoard(show), RENEW_EVERY);
    return () => window.clearInterval(timer);
  }, [board, away]);

  const go = (to: number) => setPage(Math.max(0, Math.min(slides.length - 1, to)));
  const onKeyDown = (event: KeyboardEvent<HTMLDialogElement>) => {
    if (event.key === "ArrowRight") go(page + 1);
    else if (event.key === "ArrowLeft") go(page - 1);
    else return;
    event.preventDefault();
  };

  return (
    <dialog
      ref={dialog}
      className="tour wrapped-dialog"
      aria-labelledby="wrapped-title"
      onKeyDown={onKeyDown}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <header>
        <span className="news-version">
          <span className="dot wrapped-dot" />
          {words.title(monthName(wrapped.month, words.locale, false))}
        </span>
        <div className="tour-dots">
          {slides.map((other, index) => (
            <button
              key={other.key}
              type="button"
              className={index < page ? "seen" : undefined}
              aria-label={texts.tour.goTo(index + 1)}
              aria-current={index === page ? "step" : undefined}
              onClick={() => go(index)}
            >
              <span />
            </button>
          ))}
        </div>
        <button type="button" className="tour-skip" onClick={onClose}>
          {texts.close}
        </button>
      </header>

      <Stage>
        <div key={slide.key} className="tour-scene wrapped-scene">
          {slide.scene}
        </div>
      </Stage>

      <div className="tour-text" aria-live="polite">
        <p className="tour-counter">{texts.tour.counter(page + 1, slides.length)}</p>
        <h2 id="wrapped-title">{slide.title}</h2>
        <p className="muted">
          {slide.lead}
          {wrapped.imported && slide.key === "intro" && <span className="wrapped-imported"> {words.imported}</span>}
        </p>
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
