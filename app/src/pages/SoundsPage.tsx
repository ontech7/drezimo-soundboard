import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { type Dispatch, type DragEvent, type SetStateAction, useEffect, useRef, useState } from "react";
import { closedUp, type CustomPage, emptyPage, type Library, PAD_COUNT, useCustomPages, useLibrary } from "../customPages";
import { useDismiss } from "../dismiss";
import { type Texts, useTexts } from "../i18n";
import { SearchSelect } from "../SearchSelect";
import { DotsIcon, EditIcon, ImportIcon, PlayIcon, PlusIcon, StopIcon } from "../icons";
import {
  type Devices,
  drawPeaks,
  type OwnSound,
  type ReplayOutcome,
  type Sources,
  soundAudio,
  useOwnSounds,
  usePlayer,
} from "../ownSounds";
import { useSettings } from "../settings";
import type { Status } from "../status";
import { Tabs } from "../Tabs";
import { Dialog } from "./PadPicker";
import { PadRecordingCard, SourcesCard } from "./QuickRecording";
import { ReplayCard } from "./ReplayCard";
import { LookDialog, lookClass, lookStyle } from "./SoundLook";
import { ExportPackDialog, ImportPackDialog, isPack, PACK_EXTENSION, type PackSummary } from "./SoundPacks";
import { type Draft, SoundEditor } from "./SoundEditor";
import { SoundRecorder } from "./SoundRecorder";

interface Editing {
  kind: "edit";
  sound: OwnSound | null;
  recorded: number;
  name: string;
  imported?: { cutShort: boolean };
  draft?: Draft;
}

export type SoundsView =
  | { kind: "list" }
  // Recording again: the take before waits until a new one takes its place
  | { kind: "record"; take?: Editing }
  | Editing;

const TAKE_KEY = "drezimo.take";

/**
 * What the page shows, kept by the window. A recording or a file not saved yet waits in the editor, also for the next
 * time the window opens: until then it stays the latest recording on disk.
 */
export function useSoundsView(): [SoundsView, Dispatch<SetStateAction<SoundsView>>] {
  const [view, setView] = useState<SoundsView>(() => {
    try {
      const take = JSON.parse(localStorage.getItem(TAKE_KEY) ?? "null");
      if (take) return { ...take, kind: "edit", sound: null };
    } catch {
      // As if there were none
    }
    return { kind: "list" };
  });
  useEffect(() => {
    try {
      const take = takeOf(view);
      if (take) localStorage.setItem(TAKE_KEY, JSON.stringify(take));
      else localStorage.removeItem(TAKE_KEY);
    } catch {
      // Kept while the window is open only
    }
  }, [view]);
  return [view, setView];
}

/** A recording or a file not saved yet, in the editor or recorded again */
export function takeOf(view: SoundsView): Editing | null {
  if (view.kind === "edit") return view.sound ? null : view;
  return view.kind === "record" ? (view.take ?? null) : null;
}

/** What the open dialog offers; a file dropped is tried whatever its name */
const IMPORTED = ["mp3", "wav", "ogg", "flac", "m4a", "aac", "mp4", "m4v", "mov", "mkv", "webm", "aiff"];
/** Past this, a file dropped is read through the open dialog instead, so it never sits whole in the window */
const MAX_DROPPED = 200_000_000;

interface Imported {
  seconds: number;
  name: string;
  cutShort: boolean;
}

/** A file picked, by its path, or dropped */
type Source = string | File;

function nameOf(source: Source): string {
  return typeof source === "string" ? (source.split(/[\\/]/).pop() ?? source) : source.name;
}

/** Several files imported at once */
interface ImportReport {
  added: number;
  failed: { name: string; reason: string }[];
  /** Of which only the first minutes were kept */
  cutShort: string[];
  /** One among them, opened once the report is read */
  pack: Source | null;
}

export type SoundsTab = "sounds" | "quick";
const TABS: SoundsTab[] = ["sounds", "quick"];

const TOAST_TIME = 4000;

