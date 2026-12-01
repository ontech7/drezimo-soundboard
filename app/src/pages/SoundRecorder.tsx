import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { useTexts } from "../i18n";
import { SearchSelect } from "../SearchSelect";
import { ChevronLeft } from "../icons";
import {
  type Devices,
  type Kind,
  minutes,
  type RecorderChoices,
  type Sources,
  saveChoices,
  savedChoices,
  useMeters,
} from "../ownSounds";
import { Dialog } from "./PadPicker";

const SOURCES: Sources[] = ["computer", "microphone", "both"];
/** Bars of the live wave kept on screen, one per meter */
const LIVE_BARS = 240;
/** A source that has heard nothing for this long may lack the system's permission */
const SILENT_HINT_MS = 6000;
const MAC = navigator.userAgent.includes("Mac");

/** A level as the meters show it: 50 dB of range, so a quiet voice still moves them */
function shown(level: number): number {
  if (level <= 0) return 0;
  return Math.max(0, Math.min(1, 1 + (20 * Math.log10(level)) / 50));
}

interface Props {
  onBack: () => void;
  /** The recording is kept: its length in seconds. Also once the recorder is gone, for one left while recording */
  onRecorded: (seconds: number, sources: Sources) => void;
  /** While it records, the window asks before leaving the page */
  onRecording: (recording: boolean) => void;
}

