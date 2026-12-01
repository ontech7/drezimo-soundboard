import { invoke } from "@tauri-apps/api/core";
import { type PointerEvent as ReactPointerEvent, useCallback, useEffect, useRef, useState } from "react";
import { useTexts } from "../i18n";
import { ChevronLeft, PlayIcon, PlusIcon, StopIcon } from "../icons";
import { type Cut, drawPeaks, MAX_NAME, type OwnSound, soundAudio, soundPeaks, usePlayer } from "../ownSounds";
import { Dialog } from "./PadPicker";

/** The shortest sound the app saves, in seconds */
const SHORTEST = 0.05;
/** The narrowest stretch the wave zooms to, in seconds */
const CLOSEST = 0.25;
/** One bar of the wave every few pixels */
const BAR_WIDTH = 3;
const AMBER = "#ffb020";
/** How long the editor is left still before what it holds is kept, in milliseconds */
const DRAFT_PAUSE = 500;

interface View {
  from: number;
  to: number;
}

/** What the editor was left with */
export interface Draft {
  name: string;
  cut: Cut;
  toVoicemod: boolean;
}

interface Props {
  /** None for the latest recording */
  sound: OwnSound | null;
  /** The whole recording's length, in seconds */
  recorded: number;
  name: string;
  /** Where it was left, to go on from there */
  draft?: Draft;
  voicemod: {
    open: boolean;
    /** The user's own soundboard's name, where the sound goes */
    soundboard: string | null;
  };
  /** For the latest recording, only once the user agrees to lose it */
  onBack: () => void;
  /** Only for a new recording: as it was left, to come back to */
  onRecordAgain?: (draft: Draft) => void;
  /** A line under the title, as for a file of which only the start was kept */
  note?: string;
  onSaved: (id: string, toVoicemod: boolean, onPad: boolean) => void;
  /** What it was left with, a moment after each change and as the editor goes, however it goes */
  onDraft?: (draft: Draft) => void;
}

