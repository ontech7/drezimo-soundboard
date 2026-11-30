import { useSyncExternalStore } from "react";
import type { KeyboardLayout } from "./tasks";

/**
 * What the keyboard types at each place, so a shortcut's keys show what is printed on them. Windows' WebView tells the
 * whole layout; macOS' does not, so there it is learnt from the keys typed in the window, and kept for the next time.
 */

const STORED = "drezimo.keyboardLayout";

interface LayoutMapKeyboard {
  getLayoutMap?: () => Promise<Map<string, string>>;
}

let told = new Map<string, string>();
let learnt = load();
let layout: KeyboardLayout = new Map([...learnt, ...told]);
const listeners = new Set<() => void>();

function load(): Map<string, string> {
  try {
    const stored = JSON.parse(localStorage.getItem(STORED) ?? "{}") as Record<string, unknown>;
    return new Map(Object.entries(stored).filter((entry): entry is [string, string] => typeof entry[1] === "string"));
  } catch {
    return new Map();
  }
}

function changed() {
  layout = new Map([...learnt, ...told]);
  listeners.forEach((listener) => listener());
}

const PRINTING =
  /^(Key[A-Z]|Digit[0-9]|Backquote|Minus|Equal|Bracket(Left|Right)|Backslash|Semicolon|Quote|Comma|Period|Slash|IntlBackslash)$/;

/** A place and what it types, from a key pressed without Shift or Alt, which would change what it types */
export function layoutEntry(event: { code: string; key: string; shiftKey: boolean; altKey: boolean }): [string, string] | null {
  if (event.shiftKey || event.altKey || !PRINTING.test(event.code)) return null;
  if ([...event.key].length !== 1 || event.key === " ") return null;
  return [event.code, event.key.toLowerCase()];
}

function learn(event: KeyboardEvent) {
  const pair = layoutEntry(event);
  if (!pair || learnt.get(pair[0]) === pair[1]) return;
  learnt = new Map(learnt).set(pair[0], pair[1]);
  try {
    localStorage.setItem(STORED, JSON.stringify(Object.fromEntries(learnt)));
  } catch {
    // Kept for this run only
  }
  changed();
}

function ask() {
  const keyboard = (navigator as Navigator & { keyboard?: LayoutMapKeyboard }).keyboard;
  keyboard
    ?.getLayoutMap?.()
    .then((map) => {
      told = new Map(map);
      changed();
    })
    .catch(() => {});
}

if (typeof window !== "undefined") {
  window.addEventListener("keydown", learn, true);
  // Another layout may have been picked meanwhile
  window.addEventListener("focus", ask);
  ask();
}

export function currentLayout(): KeyboardLayout {
  return layout;
}

export function useKeyboardLayout(): KeyboardLayout {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => layout
  );
}
