import { type CSSProperties, type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { Row, Section, Segmented, Toggle } from "../controls";
import {
  ACTION_COLOURS,
  LOCKED_COLOUR,
  MACRO_COLOUR,
  PLAYING_COLOUR,
  type Rgb,
  rgb,
  SOUND_COLOUR,
  UNAVAILABLE_COLOUR,
  VOICE_COLOUR,
} from "../customPages";
import { DisplayCanvas } from "../DisplayPreview";
import { Cap } from "../Drezimo";
import { MiniBoard } from "../MiniBoard";
import { Swatches } from "../editing";
import type { KnobGesture } from "../explain/story";
import { useTexts } from "../i18n";
import { MacroIcon, MuteMeIcon, PlayIcon, PlusIcon, ShortcutIcon, SoundIcon, StopIcon, TypeIcon, VoiceIcon } from "../icons";
import { actionName, PRESS_ACTIONS, TURN_ACTIONS } from "../knob";
import { describe, Tinted } from "../pages/MacrosPage";
import { MacroTimeline } from "../pages/MacroTimeline";
import { languages, SETTINGS_TABS } from "../pages/SettingsPage";
import { timelineOf } from "../macros";
import { choiceLabel, choicesFor, MODE_ROWS, usePressOutcomes } from "../pressAgain";
import { SearchSelect } from "../SearchSelect";
import type { KnobSettings, PressAction, PressAgainByMode } from "../settings";
import { PAGES, Sidebar } from "../Sidebar";
import {
  FIRST_TARGET,
  type Kind,
  type Legend,
  MACRO_PAD,
  padName,
  type Pictures,
  SAMPLE_PADS,
  sampleMacro,
  SAVED_MACRO_PAD,
} from "./sample";
import { Tabs } from "../Tabs";
import { newTask, TASK_COLOURS } from "../tasks";

export const OVERLAY_WIDTH = 372;

export function Parts({ part, onPick }: { part: number; onPick: (part: number) => void }) {
  const texts = useTexts();
  return (
    <div className="tour-side tour-parts">
      {texts.tour.parts.map((item, i) => (
        <button
          key={i}
          type="button"
          className={i === part ? "choice on" : "choice"}
          aria-pressed={i === part}
          onClick={() => onPick(i)}
        >
          <span className="tour-number">{i + 1}</span>
          <span className="text">
            <span className="name">{item.title}</span>
            <span className="muted">{item.text}</span>
          </span>
        </button>
      ))}
    </div>
  );
}

const LEGENDS: { id: Exclude<Legend, "white">; led: Rgb | null; breathe?: boolean }[] = [
  { id: "blue", led: SOUND_COLOUR },
  { id: "green", led: PLAYING_COLOUR },
  { id: "breathe", led: PLAYING_COLOUR, breathe: true },
  { id: "purple", led: VOICE_COLOUR },
  { id: "amber", led: MACRO_COLOUR },
  { id: "red", led: ACTION_COLOURS.stopSounds },
  { id: "dimRed", led: LOCKED_COLOUR },
  { id: "off", led: null },
];

export function Colours({ legend, onPick }: { legend: Legend | null; onPick: (legend: Legend | null) => void }) {
  const texts = useTexts();
  return (
    <div className="tour-side">
      <div className="choices wide">
        {LEGENDS.map(({ id, led, breathe }) => {
          const [name, meaning] = texts.tour.legend[id];
          const on = legend === id;
          return (
            <button
              key={id}
              type="button"
              className={on ? "choice on" : "choice"}
              aria-pressed={on}
              onClick={() => onPick(on ? null : id)}
            >
              <Cap led={led} breathe={breathe} small />
              <span className="text">
                <span className="name">{name}</span>
                <span className="muted">{meaning}</span>
              </span>
            </button>
          );
        })}
      </div>
      <p className="tour-warning">
        <span className="cap lit small blink" style={{ "--led": rgb(UNAVAILABLE_COLOUR) } as CSSProperties} />
        {texts.tour.allRed}
      </p>
    </div>
  );
}

type Screen = "home" | "peek" | "row";

export function Screens({ pictures }: { pictures: Pictures | null }) {
  const texts = useTexts();
  const [screen, setScreen] = useState<Screen>("home");
  const screens: Screen[] = ["home", "peek", "row"];
  return (
    <>
      <div className="tour-display">
        <div className="tour-bezel">
          <DisplayCanvas frame={pictures?.[screen] ?? ""} className="tour-oled" />
        </div>
        <Segmented
          label={texts.tour.screensLabel}
          options={screens.map((value) => ({ value, label: texts.tour.screens[value] }))}
          value={screen}
          onChange={setScreen}
        />
        <p className="muted">{texts.tour.screenTexts[screen]}</p>
      </div>
      <figure className="tour-overlay">
        {pictures && <OverlayPicture picture={pictures.overlay} />}
        <figcaption className="muted">{texts.tour.onTheComputer}</figcaption>
      </figure>
    </>
  );
}

function OverlayPicture({ picture }: { picture: ImageData }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    canvas.current?.getContext("2d")?.putImageData(picture, 0, 0);
  }, [picture]);
  return (
    <canvas
      ref={canvas}
      width={picture.width}
      height={picture.height}
      style={{ width: OVERLAY_WIDTH, aspectRatio: `${picture.width} / ${picture.height}` }}
    />
  );
}