interface Props {
  status: Status;
  /** Kept by the window, so the page opens again on it */
  tab: SoundsTab;
  onTab: (tab: SoundsTab) => void;
  view: SoundsView;
  onView: Dispatch<SetStateAction<SoundsView>>;
  onRecording: (recording: boolean) => void;
  onOpenBoard: () => void;
}

export function SoundsPage({ status, tab, onTab, view, onView: setView, onRecording, onOpenBoard }: Props) {
  const all = useTexts();
  const texts = all.sounds;
  const sounds = useOwnSounds();
  const settings = useSettings();
  const library = useLibrary();
  const [pages, savePages, , savePagesNow] = useCustomPages();
  const [placing, setPlacing] = useState<string | null>(null);
  // Just saved for Voicemod: once it is there, or waits for it, the pad picker opens, or a toast says so
  const [waiting, setWaiting] = useState<{ id: string; onPad: boolean } | null>(null);
  const [deleting, setDeleting] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  // Several files, one after the other
  const [progress, setProgress] = useState<{ at: number; count: number } | null>(null);
  const [report, setReport] = useState<ImportReport | null>(null);
  const [dropping, setDropping] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [pack, setPack] = useState<PackSummary | null>(null);
  const [devices, setDevices] = useState<Devices | null>(null);
  // Listed each time the tab opens, so a device plugged in meanwhile shows
  useEffect(() => {
    if (tab !== "quick") return;
    invoke<Devices>("recording_devices")
      .then(setDevices)
      .catch(() => {});
  }, [tab]);
  // A pack still open when the page goes is let go
  const packNow = useRef(pack);
  packNow.current = pack;
  useEffect(
    () => () => {
      if (packNow.current) invoke("close_pack", { token: packNow.current.token }).catch(() => {});
    },
    []
  );
  const textsNow = useRef(texts);
  textsNow.current = texts;
  const voicemodOpen = status.voicemod.state === "connected";
  const ownSoundboard = library?.soundboards.find((soundboard) => soundboard.custom) ?? null;

  // Saved from anywhere, the board and the shortcut included: said here too
  useEffect(() => {
    const unlisten = listen<ReplayOutcome>("replay-saved", ({ payload }) => {
      const toasts = textsNow.current.toasts;
      if (payload.outcome === "saved") {
        const length = textsNow.current.seconds(payload.seconds);
        setToast(payload.sent ? toasts.replaySent(length) : toasts.replay(length));
      } else if (payload.outcome === "off") setToast(toasts.replayOff);
      else if (payload.outcome === "silent") setToast(toasts.replaySilent);
      else setToast(toasts.replayFailed);
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), TOAST_TIME);
    return () => window.clearTimeout(timer);
  }, [toast]);

  // What was waiting to be sent before going on a pad, once it is there or could not go. Until the sending starts, the
  // list may still show the sound as it was saved
  useEffect(() => {
    const sound = sounds?.find((one) => one.id === waiting?.id);
    if (!waiting || !sound || sound.sending) return;
    if (sound.failure) {
      setWaiting(null);
    } else if (sound.pending) {
      setWaiting(null);
      if (waiting.onPad) setPlacing(sound.id);
      else setToast(texts.toasts.pending);
    } else if (sound.voicemod && !sound.outdated) {
      setWaiting(null);
      if (waiting.onPad) setPlacing(sound.id);
      else setToast(texts.toasts.inVoicemod(sound.name));
    }
  }, [sounds, waiting, texts]);

  const opened = (imported: Imported) =>
    setView({
      kind: "edit",
      sound: null,
      recorded: imported.seconds,
      name: imported.name || texts.importer.untitled,
      imported: { cutShort: imported.cutShort },
    });
  const reasonOf = (reason: unknown) =>
    texts.importer.reasons[String(reason)] ?? texts.packs.reasons[String(reason)] ?? texts.importer.reasons.damaged;
  const notOpened = (reason: unknown) => setToast(reasonOf(reason));

  const openPack = (source: Source) =>
    (typeof source === "string"
      ? invoke<PackSummary>("open_pack_file", { path: source })
      : source.arrayBuffer().then((buffer) => invoke<PackSummary>("open_pack_data", new Uint8Array(buffer)))
    ).then(setPack);

  // In the editor, as the latest recording
  const openSound = (source: Source) =>
    (typeof source === "string"
      ? invoke<Imported>("import_sound_file", { path: source })
      : source.arrayBuffer().then((buffer) =>
          invoke<Imported>("import_sound_data", new Uint8Array(buffer), {
            headers: { name: encodeURIComponent(source.name) },
          })
        )
    ).then(opened);

  // Straight into the list: whether only its first minutes were kept
  const addSound = (source: Source) =>
    typeof source === "string"
      ? invoke<boolean>("add_sound_file", { path: source, untitled: texts.importer.untitled })
      : source.arrayBuffer().then((buffer) =>
          invoke<boolean>("add_sound_data", new Uint8Array(buffer), {
            headers: { name: encodeURIComponent(source.name), untitled: encodeURIComponent(texts.importer.untitled) },
          })
        );

  // One file opens in the editor, or says what its pack adds. Several go into the list one after the other, and a pack
  // among them opens after
  const importAll = async (sources: Source[]) => {
    const tooBig = (source: Source) => typeof source !== "string" && source.size > MAX_DROPPED;
    setImporting(true);
    if (sources.length === 1) {
      const [source] = sources;
      if (tooBig(source)) setToast(texts.importer.tooBig);
      else await (isPack(nameOf(source)) ? openPack(source) : openSound(source)).catch(notOpened);
      setImporting(false);
      return;
    }
    const [pack, ...morePacks] = sources.filter((source) => isPack(nameOf(source)));
    const outcome: ImportReport = {
      added: 0,
      failed: morePacks.map((source) => ({ name: nameOf(source), reason: texts.importer.reasons.onePack })),
      cutShort: [],
      pack: null,
    };
    const files = sources.filter((source) => !isPack(nameOf(source)));
    for (const [index, source] of files.entries()) {
      setProgress({ at: index + 1, count: files.length });
      const name = nameOf(source);
      if (tooBig(source)) {
        outcome.failed.push({ name, reason: texts.importer.tooBig });
        continue;
      }
      try {
        if (await addSound(source)) outcome.cutShort.push(name);
        outcome.added++;
      } catch (reason) {
        outcome.failed.push({ name, reason: reasonOf(reason) });
      }
    }
    setProgress(null);
    setImporting(false);
    if (pack && tooBig(pack)) outcome.failed.push({ name: nameOf(pack), reason: texts.importer.tooBig });
    else if (pack) outcome.pack = pack;
    if (outcome.failed.length > 0 || outcome.cutShort.length > 0) {
      setReport(outcome);
      return;
    }
    if (outcome.added > 0) setToast(texts.importer.imported(outcome.added));
    if (outcome.pack) openPack(outcome.pack).catch(notOpened);
  };

  const importFile = async () => {
    const paths = await open({
      multiple: true,
      directory: false,
      filters: [{ name: texts.importer.files, extensions: [...IMPORTED, PACK_EXTENSION] }],
    });
    if (paths && paths.length > 0) importAll(paths);
  };

  // Files from outside, dropped anywhere on the page but its dialogs; the window turns any other drop away
  const forUs = (event: DragEvent) =>
    event.dataTransfer.types.includes("Files") && !(event.target as Element).closest?.("dialog, [role=dialog]");
  const dropZone = {
    onDragOver: (event: DragEvent) => {
      if (!forUs(event)) return;
      event.preventDefault();
      event.stopPropagation();
      event.dataTransfer.dropEffect = importing ? "none" : "copy";
      setDropping(!importing);
    },
    onDragLeave: (event: DragEvent) => {
      if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setDropping(false);
    },
    onDrop: (event: DragEvent) => {
      if (!forUs(event)) return;
      event.preventDefault();
      event.stopPropagation();
      setDropping(false);
      const files = Array.from(event.dataTransfer.files);
      if (files.length > 0 && !importing) importAll(files);
    },
  };

  if (view.kind === "record") {
    return (
      <SoundRecorder
        onBack={() => setView(view.take ?? { kind: "list" })}
        onRecorded={(recorded, sources: Sources) =>
          setView({ kind: "edit", sound: null, recorded, name: texts.editor.names[sources] })
        }
        onRecording={onRecording}
      />
    );
  }

  if (view.kind === "edit") {
    return (
      <SoundEditor
        sound={view.sound}
        recorded={view.recorded}
        name={view.name}
        draft={view.draft}
        voicemod={{ open: voicemodOpen, soundboard: ownSoundboard?.name ?? null }}
        onBack={() => setView({ kind: "list" })}
        onRecordAgain={
          view.sound || view.imported ? undefined : (draft) => setView({ kind: "record", take: { ...view, draft } })
        }
        note={view.imported?.cutShort ? texts.importer.cutShort : undefined}
        onSaved={(id, toVoicemod, onPad) => {
          setView({ kind: "list" });
          if (!toVoicemod) setToast(texts.toasts.saved);
          else setWaiting({ id, onPad });
        }}
        onLeave={(draft) => setView((current) => (current.kind === "edit" && !current.sound ? { ...current, draft } : current))}
      />
    );
  }

  const placingSound = sounds?.find((sound) => sound.id === placing);
  const deletingSound = sounds?.find((sound) => sound.id === deleting);
  const mine = sounds?.filter((sound) => sound.origin !== "replay") ?? null;
  const replays = sounds?.filter((sound) => sound.origin === "replay") ?? null;
  const freshReplays = replays?.filter((sound) => sound.fresh).length ?? 0;

  const list = (shown: OwnSound[]) => (
    <ul className="own-sounds">
      {shown.map((sound) => (
        <SoundRow
          key={sound.id}
          sound={sound}
          library={library}
          pages={pages ?? []}
          onEdit={() => {
            if (sound.fresh) invoke("seen_own_sound", { id: sound.id }).catch(() => {});
            setView({ kind: "edit", sound, recorded: sound.recorded, name: sound.name });
          }}
          onPlace={() => setPlacing(sound.id)}
          onDelete={() => setDeleting(sound.id)}
          onExported={(done) => setToast(done ? texts.toasts.exported : texts.toasts.notExported)}
        />
      ))}
    </ul>
  );

  let importLabel = texts.importer.button;
  if (progress) importLabel = texts.importer.progress(progress.at, progress.count);
  else if (importing) importLabel = texts.importer.opening;

  const tools = (
    <>
      {sounds && sounds.length > 0 && (
        <button type="button" className="button ghost" onClick={() => setExporting(true)}>
          {texts.packs.exportButton}
        </button>
      )}
      <button type="button" className="button secondary with-icon" disabled={importing} onClick={importFile}>
        <ImportIcon />
        {importLabel}
      </button>
      <button type="button" className="button with-icon" onClick={() => setView({ kind: "record" })}>
        <PlusIcon />
        {texts.newSound}
      </button>
    </>
  );

  return (
    <div className="sounds-view" {...dropZone}>
      <header className="page-header">
        <div className="page-title">
          <h1>{all.nav.sounds}</h1>
          <p className="muted">{texts.intro}</p>
        </div>
        {tab === "sounds" && mine && mine.length > 0 && <div className="page-tools">{tools}</div>}
      </header>

      <Tabs label={all.nav.sounds} tabs={TABS} names={texts.tabs} tab={tab} onTab={onTab} counts={{ quick: freshReplays }}>
        {tab === "sounds" && (
          <>
            {mine && mine.length === 0 && (
              <section className="card sounds-empty">
                <p className="status-title">{texts.empty}</p>
                <p className="muted">{texts.emptyText}</p>
                <div className="sounds-empty-tools">{tools}</div>
                <p className="muted sounds-drop-hint">{texts.importer.dropHint}</p>
              </section>
            )}
            {mine && list(mine)}
          </>
        )}
        {tab === "quick" && (
          <>
            {settings && (
              <>
                <SourcesCard settings={settings} devices={devices} />
                <ReplayCard settings={settings} devices={devices} onOpenBoard={onOpenBoard} />
                <PadRecordingCard settings={settings} />
              </>
            )}
            {replays && (
              <section className="saved-replays">
                <h2>{texts.savedReplays}</h2>
                {replays.length === 0 ? <p className="muted">{texts.noReplays}</p> : list(replays)}
              </section>
            )}
          </>
        )}
      </Tabs>

      {placingSound && (
        <PadPlacer
          sound={placingSound}
          pages={pages ?? []}
          onPlace={(next, page, pad) => {
            savePages(next);
            setPlacing(null);
            setToast(texts.toasts.placed(page, pad + 1));
          }}
          onWait={async (page, pad, made) => {
            setPlacing(null);
            if (made) {
              savePages(made);
              await savePagesNow();
            }
            invoke<number | null>("set_own_sound_place", { id: placingSound.id, place: { page: page.id, pad } })
              .then((placed) =>
                setToast(
                  placed === null ? texts.toasts.placeLater(page.name, pad + 1) : texts.toasts.placed(page.name, placed + 1)
                )
              )
              .catch((reason) => console.error("cannot keep the sound's pad", reason));
          }}
          onClose={() => setPlacing(null)}
        />
      )}
      {deletingSound && (
        <DeleteDialog
          sound={deletingSound}
          inVoicemod={stillInVoicemod(deletingSound, library)}
          onClose={() => setDeleting(null)}
        />
      )}
      {toast && (
        <div className="toast" role="status">
          {toast}
        </div>
      )}
      {exporting && sounds && (
        <ExportPackDialog
          sounds={sounds}
          onClose={() => setExporting(false)}
          onDone={(count) => {
            setExporting(false);
            setToast(count === null ? texts.packs.notExported : texts.packs.exported(count));
          }}
        />
      )}
      {report && (
        <ImportReportDialog
          report={report}
          onClose={() => {
            setReport(null);
            if (report.pack) openPack(report.pack).catch(notOpened);
          }}
        />
      )}
      {pack && (
        <ImportPackDialog
          summary={pack}
          voicemodOpen={voicemodOpen}
          onClose={() => setPack(null)}
          onDone={(count) => {
            setPack(null);
            setToast(count === null ? texts.packs.notImported : texts.packs.imported(count));
          }}
        />
      )}
      {dropping && (
        <div className="drop-veil" aria-hidden="true">
          <ImportIcon />
          <p>{texts.importer.drop}</p>
          <p className="muted">{texts.importer.dropText}</p>
        </div>
      )}
    </div>
  );
}

