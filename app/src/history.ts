import { useEffect, useRef, useState } from "react";

/** The changes an editor can go back through */
const MAX_UNDO = 50;
/** Where what is typed is saved at each letter */
const TEXT_FIELDS = "input[type=text], input:not([type]), textarea";
/** Where text is typed, with an undo of its own; a slider or a tick box has none, though it keeps the focus once clicked */
const OWN_UNDO = "textarea, [contenteditable], input:not([type=range], [type=checkbox], [type=radio])";

export interface Undoable {
  canUndo: boolean;
  canRedo: boolean;
  undo: () => void;
  redo: () => void;
}

export interface History<T> extends Undoable {
  /** Shows the next state, a step to undo */
  change: (next: T) => void;
}

interface Steps<T> {
  /** What they were taken on */
  scope: string;
  past: T[];
  future: T[];
}

/**
 * An editor's undo and redo. What it gives is called at each render with what the editor shows and how to show another
 * state, `back` when undone or done again; the steps taken on another `scope`, as another macro, are let go.
 */
export function useHistory<T>() {
  const [steps, setSteps] = useState<Steps<T>>({ scope: "", past: [], future: [] });
  // The text field the last change was typed in: the letters typed in it, until it is left, go back together
  const typedIn = useRef<Element | null>(null);
  useEffect(() => {
    const left = () => {
      typedIn.current = null;
    };
    document.addEventListener("focusout", left);
    return () => document.removeEventListener("focusout", left);
  }, []);

  return (present: T, show: (state: T, back: boolean) => void, scope = ""): History<T> => {
    const { past, future } = steps.scope === scope ? steps : { past: [] as T[], future: [] as T[] };
    const goTo = (state: T, next: Steps<T>) => {
      typedIn.current = null;
      setSteps(next);
      show(state, true);
    };
    return {
      canUndo: past.length > 0,
      canRedo: future.length > 0,
      change: (next) => {
        // A change that changes nothing, as an arrow at the start, is no step to undo
        if (JSON.stringify(next) === JSON.stringify(present)) return;
        const field = document.activeElement?.matches(TEXT_FIELDS) ? document.activeElement : null;
        const typing = field !== null && field === typedIn.current && past.length > 0;
        typedIn.current = field;
        setSteps({ scope, past: typing ? past : [...past, present].slice(-MAX_UNDO), future: [] });
        show(next, false);
      },
      undo: () => {
        if (past.length === 0) return;
        goTo(past[past.length - 1], { scope, past: past.slice(0, -1), future: [present, ...future] });
      },
      redo: () => {
        if (future.length === 0) return;
        goTo(future[0], { scope, past: [...past, present], future: future.slice(1) });
      },
    };
  };
}

/**
 * Ctrl/⌘+Z and Ctrl/⌘+Y (or Shift+Z) from anywhere on the page, but in a text field, which has its own: the editor
 * points the ref at its history at each render. Out of a dialog, a dialog open over the editor keeps them, as what is
 * under it is out of sight.
 */
export function useUndoKeys(inDialog = false) {
  const history = useRef<Undoable | null>(null);
  useEffect(() => {
    const keys = (event: KeyboardEvent) => {
      const key = event.key.toLowerCase();
      if (!(event.ctrlKey || event.metaKey) || (key !== "z" && key !== "y")) return;
      if ((event.target as HTMLElement | null)?.closest(OWN_UNDO)) return;
      if (!inDialog && document.querySelector("dialog[open]")) return;
      event.preventDefault();
      if (key === "y" || event.shiftKey) history.current?.redo();
      else history.current?.undo();
    };
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  }, [inDialog]);
  return history;
}