export function SoundRecorder({ onBack, onRecorded, onRecording }: Props) {
  const all = useTexts();
  const texts = all.sounds.recorder;
  const [choices, setChoices] = useState<RecorderChoices>(savedChoices);
  const [devices, setDevices] = useState<Devices | null>(null);
  const [failed, setFailed] = useState<Partial<Record<Kind, string>>>({});
  const [recording, setRecording] = useState(false);
  const [busy, setBusy] = useState(false);
  // The sources are starting: recording now would keep nothing
  const [opening, setOpening] = useState(true);
  const [error, setError] = useState<string | null>(null);
  // Bumped to open the sources again, as after a recording that kept nothing
  const [opened, setOpened] = useState(0);
  const meters = useMeters();
  const live = useRef<number[]>([]);
  const canvas = useRef<HTMLCanvasElement>(null);
  const alive = useRef(true);
  const openings = useRef(0);
  // For the calls that end later, in the language shown then
  const textsNow = useRef(texts);
  textsNow.current = texts;
  const choicesNow = useRef(choices);
  choicesNow.current = choices;
  const back = useRef(onBack);
  back.current = onBack;
  const recorded = useRef(onRecorded);
  recorded.current = onRecorded;
  const recordingNow = useRef(recording);
  recordingNow.current = recording;
  const heardAt = useRef<Record<Kind, number>>({ microphone: Date.now(), computer: Date.now() });
  const [silent, setSilent] = useState<Kind[]>([]);

  const computerAudio = devices?.computerAudio ?? true;
  const sources: Sources = !computerAudio && choices.sources !== "microphone" ? "microphone" : choices.sources;
  const kinds: Kind[] = sources === "both" ? ["microphone", "computer"] : [sources];
  const sourcesNow = useRef(sources);
  sourcesNow.current = sources;

  // Closing the window stops the sources: the page goes back to the list, or to the editor with what was recorded
  useEffect(() => {
    const closed = listen("window-closed", () => {
      if (!recordingNow.current) back.current();
    });
    const kept = listen<number | null>("recording-kept", ({ payload }) => {
      if (payload === null) back.current();
      else recorded.current(payload, sourcesNow.current);
    });
    return () => {
      for (const unlisten of [closed, kept]) unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (!recording) return;
    onRecording(true);
    return () => onRecording(false);
  }, [recording]);

  const deviceList = (kind: Kind) => (kind === "microphone" ? devices?.microphones : devices?.outputs) ?? [];
  const suggested = (kind: Kind) => deviceList(kind).find((device) => device.suggested)?.id ?? null;
  // Voicemod's own microphone carries the voice as the others hear it
  const voicemodMicrophone = deviceList("microphone").find((device) => /voicemod/i.test(device.name))?.id ?? null;
  // Only with another microphone to go back to; the one picked before comes back
  const otherMicrophone = deviceList("microphone").some((device) => !/voicemod/i.test(device.name));
  const microphoneBefore = useRef<string | null>(null);
  const withVoice = (on: boolean) => {
    if (on) microphoneBefore.current = choices.microphone;
    choose({ ...choices, microphone: on ? voicemodMicrophone : microphoneBefore.current });
  };

  const choose = (next: RecorderChoices) => {
    setChoices(next);
    saveChoices(next);
  };

  useEffect(() => {
    alive.current = true;
    invoke<Devices>("recording_devices")
      .then((found) => {
        // A device chosen once and no longer connected: back to the system's
        setChoices((current) => {
          const has = (list: Devices["microphones"], id: string | null) => !!list.find((device) => device.id === id);
          const next = {
            ...current,
            microphone: has(found.microphones, current.microphone) ? current.microphone : null,
            output: has(found.outputs, current.output) ? current.output : null,
          };
          if (next.microphone !== current.microphone || next.output !== current.output) saveChoices(next);
          return next;
        });
        setDevices(found);
      })
      .catch((reason) => setError(textsNow.current.cannot(String(reason))));
    return () => {
      alive.current = false;
      // Left while recording: what it has goes to the editor
      invoke<number | null>("close_recorder")
        .then((seconds) => {
          if (seconds !== null) recorded.current(seconds, sourcesNow.current);
        })
        .catch(() => {});
    };
  }, []);

  const microphone = choices.microphone;
  const output = choices.output;
  useEffect(() => {
    if (!devices) return;
    const level = (kind: Kind) => (kind === "microphone" ? choices.microphoneLevel : choices.computerLevel) / 100;
    const asked = kinds.map((kind) => ({
      kind,
      device: (kind === "microphone" ? microphone : output) ?? suggested(kind),
      gain: level(kind),
    }));
    setFailed({});
    setSilent([]);
    setOpening(true);
    heardAt.current = { microphone: Date.now(), computer: Date.now() };
    const opened = ++openings.current;
    invoke<[Kind, string][]>("open_recorder", { sources: asked })
      .then((refused) => {
        // Closed meanwhile: what just opened would stay open
        if (!alive.current) {
          invoke("close_recorder").catch(() => {});
        } else if (opened === openings.current) {
          setFailed(Object.fromEntries(refused));
          // A level moved while the sources were starting
          const now = choicesNow.current;
          for (const kind of kinds) {
            const gain = (kind === "microphone" ? now.microphoneLevel : now.computerLevel) / 100;
            invoke("set_recorder_gain", { kind, gain }).catch(() => {});
          }
        }
      })
      .catch((reason) => setError(textsNow.current.cannot(String(reason))))
      .finally(() => {
        if (opened === openings.current) setOpening(false);
      });
    // The levels change on their own, without opening the sources again
  }, [devices, sources, microphone, output, opened]);

  // The live wave, and a hint for a source that stays silent
  useEffect(() => {
    if (!meters) return;
    // A source that stopped on its own, as a device unplugged, stays so until opened again
    const lost = meters.failed?.[0];
    if (lost && !failed[lost]) setFailed((current) => ({ ...current, [lost]: "lost" }));
    const now = Date.now();
    for (const kind of kinds) {
      const level = meters[kind];
      if (level !== null && level > 0.0005) heardAt.current[kind] = now;
    }
    const quiet = kinds.filter((kind) => now - heardAt.current[kind] > SILENT_HINT_MS && !failed[kind]);
    if (quiet.join() !== silent.join()) setSilent(quiet);
    if (meters.seconds !== null) {
      const level = Math.max(...kinds.map((kind) => meters[kind] ?? 0));
      live.current.push(shown(level));
      if (live.current.length > LIVE_BARS) live.current.shift();
    }
    drawLive(canvas.current, live.current, meters.seconds !== null);
    if (meters.full && recording && !busy) toggle();
  }, [meters]);

  const toggle = async () => {
    if (busy) return;
    setError(null);
    if (!recording) {
      if (await invoke<boolean>("start_recording")) {
        live.current = [];
        setRecording(true);
      }
      return;
    }
    setRecording(false);
    setBusy(true);
    try {
      const seconds = await invoke<number>("stop_recording");
      onRecorded(seconds, sources);
    } catch {
      setError(texts.nothing);
      setOpened((count) => count + 1);
    } finally {
      setBusy(false);
    }
  };

  const setLevel = (kind: Kind, percent: number) => {
    choose(kind === "microphone" ? { ...choices, microphoneLevel: percent } : { ...choices, computerLevel: percent });
    invoke("set_recorder_gain", { kind, gain: percent / 100 }).catch(() => {});
  };

  /**
   * Under a source's meter: why it cannot record, or why it may stay still. On Windows what the computer plays needs no
   * permission, and its loopback sends nothing at all while nothing plays.
   */
  const note = (kind: Kind, level: number | null): string | null => {
    const reason = failed[kind];
    if (reason) return texts.cannot(texts.reasons[reason] ?? reason);
    const nothingPlays = kind === "computer" && !MAC;
    if (level === null) return nothingPlays ? texts.silent : texts.starting;
    if (silent.includes(kind)) return nothingPlays ? texts.silent : texts.permission;
    return null;
  };

  const seconds = recording ? (meters?.seconds ?? 0) : 0;

  return (
    <div className="sounds-view">
      <div className="sounds-subheader">
        <button type="button" className="button ghost back-button" onClick={onBack} disabled={recording || busy}>
          <ChevronLeft />
          {all.sounds.back}
        </button>
        <h1>{texts.title}</h1>
      </div>

      <section className="card">
        <h2>{texts.what}</h2>
        <div className="recorder-sources" role="radiogroup" aria-label={texts.what}>
          {SOURCES.map((option) => {
            const unavailable = option !== "microphone" && !computerAudio;
            return (
              <button
                key={option}
                type="button"
                role="radio"
                aria-checked={sources === option}
                className={sources === option ? "recorder-source on" : "recorder-source"}
                disabled={recording || busy || unavailable}
                title={unavailable ? texts.noComputerAudio : undefined}
                onClick={() => choose({ ...choices, sources: option })}
              >
                <SourceIcon source={option} />
                <span>
                  <strong>{texts.sources[option].name}</strong>
                  <span className="muted">{unavailable ? texts.noComputerAudio : texts.sources[option].text}</span>
                </span>
              </button>
            );
          })}
        </div>
        <div className="recorder-inputs">
          {kinds.map((kind) => {
            const name = kind === "microphone" ? texts.microphone : texts.computer;
            const level = meters?.[kind] ?? null;
            const percent = kind === "microphone" ? choices.microphoneLevel : choices.computerLevel;
            const chosen = (kind === "microphone" ? choices.microphone : choices.output) ?? suggested(kind);
            const effects =
              kind === "microphone" && /voicemod/i.test(deviceList(kind).find((device) => device.id === chosen)?.name ?? "");
            const shownNote = note(kind, level) ?? (effects ? texts.voicemodMicrophone : null);
            return (
              <div key={kind} className="recorder-input">
                <label htmlFor={`device-${kind}`}>{name}</label>
                <SearchSelect
                  id={`device-${kind}`}
                  label={name}
                  options={deviceList(kind).map((device) => ({
                    value: device.id,
                    label: device.default ? texts.systemDefault(device.name) : device.name,
                  }))}
                  value={chosen ?? ""}
                  placeholder={texts.noDevice}
                  disabled={recording || busy || !devices || deviceList(kind).length === 0}
                  onChange={(device) =>
                    choose(kind === "microphone" ? { ...choices, microphone: device } : { ...choices, output: device })
                  }
                />
                <div className="level-meter" role="meter" aria-label={texts.level(name)} aria-valuenow={level ?? 0}>
                  <i style={{ width: `${shown(level ?? 0) * 100}%` }} />
                </div>
                <input
                  type="range"
                  min={0}
                  max={200}
                  step={5}
                  value={percent}
                  aria-label={texts.level(name)}
                  title={`${percent}%`}
                  onChange={(event) => setLevel(kind, Number(event.target.value))}
                />
                {kind === "microphone" && voicemodMicrophone && otherMicrophone && (
                  <label className="check-row recorder-voice">
                    <input
                      type="checkbox"
                      checked={effects}
                      disabled={recording || busy}
                      onChange={(event) => withVoice(event.target.checked)}
                    />
                    <span>{texts.withVoice}</span>
                  </label>
                )}
                {shownNote && <p className={failed[kind] ? "recorder-note failed" : "recorder-note"}>{shownNote}</p>}
              </div>
            );
          })}
        </div>
        {sources === "both" && <p className="recorder-hint">{texts.headphones}</p>}
      </section>

      <section className="card recorder-stage">
        <canvas ref={canvas} className="recorder-live" aria-hidden="true" />
        <p className="recorder-timer" aria-live="off">
          {recording && <span className="recording-dot" />}
          {minutes(seconds)} <small>/ {texts.max}</small>
        </p>
        <button
          type="button"
          className={recording ? "record-button on" : "record-button"}
          aria-label={recording ? texts.stopRecording : texts.record}
          title={recording ? texts.stopRecording : texts.record}
          disabled={busy || (!recording && (opening || kinds.every((kind) => failed[kind])))}
          onClick={toggle}
        >
          <i />
        </button>
        <p className={error ? "recorder-note failed" : "muted"} role={error ? "alert" : undefined}>
          {error ?? (recording ? texts.recordingHint : texts.hint)}
        </p>
      </section>
    </div>
  );
}

/** Asked before leaving the Sounds page while it records: stopped, the recording waits there in the editor */
export function LeaveRecordingDialog({ onStay, onStop }: { onStay: () => void; onStop: () => void }) {
  const texts = useTexts().sounds.recorder.leaving;
  return (
    <Dialog label={texts.title} title={texts.title} subtitle={texts.text} className="compact" onClose={onStay}>
      <div className="dialog-body" />
      <footer>
        <p />
        <button type="button" className="button secondary" onClick={onStop}>
          {texts.stop}
        </button>
        <button type="button" className="button" data-autofocus onClick={onStay}>
          {texts.keep}
        </button>
      </footer>
    </Dialog>
  );
}

function drawLive(canvas: HTMLCanvasElement | null, levels: number[], recording: boolean) {
  if (!canvas) return;
  const ratio = window.devicePixelRatio || 1;
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  canvas.width = Math.round(width * ratio);
  canvas.height = Math.round(height * ratio);
  const context = canvas.getContext("2d");
  if (!context) return;
  context.scale(ratio, ratio);
  const bar = width / LIVE_BARS;
  context.fillStyle = recording ? "#ff8a94" : "#3a3a42";
  // The newest on the right, the line in the middle while nothing has been heard yet
  const start = LIVE_BARS - levels.length;
  for (let i = 0; i < LIVE_BARS; i++) {
    const level = i >= start ? levels[i - start] : 0;
    const tall = Math.max(1.5, level * (height - 8));
    context.fillRect(i * bar + bar * 0.15, (height - tall) / 2, Math.max(1, bar * 0.7), tall);
  }
}

function SourceIcon({ source }: { source: Sources }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true">
      {source === "microphone" && (
        <>
          <rect x="9" y="3" width="6" height="11" rx="3" />
          <path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21" />
        </>
      )}
      {source === "computer" && (
        <>
          <rect x="3" y="4" width="18" height="12" rx="2" />
          <path d="M8 20h8M12 16v4" />
        </>
      )}
      {source === "both" && (
        <>
          <rect x="5" y="3" width="5" height="9" rx="2.5" />
          <path d="M2.5 10a5 5 0 0 0 10 0M7.5 15v3" />
          <rect x="14" y="9" width="8" height="6" rx="1" />
          <path d="M16 19h4M18 15v4" />
        </>
      )}
    </svg>
  );
}