// What the Pages slide puts on a pad: a sound, a voice, Mute for me, a macro, a shortcut or a text
const KINDS: Record<Kind, { colour: Rgb; icon: ReactNode }> = {
  sound: { colour: SOUND_COLOUR, icon: <SoundIcon /> },
  voice: { colour: VOICE_COLOUR, icon: <VoiceIcon /> },
  action: { colour: ACTION_COLOURS.muteForMe, icon: <MuteMeIcon /> },
  macro: { colour: MACRO_COLOUR, icon: <MacroIcon /> },
  shortcut: { colour: TASK_COLOURS.shortcut, icon: <ShortcutIcon /> },
  type: { colour: TASK_COLOURS.type, icon: <TypeIcon /> },
};

export function Pages() {
  const texts = useTexts();
  const [target, setTarget] = useState(FIRST_TARGET);
  // What the user put on the pads, and the colours they picked
  const [placed, setPlaced] = useState<Record<number, Kind>>({});
  const [colours, setColours] = useState<Record<number, Rgb>>({});

  const kindAt = (pad: number) => placed[pad] ?? SAMPLE_PADS[pad].kind;
  const nameAt = (pad: number) => {
    const kind = placed[pad];
    if (kind === "sound") return texts.tour.soundSample;
    if (kind === "voice") return texts.tour.voiceSample;
    if (kind === "action") return texts.actionNames.muteForMe;
    if (kind === "macro") return padName(texts, SAVED_MACRO_PAD);
    if (kind === "shortcut" || kind === "type") return texts.taskNames[kind];
    return padName(texts, pad);
  };
  const colourAt = (pad: number) => colours[pad] ?? (placed[pad] ? KINDS[placed[pad]].colour : SAMPLE_PADS[pad].rest);
  const pick = (colour: Rgb | null) => {
    const next = { ...colours };
    if (colour) next[target] = colour;
    else delete next[target];
    setColours(next);
  };
  const targetKind = kindAt(target);

  return (
    <>
      <div className="tour-editor">
        <div className="tour-chips" aria-hidden="true">
          <span className="chip selected">{texts.tour.page}</span>
          <span className="chip">{texts.tour.otherPage}</span>
          <span className="chip add">
            <PlusIcon />
          </span>
        </div>
        <div className="pads">
          {SAMPLE_PADS.map((pad, i) => {
            const kind = kindAt(i);
            const colour = colourAt(i);
            const classes = [
              "pad",
              kind ? "lit" : "empty",
              i === target ? "selected" : "",
              pad.locked && !placed[i] ? "locked" : "",
            ];
            return (
              <button
                key={i}
                type="button"
                className={classes.join(" ")}
                style={colour ? ({ "--led": rgb(colour) } as CSSProperties) : undefined}
                aria-label={kind ? texts.padLabel(i + 1, nameAt(i)) : texts.emptyPadLabel(i + 1)}
                aria-pressed={i === target}
                onClick={() => setTarget(i)}
              >
                {kind ? <span className="name">{nameAt(i)}</span> : <PlusIcon />}
              </button>
            );
          })}
        </div>
      </div>

      <div className="tour-inspector">
        <div>
          <p className="muted">{texts.tour.padAt(Math.floor(target / 6) + 1, (target % 6) + 1)}</p>
          <p className="title">{targetKind ? nameAt(target) : texts.tour.emptyPad}</p>
        </div>
        <div className="tour-kinds">
          {(Object.keys(KINDS) as Kind[]).map((kind) => (
            <button
              key={kind}
              type="button"
              className={kind === targetKind ? "choice on" : "choice"}
              aria-pressed={kind === targetKind}
              onClick={() => {
                setPlaced({ ...placed, [target]: kind });
                pick(null);
              }}
            >
              <Tinted colour={KINDS[kind].colour}>{KINDS[kind].icon}</Tinted>
              <span className="name">{texts.tour.kinds[kind]}</span>
            </button>
          ))}
        </div>
        <div>
          <p className="muted">{texts.ledColour}</p>
          <Swatches colour={colours[target] ?? null} disabled={!targetKind} onChange={pick} />
        </div>
      </div>
    </>
  );
}

