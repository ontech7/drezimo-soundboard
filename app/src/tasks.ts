import type { Library, Rgb } from "./customPages";
import type { Texts } from "./i18n";
import { currentLayout } from "./keyboardLayout";

const MAC = navigator.userAgent.includes("Mac");

/** The actions with options of their own (src-tauri/src/tasks.rs) */
export type Task =
  | { does: "shortcut"; keys: string[]; hold: boolean }
  | { does: "open"; target: string }
  | { does: "type"; text: string; enter: boolean }
  | { does: "randomSound"; from: Pool; noRepeat: boolean }
  | { does: "roulette"; voices: boolean; spin: Spin };

export type TaskKind = Task["does"];

export type Pool =
  | { kind: "soundboard"; id: string }
  | { kind: "page"; id: string }
  | { kind: "sounds"; sounds: { id: string; name: string }[] };

export type Spin = "short" | "medium" | "long";

export const TASKS: TaskKind[] = ["shortcut", "open", "type", "randomSound", "roulette"];

/** What a macro step can do: the roulette runs on a pad's page, for seconds */
export const MACRO_TASKS = ["shortcut", "open", "type", "randomSound"] as const;
export type MacroTask = (typeof MACRO_TASKS)[number];

export function isMacroTask(kind: string): kind is MacroTask {
  return (MACRO_TASKS as readonly string[]).includes(kind);
}

/** The pads' LEDs at rest, as the board shows them (src-tauri/src/controller/mod.rs) */
export const TASK_COLOURS: Record<TaskKind, Rgb> = {
  shortcut: [24, 200, 180],
  open: [120, 120, 130],
  type: [123, 224, 74],
  randomSound: [255, 176, 32],
  roulette: [255, 60, 160],
};

/** As the app keeps at most */
export const MAX_TEXT = 500;
export const MAX_KEYS = 3;
export const MAX_SOUNDS = 100;

export const MODIFIERS = ["ctrl", "alt", "shift", "meta"] as const;
export const MEDIA_KEYS = ["playPause", "nextTrack", "previousTrack", "volumeUp", "volumeDown", "volumeMute"] as const;
export type MediaKey = (typeof MEDIA_KEYS)[number];

/** A new pad's, before the user fills it in: `soundboard` the first one a random sound can pick from */
export function newTask(kind: TaskKind, soundboard: string | null): Task {
  switch (kind) {
    case "shortcut":
      return { does: "shortcut", keys: [], hold: false };
    case "open":
      return { does: "open", target: "" };
    case "type":
      return { does: "type", text: "", enter: false };
    case "randomSound":
      return {
        does: "randomSound",
        from: soundboard ? { kind: "soundboard", id: soundboard } : { kind: "sounds", sounds: [] },
        noRepeat: true,
      };
    case "roulette":
      return { does: "roulette", voices: false, spin: "medium" };
  }
}

const NAMED: Record<string, string> = {
  Space: "space",
  Enter: "enter",
  NumpadEnter: "enter",
  Tab: "tab",
  Escape: "escape",
  Backspace: "backspace",
  Delete: "delete",
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  Home: "home",
  End: "end",
  PageUp: "pageUp",
  PageDown: "pageDown",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  IntlBackslash: "intlBackslash",
  NumpadAdd: "numAdd",
  NumpadSubtract: "numSubtract",
  NumpadMultiply: "numMultiply",
  NumpadDivide: "numDivide",
  NumpadDecimal: "numDecimal",
};

/** What the keypad's keys show */
const NUMPAD_CAPS: Record<string, string> = {
  numAdd: "+",
  numSubtract: "−",
  numMultiply: "*",
  numDivide: "/",
  numDecimal: ".",
};

const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "ShiftLeft",
  "ShiftRight",
  "MetaLeft",
  "MetaRight",
]);

export function isModifierCode(code: string): boolean {
  return MODIFIER_CODES.has(code);
}

/** A key's name as the app keeps it, by its place on the keyboard: null for a modifier or a key it cannot press */
export function keyOf(code: string): string | null {
  if (MODIFIER_CODES.has(code)) return null;
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^Numpad[0-9]$/.test(code)) return `num${code.slice(6)}`;
  if (/^F([1-9]|1[0-9]|20)$/.test(code)) return code;
  return NAMED[code] ?? null;
}

