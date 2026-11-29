import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { Segmented, Toggle } from "../controls";
import { useTexts } from "../i18n";
import { ReplayIcon } from "../icons";
import { type Devices, drawPeaks, keyCaps, replayMemory, useReplayState } from "../ownSounds";
import { REPLAY_LENGTHS, type ReplaySettings, type ReplaySources, type SettingsView, saveSettings } from "../settings";
import { Dialog } from "./PadPicker";

const MAC = navigator.userAgent.includes("Mac");
const LIVE_BARS = 90;
const LIVE_EVERY_MS = 400;
/** The latest share of the strip, in red: what a save would end on */
const LATEST = 0.1;

/** `{word}` in a sentence, in bold */
function emphasised(sentence: string): ReactNode[] {
  return sentence.split(/\{([^}]+)\}/).map((part, i) => (i % 2 ? <strong key={i}>{part}</strong> : part));
}

/** The Sounds page's card: the instant replay's switch, what it keeps, how to save it */
export function ReplayCard({ settings, onOpenBoard }: { settings: SettingsView; onOpenBoard: () => void }) {
  const all = useTexts();
  const texts = all.sounds.replay;
  const replay = settings.replay;
  const state = useReplayState();
  const [devices, setDevices] = useState<Devices | null>(null);
  const [choosing, setChoosing] = useState(false);
  const [taken, setTaken] = useState(false);

  const change = (next: Partial<ReplaySettings>) => saveSettings({ ...settings, replay: { ...replay, ...next } });

  useEffect(() => {
    invoke<Devices>("recording_devices")
      .then(setDevices)
      .catch(() => {});
  }, []);

  useEffect(() => {
    const unlisten = listen<{ taken: boolean }>("shortcut", (event) => setTaken(event.payload.taken));
    invoke<{ taken: boolean }>("shortcut_state")
      .then((current) => setTaken(current.taken))
      .catch(() => {});
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  const kinds = replay.sources === "both" ? (["microphone", "computer"] as const) : ([replay.sources] as const);
  const computerAudio = devices?.computerAudio ?? true;
  const failed = state?.failed ?? [];
  const megabytes = replayMemory(replay.seconds, replay.sources) / 1_000_000;

  return (
    <section className="card replay-card">
      <div className="replay-head">
        <span className="replay-icon" aria-hidden="true">
          <ReplayIcon />
        </span>
        <div>
          <h2>{texts.title}</h2>
          <p className="muted">{texts.text}</p>
        </div>
        <Toggle label={texts.title} checked={replay.enabled} onChange={(enabled) => change({ enabled })} />
      </div>

      {replay.enabled && (
        <>
          <div className="replay-live">
            <span className="replay-last">
              <i aria-hidden="true" />
              {texts.last(texts.length(replay.seconds))}
            </span>
            <LiveWave on={state?.on ?? false} />
            <button type="button" className="button" onClick={() => invoke("save_replay_now").catch(() => {})}>
              {texts.save}
            </button>
            {replay.shortcut.enabled && <Keys keys={replay.shortcut.keys} />}
          </div>
          {failed.map(([kind, reason]) => (
            <p key={kind} className="recorder-note failed" role="alert">
              {texts.cannot(all.sounds.recorder.sources[kind].name, all.sounds.recorder.reasons[reason] ?? reason)}
            </p>
          ))}

          <div className="replay-grid">
            <div>
              <p className="replay-label">{texts.howLong}</p>
              <Segmented
                label={texts.howLong}
                options={REPLAY_LENGTHS.map((seconds) => ({ value: seconds, label: texts.length(seconds) }))}
                value={replay.seconds}
                onChange={(seconds) => change({ seconds })}
              />
              <p className="muted replay-note">{texts.memory(megabytes)}</p>
            </div>
            <div>
              <p className="replay-label">{texts.keeps}</p>
              <Segmented<ReplaySources>
                label={texts.keeps}
                options={(["computer", "microphone", "both"] as const)
                  .filter((sources) => computerAudio || sources === "microphone")
                  .map((sources) => ({ value: sources, label: texts.sources[sources] }))}
                value={replay.sources}
                onChange={(sources) => change({ sources })}
              />
              <div className="replay-devices">
                {kinds.map((kind) => {
                  const list = (kind === "microphone" ? devices?.microphones : devices?.outputs) ?? [];
                  const chosen = kind === "microphone" ? replay.microphone : replay.output;
                  const suggested = list.find((device) => device.suggested)?.id ?? "";
                  return (
                    <select
                      key={kind}
                      aria-label={all.sounds.recorder[kind]}
                      value={chosen ?? suggested}
                      onChange={(event) => {
                        // The suggested one stays the system's choice, so it follows a change of the default
                        const device = event.target.value === suggested ? null : event.target.value;
                        change(kind === "microphone" ? { microphone: device } : { output: device });
                      }}
                    >
                      {list.map((device) => (
                        <option key={device.id} value={device.id}>
                          {device.default ? all.sounds.recorder.systemDefault(device.name) : device.name}
                        </option>
                      ))}
                    </select>
                  );
                })}
              </div>
            </div>
            <div>
              <p className="replay-label">{texts.then}</p>
              <Segmented
                label={texts.then}
                options={[
                  { value: "keep", label: texts.keep },
                  { value: "send", label: texts.send },
                ]}
                value={replay.send ? "send" : "keep"}
                onChange={(then) => change({ send: then === "send" })}
              />
              <p className="muted replay-note">{texts.trimmed}</p>
            </div>
            <div>
              <p className="replay-label">{texts.shortcut}</p>
              <div className="replay-shortcut">
                <Toggle
                  label={texts.shortcut}
                  checked={replay.shortcut.enabled}
                  onChange={(enabled) => change({ shortcut: { ...replay.shortcut, enabled } })}
                />
                <Keys keys={replay.shortcut.keys} />
                <button type="button" className="button secondary" onClick={() => setChoosing(true)}>
                  {texts.change}
                </button>
              </div>
              {taken && replay.shortcut.enabled ? (
                <p className="recorder-note failed replay-note">{texts.taken}</p>
              ) : (
                <p className="muted replay-note">{texts.shortcutText}</p>
              )}
            </div>
          </div>

          <p className="muted replay-elsewhere">
            {emphasised(texts.elsewhere)}{" "}
            <button type="button" className="link-button" onClick={onOpenBoard}>
              {texts.openDrezimo}
            </button>
          </p>
        </>
      )}

      {choosing && (
        <ShortcutDialog
          current={replay.shortcut.keys}
          onClose={() => setChoosing(false)}
          onPick={(keys) => {
            change({ shortcut: { enabled: true, keys } });
            setChoosing(false);
          }}
        />
      )}
    </section>
  );
}

function Keys({ keys }: { keys: string }) {
  const shift = useTexts().sounds.replay.shift;
  return (
    <span className="key-caps">
      {keyCaps(keys, MAC, shift).map((cap) => (
        <kbd key={cap}>{cap}</kbd>
      ))}
    </span>
  );
}

/** The last seconds as they come, the latest in red */
function LiveWave({ on }: { on: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    if (!on) return;
    let alive = true;
    const draw = () =>
      invoke<number[]>("replay_peaks", { count: LIVE_BARS })
        .then((peaks) => {
          if (alive && canvas.current) {
            drawPeaks(
              canvas.current,
              peaks.map((peak) => Math.min(255, peak * 255)),
              "#ff5f6d",
              { from: 1 - LATEST, to: 1 }
            );
          }
        })
        .catch(() => {});
    draw();
    const timer = window.setInterval(draw, LIVE_EVERY_MS);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [on]);
  return <canvas ref={canvas} className="replay-wave" aria-hidden="true" />;
}

const MODIFIERS: Record<string, string> = {
  ControlLeft: "Ctrl",
  ControlRight: "Ctrl",
  AltLeft: "Alt",
  AltRight: "Alt",
  ShiftLeft: "Shift",
  ShiftRight: "Shift",
  MetaLeft: MAC ? "Cmd" : "Win",
  MetaRight: MAC ? "Cmd" : "Win",
};

type Problem = "invalid" | "tooMany" | "taken";

/** Takes the keys pressed together, up to three, and tells whether the system lets the app have them */
function ShortcutDialog(props: { current: string; onClose: () => void; onPick: (keys: string) => void }) {
  const replayTexts = useTexts().sounds.replay;
  const texts = { ...replayTexts.dialog, shift: replayTexts.shift };
  const [held, setHeld] = useState<string[]>([]);
  const [picked, setPicked] = useState<string | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);

  // The keys registered now would save a replay instead of reaching the dialog. A window closed meanwhile closes it.
  const close = useRef(props.onClose);
  close.current = props.onClose;
  useEffect(() => {
    invoke("hold_shortcut", { held: true }).catch(() => {});
    const closed = listen("window-closed", () => close.current());
    return () => {
      invoke("hold_shortcut", { held: false }).catch(() => {});
      closed.then((stop) => stop()).catch(() => {});
    };
  }, []);

  const keyDown = (event: KeyboardEvent) => {
    // Escape alone closes the dialog, as anywhere
    const alone = !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;
    if (event.key === "Escape" && alone) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    const modifiers = [
      event.ctrlKey && "Ctrl",
      event.altKey && "Alt",
      event.shiftKey && "Shift",
      event.metaKey && (MAC ? "Cmd" : "Win"),
    ].filter(Boolean) as string[];
    setProblem(null);
    if (event.code in MODIFIERS) {
      setPicked(null);
      setHeld(modifiers);
      return;
    }
    const keys = [...modifiers, event.code];
    setHeld(keys);
    if (keys.length > 3) {
      setPicked(null);
      setProblem("tooMany");
      return;
    }
    const combination = keys.join("+");
    invoke("try_shortcut", { keys: combination })
      .then(() => setPicked(combination))
      .catch((reason) => {
        setPicked(null);
        setProblem(reason === "taken" ? "taken" : "invalid");
      });
  };

  const shown = picked ?? (held.length ? held.join("+") : null);

  return (
    <Dialog label={texts.title} title={texts.title} className="compact shortcut-dialog" onClose={props.onClose}>
      <div className="dialog-body">
        <p className="muted">{texts.text}</p>
        <div
          className={picked ? "shortcut-capture picked" : "shortcut-capture"}
          tabIndex={0}
          role="textbox"
          aria-label={texts.title}
          aria-describedby="shortcut-problem"
          onKeyDown={keyDown}
          onKeyUp={(event) => {
            event.preventDefault();
            if (!picked && event.code in MODIFIERS) setHeld([]);
          }}
          data-autofocus
        >
          {shown ? (
            <span className="key-caps large">
              {keyCaps(shown, MAC, texts.shift).map((cap) => (
                <kbd key={cap}>{cap}</kbd>
              ))}
            </span>
          ) : (
            <span className="muted">{texts.waiting}</span>
          )}
        </div>
        <p id="shortcut-problem" className="recorder-note failed" role="alert">
          {problem && texts[problem]}
        </p>
      </div>
      <footer>
        <p />
        <button type="button" className="button secondary" onClick={props.onClose}>
          {texts.cancel}
        </button>
        <button type="button" className="button" disabled={!picked} onClick={() => picked && props.onPick(picked)}>
          {texts.use}
        </button>
      </footer>
    </Dialog>
  );
}