/** Where a sound in Voicemod sits on the user's pages: the first pad that plays it */
function placeOf(pages: CustomPage[], voicemodId: string): { page: string; pad: number } | null {
  for (const page of pages) {
    const pad = page.pads.findIndex((one) => one?.kind === "sound" && one.id === voicemodId);
    if (pad >= 0) return { page: page.name, pad: pad + 1 };
  }
  return null;
}

/** Still in Voicemod: unless Voicemod's soundboards, once sent, no longer have it, as when deleted there */
function stillInVoicemod(sound: OwnSound, library: Library | null): boolean {
  if (!sound.voicemod) return false;
  if (!library || library.soundboards.length === 0) return true;
  return library.soundboards.some((soundboard) => soundboard.sounds.some((one) => one.id === sound.voicemod!.id));
}

type State = keyof Texts["sounds"]["states"];

function stateOf(sound: OwnSound, inVoicemod: boolean): State {
  if (sound.sending) return "sending";
  if (sound.failure) return "failed";
  if (sound.pending) return "pending";
  if (!inVoicemod) return "here";
  return sound.outdated ? "outdated" : "voicemod";
}

interface RowProps {
  sound: OwnSound;
  library: Library | null;
  pages: CustomPage[];
  onEdit: () => void;
  onPlace: () => void;
  onDelete: () => void;
  onExported: (done: boolean) => void;
}