/** The place of a key that types a character, as the browser names it; null for the others */
export function codeOf(key: string): string | null {
  if (/^[A-Z]$/.test(key)) return `Key${key}`;
  if (/^[0-9]$/.test(key)) return `Digit${key}`;
  if (key === "intlBackslash" || key.length === 1) {
    return Object.keys(NAMED).find((code) => NAMED[code] === key) ?? null;
  }
  return null;
}

/** The keyboard's own characters, by place: the keys show what is printed on them, an Italian ò rather than ; */
export type KeyboardLayout = ReadonlyMap<string, string>;

/** What a key with a character shows on this keyboard, by what its layout types there */
function printed(key: string, layout: KeyboardLayout): string | null {
  const code = codeOf(key);
  const typed = code ? layout.get(code) : undefined;
  if (!typed || [...typed].length !== 1) return null;
  return /^[a-z]$/.test(typed) ? typed.toUpperCase() : typed;
}

/** The modifiers held during a key press, in the app's order */
export function modifiersOf(event: { ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean }): string[] {
  return [event.ctrlKey && "ctrl", event.altKey && "alt", event.shiftKey && "shift", event.metaKey && "meta"].filter(
    (key): key is string => Boolean(key)
  );
}

export function isMedia(key: string): key is MediaKey {
  return (MEDIA_KEYS as readonly string[]).includes(key);
}

/** As printed on the key: `named` the window's words for the keys with a name, `layout` the keyboard's characters */
export function keyCap(key: string, mac: boolean, named: Record<string, string>, layout: KeyboardLayout = new Map()): string {
  const own = printed(key, layout);
  if (own) return own;
  if (key === "intlBackslash") return "<";
  if (/^num[0-9]$/.test(key)) return `Num ${key.slice(3)}`;
  if (key in NUMPAD_CAPS) return `Num ${NUMPAD_CAPS[key]}`;
  switch (key) {
    case "ctrl":
      return mac ? "⌃" : "Ctrl";
    case "alt":
      return mac ? "⌥" : "Alt";
    case "shift":
      return mac ? "⇧" : named.shift;
    case "meta":
      return mac ? "⌘" : "Win";
    case "up":
      return "↑";
    case "down":
      return "↓";
    case "left":
      return "←";
    case "right":
      return "→";
  }
  return named[key] ?? key;
}

/** A web address or another program's link, as opposed to a path on the computer */
export function isLink(target: string): boolean {
  return /^[a-z][a-z0-9+.-]+:/i.test(target) && !/^[a-z]:[\\/]/i.test(target);
}

export function programName(path: string): string {
  const file = path.split(/[\\/]/).pop() ?? path;
  return file.replace(/\.(app|exe|lnk|bat|cmd)$/i, "");
}

/** What it does, in a line: its keys, its program, its text or where its sounds come from */
export function taskSummary(task: Task, texts: Texts, library: Library | null): string {
  const words = texts.task;
  switch (task.does) {
    case "shortcut":
      return task.keys.length
        ? task.keys
            .map((key) => (isMedia(key) ? words.media[key] : keyCap(key, MAC, words.keyNames, currentLayout())))
            .join(" + ")
        : words.noKeys;
    case "open":
      if (!task.target) return words.noProgram;
      return isLink(task.target) ? task.target : programName(task.target);
    case "type": {
      const text = task.text.length > 40 ? `${task.text.slice(0, 40)}…` : task.text;
      return text ? `“${text}”` : "";
    }
    case "randomSound": {
      const from = task.from;
      if (from.kind === "soundboard") return library?.soundboards.find((board) => board.id === from.id)?.name ?? "";
      return from.kind === "page" ? words.fromPage : words.fromSounds;
    }
    case "roulette":
      return words.spins[task.spin];
  }
}

/** What a task not filled in yet still needs, in a line: until then a press does nothing */
export function stillMissing(task: Task, texts: Texts): string | null {
  const words = texts.task.unfinished;
  switch (task.does) {
    case "shortcut":
      return task.keys.length ? null : words.shortcut;
    case "open":
      return task.target.trim() ? null : words.open;
    case "type":
      return task.text ? null : words.type;
    case "randomSound":
      return task.from.kind === "sounds" && task.from.sounds.length === 0 ? words.randomSound : null;
    case "roulette":
      return null;
  }
}
