import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { Segmented } from "./controls";
import { type CustomPage, type Library, shownSoundboards } from "./customPages";
import { useTexts } from "./i18n";
import { useKeyboardLayout } from "./keyboardLayout";
import { SearchSelect } from "./SearchSelect";
import type { ShownPages } from "./settings";
import {
  isLink,
  isMedia,
  isModifierCode,
  keyCap,
  keyOf,
  MAX_KEYS,
  MAX_SOUNDS,
  MAX_TEXT,
  MEDIA_KEYS,
  MODIFIERS,
  modifiersOf,
  type Pool,
  programName,
  type Spin,
  type Task,
} from "./tasks";

const MAC = navigator.userAgent.includes("Mac");
const WINDOWS = navigator.userAgent.includes("Windows");

/** Where the task is set: only a pad can hold keys down, as long as it is held */
export type TaskPlace = "pad" | "gesture" | "step";

interface Props {
  task: Task;
  place: TaskPlace;
  library: Library | null;
  shownPages: ShownPages;
  pages: CustomPage[];
  onChange: (task: Task) => void;
}

/** A task's own options, as the Pages editor, the knob, the wheel and the macros set them */
export function TaskFields(props: Props) {
  const { task, onChange } = props;
  switch (task.does) {
    case "shortcut":
      return <ShortcutFields task={task} hold={props.place === "pad"} onChange={onChange} />;
    case "open":
      return <OpenFields task={task} onChange={onChange} />;
    case "type":
      return <TypeFields task={task} onChange={onChange} />;
    case "randomSound":
      return <RandomFields {...props} task={task} />;
    case "roulette":
      return <RouletteFields task={task} onChange={onChange} />;
  }
}

/** The keys as printed on them */
export function KeyCaps({ keys }: { keys: string[] }) {
  const texts = useTexts().task;
  const layout = useKeyboardLayout();
  return (
    <span className="key-caps">
      {keys.map((key) => (
        <kbd key={key}>{isMedia(key) ? texts.media[key] : keyCap(key, MAC, texts.keyNames, layout)}</kbd>
      ))}
    </span>
  );
}

type Shortcut = Extract<Task, { does: "shortcut" }>;

