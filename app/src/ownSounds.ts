import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import type { Rgb } from "./customPages";

/** Which part of a recording a sound is, and how it is touched up (src-tauri/src/own_sounds/audio.rs) */
export interface Cut {
  start: number;
  end: number;
  fade: boolean;
  even: boolean;
}

export type Failure = "noBridge" | "noSoundboard" | "refused" | "noAnswer" | "noFile";

/** A sound the user made (src-tauri/src/own_sounds/mod.rs) */
export interface OwnSound {
  id: string;
  name: string;
  /** Milliseconds since 1970 */
  created: number;
  /** The whole recording's length, in seconds */
  recorded: number;
  cut: Cut;
  /** Its overview, 0 to 255 */
  peaks: number[];
  voicemod: { id: string; soundboard: string } | null;
  /** Changed since it was sent: Voicemod has it as it was */
  outdated: boolean;
  /** Sent once Voicemod opens */
  pending: boolean;
  /** The pad it goes on once Voicemod has it: a page's id and a pad from 0 */
  place?: { page: string; pad: number };
  origin: "recorded" | "replay" | "pad";
  /** Made without the editor, as a replay, and not opened in it since */
  fresh: boolean;
  /** Its pads' LED, unless a pad has its own */
  colour: Rgb | null;
  /** Its picture's checksum */
  picture: string | null;
  sending: boolean;
  failure: Failure | null;
}

export type Kind = "microphone" | "computer";
export type Sources = Kind | "both";

export interface DeviceChoice {
  id: string;
  name: string;
  /** The system's default */
  default: boolean;
  /** Taken until the user picks another: the system's, unless that is a virtual microphone */
  suggested: boolean;
}

export interface Devices {
  microphones: DeviceChoice[];
  outputs: DeviceChoice[];
  /** Whether this computer can record what it plays: on macOS from 14.6 */
  computerAudio: boolean;
}

/** The recorder's meters, a few times a second */
export interface Meters {
  microphone: number | null;
  computer: number | null;
  seconds: number | null;
  full: boolean;
  failed: [Kind, string] | null;
}

/** The instant replay's sources, as running (src-tauri/src/own_sounds/replay.rs) */
export interface ReplayState {
  on: boolean;
  /** The sources that could not start or stopped, and why */
  failed: [Kind, string][];
}

/** What saving a replay did, from the board, the shortcut or the window */
export type ReplayOutcome =
  | { outcome: "saved"; id: string; seconds: number; sent: boolean }
  | { outcome: "off" }
  | { outcome: "silent" }
  | { outcome: "failed" };