function SoundRow({ sound, library, pages, onEdit, onPlace, onDelete, onExported }: RowProps) {
  const all = useTexts();
  const texts = all.sounds;
  const canvas = useRef<HTMLCanvasElement>(null);
  const player = usePlayer();
  const [playing, setPlaying] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [looking, setLooking] = useState(false);
  const menu = useDismiss<HTMLDivElement>(menuOpen, () => setMenuOpen(false));
  const inVoicemod = stillInVoicemod(sound, library);
  const state = stateOf(sound, inVoicemod);
  const place = inVoicemod && sound.voicemod ? placeOf(pages, sound.voicemod.id) : null;
  // Kept for when Voicemod has it
  const waitsFor = sound.place && pages.find((page) => page.id === sound.place?.page);

  // Again when its size changes, or it shows empty
  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const draw = () => drawPeaks(element, sound.peaks, "#9a9aa3");
    draw();
    const observer = new ResizeObserver(draw);
    observer.observe(element);
    return () => observer.disconnect();
  }, [sound.peaks]);

  const listen = async () => {
    if (playing) {
      player.stop();
      setPlaying(false);
      return;
    }
    try {
      const file = await soundAudio(sound.id, sound.cut);
      if (await player.play(file, 0, () => setPlaying(false))) setPlaying(true);
    } catch (reason) {
      console.error("cannot play an own sound", reason);
    }
  };

  const send = () => invoke("send_own_sound", { id: sound.id }).catch(() => {});

  const exportFile = async () => {
    setMenuOpen(false);
    const path = await save({
      title: texts.exportTitle,
      defaultPath: `${sound.name.replace(/[\\/:*?"<>|]/g, "_")}.wav`,
      filters: [{ name: "WAV", extensions: ["wav"] }],
    }).catch(() => null);
    if (!path) return;
    invoke("export_own_sound", { id: sound.id, path })
      .then(() => onExported(true))
      .catch(() => onExported(false));
  };

  let action = null;
  if (state === "failed" || state === "here") {
    action = (
      <button type="button" className="button secondary" onClick={send}>
        {state === "failed" ? texts.retry : texts.send}
      </button>
    );
  } else if (state === "outdated") {
    action = (
      <button type="button" className="button secondary" onClick={send}>
        {texts.update}
      </button>
    );
  } else if (state === "voicemod" || state === "pending") {
    let placeText = texts.onPad;
    if (place) placeText = texts.onPage(place.page, place.pad);
    else if (waitsFor) placeText = texts.goesOn(waitsFor.name, sound.place!.pad + 1);
    action = (
      <button type="button" className="button secondary" title={placeText} onClick={onPlace}>
        {placeText}
      </button>
    );
  }

  const length = sound.cut.end - sound.cut.start;
  return (
    <li className="own-sound">
      <button
        type="button"
        className={["play-round", playing ? "on" : "", lookClass(sound)].join(" ")}
        style={lookStyle(sound)}
        aria-label={playing ? texts.stop : texts.listen}
        title={playing ? texts.stop : texts.listen}
        onClick={listen}
      >
        {playing ? <StopIcon /> : <PlayIcon />}
      </button>
      <div className="own-sound-name">
        <p>
          <span>{sound.name}</span>
          {sound.fresh && <span className="own-sound-fresh">{texts.fresh}</span>}
        </p>
        <p className="muted">
          {texts.seconds(length)} · {made(sound.created, texts)}
          {texts.origins[sound.origin] && ` · ${texts.origins[sound.origin]}`}
        </p>
      </div>
      <canvas ref={canvas} className="own-sound-wave" aria-hidden="true" />
      <span className={`sound-state ${state}`}>
        {state === "sending" && <i className="spinner" aria-hidden="true" />}
        {texts.states[state]}
      </span>
      <div className="own-sound-actions">
        {action}
        <button type="button" className="icon-button" aria-label={texts.cutAgain} title={texts.cutAgain} onClick={onEdit}>
          <EditIcon />
        </button>
        <div className="anchor" ref={menu}>
          <button
            type="button"
            className="icon-button"
            aria-label={texts.more}
            title={texts.more}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            onClick={() => setMenuOpen(!menuOpen)}
          >
            <DotsIcon />
          </button>
          {menuOpen && (
            <div className="menu right" role="menu">
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  setMenuOpen(false);
                  setLooking(true);
                }}
              >
                {texts.look.menu}
              </button>
              <button type="button" role="menuitem" onClick={exportFile}>
                {texts.exportFile}
              </button>
              <button
                type="button"
                role="menuitem"
                className="danger"
                onClick={() => {
                  setMenuOpen(false);
                  onDelete();
                }}
              >
                {texts.deleteSound}
              </button>
            </div>
          )}
        </div>
      </div>
      {state === "failed" && sound.failure && <p className="own-sound-failure">{texts.failures[sound.failure]}</p>}
      {looking && <LookDialog sound={sound} onClose={() => setLooking(false)} />}
    </li>
  );
}