/** The bars of the sample recording, a voice's bursts and pauses */
const SAMPLE_WAVE = Array.from({ length: 64 }, (_, i) => {
  const burst = Math.sin(i / 3.1) * Math.sin(i / 7.3);
  return Math.round(18 + Math.abs(burst) * 82 * (0.6 + 0.4 * Math.sin(i * 1.7) ** 2));
});
/** Recording, cutting, sending, on a pad: the sample's steps, looping */
const SOUND_STEPS = 4;
const SOUND_STEP_TIME = 1800;

/** A sound recorded, cut, sent to Voicemod and put on a pad, over and over; the sources can be picked */
export function Sounds() {
  const texts = useTexts();
  const sounds = texts.sounds;
  const [source, setSource] = useState<"computer" | "microphone" | "both">("computer");
  const [step, setStep] = useState(0);

  useEffect(() => {
    const timer = window.setInterval(() => setStep((current) => (current + 1) % SOUND_STEPS), SOUND_STEP_TIME);
    return () => window.clearInterval(timer);
  }, []);

  const state = step < 2 ? "here" : step === 2 ? "sending" : "voicemod";
  const leds = Array.from({ length: 36 }, (_, i) => (i === 7 && step === 3 ? SOUND_COLOUR : i < 4 ? SOUND_COLOUR : null));
  return (
    <div className="tour-sounds">
      <div className="tour-sources" role="radiogroup" aria-label={sounds.recorder.what}>
        {(["computer", "microphone", "both"] as const).map((option) => (
          <button
            key={option}
            type="button"
            role="radio"
            aria-checked={source === option}
            className={source === option ? "choice on" : "choice"}
            onClick={() => setSource(option)}
          >
            <span className="name">{sounds.recorder.sources[option].name}</span>
          </button>
        ))}
      </div>
      <div className={`tour-wave step-${step}`} aria-hidden="true">
        {SAMPLE_WAVE.map((height, i) => (
          <span key={i} style={{ height: `${height}%`, "--at": i } as CSSProperties} />
        ))}
        <i className="tour-handle start" />
        <i className="tour-handle end" />
      </div>
      <div className="tour-sound-row" aria-hidden="true">
        <div>
          <p className="title">{sounds.editor.names[source]}</p>
          <p className="muted">{sounds.seconds(2.4)}</p>
        </div>
        <span className={`sound-state ${state}`}>
          {state === "sending" && <i className="spinner" />}
          {sounds.states[state]}
        </span>
        <MiniBoard leds={leds} solid />
      </div>
    </div>
  );
}

/** How long each step of the sample macro shows, sped up */
const STEP_TIMES = [700, 1700, 800, 700, 1300];