function ShortcutFields({ task, hold, onChange }: { task: Shortcut; hold: boolean; onChange: (task: Task) => void }) {
  const texts = useTexts().task;
  const [listening, setListening] = useState(false);
  const [held, setHeld] = useState<string[]>([]);
  const [down, setDown] = useState<Set<string>>(new Set());
  // A key Drezimo cannot press was pressed: nothing is saved, rather than its modifiers alone
  const [refused, setRefused] = useState(false);

  // The replay's keys would save a replay instead of being recorded here
  useEffect(() => {
    if (!listening) return;
    invoke("hold_shortcut", { held: true }).catch(() => {});
    return () => {
      invoke("hold_shortcut", { held: false }).catch(() => {});
    };
  }, [listening]);

  const stop = () => {
    setListening(false);
    setHeld([]);
    setDown(new Set());
  };

  const finish = (keys: string[]) => {
    const order = (key: string) => {
      const modifier = (MODIFIERS as readonly string[]).indexOf(key);
      return modifier >= 0 ? modifier : MODIFIERS.length + keys.indexOf(key);
    };
    onChange({ ...task, keys: [...keys].sort((a, b) => order(a) - order(b)) });
    stop();
  };

  const listen = () => {
    setRefused(false);
    setListening(true);
  };

  const keyDown = (event: KeyboardEvent) => {
    if (!listening) {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        listen();
      }
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    if (event.key === "Escape" && held.length === 0) {
      stop();
      return;
    }
    const name = keyOf(event.code);
    if (!name && !isModifierCode(event.code)) {
      setRefused(true);
      stop();
      return;
    }
    const others = held.filter((key) => !(MODIFIERS as readonly string[]).includes(key));
    const added = name && !held.includes(name) && others.length < MAX_KEYS ? [name] : [];
    const modifiers = modifiersOf(event).filter((key) => !held.includes(key));
    const keys = [...held, ...modifiers, ...added];
    // With Cmd held a Mac sends no key-up for the other keys: the shortcut is done at its first key
    if (event.metaKey && added.length && !(MODIFIERS as readonly string[]).includes(added[0])) {
      finish(keys);
      return;
    }
    setHeld(keys);
    setDown(new Set(down).add(event.code));
  };

  const keyUp = (event: KeyboardEvent) => {
    if (!listening) return;
    event.preventDefault();
    const still = new Set(down);
    still.delete(event.code);
    setDown(still);
    if ((still.size === 0 || event.key === "Meta") && held.length > 0) finish(held);
  };

  const media = task.keys.length === 1 && isMedia(task.keys[0]) ? task.keys[0] : null;
  let shown;
  if (listening) shown = held.length ? <KeyCaps keys={held} /> : <span className="waiting">{texts.pressKeys}</span>;
  else if (task.keys.length) shown = <KeyCaps keys={task.keys} />;
  else shown = <span className="muted">{texts.noKeys}</span>;

  return (
    <div className="task-fields">
      <div className="task-field">
        <span className="task-label">{texts.keys}</span>
        <div
          className={listening ? "key-recorder listening" : "key-recorder"}
          tabIndex={0}
          role="button"
          aria-label={texts.recordKeys}
          onClick={() => !listening && listen()}
          onKeyDown={keyDown}
          onKeyUp={keyUp}
          onBlur={stop}
        >
          <span className="caps">{shown}</span>
          <span className="link">{listening ? texts.cancel : texts.change}</span>
        </div>
        {refused && (
          <p className="task-hint warning" role="alert">
            {texts.unknownKey}
          </p>
        )}
        <p className="task-hint">{texts.keysHint(MAC)}</p>
      </div>
      <div className="task-field">
        <span className="task-label">{texts.orMedia}</span>
        <div className="media-keys" role="group" aria-label={texts.orMedia}>
          {MEDIA_KEYS.map((key) => (
            <button
              key={key}
              type="button"
              className={media === key ? "chip selected" : "chip"}
              aria-pressed={media === key}
              onClick={() => onChange({ ...task, keys: media === key ? [] : [key] })}
            >
              {texts.media[key]}
            </button>
          ))}
        </div>
        <p className="task-hint">{texts.mediaHint}</p>
      </div>
      {hold && (
        <label className="check-row task-field">
          <input type="checkbox" checked={task.hold} onChange={() => onChange({ ...task, hold: !task.hold })} />
          <span>
            {texts.hold}
            <small>{texts.holdHint}</small>
          </span>
        </label>
      )}
      <p className="task-note">{texts.permissions(MAC)}</p>
    </div>
  );
}

/**
 * What is typed shows at once, while the saved value comes back later (on the knob and the wheel, through the
 * settings): the values sent coming back leave it alone, another one (another pad picked) replaces it
 */
function useDraft(saved: string, replaced?: (value: string) => void): [string, (value: string) => void] {
  const [draft, setDraft] = useState(saved);
  const sent = useRef<string[]>([]);
  useEffect(() => {
    const index = sent.current.indexOf(saved);
    if (index >= 0) {
      sent.current = sent.current.slice(index + 1);
    } else {
      sent.current = [];
      setDraft(saved);
      replaced?.(saved);
    }
  }, [saved]);
  const type = (value: string) => {
    sent.current.push(value);
    setDraft(value);
  };
  return [draft, type];
}

type Open = Extract<Task, { does: "open" }>;