export function SoundEditor({
  sound,
  recorded,
  name: firstName,
  draft,
  voicemod,
  onBack,
  onRecordAgain,
  note,
  onSaved,
  onDraft,
}: Props) {
  const all = useTexts();
  const texts = all.sounds.editor;
  const [cut, setCut] = useState<Cut>(draft?.cut ?? sound?.cut ?? { start: 0, end: recorded, fade: true, even: true });
  const [name, setName] = useState(draft?.name ?? firstName);
  // A sound kept only here, by choice, stays so unless asked again
  const [toVoicemod, setToVoicemod] = useState(draft?.toVoicemod ?? (sound ? !!sound.voicemod || sound.pending : true));
  const [discarding, setDiscarding] = useState(false);
  const [view, setView] = useState<View>({ from: 0, to: recorded });
  const [peaks, setPeaks] = useState<number[]>([]);
  const [at, setAt] = useState(cut.start);
  const [playing, setPlaying] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [width, setWidth] = useState(0);
  const editor = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const player = usePlayer();
  const source = sound?.id ?? null;
  // For a drag, which reads it between renders
  const cutNow = useRef(cut);
  cutNow.current = cut;
  const left = useRef({ name, cut, toVoicemod });
  left.current = { name, cut, toVoicemod };
  const tell = useRef(onDraft);
  tell.current = onDraft;

  // Not only as it goes: a window destroyed while hidden, or the app quit from the tray, unmounts nothing
  useEffect(() => {
    const timer = window.setTimeout(() => tell.current?.(left.current), DRAFT_PAUSE);
    return () => window.clearTimeout(timer);
  }, [name, cut, toVoicemod]);
  useEffect(() => () => tell.current?.(left.current), []);

  // The wave follows the editor's width; the recording it read goes with it
  useEffect(() => {
    const element = editor.current;
    if (!element) return;
    const observer = new ResizeObserver(() => setWidth(element.clientWidth));
    observer.observe(element);
    return () => {
      observer.disconnect();
      invoke("close_sound").catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (width === 0) return;
    let current = true;
    const timer = window.setTimeout(() => {
      soundPeaks(source, view.from, view.to, Math.max(1, Math.round(width / BAR_WIDTH)))
        .then((read) => {
          if (current) setPeaks(read);
        })
        .catch((reason) => {
          console.error("cannot read the recording", reason);
          setError(texts.unreadable);
        });
    }, 40);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [source, view, width]);

  const span = view.to - view.from;
  const fraction = (seconds: number) => (seconds - view.from) / span;
  const secondsAt = (clientX: number) => {
    const box = editor.current!.getBoundingClientRect();
    return Math.min(recorded, Math.max(0, view.from + ((clientX - box.left) / box.width) * span));
  };

  useEffect(() => {
    if (!canvas.current) return;
    drawPeaks(canvas.current, peaks, AMBER, { from: fraction(cut.start), to: fraction(cut.end) });
  });

  const stop = useCallback(() => {
    player.stop();
    setPlaying(false);
  }, [player]);

  const changeCut = (next: Cut) => {
    stop();
    setCut(next);
  };

  // The playhead follows what plays
  useEffect(() => {
    if (!playing) return;
    let frame = 0;
    const follow = () => {
      const position = player.position();
      if (position !== null) setAt(cut.start + position);
      frame = requestAnimationFrame(follow);
    };
    frame = requestAnimationFrame(follow);
    return () => cancelAnimationFrame(frame);
  }, [playing, player, cut.start]);

  const play = async () => {
    if (playing) {
      stop();
      return;
    }
    const from = at >= cut.start && at < cut.end - 0.02 ? at : cut.start;
    setAt(from);
    try {
      const file = await soundAudio(source, cut);
      const started = await player.play(file, from - cut.start, () => {
        setPlaying(false);
        setAt(cut.start);
      });
      if (started) setPlaying(true);
    } catch (reason) {
      console.error("cannot play the recording", reason);
      setError(texts.unreadable);
    }
  };

  const zoom = (factor: number, around = (view.from + view.to) / 2) => {
    const next = Math.min(recorded, Math.max(CLOSEST, span * factor));
    const ratio = (around - view.from) / span;
    let from = around - next * ratio;
    from = Math.max(0, Math.min(from, recorded - next));
    setView({ from, to: from + next });
  };

  const fit = () => {
    const margin = Math.max((cut.end - cut.start) * 0.08, 0.05);
    const from = Math.max(0, cut.start - margin);
    const to = Math.min(recorded, cut.end + margin);
    setView(to - from >= CLOSEST ? { from, to } : { from, to: Math.min(recorded, from + CLOSEST) });
  };

  const pan = (seconds: number) => {
    const from = Math.max(0, Math.min(view.from + seconds, recorded - span));
    setView({ from, to: from + span });
  };

  const onWheel = (event: React.WheelEvent) => {
    if (event.ctrlKey || event.metaKey) {
      zoom(event.deltaY > 0 ? 1.25 : 0.8, secondsAt(event.clientX));
    } else if (span < recorded) {
      const delta = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.shiftKey ? event.deltaY : 0;
      if (delta !== 0) pan((delta / editor.current!.clientWidth) * span);
    }
  };

  const drag = (edge: "start" | "end") => (event: ReactPointerEvent<HTMLDivElement>) => {
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    stop();
    const { from, to } = view;
    const move = (moved: PointerEvent) => {
      const seconds = Math.min(to, Math.max(from, secondsAt(moved.clientX)));
      const current = cutNow.current;
      const next =
        edge === "start"
          ? { ...current, start: Math.min(seconds, current.end - SHORTEST) }
          : { ...current, end: Math.max(seconds, current.start + SHORTEST) };
      cutNow.current = next;
      setCut(next);
      setAt(next.start);
    };
    const target = event.currentTarget;
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", up);
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", up);
  };

  const seek = (event: ReactPointerEvent<HTMLDivElement>) => {
    stop();
    setAt(secondsAt(event.clientX));
  };

  // Space, I and O, as in video editors, while no field has the focus
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      if (target.closest("input, textarea, select, dialog") || event.metaKey || event.ctrlKey || event.altKey) return;
      if (event.code === "Space") {
        event.preventDefault();
        play();
      } else if (event.code === "KeyI") {
        changeCut({ ...cut, start: Math.min(at, cut.end - SHORTEST) });
      } else if (event.code === "KeyO") {
        changeCut({ ...cut, end: Math.max(at, cut.start + SHORTEST) });
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });

  // The handles go to the first and last moments heard, with a little room around them
  const trim = async () => {
    try {
      const span = await invoke<[number, number] | null>("loud_span_of", { sound: source });
      if (!span) {
        setError(texts.allSilent);
        return;
      }
      const [start, end] = span;
      changeCut({ ...cut, start, end });
      setAt(start);
      const margin = Math.max((end - start) * 0.08, 0.05);
      const from = Math.max(0, start - margin);
      setView({ from, to: Math.min(recorded, Math.max(end + margin, from + CLOSEST)) });
    } catch (reason) {
      console.error("cannot read the recording", reason);
      setError(texts.unreadable);
    }
  };

  const save = async (onPad: boolean, asNew = false) => {
    stop();
    if (!name.trim()) {
      setError(texts.noName);
      return;
    }
    if (cut.end - cut.start < SHORTEST) {
      setError(texts.tooShort);
      return;
    }
    setSaving(true);
    try {
      const id = await invoke<string>("save_own_sound", { edit: { sound: source, name, cut, toVoicemod, asNew } });
      onSaved(id, toVoicemod, onPad);
    } catch (reason) {
      console.error("cannot save the sound", reason);
      setError(texts.notSaved);
      setSaving(false);
    }
  };

  const length = cut.end - cut.start;
  const shownHandle = (seconds: number) => seconds >= view.from - 1e-6 && seconds <= view.to + 1e-6;
  const ticks = Array.from({ length: 7 }, (_, i) => view.from + (span * i) / 6);
  const inVoicemod = !!sound?.voicemod;

  // A recording or a file not saved yet would be gone for good
  const back = () => {
    if (sound) {
      onBack();
    } else {
      stop();
      setDiscarding(true);
    }
  };

  return (
    <div className="sounds-view">
      <div className="sounds-subheader">
        <button type="button" className="button ghost back-button" onClick={back}>
          <ChevronLeft />
          {all.sounds.back}
        </button>
        <h1>{texts.title}</h1>
        {onRecordAgain && (
          <button type="button" className="button secondary" onClick={() => onRecordAgain({ name, cut, toVoicemod })}>
            {texts.again}
          </button>
        )}
      </div>
      {note && <p className="muted editor-note">{note}</p>}

      <section className="card">
        <div ref={editor} className="wave-editor" onPointerDown={seek} onWheel={onWheel} role="group" aria-label={texts.title}>
          <canvas ref={canvas} aria-hidden="true" />
          {shownHandle(at) && <div className="wave-playhead" style={{ left: `${fraction(at) * 100}%` }} />}
          {shownHandle(cut.start) && (
            <div
              className="wave-handle start"
              style={{ left: `${fraction(cut.start) * 100}%` }}
              role="slider"
              aria-label={texts.start}
              aria-valuemin={0}
              aria-valuemax={recorded}
              aria-valuenow={cut.start}
              tabIndex={0}
              onPointerDown={drag("start")}
              onKeyDown={(event) => nudge(event, "start")}
            >
              <b>{all.sounds.seconds(cut.start)}</b>
            </div>
          )}
          {shownHandle(cut.end) && (
            <div
              className="wave-handle end"
              style={{ left: `${fraction(cut.end) * 100}%` }}
              role="slider"
              aria-label={texts.end}
              aria-valuemin={0}
              aria-valuemax={recorded}
              aria-valuenow={cut.end}
              tabIndex={0}
              onPointerDown={drag("end")}
              onKeyDown={(event) => nudge(event, "end")}
            >
              <b>{all.sounds.seconds(cut.end)}</b>
            </div>
          )}
        </div>
        <div className="wave-ruler" aria-hidden="true">
          {ticks.map((tick, i) => (
            <span key={i}>{all.sounds.seconds(tick)}</span>
          ))}
        </div>
        <div className="wave-transport">
          <button type="button" className="button" onClick={play}>
            {playing ? <StopIcon /> : <PlayIcon />}
            {playing ? texts.stop : texts.listen}
          </button>
          <div className="wave-zoom">
            <button
              type="button"
              className="icon-button small"
              aria-label={texts.zoomOut}
              title={texts.zoomOut}
              disabled={span >= recorded}
              onClick={() => zoom(2)}
            >
              <MinusIcon />
            </button>
            <button
              type="button"
              className="icon-button small"
              aria-label={texts.zoomIn}
              title={texts.zoomIn}
              disabled={span <= CLOSEST}
              onClick={() => zoom(0.5, cut.start <= at && at <= cut.end ? at : undefined)}
            >
              <PlusIcon />
            </button>
            <button type="button" className="button ghost" onClick={fit}>
              {texts.zoomFit}
            </button>
            <button type="button" className="button ghost" onClick={trim}>
              {texts.trim}
            </button>
          </div>
          <p className="wave-length">
            {texts.length} <strong>{all.sounds.seconds(length)}</strong>
          </p>
        </div>
        <p className="muted wave-keys">
          <kbd>{texts.space}</kbd> {keysText(texts.keys)}
        </p>
      </section>

      <section className="card sound-form">
        <div className="sound-field">
          <label htmlFor="sound-name">{texts.name}</label>
          <input
            id="sound-name"
            type="text"
            value={name}
            maxLength={MAX_NAME}
            spellCheck={false}
            onChange={(event) => {
              setName(event.target.value);
              setError(null);
            }}
          />
          <Check label={texts.fade} text={texts.fadeText} checked={cut.fade} onChange={(fade) => changeCut({ ...cut, fade })} />
          <Check label={texts.even} text={texts.evenText} checked={cut.even} onChange={(even) => changeCut({ ...cut, even })} />
        </div>
        <div className="sound-field">
          <Check
            label={texts.toVoicemod}
            text={inVoicemod ? texts.replaces : texts.toVoicemodText(voicemod.soundboard)}
            checked={toVoicemod}
            onChange={setToVoicemod}
          />
          {toVoicemod && !voicemod.open && <p className="note">{texts.voicemodClosed}</p>}
        </div>
      </section>

      <div className="sound-actions">
        <p className={error ? "recorder-note failed" : "muted"} role={error ? "alert" : undefined}>
          {error ?? texts.size((length * 48_000 * 4) / 1_000_000)}
        </p>
        {sound && (
          <button type="button" className="button ghost" disabled={saving} onClick={() => save(false, true)}>
            {texts.saveAsNew}
          </button>
        )}
        <button type="button" className="button secondary" disabled={saving} onClick={() => save(false)}>
          {texts.save}
        </button>
        <button type="button" className="button" disabled={saving || !toVoicemod} onClick={() => save(true)}>
          {texts.savePad}
        </button>
      </div>

      {discarding && (
        <Dialog
          label={texts.discard.title}
          title={texts.discard.title}
          subtitle={texts.discard.text}
          className="compact"
          onClose={() => setDiscarding(false)}
        >
          <div className="dialog-body" />
          <footer>
            <p />
            <button type="button" className="button secondary" data-autofocus onClick={() => setDiscarding(false)}>
              {texts.discard.keep}
            </button>
            <button type="button" className="button danger" onClick={onBack}>
              {texts.discard.confirm}
            </button>
          </footer>
        </Dialog>
      )}
    </div>
  );

  /** The arrows move a focused handle by a hundredth of a second, a tenth with Shift */
  function nudge(event: React.KeyboardEvent, edge: "start" | "end") {
    const step = event.shiftKey ? 0.1 : 0.01;
    const by = event.key === "ArrowLeft" ? -step : event.key === "ArrowRight" ? step : 0;
    if (by === 0) return;
    event.preventDefault();
    const next =
      edge === "start"
        ? { ...cut, start: Math.max(0, Math.min(cut.start + by, cut.end - SHORTEST)) }
        : { ...cut, end: Math.min(recorded, Math.max(cut.end + by, cut.start + SHORTEST)) };
    changeCut(next);
    setAt(next.start);
  }
}

/** "{I} {O} set…" with the letters as keys */
function keysText(text: string) {
  return text.split(/(\{[A-Z]\})/).map((part, i) => {
    const key = /^\{([A-Z])\}$/.exec(part);
    return key ? <kbd key={i}>{key[1]}</kbd> : part;
  });
}

function Check(props: { label: string; text: string; checked: boolean; onChange: (checked: boolean) => void }) {
  return (
    <label className="check-row">
      <input type="checkbox" checked={props.checked} onChange={(event) => props.onChange(event.target.checked)} />
      <span>
        {props.label}
        <small>{props.text}</small>
      </span>
    </label>
  );
}

const MinusIcon = () => (
  <svg className="icon" viewBox="0 0 24 24" aria-hidden="true">
    <path d="M5 12h14" />
  </svg>
);