/** Today, yesterday or the date, as the window's language writes it */
function made(created: number, texts: Texts["sounds"]): string {
  const day = (time: number) => new Date(time).toDateString();
  if (day(created) === day(Date.now())) return texts.today;
  if (day(created) === day(Date.now() - 86_400_000)) return texts.yesterday;
  return new Date(created).toLocaleDateString(document.documentElement.lang || undefined, {
    day: "numeric",
    month: "short",
  });
}

interface PlacerProps {
  sound: OwnSound;
  pages: CustomPage[];
  /** The pages with the sound on its pad, and where it went */
  onPlace: (pages: CustomPage[], page: string, pad: number) => void;
  /** Not in Voicemod yet: the free pad it goes on once there, and the pages to save first when one was made for it */
  onWait: (page: CustomPage, pad: number, made: CustomPage[] | null) => void;
  onClose: () => void;
}

/** Puts a sound in Voicemod on a pad of the user's own pages; one waiting for Voicemod, on a free pad once there */
function PadPlacer({ sound, pages, onPlace, onWait, onClose }: PlacerProps) {
  const texts = useTexts().sounds.picker;
  const [pageId, setPageId] = useState(pages[0]?.id ?? "");
  const page = pages.find((one) => one.id === pageId) ?? pages[0];
  const pad = sound.voicemod && {
    kind: "sound" as const,
    id: sound.voicemod.id,
    name: sound.name,
    label: "",
    colour: sound.colour,
  };

  // A page without gaps takes it on its first free pad
  const placeAt = (index: number) => {
    if (!pad) {
      onWait(page, page.compact ? page.pads.indexOf(null) : index, null);
      return;
    }
    const placed = page.pads.map((old, i) => (i === index ? pad : old));
    const pads = page.compact ? closedUp(placed) : placed;
    onPlace(
      pages.map((one) => (one.id === page.id ? { ...one, pads } : one)),
      page.name,
      pads.indexOf(pad)
    );
  };

  return (
    <Dialog
      label={texts.title(sound.name)}
      title={texts.title(sound.name)}
      subtitle={pad ? texts.text : texts.waitText}
      className="placer"
      onClose={onClose}
    >
      <div className="dialog-body">
        {page ? (
          <>
            {pages.length > 1 && (
              <div className="placer-page">
                {texts.page}
                <SearchSelect
                  label={texts.page}
                  options={pages.map((one) => ({ value: one.id, label: one.name }))}
                  value={page.id}
                  autoFocus
                  onChange={setPageId}
                />
              </div>
            )}
            <div className="pads placer-pads">
              {Array.from({ length: PAD_COUNT }, (_, i) => {
                const current = page.pads[i];
                const currentName = current
                  ? current.label || ("name" in current && current.name) || (current.kind === "action" ? "•" : "")
                  : "";
                let label = texts.free(i + 1);
                if (current) label = pad ? texts.replace(i + 1, currentName || "") : texts.used(i + 1, currentName || "");
                return (
                  <button
                    key={i}
                    type="button"
                    className={current ? "pad placer-pad used" : "pad placer-pad empty"}
                    title={label}
                    aria-label={label}
                    disabled={!pad && !!current}
                    onClick={() => placeAt(i)}
                  >
                    {current ? <span>{currentName}</span> : <PlusIcon />}
                  </button>
                );
              })}
            </div>
          </>
        ) : (
          <div className="placer-none">
            <p className="muted">{texts.noPages}</p>
            <button
              type="button"
              className="button"
              data-autofocus
              onClick={() => {
                const made = emptyPage(texts.pageName);
                if (pad) {
                  made.pads[0] = pad;
                  onPlace([made], made.name, 0);
                } else {
                  onWait(made, 0, [made]);
                }
              }}
            >
              {texts.makePage}
            </button>
          </div>
        )}
      </div>
      <footer>
        <p />
        <button type="button" className="button secondary" onClick={onClose}>
          {texts.later}
        </button>
      </footer>
    </Dialog>
  );
}