function OpenFields({ task, onChange }: { task: Open; onChange: (task: Task) => void }) {
  const texts = useTexts().task;
  const [link, setLink] = useState(isLink(task.target));
  // Another pad, step or slice picked: its own kind of target
  const [address, setAddress] = useDraft(task.target, (target) => target && setLink(isLink(target)));
  const typeAddress = (target: string) => {
    setAddress(target);
    onChange({ ...task, target });
  };

  const choose = () => {
    const extensions = WINDOWS ? ["exe", "lnk", "bat", "cmd"] : ["app"];
    open({ multiple: false, directory: false, filters: [{ name: texts.programs, extensions }] })
      .then((path) => {
        if (typeof path === "string") onChange({ ...task, target: path });
      })
      .catch((error) => console.error("cannot choose a program", error));
  };

  return (
    <div className="task-fields">
      <div className="task-field">
        <span className="task-label">{texts.opens}</span>
        <Segmented<"program" | "link">
          label={texts.opens}
          options={[
            { value: "program", label: texts.program },
            { value: "link", label: texts.link },
          ]}
          value={link ? "link" : "program"}
          onChange={(value) => {
            setLink(value === "link");
            if ((value === "link") !== isLink(task.target)) onChange({ ...task, target: "" });
          }}
        />
      </div>
      {link ? (
        <label className="task-field">
          <span className="task-label">{texts.address}</span>
          <input
            type="text"
            value={address}
            placeholder="https://"
            spellCheck={false}
            maxLength={2048}
            onChange={(event) => typeAddress(event.target.value)}
            // "www.example.com" alone opens nothing: a web address is meant
            onBlur={() => {
              const trimmed = address.trim();
              if (trimmed && !isLink(trimmed)) typeAddress(`https://${trimmed}`);
            }}
          />
          <p className="task-hint">{texts.linkHint}</p>
        </label>
      ) : (
        <div className="task-field">
          <span className="task-label">{texts.program}</span>
          <div className="program-pick">
            <span className="grow">
              {task.target ? programName(task.target) : <span className="muted">{texts.noProgram}</span>}
              {task.target && <small title={task.target}>{task.target}</small>}
            </span>
            <button type="button" className="button secondary" onClick={choose}>
              {texts.choose}
            </button>
          </div>
          <p className="task-hint">{texts.programHint}</p>
        </div>
      )}
    </div>
  );
}

type Type = Extract<Task, { does: "type" }>;

function TypeFields({ task, onChange }: { task: Type; onChange: (task: Task) => void }) {
  const texts = useTexts().task;
  const [text, setText] = useDraft(task.text);
  return (
    <div className="task-fields">
      <label className="task-field">
        <span className="task-label">{texts.text}</span>
        <textarea
          value={text}
          maxLength={MAX_TEXT}
          rows={3}
          placeholder={texts.textPlaceholder}
          // One line: a line break would press Enter, sending each line apart in a chat
          onKeyDown={(event) => event.key === "Enter" && event.preventDefault()}
          onChange={(event) => {
            const typed = event.target.value.replace(/[\r\n]+/g, " ");
            setText(typed);
            onChange({ ...task, text: typed });
          }}
        />
        <span className="task-counter">
          {text.length}/{MAX_TEXT}
        </span>
        <p className="task-hint">{texts.textHint}</p>
      </label>
      <label className="check-row task-field">
        <input type="checkbox" checked={task.enter} onChange={() => onChange({ ...task, enter: !task.enter })} />
        <span>
          {texts.enter}
          <small>{texts.enterHint}</small>
        </span>
      </label>
      <p className="task-note">{texts.permissions(MAC)}</p>
    </div>
  );
}

type Random = Extract<Task, { does: "randomSound" }>;