export function useReplayState(): ReplayState | null {
  const [state, setState] = useState<ReplayState | null>(null);
  useEffect(() => {
    let updated = false;
    const unlisten = listen<ReplayState>("replay", (event) => {
      updated = true;
      setState(event.payload);
    });
    unlisten
      .then(() => invoke<ReplayState>("replay_state"))
      .then((current) => {
        if (!updated) setState(current);
      })
      .catch((error) => console.error("cannot follow the replay", error));
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);
  return state;
}

/** The bytes the replay keeps while on: 16-bit stereo at 48 kHz, the usual device */
export function replayMemory(seconds: number, sources: "computer" | "microphone" | "both"): number {
  return seconds * 48_000 * 2 * 2 * (sources === "both" ? 2 : 1);
}

/** As the app starts with (src-tauri/src/own_sounds/replay.rs) */
export const DEFAULT_REPLAY_KEYS = "Ctrl+Alt+F9";

/** The keys of a shortcut as their caps show them: "Ctrl+Shift+KeyR" is Ctrl, Shift, R; `shift` in the window's language */
export function keyCaps(keys: string, mac: boolean, shift: string): string[] {
  return keys
    .split("+")
    .filter(Boolean)
    .map((key) => {
      if (key === "Win" || key === "Cmd") return mac ? "⌘" : "Win";
      if (key === "Alt" && mac) return "⌥";
      if (key === "Shift") return mac ? "⇧" : shift;
      if (key.startsWith("Key")) return key.slice(3);
      if (key.startsWith("Digit")) return key.slice(5);
      if (key.startsWith("Numpad")) return `Num ${key.slice(6)}`;
      if (key.startsWith("Arrow")) return { Up: "↑", Down: "↓", Left: "←", Right: "→" }[key.slice(5)] ?? key;
      return key;
    });
}

/** As the app allows at most (src-tauri/src/own_sounds/recorder.rs) */
export const MAX_SECONDS = 300;
export const MAX_NAME = 40;

export function useOwnSounds(): OwnSound[] | null {
  const [sounds, setSounds] = useState<OwnSound[] | null>(null);
  useEffect(() => {
    let updated = false;
    const unlisten = listen<OwnSound[]>("own-sounds", (event) => {
      updated = true;
      setSounds(event.payload);
    });
    unlisten
      .then(() => invoke<OwnSound[]>("own_sounds"))
      .then((current) => {
        if (!updated) setSounds(current);
      })
      .catch((error) => console.error("cannot follow the own sounds", error));
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);
  return sounds;
}

export function useMeters(): Meters | null {
  const [meters, setMeters] = useState<Meters | null>(null);
  useEffect(() => {
    const unlisten = listen<Meters>("recorder", (event) => setMeters(event.payload));
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);
  return meters;
}

/** The cut part as the sound will be, as a WAV file: `sound` null for the latest recording */
export function soundAudio(sound: string | null, cut: Cut): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("sound_audio", { sound, cut });
}

export function soundPeaks(sound: string | null, from: number, to: number, count: number): Promise<number[]> {
  return invoke<number[]>("sound_peaks", { sound, from, to, count });
}

/** The recorder's choices, kept in the window for the next time */
export interface RecorderChoices {
  sources: Sources;
  microphone: string | null;
  output: string | null;
  /** In percent, 0 to 200 */
  microphoneLevel: number;
  computerLevel: number;
}

const CHOICES_KEY = "drezimo.recorder";

export function savedChoices(): RecorderChoices {
  const fallback: RecorderChoices = {
    sources: "computer",
    microphone: null,
    output: null,
    microphoneLevel: 100,
    computerLevel: 100,
  };
  try {
    return { ...fallback, ...JSON.parse(localStorage.getItem(CHOICES_KEY) ?? "{}") };
  } catch {
    return fallback;
  }
}

export function saveChoices(choices: RecorderChoices) {
  localStorage.setItem(CHOICES_KEY, JSON.stringify(choices));
}

/** Plays WAV files on this computer only, never through Voicemod: the others in a call do not hear it */
export class Player {
  private context: AudioContext | null = null;
  private source: AudioBufferSourceNode | null = null;
  private startedAt = 0;
  private from = 0;
  // Counts the plays and stops: a play stopped, or played over, while it decodes never starts
  private turn = 0;

  /**
   * Plays from `offset` seconds into the file; `onEnd` runs when it ends by itself. Whether it started: not if stopped
   * or played again meanwhile.
   */
  async play(file: ArrayBuffer, offset: number, onEnd: () => void): Promise<boolean> {
    this.stop();
    const turn = this.turn;
    this.context ??= new AudioContext();
    const context = this.context;
    await context.resume();
    const buffer = await context.decodeAudioData(file);
    if (turn !== this.turn || context !== this.context) return false;
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(context.destination);
    source.onended = () => {
      if (this.source !== source) return;
      this.source = null;
      onEnd();
    };
    this.source = source;
    this.from = Math.min(Math.max(offset, 0), buffer.duration);
    this.startedAt = context.currentTime;
    source.start(0, this.from);
    return true;
  }

  /** Seconds into the file, while it plays */
  position(): number | null {
    if (!this.source || !this.context) return null;
    return this.from + this.context.currentTime - this.startedAt;
  }

  stop() {
    this.turn++;
    const source = this.source;
    this.source = null;
    source?.stop();
  }

  close() {
    this.stop();
    this.context?.close().catch(() => {});
    this.context = null;
  }
}

/** One player for a component, closed with it */
export function usePlayer(): Player {
  const player = useRef<Player | null>(null);
  player.current ??= new Player();
  useEffect(() => {
    const current = player.current;
    return () => current?.close();
  }, []);
  return player.current;
}

/** Draws peaks as mirrored bars: those between `from` and `to`, as fractions, in `colour`, the others dimmed */
export function drawPeaks(
  canvas: HTMLCanvasElement,
  peaks: number[],
  colour: string,
  selection?: { from: number; to: number }
) {
  const ratio = window.devicePixelRatio || 1;
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  canvas.width = Math.round(width * ratio);
  canvas.height = Math.round(height * ratio);
  const context = canvas.getContext("2d");
  if (!context || width === 0) return;
  context.scale(ratio, ratio);
  context.clearRect(0, 0, width, height);
  const bar = width / Math.max(peaks.length, 1);
  peaks.forEach((peak, i) => {
    const x = i * bar;
    const middle = (i + 0.5) / peaks.length;
    const inside = !selection || (middle >= selection.from && middle <= selection.to);
    context.fillStyle = inside ? colour : "#3a3a42";
    // On a square-root scale, so a quiet voice still shows
    const tall = Math.max(1.5, Math.sqrt(peak / 255) * (height - 6));
    context.fillRect(x + bar * 0.15, (height - tall) / 2, Math.max(1, bar * 0.7), tall);
  });
}

export function minutes(seconds: number): string {
  const whole = Math.max(0, seconds);
  return `${Math.floor(whole / 60)}:${(whole % 60).toFixed(1).padStart(4, "0")}`;
}