/** Which of several files were imported, which not and why */
function ImportReportDialog({ report, onClose }: { report: ImportReport; onClose: () => void }) {
  const texts = useTexts().sounds.importer.report;
  return (
    <Dialog
      label={texts.title(report.added)}
      title={texts.title(report.added)}
      subtitle={report.added > 0 ? texts.text : undefined}
      className="compact pack-dialog"
      onClose={onClose}
    >
      <div className="dialog-body">
        {report.failed.length > 0 && (
          <>
            <p>{texts.failed}</p>
            <ul className="pack-names import-failed">
              {report.failed.map(({ name, reason }, i) => (
                <li key={i}>
                  {name}
                  <small>{reason}</small>
                </li>
              ))}
            </ul>
          </>
        )}
        {report.cutShort.length > 0 && <p className="muted">{texts.cutShort(report.cutShort.join(", "))}</p>}
      </div>
      <footer>
        <p />
        <button type="button" className="button" data-autofocus onClick={onClose}>
          {texts.close}
        </button>
      </footer>
    </Dialog>
  );
}

/** `inVoicemod`: its copy is still there, as far as Voicemod's soundboards tell */
function DeleteDialog({ sound, inVoicemod, onClose }: { sound: OwnSound; inVoicemod: boolean; onClose: () => void }) {
  const texts = useTexts().sounds.deleting;
  const [fromVoicemod, setFromVoicemod] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const confirm = async () => {
    setBusy(true);
    setError(null);
    try {
      await invoke("delete_own_sound", { id: sound.id, fromVoicemod: fromVoicemod && inVoicemod });
      onClose();
    } catch (reason) {
      setError(reason === "voicemodAway" ? texts.voicemodAway : texts.refused);
      setBusy(false);
    }
  };

  return (
    <Dialog
      label={texts.title(sound.name)}
      title={texts.title(sound.name)}
      subtitle={texts.text}
      className="compact"
      onClose={onClose}
    >
      <div className="dialog-body">
        {inVoicemod && (
          <label className="check-row">
            <input type="checkbox" checked={fromVoicemod} onChange={(event) => setFromVoicemod(event.target.checked)} />
            <span>
              {texts.alsoVoicemod}
              <small>{texts.alsoVoicemodText}</small>
            </span>
          </label>
        )}
        {error && (
          <p className="recorder-note failed" role="alert">
            {error}
          </p>
        )}
      </div>
      <footer>
        <p />
        <button type="button" className="button secondary" onClick={onClose}>
          {texts.cancel}
        </button>
        <button type="button" className="button danger" disabled={busy} onClick={confirm} data-autofocus>
          {texts.confirm}
        </button>
      </footer>
    </Dialog>
  );
}