function RandomFields(props: Props & { task: Random }) {
  const { task, onChange, library } = props;
  const texts = useTexts().task;
  const soundboards = shownSoundboards(library, props.shownPages);
  const from = task.from;

  const pickFrom = (kind: Pool["kind"]) => {
    if (kind === from.kind) return;
    let next: Pool;
    if (kind === "soundboard") next = { kind, id: soundboards[0]?.id ?? "" };
    else if (kind === "page") next = { kind, id: props.pages[0]?.id ?? "" };
    else next = { kind, sounds: [] };
    onChange({ ...task, from: next });
  };

  let pick = null;
  if (from.kind === "soundboard") {
    pick = (
      <div className="task-field">
        <span className="task-label">{texts.soundboard}</span>
        <SearchSelect
          label={texts.soundboard}
          options={soundboards.map((soundboard) => ({ value: soundboard.id, label: soundboard.name }))}
          value={from.id}
          placeholder={texts.chooseSoundboard}
          onChange={(id) => onChange({ ...task, from: { kind: "soundboard", id } })}
        />
      </div>
    );
  } else if (from.kind === "page") {
    pick = (
      <div className="task-field">
        <span className="task-label">{texts.page}</span>
        {props.pages.length ? (
          <SearchSelect
            label={texts.page}
            options={props.pages.map((page) => ({ value: page.id, label: page.name }))}
            value={from.id}
            placeholder={texts.choosePage}
            onChange={(id) => onChange({ ...task, from: { kind: "page", id } })}
          />
        ) : (
          <p className="task-hint">{texts.noOwnPages}</p>
        )}
        <p className="task-hint">{texts.pageHint}</p>
      </div>
    );
  } else {
    const chosen = new Set(from.sounds.map((sound) => sound.id));
    const sounds = soundboards.flatMap((soundboard) =>
      soundboard.sounds.filter((sound) => sound.enabled && !chosen.has(sound.id))
    );
    const unique = [...new Map(sounds.map((sound) => [sound.id, sound])).values()];
    pick = (
      <div className="task-field">
        <span className="task-label">{texts.sounds}</span>
        <div className="picked-sounds">
          {from.sounds.map((sound) => (
            <span key={sound.id} className="picked-sound">
              {sound.name}
              <button
                type="button"
                aria-label={texts.remove(sound.name)}
                onClick={() =>
                  onChange({
                    ...task,
                    from: { kind: "sounds", sounds: from.sounds.filter((other) => other.id !== sound.id) },
                  })
                }
              >
                ✕
              </button>
            </span>
          ))}
          {from.sounds.length === 0 && <span className="muted">{texts.noSounds}</span>}
        </div>
        {from.sounds.length < MAX_SOUNDS && (
          <SearchSelect
            label={texts.addSound}
            options={unique.map((sound) => ({ value: sound.id, label: sound.name }))}
            value=""
            placeholder={texts.addSound}
            onChange={(id) => {
              const sound = unique.find((other) => other.id === id);
              if (sound) {
                onChange({
                  ...task,
                  from: { kind: "sounds", sounds: [...from.sounds, { id: sound.id, name: sound.name }] },
                });
              }
            }}
          />
        )}
      </div>
    );
  }

  return (
    <div className="task-fields">
      <div className="task-field">
        <span className="task-label">{texts.picksFrom}</span>
        <Segmented<Pool["kind"]>
          label={texts.picksFrom}
          options={[
            { value: "soundboard", label: texts.fromSoundboard },
            { value: "page", label: texts.fromPage },
            { value: "sounds", label: texts.fromSounds },
          ]}
          value={from.kind}
          onChange={pickFrom}
        />
      </div>
      {pick}
      <label className="check-row task-field">
        <input type="checkbox" checked={task.noRepeat} onChange={() => onChange({ ...task, noRepeat: !task.noRepeat })} />
        <span>{texts.noRepeat}</span>
      </label>
    </div>
  );
}

type Roulette = Extract<Task, { does: "roulette" }>;

function RouletteFields({ task, onChange }: { task: Roulette; onChange: (task: Task) => void }) {
  const texts = useTexts().task;
  return (
    <div className="task-fields">
      <div className="task-field">
        <span className="task-label">{texts.runsOver}</span>
        <Segmented<"sounds" | "voices">
          label={texts.runsOver}
          options={[
            { value: "sounds", label: texts.pageSounds },
            { value: "voices", label: texts.soundsAndVoices },
          ]}
          value={task.voices ? "voices" : "sounds"}
          onChange={(value) => onChange({ ...task, voices: value === "voices" })}
        />
        <p className="task-hint">{texts.rouletteHint}</p>
      </div>
      <div className="task-field">
        <span className="task-label">{texts.spin}</span>
        <Segmented<Spin>
          label={texts.spin}
          options={(["short", "medium", "long"] as const).map((spin) => ({ value: spin, label: texts.spins[spin] }))}
          value={task.spin}
          onChange={(spin) => onChange({ ...task, spin })}
        />
        <p className="task-hint">{texts.spinHint}</p>
      </div>
    </div>
  );
}