export function Macro({ pictures }: { pictures: Pictures | null }) {
  const texts = useTexts();
  const { steps, library } = useMemo(() => sampleMacro(texts), [texts]);
  const timeline = useMemo(
    () => timelineOf({ id: "tour", name: "", colour: null, again: "stop", repeat: 1, restore: true, steps }, library),
    [steps, library]
  );
  // From 1 while it runs
  const [step, setStep] = useState(0);
  const [started, setStarted] = useState(0);
  const running = step > 0 ? { id: "tour", step, steps: steps.length, roundStarted: started } : null;

  useEffect(() => {
    if (step === 0) return;
    const timer = setTimeout(() => setStep(step < steps.length ? step + 1 : 0), STEP_TIMES[step - 1]);
    return () => clearTimeout(timer);
  }, [step, steps.length]);

  return (
    <>
      <div className="tour-macro">
        <div className="macro-head">
          <span className="chip selected" aria-hidden="true">
            <span className="dot" style={{ "--led": rgb(MACRO_COLOUR) } as CSSProperties} />
            {padName(texts, MACRO_PAD)}
          </span>
          <button
            type="button"
            className={running ? "button" : "button outline"}
            onClick={() => {
              setStarted(Date.now());
              setStep(running ? 0 : 1);
            }}
          >
            {running ? <StopIcon /> : <PlayIcon />}
            {running ? texts.stopMacro : texts.tryMacro}
          </button>
        </div>
        {/* Nothing here is saved: a drag goes back when let go */}
        <MacroTimeline
          timeline={timeline}
          library={library}
          running={running}
          bridge
          selection={[]}
          onSelection={() => {}}
          onChange={() => {}}
          cursor={0}
          onCursor={() => {}}
          describeAction={(action) => describe(action, texts, library, [])}
        />
      </div>

      <div className="tour-macro-side">
        <div className="tour-bezel">
          <DisplayCanvas frame={(running ? pictures?.steps[step - 1] : pictures?.ready) ?? ""} className="tour-oled small" />
        </div>
        <p>
          <Cap led={MACRO_COLOUR} breathe={running !== null} small />
          {texts.tour.breathes}
        </p>
        <p className="muted">{texts.tour.macroOptions}</p>
      </div>
    </>
  );
}

type Explainer = typeof import("../explain/Explainer");

let explainer: Explainer | null = null;

/** The explanations' code, loaded with the tour so that the Drezimo slide shows them from its first frame */
export function loadExplainer(): Promise<Explainer> {
  return import("../explain/Explainer").then((module) => (explainer = module));
}

const GESTURES: KnobGesture[] = ["turn", "holdTurn", "tap", "doubleTap", "longPress"];

/** The knob as the slide starts: the gestures that do nothing at first get something to show */
const SAMPLE_KNOB: KnobSettings = {
  turn: { action: "page" },
  holdTurn: { action: "rows" },
  tap: { action: "menu" },
  doubleTap: { action: "muteMic" },
  longPress: { action: "stopSounds" },
  doubleTapMs: 300,
  longPressMs: 600,
};

const AS_IN_VOICEMOD = Object.fromEntries(MODE_ROWS.map(([, saved]) => [saved, "voicemod"])) as PressAgainByMode;

function pressChoice(action: PressAction["action"]): PressAction {
  if (action === "macro") return { action, macroId: "" };
  if (action === "page") return { action, page: "" };
  if (action === "task") return { action, task: newTask("shortcut", null) };
  return { action };
}

