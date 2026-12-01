import { invoke } from "@tauri-apps/api/core";
import { type CSSProperties, type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { type BoardView, showPage } from "../boardView";
import {
  ACTION_COLOURS,
  type Action,
  type CustomPad,
  type CustomPage,
  closedUp,
  emptyPage,
  type Library,
  type LibraryItem,
  MACRO_COLOUR,
  MAX_PAGES,
  newId,
  PAD_COUNT,
  padsFrom,
  pageTargets,
  type Rgb,
  rgb,
  shortened,
  shownSoundboards,
  SOUND_COLOUR,
  useCustomPages,
  useLibrary,
  VOICE_COLOUR,
} from "../customPages";
import { type Texts, useTexts } from "../i18n";
import { CheckIcon, DotsIcon, PlayIcon, PlusIcon, PressAgainIcon, SearchIcon, StopIcon, TrashIcon } from "../icons";
import { useDismiss } from "../dismiss";
import { Slider } from "../controls";
import { ColourPicker, RenameField } from "../editing";
import { useHistory, useUndoKeys } from "../history";
import { emptyMacro, type Macro, type MacroForPad, useMacros } from "../macros";
import { MiniBoard } from "../MiniBoard";
import { PadPicture } from "../PadPicture";
import { type KindMode, type Outcomes, type PlaybackMode, typeChoice, usePressOutcomes } from "../pressAgain";
import { PressAgainField } from "../PressAgainControls";
import { TaskFields } from "../TaskFields";
import { stillMissing, TASK_COLOURS, type TaskKind } from "../tasks";
import { matches, SearchSelect } from "../SearchSelect";
import type { PressAgainByMode, ShownPages } from "../settings";
import { Dialog, keyOf, Picker, type PickerStart } from "./PadPicker";

const MAX_PAGE_NAME = 24;
const MAX_LABEL = 20;
/** Long enough to take a pad cleared by mistake back */
const UNDO_TIME = 6000;
/** How a pad shows in the editor */
interface Look {
  name: string;
  /** Its own name, without the user's */
  own: string;
  sub: string;
  voice: boolean;
  picture: string | null;
  action: Action | null;
  macro?: boolean;
  task?: TaskKind;
  colour: Rgb;
  locked: boolean;
  missing: boolean;
  /** What an action with options not filled in yet still needs */
  unfinished?: string | null;
}

export interface Lookup {
  /** Voicemod has sent its lists */
  loaded: boolean;
  macro: (id: string) => Macro | undefined;
  sound: (id: string) => { item: LibraryItem; soundboard: string } | undefined;
  voice: (id: string) => LibraryItem | undefined;
  /** The pages a pad can open */
  targets: { id: string; name: string }[];
}

function useLookup(library: Library | null, pages: CustomPage[], macros: Macro[], shown: ShownPages, texts: Texts): Lookup {
  return useMemo(() => {
    const sounds = new Map<string, { item: LibraryItem; soundboard: string }>();
    for (const soundboard of library?.soundboards ?? []) {
      for (const item of soundboard.sounds) {
        if (!sounds.has(item.id)) sounds.set(item.id, { item, soundboard: soundboard.name });
      }
    }
    const voices = new Map((library?.voices ?? []).map((voice) => [voice.id, voice]));
    const targets = pageTargets(pages, library, shown, texts);
    return {
      loaded: (library?.soundboards.length ?? 0) > 0,
      macro: (id) => macros.find((item) => item.id === id),
      sound: (id) => sounds.get(id),
      voice: (id) => voices.get(id),
      targets,
    };
  }, [library, pages, macros, shown, texts]);
}

function look(pad: CustomPad, lookup: Lookup, texts: Texts): Look {
  const shown = (own: string) => pad.label || own;
  switch (pad.kind) {
    case "sound": {
      const found = lookup.sound(pad.id);
      const own = found?.item.name ?? pad.name;
      return {
        own,
        name: shown(own),
        sub: found ? texts.soundOf(found.soundboard) : lookup.loaded ? texts.missing : "",
        voice: false,
        picture: found?.item.picture ?? null,
        action: null,
        colour: pad.colour ?? SOUND_COLOUR,
        locked: found ? !found.item.enabled : false,
        missing: lookup.loaded && !found,
      };
    }
    case "voice": {
      const found = lookup.voice(pad.id);
      const own = found?.name ?? pad.name;
      return {
        own,
        name: shown(own),
        sub: found ? texts.voicemodVoice : lookup.loaded ? texts.missing : "",
        voice: true,
        picture: found?.picture ?? null,
        action: null,
        colour: pad.colour ?? VOICE_COLOUR,
        locked: found ? !found.enabled : false,
        missing: lookup.loaded && !found,
      };
    }
    case "macro": {
      const found = lookup.macro(pad.id);
      const own = found?.name ?? "";
      return {
        own,
        name: shown(own),
        sub: found ? texts.macroKind : texts.macroDeleted,
        voice: false,
        picture: null,
        action: null,
        macro: true,
        colour: pad.colour ?? found?.colour ?? MACRO_COLOUR,
        locked: false,
        missing: !found,
      };
    }
    case "task": {
      const own = texts.taskNames[pad.task.does];
      // A random sound from a page deleted since
      const pool = pad.task.does === "randomSound" ? pad.task.from : null;
      const gone = pool?.kind === "page" && !lookup.targets.some((page) => page.id === pool.id);
      const unfinished = stillMissing(pad.task, texts);
      return {
        own,
        name: shown(own),
        sub: gone ? texts.missing : texts.taskTexts[pad.task.does],
        voice: false,
        picture: null,
        action: null,
        task: pad.task.does,
        colour: pad.colour ?? TASK_COLOURS[pad.task.does],
        locked: false,
        missing: gone || unfinished !== null,
        unfinished,
      };
    }
    case "action": {
      const target = pad.action === "goToPage" ? lookup.targets.find((page) => page.id === pad.page) : undefined;
      const own = target ? texts.goTo(target.name) : texts.actionNames[pad.action];
      return {
        own,
        name: shown(own),
        sub: texts.actionTexts[pad.action],
        voice: false,
        picture: null,
        action: pad.action,
        colour: pad.colour ?? ACTION_COLOURS[pad.action],
        locked: false,
        missing: false,
      };
    }
  }
}

interface PagesProps {
  /** The board as the app drives it: it shows the page open here */
  view: BoardView | null;
  /** The page to open first, if the user has it, and its pad to select */
  open: string | null;
  openPad: number | null;
  shownPages: ShownPages;
  /** As set on the Drezimo page */
  pressAgainByMode: PressAgainByMode;
  /** Voicemod's bridge was found: a pad can stop a single sound */
  singleStop: boolean;
  /** The sound previewed, while it plays, and whether Voicemod is there to play one */
  preview: Preview;
  /** A new macro was made for a pad: the Macros editor opens on it */
  onMakeMacro: (made: MacroForPad) => void;
}

export interface Preview {
  playing: string | null;
  possible: boolean;
}

export function PagesPage(props: PagesProps) {
  const { view, open, shownPages, pressAgainByMode, singleStop, onMakeMacro } = props;
  const texts = useTexts();
  const [pages, savePages, saveError] = useCustomPages();
  const library = useLibrary();
  const outcomes = usePressOutcomes(singleStop);
  const [current, setCurrent] = useState(open);
  const [selected, setSelected] = useState(props.openPad);
  const [picking, setPicking] = useState<PickerStart | null>(null);
  const [startingFrom, setStartingFrom] = useState(false);
  // A pad being dragged: the space below the page becomes a bin for it
  const [dragging, setDragging] = useState<number | null>(null);
  const [macros, saveMacros, , flushMacros] = useMacros();
  const lookup = useLookup(library, pages ?? [], macros ?? [], shownPages, texts);
  const shownId = pages?.find((page) => page.id === current)?.id ?? pages?.[0]?.id ?? null;
  useBoardFollows(view, shownId);
  // The pages before and after each change, for undo and redo
  const history = useHistory<CustomPage[]>();
  const undoKeys = useUndoKeys();
  // A pad cleared or a page deleted, for a moment: the toast takes it back
  const [told, setTold] = useState<{ text: string } | null>(null);
  useEffect(() => {
    if (!told) return;
    const timer = window.setTimeout(() => setTold(null), UNDO_TIME);
    return () => window.clearTimeout(timer);
  }, [told]);
  // Changed elsewhere since last saved here, as by a sound recorded from Drezimo, the pages start a new history: undo
  // would take that change back too. The toast goes with the old one, as it has nothing left to take back
  const saved = useRef<CustomPage[] | null>(null);
  const [changedElsewhere, setChangedElsewhere] = useState(0);
  useEffect(() => {
    if (!pages || !saved.current || pages === saved.current) return;
    if (padsOf(pages) !== padsOf(saved.current)) {
      setChangedElsewhere((count) => count + 1);
      setTold(null);
    }
    saved.current = pages;
  }, [pages]);

  if (!pages) return null;

  // Undone or done again: the page it changed comes into view, with the pad it changed
  const cameBack = (next: CustomPage[]) => {
    const was = (id: string) => pages.find((page) => page.id === id);
    const page = next.find((one) => !same(one, was(one.id)));
    if (!page) {
      setSelected(null);
      return;
    }
    const before = was(page.id);
    const pad = page.pads.findIndex((one, i) => !same(one, before?.pads[i]));
    setCurrent(page.id);
    setSelected(before && pad >= 0 && page.pads[pad] ? pad : null);
  };
  const undoable = history(
    pages,
    (next, back) => {
      saved.current = next;
      savePages(next);
      setTold(null);
      if (back) cameBack(next);
    },
    String(changedElsewhere)
  );
  const save = undoable.change;
  undoKeys.current = undoable;
  const toast = told && (
    <div className="toast" role="status">
      {told.text}
      <button type="button" onClick={undoable.undo}>
        {texts.undoNow}
      </button>
    </div>
  );

  const add = (page: CustomPage) => {
    save([...pages, page]);
    setCurrent(page.id);
    setSelected(null);
  };
  const chooser = startingFrom && (
    <SoundboardChooser
      library={library}
      shownPages={shownPages}
      onPick={(page) => {
        setStartingFrom(false);
        add(page);
      }}
      onClose={() => setStartingFrom(false)}
    />
  );

  if (pages.length === 0) {
    return (
      <>
        <EmptyPages onBlank={() => add(emptyPage(texts.pageNumber(1)))} onFromSoundboard={() => setStartingFrom(true)} />
        {chooser}
        {toast}
      </>
    );
  }

  const index = Math.max(
    0,
    pages.findIndex((page) => page.id === shownId)
  );
  const page = pages[index];
  // A page kept without gaps closes up at each change
  const tidy = (next: CustomPage): CustomPage => (next.compact ? { ...next, pads: closedUp(next.pads) } : next);
  const savePage = (next: CustomPage) => save(pages.map((other, i) => (i === index ? tidy(next) : other)));
  // Where a pad is once the page closed up
  const whereNow = (pads: (CustomPad | null)[], at: number) =>
    page.compact && pads[at] ? closedUp(pads).indexOf(pads[at]) : at;
  const setPad = (pad: number, value: CustomPad | null) =>
    savePage({ ...page, pads: page.pads.map((other, i) => (i === pad ? value : other)) });
  const selectedPad = selected === null ? null : page.pads[selected];

  const place = (start: number, contents: CustomPad[]) => {
    const pads = [...page.pads];
    const slots = padsFrom(pads, start);
    contents.forEach((content, k) => {
      const at = slots[k];
      if (at === undefined) return;
      // A replaced pad keeps the colour picked for it, and a sound what it does when pressed again
      const before = pads[at];
      const sound = content.kind === "sound" && before?.kind === "sound";
      const pressAgain = sound ? before.pressAgain : null;
      const volume = sound ? before.volume : null;
      pads[at] = { ...content, colour: content.colour ?? before?.colour ?? null, pressAgain, volume };
    });
    savePage({ ...page, pads });
    setSelected(whereNow(pads, start));
    setPicking(null);
  };

  const clear = (pad: number) => {
    setPad(pad, null);
    setTold({ text: texts.padCleared(pad + 1) });
    // Closing up, the pads after it move back one
    setSelected((shown) => (shown === pad ? null : page.compact && shown !== null && shown > pad ? shown - 1 : shown));
  };

  // A new macro for the pad, saved before the Macros editor opens on it
  const makeMacro = (pad: number) => {
    if (!macros) return;
    const made = emptyMacro(texts.macroNumber(macros.length + 1));
    saveMacros([...macros, made]);
    flushMacros().then(() => onMakeMacro({ macro: made.id, page: page.id, pad }));
  };

  // Two pads change places; on a page without gaps the pad goes in there instead, the others making room
  const move = (from: number, to: number) => {
    if (from === to) return;
    const pads = [...page.pads];
    if (page.compact) {
      const [moved] = pads.splice(from, 1);
      pads.splice(to, 0, moved);
    } else {
      [pads[from], pads[to]] = [pads[to], pads[from]];
    }
    const shown = selected === null ? null : page.pads[selected];
    savePage({ ...page, pads });
    setSelected(shown ? tidy({ ...page, pads }).pads.indexOf(shown) : null);
  };

  return (
    <>
      {saveError && <p className="note">{texts.saveFailed(saveError)}</p>}
      <section className="card editor" aria-label={page.name}>
        <PageTabs
          pages={pages}
          index={index}
          used={page.pads.filter(Boolean).length}
          onSelect={(i) => {
            setCurrent(pages[i].id);
            setSelected(null);
          }}
          onAdd={() => add(emptyPage(texts.pageNumber(pages.length + 1)))}
          onAddFrom={() => setStartingFrom(true)}
          onRename={(name) => savePage({ ...page, name })}
          compact={page.compact ?? false}
          onCompact={() => {
            savePage({ ...page, compact: !page.compact });
            setSelected(null);
          }}
          onDuplicate={() => {
            const copy = { ...page, id: newId(), name: shortened(texts.copyOf(page.name), MAX_PAGE_NAME) };
            save([...pages.slice(0, index + 1), copy, ...pages.slice(index + 1)]);
            setCurrent(copy.id);
          }}
          onMove={(step) => {
            const to = index + step;
            if (to < 0 || to >= pages.length) return;
            const next = [...pages];
            [next[index], next[to]] = [next[to], next[index]];
            save(next);
          }}
          onDelete={() => {
            save(pages.filter((_, i) => i !== index));
            setTold({ text: texts.pageDeleted(page.name) });
            setCurrent(pages[Math.max(0, index - 1)].id);
            setSelected(null);
          }}
        />
        <PadGrid
          page={page}
          lookup={lookup}
          selected={selected}
          onSelect={setSelected}
          onOpen={(pad) => setPicking({ pad, tab: "sounds", chosen: [], replace: false })}
          onReplace={(pad) => {
            const content = page.pads[pad];
            if (content) setPicking(pickerStart(pad, content));
          }}
          onMove={move}
          onClear={clear}
          preview={props.preview}
          dragging={dragging !== null}
          onDragging={setDragging}
        />
      </section>

      {dragging !== null ? (
        <Bin
          onDrop={() => {
            clear(dragging);
            setDragging(null);
          }}
        />
      ) : selectedPad && selected !== null ? (
        <Inspector
          pad={selectedPad}
          look={look(selectedPad, lookup, texts)}
          pressAgainByMode={pressAgainByMode}
          mode={selectedPad.kind === "sound" ? (lookup.sound(selectedPad.id)?.item.mode ?? null) : null}
          outcomes={outcomes}
          targets={lookup.targets.filter((target) => target.id !== page.id)}
          singleStop={singleStop}
          library={library}
          shownPages={shownPages}
          pages={pages}
          onChange={(pad) => {
            // Heard at once while it plays
            if (pad.kind === "sound" && props.preview.playing === pad.id && pad.volume !== selectedPad.volume) {
              invoke("set_preview_volume", { volume: pad.volume ?? null }).catch(() => {});
            }
            setPad(selected, pad);
          }}
          onReplace={() => setPicking(pickerStart(selected, selectedPad))}
          onClear={() => clear(selected)}
        />
      ) : (
        <p className="editor-hint">{texts.editorHint}</p>
      )}

      {picking && (
        <Picker
          page={page}
          start={picking}
          library={library}
          shownPages={shownPages}
          lookup={lookup}
          macros={macros ?? []}
          preview={props.preview}
          onMakeMacro={() => makeMacro(picking.pad)}
          onPlace={place}
          onClose={() => setPicking(null)}
        />
      )}
      {chooser}
      {toast}
    </>
  );
}

function same(one: unknown, other: unknown): boolean {
  return JSON.stringify(one) === JSON.stringify(other);
}

/**
 * Which pages there are and what their pads hold: a change from elsewhere alters it, while this window's own save, coming
 * back, does not
 */
function padsOf(pages: CustomPage[]): string {
  return JSON.stringify(pages.map((page) => [page.id, page.pads.map((pad) => pad && keyOf(pad))]));
}

/**
 * The board shows the page open in the editor, to try it there; once there, the board is free to move on. A new page
 * gets there as soon as the board has it.
 */
function useBoardFollows(view: BoardView | null, id: string | null) {
  const latest = useRef(view);
  latest.current = view;
  const available = !!id && !!view?.ids.includes(id);
  useEffect(() => {
    if (id && available && latest.current) showPage(latest.current, id);
  }, [id, available]);
}

/** The picker opened on a full pad, on its kind, with it chosen. */
function pickerStart(pad: number, content: CustomPad): PickerStart {
  switch (content.kind) {
    case "sound":
      return { pad, tab: "sounds", chosen: [`sound:${content.id}`], replace: true };
    case "voice":
      return { pad, tab: "voices", chosen: [`voice:${content.id}`], replace: true };
    case "action":
      return { pad, tab: "actions", chosen: [`action:${content.action}`], replace: true };
    case "macro":
      return { pad, tab: "macros", chosen: [`macro:${content.id}`], replace: true };
    case "task":
      return { pad, tab: "actions", chosen: [`task:${content.task.does}`], replace: true };
  }
}

function EmptyPages({ onBlank, onFromSoundboard }: { onBlank: () => void; onFromSoundboard: () => void }) {
  const texts = useTexts();
  // A board with a few pads lit, as a page of the user's own could look
  const lit: Record<number, Rgb> = {
    0: SOUND_COLOUR,
    1: SOUND_COLOUR,
    2: SOUND_COLOUR,
    3: SOUND_COLOUR,
    6: SOUND_COLOUR,
    7: SOUND_COLOUR,
    18: VOICE_COLOUR,
    19: VOICE_COLOUR,
    20: VOICE_COLOUR,
    30: ACTION_COLOURS.muteMic,
    31: ACTION_COLOURS.muteForMe,
    32: ACTION_COLOURS.voiceChanger,
  };
  return (
    <section className="card empty-pages">
      <MiniBoard leds={Array.from({ length: PAD_COUNT }, (_, i) => lit[i] ?? null)} />
      <h2>{texts.emptyPagesTitle}</h2>
      <p className="muted">{texts.emptyPagesText}</p>
      <div className="actions">
        <button type="button" className="button" onClick={onBlank}>
          {texts.newPage}
        </button>
        <button type="button" className="button secondary" onClick={onFromSoundboard}>
          {texts.fromSoundboard}
        </button>
      </div>
    </section>
  );
}

interface TabsProps {
  pages: CustomPage[];
  index: number;
  used: number;
  onSelect: (index: number) => void;
  onAdd: () => void;
  onAddFrom: () => void;
  onRename: (name: string) => void;
  compact: boolean;
  onCompact: () => void;
  onDuplicate: () => void;
  onMove: (step: number) => void;
  onDelete: () => void;
}

function PageTabs(props: TabsProps) {
  const texts = useTexts();
  const [renaming, setRenaming] = useState(false);
  const [adding, setAdding] = useState(false);
  const [menu, setMenu] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const addMenu = useDismiss<HTMLDivElement>(adding, () => setAdding(false));
  const pageMenu = useDismiss<HTMLDivElement>(menu, () => {
    setMenu(false);
    setConfirming(false);
  });
  const run = (action: () => void) => () => {
    setMenu(false);
    setConfirming(false);
    action();
  };
  const full = props.pages.length >= MAX_PAGES;

  return (
    <div className="page-tabs">
      <div className="tabs" role="group" aria-label={texts.yourPages}>
        {props.pages.map((page, i) =>
          renaming && i === props.index ? (
            <RenameField
              key={page.id}
              name={page.name}
              label={texts.pageName}
              max={MAX_PAGE_NAME}
              onDone={(name) => {
                setRenaming(false);
                if (name) props.onRename(name);
              }}
            />
          ) : (
            <button
              key={page.id}
              type="button"
              className={i === props.index ? "chip selected" : "chip"}
              aria-pressed={i === props.index}
              onClick={() => props.onSelect(i)}
              onDoubleClick={() => i === props.index && setRenaming(true)}
            >
              {page.name}
            </button>
          )
        )}
      </div>
      <div className="anchor" ref={addMenu}>
        <button
          type="button"
          className="chip add"
          aria-label={texts.newPage}
          title={full ? texts.tooManyPages : texts.newPage}
          aria-expanded={adding}
          disabled={full}
          onClick={() => setAdding(!adding)}
        >
          <PlusIcon />
        </button>
        {adding && (
          <div className="menu">
            <button
              type="button"
              onClick={() => {
                setAdding(false);
                props.onAdd();
              }}
            >
              {texts.blankPage}
            </button>
            <button
              type="button"
              onClick={() => {
                setAdding(false);
                props.onAddFrom();
              }}
            >
              {texts.fromSoundboard}…
            </button>
          </div>
        )}
      </div>
      <span className="spacer" />
      <span className="muted used">{texts.padsUsed(props.used)}</span>
      <div className="anchor" ref={pageMenu}>
        <button
          type="button"
          className="icon-button small"
          aria-label={texts.pageOptions}
          title={texts.pageOptions}
          aria-expanded={menu}
          onClick={() => setMenu(!menu)}
        >
          <DotsIcon />
        </button>
        {menu && (
          <div className="menu right">
            <button type="button" onClick={run(() => setRenaming(true))}>
              {texts.rename}
            </button>
            <button
              type="button"
              className="check-item"
              role="menuitemcheckbox"
              aria-checked={props.compact}
              onClick={run(props.onCompact)}
            >
              <span className="check" aria-hidden="true">
                {props.compact && <CheckIcon />}
              </span>
              <span className="text">
                {texts.noGaps}
                <span className="muted">{texts.noGapsText}</span>
              </span>
            </button>
            <button type="button" disabled={full} onClick={run(props.onDuplicate)}>
              {texts.duplicate}
            </button>
            <button type="button" disabled={props.index === 0} onClick={run(() => props.onMove(-1))}>
              {texts.moveLeft}
            </button>
            <button type="button" disabled={props.index === props.pages.length - 1} onClick={run(() => props.onMove(1))}>
              {texts.moveRight}
            </button>
            {/* Deleting takes a second click: the pads go with the page */}
            <button type="button" className="danger" onClick={confirming ? run(props.onDelete) : () => setConfirming(true)}>
              {confirming ? `${texts.deletePage} “${props.pages[props.index].name}”?` : texts.deletePage}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

/** With what it does when pressed again, where the pad has its own */
function padLabel(texts: Texts, number: number, name: string, pad: CustomPad | null): string {
  const label = texts.padLabel(number, name);
  return pad?.kind === "sound" && pad.pressAgain
    ? `${label}, ${texts.ownPressAgain(texts.pressAgainNames[pad.pressAgain])}`
    : label;
}

interface GridProps {
  page: CustomPage;
  lookup: Lookup;
  selected: number | null;
  onSelect: (pad: number) => void;
  onOpen: (pad: number) => void;
  onReplace: (pad: number) => void;
  onMove: (from: number, to: number) => void;
  onClear: (pad: number) => void;
  preview: Preview;
  dragging: boolean;
  /** The pad being dragged, or null once let go */
  onDragging: (pad: number | null) => void;
}

function PadGrid(props: GridProps) {
  const { page, lookup, selected, onSelect, onOpen, onReplace, onMove, onClear, preview, dragging, onDragging } = props;
  const texts = useTexts();
  const dragged = useRef<number | null>(null);
  const [over, setOver] = useState<number | null>(null);
  const ended = () => {
    dragged.current = null;
    setOver(null);
    onDragging(null);
  };

  return (
    <div className="pads">
      {page.pads.map((pad, i) => {
        const shown = pad && look(pad, lookup, texts);
        const classes = [
          "pad",
          shown ? "lit" : "empty",
          i === selected ? "selected" : "",
          i === over ? "over" : "",
          shown?.locked || shown?.missing ? "locked" : "",
          // As it moves at rest on Drezimo
          pad?.animation && pad.animation !== "solid" ? `rest-${pad.animation}` : "",
        ];
        return (
          <button
            key={i}
            type="button"
            className={classes.join(" ")}
            // Placed in its cell, as the selected pad's menu shares it
            style={{ ...cell(i), ...(shown ? { "--led": rgb(shown.colour) } : {}) } as CSSProperties}
            aria-label={shown ? padLabel(texts, i + 1, shown.name, pad) : texts.emptyPadLabel(i + 1)}
            aria-pressed={shown ? i === selected : undefined}
            title={shown ? `${shown.name} · ${texts.dragHint}` : undefined}
            draggable={!!shown}
            onClick={() => (shown ? onSelect(i) : onOpen(i))}
            onKeyDown={(event) => {
              if (shown && (event.key === "Delete" || event.key === "Backspace")) onClear(i);
            }}
            onDragStart={(event) => {
              dragged.current = i;
              event.dataTransfer.effectAllowed = "move";
              onDragging(i);
            }}
            onDragOver={(event) => {
              if (dragged.current === null) return;
              event.preventDefault();
              setOver(i);
            }}
            onDragLeave={() => setOver((shownOver) => (shownOver === i ? null : shownOver))}
            onDrop={(event) => {
              event.preventDefault();
              if (dragged.current !== null) onMove(dragged.current, i);
              ended();
            }}
            onDragEnd={ended}
          >
            {shown ? (
              <>
                <PadPicture
                  voice={shown.voice}
                  picture={shown.picture}
                  action={shown.action}
                  macro={shown.macro}
                  task={shown.task}
                  tint={shown.colour}
                />
                <span className="name">{shown.name}</span>
                {pad.kind === "sound" && pad.pressAgain && (
                  <span className="own-press" title={texts.ownPressAgain(texts.pressAgainNames[pad.pressAgain])}>
                    <PressAgainIcon choice={pad.pressAgain} />
                  </span>
                )}
              </>
            ) : (
              <PlusIcon />
            )}
          </button>
        );
      })}
      {/* Out of the way of a pad dropped on its cell */}
      {!dragging && selected !== null && page.pads[selected] && (
        <PadMenu
          key={selected}
          pad={selected}
          content={page.pads[selected]}
          playable={preview.possible && soundPlayable(page.pads[selected], lookup)}
          playing={preview.playing}
          onReplace={() => onReplace(selected)}
          onClear={() => onClear(selected)}
        />
      )}
    </div>
  );
}

const COLUMNS = 6;

/** A sound pad whose sound Voicemod has, in the licence */
function soundPlayable(pad: CustomPad | null, lookup: Lookup): boolean {
  if (pad?.kind !== "sound") return false;
  const sound = lookup.sound(pad.id)?.item;
  return !!sound && sound.enabled;
}

function cell(pad: number): CSSProperties {
  return { gridRow: Math.floor(pad / COLUMNS) + 1, gridColumn: (pad % COLUMNS) + 1 };
}

/**
 * Over the selected pad's top right corner, in its own cell of the grid: what the bar below the page also does, and
 * a sound's preview
 */
function PadMenu(props: {
  pad: number;
  content: CustomPad | null;
  /** Its sound is in Voicemod, which is there to play it */
  playable: boolean;
  /** The sound previewed, while it plays */
  playing: string | null;
  onReplace: () => void;
  onClear: () => void;
}) {
  const { pad, content, onReplace, onClear } = props;
  const texts = useTexts();
  const sound = content?.kind === "sound" ? content : null;
  const playing = sound !== null && props.playing === sound.id;
  // Another pad picked, or the page left: a preview does not play on by itself, as a looping one would
  const stillPlaying = useRef(playing);
  stillPlaying.current = playing;
  useEffect(
    () => () => {
      if (stillPlaying.current) invoke("stop_preview").catch(() => {});
    },
    []
  );
  const [open, setOpen] = useState(false);
  const menu = useDismiss<HTMLDivElement>(open, () => setOpen(false));
  const run = (action: () => void) => () => {
    setOpen(false);
    action();
  };
  return (
    <div className={open ? "pad-menu anchor open" : "pad-menu anchor"} style={cell(pad)} ref={menu}>
      {sound && (
        <button
          type="button"
          className={playing ? "pad-menu-button playing" : "pad-menu-button"}
          aria-label={playing ? texts.stopPreview : texts.previewSound}
          title={props.playable ? (playing ? texts.stopPreview : texts.previewSoundHint) : texts.previewNeedsVoicemod}
          disabled={!props.playable && !playing}
          onClick={() =>
            (playing ? invoke("stop_preview") : invoke("preview_sound", { id: sound.id, volume: sound.volume ?? null })).catch(
              (error) => console.error("cannot preview the sound", error)
            )
          }
        >
          {playing ? <StopIcon /> : <PlayIcon />}
        </button>
      )}
      <button
        type="button"
        className="pad-menu-button"
        aria-label={texts.padOptions}
        title={texts.padOptions}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <DotsIcon />
      </button>
      {open && (
        <div className={pad % COLUMNS < COLUMNS / 2 ? "menu" : "menu right"}>
          <button type="button" onClick={run(onReplace)}>
            {texts.change}
          </button>
          <button type="button" className="danger" onClick={run(onClear)}>
            {texts.clearPad}
          </button>
        </div>
      )}
    </div>
  );
}

/** Where a pad dragged off the page is cleared: shown only while one is dragged */
function Bin({ onDrop }: { onDrop: () => void }) {
  const texts = useTexts();
  const [over, setOver] = useState(false);
  return (
    <div
      className={over ? "bin over" : "bin"}
      onDragOver={(event) => {
        event.preventDefault();
        event.dataTransfer.dropEffect = "move";
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(event) => {
        event.preventDefault();
        onDrop();
      }}
    >
      <TrashIcon />
      {texts.dropToClear}
    </div>
  );
}

interface InspectorProps {
  pad: CustomPad;
  look: Look;
  /** As set on the Drezimo page */
  pressAgainByMode: PressAgainByMode;
  mode: PlaybackMode | null;
  outcomes: Outcomes | null;
  targets: { id: string; name: string }[];
  /** Voicemod's bridge was found: a sound's mode can be changed */
  singleStop: boolean;
  /** For a random sound's choices */
  library: Library | null;
  shownPages: ShownPages;
  pages: CustomPage[];
  onChange: (pad: CustomPad) => void;
  onReplace: () => void;
  onClear: () => void;
}

function Inspector({
  pad,
  look: shown,
  pressAgainByMode,
  mode,
  outcomes,
  targets,
  singleStop,
  library,
  shownPages,
  pages,
  onChange,
  onReplace,
  onClear,
}: InspectorProps) {
  const texts = useTexts();

  return (
    <section className="card inspector" aria-label={shown.name}>
      <PadPicture
        voice={shown.voice}
        picture={shown.picture}
        action={shown.action}
        macro={shown.macro}
        task={shown.task}
        tint={shown.colour}
        large
      />
      <div className="identity">
        <p className="title">{shown.name}</p>
        <p className="muted">{shown.sub}</p>
      </div>
      {shown.unfinished && <p className="note inspector-note">{shown.unfinished}</p>}
      <label className="field">
        {texts.nameOnDisplay}
        <input
          type="text"
          value={pad.label}
          placeholder={shown.own}
          maxLength={MAX_LABEL}
          onChange={(event) => onChange({ ...pad, label: event.target.value })}
        />
      </label>
      {pad.kind === "action" && pad.action === "goToPage" && (
        <div className="field">
          {texts.pageToOpen}
          {/* A page gone, or none picked yet, shows as the placeholder */}
          <SearchSelect
            label={texts.pageToOpen}
            options={targets.map((target) => ({ value: target.id, label: target.name }))}
            value={pad.page ?? ""}
            placeholder={texts.choosePage}
            onChange={(page) => onChange({ ...pad, page })}
            searchLabel={texts.searchPage}
            empty={texts.noPage}
          />
        </div>
      )}
      {pad.kind === "task" && (
        <TaskFields
          task={pad.task}
          place="pad"
          library={library}
          shownPages={shownPages}
          pages={pages}
          onChange={(task) => onChange({ ...pad, task })}
        />
      )}
      {pad.kind === "sound" && (
        <VolumeField volume={pad.volume ?? null} bridge={singleStop} onChange={(volume) => onChange({ ...pad, volume })} />
      )}
      {pad.kind === "sound" && mode && mode !== "Unknown" && (
        <ModeField key={pad.id} sound={pad.id} mode={mode} bridge={singleStop} />
      )}
      {pad.kind === "sound" && (
        <PressAgainField
          own={pad.pressAgain ?? null}
          typeChoice={typeChoice(pressAgainByMode, mode)}
          mode={mode}
          outcomes={outcomes}
          onChange={(pressAgain) => onChange({ ...pad, pressAgain })}
        />
      )}
      <ColourPicker
        colour={pad.colour}
        shown={shown.colour}
        onChange={(colour) => onChange({ ...pad, colour })}
        animation={pad.animation ?? "solid"}
        onAnimation={(animation) => onChange({ ...pad, animation })}
      />
      <button type="button" className="button secondary" onClick={onReplace}>
        {texts.change}
      </button>
      <button type="button" className="icon-button" aria-label={texts.clearPad} title={texts.clearPad} onClick={onClear}>
        <TrashIcon />
      </button>
    </section>
  );
}

/** A sound's volume when started from this pad, or Voicemod's own */
function VolumeField(props: { volume: number | null; bridge: boolean; onChange: (volume: number | null) => void }) {
  const texts = useTexts();
  const { volume, bridge, onChange } = props;
  return (
    <div
      className={volume === null ? "field volume-field unset" : "field volume-field"}
      title={bridge ? texts.padVolumeHint : texts.padVolumeNeedsBridge}
    >
      {texts.padVolume}
      <div className="volume-control">
        <Slider
          label={texts.padVolume}
          value={volume ?? 100}
          min={0}
          max={100}
          step={5}
          disabled={!bridge}
          onCommit={(next) => onChange(next)}
        />
        {volume !== null && (
          <button type="button" className="link" onClick={() => onChange(null)}>
            {texts.padVolumeVoicemods}
          </button>
        )}
      </div>
      {volume === null && <span className="volume-own">{texts.padVolumeVoicemods}</span>}
    </div>
  );
}

const MODES: KindMode[] = ["PlayRestart", "PlayOverlap", "PlayStop", "PlayPause", "PlayLoopOnPress"];
/** Voicemod takes about a second to change it and send the soundboards again */
const MODE_WAIT = 4000;

/** The sound's own mode in Voicemod, changed there for good: on every soundboard that has it */
function ModeField({ sound, mode, bridge }: { sound: string; mode: KindMode; bridge: boolean }) {
  const texts = useTexts();
  const [asked, setAsked] = useState<KindMode | null>(null);
  // Voicemod never answers the change: only the mode it sends back tells it went through
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!asked) return;
    const timer = setTimeout(() => {
      setAsked(null);
      setFailed(true);
    }, MODE_WAIT);
    return () => clearTimeout(timer);
  }, [asked]);
  useEffect(() => {
    setAsked(null);
    setFailed(false);
  }, [mode]);

  return (
    <>
      <div className="field" title={texts.modeInVoicemodHint}>
        {texts.modeInVoicemod}
        {bridge ? (
          <SearchSelect
            label={texts.modeInVoicemod}
            options={MODES.map((value) => ({ value, label: texts.modeNames[value] }))}
            value={asked ?? mode}
            onChange={(picked) => {
              if (picked === (asked ?? mode)) return;
              setAsked(picked);
              setFailed(false);
              invoke("set_sound_mode", { id: sound, mode: picked }).catch((error) =>
                console.error("cannot change the sound's mode", error)
              );
            }}
          />
        ) : (
          <span className="field-value" title={texts.modeNeedsBridge}>
            {texts.modeNames[mode]}
          </span>
        )}
      </div>
      {failed && (
        <p className="recorder-note failed inspector-note" role="alert">
          {texts.modeNotChanged}
        </p>
      )}
    </>
  );
}

function SoundboardChooser(props: {
  library: Library | null;
  shownPages: ShownPages;
  onPick: (page: CustomPage) => void;
  onClose: () => void;
}) {
  const texts = useTexts();
  const [query, setQuery] = useState("");
  const filled = shownSoundboards(props.library, props.shownPages).filter((soundboard) => soundboard.sounds.length > 0);
  const soundboards = filled.filter((soundboard) => matches(query, soundboard.name));
  // A soundboard longer than a page comes in parts of 36, as the board shows it: one of them makes the page
  const partsOf = (soundboard: Library["soundboards"][number]) => Math.ceil(soundboard.sounds.length / PAD_COUNT);
  const pick = (soundboard: Library["soundboards"][number], part: number) => {
    const parts = partsOf(soundboard);
    const pads: (CustomPad | null)[] = soundboard.sounds
      .slice(part * PAD_COUNT, (part + 1) * PAD_COUNT)
      .map((sound) => ({ kind: "sound", id: sound.id, name: sound.name, label: "", colour: null }));
    while (pads.length < PAD_COUNT) pads.push(null);
    const name = parts > 1 ? `${soundboard.name} ${part + 1}/${parts}` : soundboard.name;
    props.onPick({ id: newId(), name: shortened(name, MAX_PAGE_NAME), pads });
  };
  const loaded = props.library?.soundboards.some((soundboard) => soundboard.sounds.length > 0) ?? false;
  let list: ReactNode;
  if (!loaded) {
    list = <p className="muted nothing">{texts.voicemodNeeded}</p>;
  } else if (filled.length === 0) {
    list = <p className="muted nothing">{texts.allSoundboardsOff}</p>;
  } else if (soundboards.length === 0) {
    list = <p className="muted nothing">{texts.noResults}</p>;
  } else {
    list = (
      <div className="choices">
        {soundboards.map((soundboard) => {
          const parts = partsOf(soundboard);
          const about = (
            <>
              <PadPicture picture={soundboard.sounds[0]?.picture} />
              <span className="text">
                <span className="name">{soundboard.name}</span>
                <span className="muted">
                  {parts > 1
                    ? texts.soundCountInParts(soundboard.sounds.length, parts)
                    : texts.soundCount(soundboard.sounds.length)}
                </span>
              </span>
            </>
          );
          if (parts === 1) {
            return (
              <button key={soundboard.id} type="button" className="choice" onClick={() => pick(soundboard, 0)}>
                {about}
              </button>
            );
          }
          return (
            <div key={soundboard.id} className="choice in-parts">
              {about}
              <span className="parts" role="group" aria-label={texts.whichPart(soundboard.name)}>
                {Array.from({ length: parts }, (_, part) => (
                  <button
                    key={part}
                    type="button"
                    aria-label={texts.partOf(part + 1, parts, soundboard.name)}
                    onClick={() => pick(soundboard, part)}
                  >
                    {part + 1}/{parts}
                  </button>
                ))}
              </span>
            </div>
          );
        })}
      </div>
    );
  }
  return (
    <Dialog
      label={texts.fromSoundboard}
      title={texts.fromSoundboard}
      subtitle={texts.fromSoundboardText}
      onClose={props.onClose}
    >
      {filled.length > 0 && (
        <div className="picker-filters">
          <label className="search">
            <SearchIcon />
            <input
              type="search"
              aria-label={texts.searchSoundboard}
              placeholder={texts.searchSoundboard}
              value={query}
              data-autofocus
              onChange={(event) => setQuery(event.target.value)}
            />
          </label>
        </div>
      )}
      <div className="dialog-body">{list}</div>
    </Dialog>
  );
}