/** The Drezimo page's tabs and rows, each tried in its explanation: nothing is saved */
export function DrezimoPage() {
  const texts = useTexts();
  const [demos, setDemos] = useState(explainer);
  const [tab, setTab] = useState<"pad" | "knob">("knob");
  const [knob, setKnob] = useState(SAMPLE_KNOB);
  const [gesture, setGesture] = useState<KnobGesture>("turn");
  const [pads, setPads] = useState(AS_IN_VOICEMOD);
  const [row, setRow] = useState(0);
  // As with Voicemod's bridge, which stops a single sound on Windows and macOS alike
  const outcomes = usePressOutcomes(true);
  const [mode, saved] = MODE_ROWS[row];

  useEffect(() => {
    if (!demos) loadExplainer().then(setDemos, () => {});
  }, [demos]);

  const rowButton = (on: boolean, name: string, value: string, onPick: () => void) => (
    <button key={name} type="button" className={on ? "choice on" : "choice"} aria-pressed={on} onClick={onPick}>
      <span className="text">
        <span className="name">{name}</span>
        <span className="muted">{value}</span>
      </span>
    </button>
  );

  let select: ReactNode;
  let demo: ReactNode = null;
  if (tab === "pad") {
    select = (
      <SearchSelect
        label={texts.kindNames[mode]}
        options={(outcomes ? choicesFor(mode, outcomes) : [pads[saved]]).map((value) => ({
          value,
          label: choiceLabel(texts, mode, value, outcomes),
        }))}
        value={pads[saved]}
        onChange={(picked) => setPads({ ...pads, [saved]: picked })}
        align="left"
        above
      />
    );
    if (demos) demo = <demos.PadDemo mode={mode} choice={pads[saved]} outcome={outcomes?.[mode][pads[saved]] ?? null} />;
  } else {
    select =
      gesture === "turn" || gesture === "holdTurn" ? (
        <SearchSelect
          label={texts.knobTab.gestures[gesture]}
          options={TURN_ACTIONS.map((action) => ({ value: action, label: texts.knobTab.turnActions[action] }))}
          value={knob[gesture].action}
          onChange={(action) => setKnob({ ...knob, [gesture]: { action } })}
          align="left"
          above
        />
      ) : (
        <SearchSelect
          label={texts.knobTab.gestures[gesture]}
          options={PRESS_ACTIONS.map((action) => ({ value: action, label: texts.knobTab.pressActions[action] }))}
          value={knob[gesture].action}
          onChange={(action) => setKnob({ ...knob, [gesture]: pressChoice(action) })}
          align="left"
          above
        />
      );
    if (demos) demo = <demos.KnobDemo gesture={gesture} knob={knob} />;
  }

  return (
    <>
      <div className="tour-drezimo-rows">
        <Segmented
          label={texts.nav.board}
          options={[
            { value: "pad" as const, label: texts.boardTabs.pad },
            { value: "knob" as const, label: texts.boardTabs.knob },
          ]}
          value={tab}
          onChange={setTab}
        />
        {tab === "pad"
          ? MODE_ROWS.map(([kind, kindSaved], i) =>
              rowButton(i === row, texts.kindNames[kind], choiceLabel(texts, kind, pads[kindSaved], outcomes), () => setRow(i))
            )
          : GESTURES.map((item) =>
              rowButton(item === gesture, texts.knobTab.gestures[item], actionName(texts, item, knob), () => setGesture(item))
            )}
      </div>
      <div className="tour-drezimo-stage">
        {demo}
        {select}
      </div>
    </>
  );
}

/** The Settings page as it opens, where the tour stays; the backup and the trophies are in its other tabs */
export function AllSet() {
  const texts = useTexts();
  const nothing = () => {};
  return (
    <div className="tour-window" inert>
      <div className="app">
        <Sidebar
          pages={PAGES}
          page="settings"
          connections={[
            { state: "ok", label: texts.boardConnected },
            { state: "ok", label: texts.voicemodConnected },
          ]}
          onSelect={nothing}
        />
        <main>
          <header className="page-header">
            <h1>{texts.nav.settings}</h1>
          </header>
          <Tabs label={texts.nav.settings} tabs={SETTINGS_TABS} names={texts.settingsTabs} tab="general" onTab={nothing}>
            <Section>
              <Row label={texts.language}>
                <Segmented label={texts.language} options={languages(texts)} value="system" onChange={nothing} />
              </Row>
              <Row label={texts.startAtLogin} text={texts.startAtLoginText}>
                <Toggle label={texts.startAtLogin} checked onChange={nothing} />
              </Row>
              <Row label={texts.tour.label} text={texts.tour.settingText}>
                <button type="button" className="button secondary calling">
                  {texts.tour.watch}
                </button>
              </Row>
            </Section>
          </Tabs>
        </main>
      </div>
    </div>
  );
}
