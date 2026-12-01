import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { useBoardActivity } from "./board";
import { useBoardView } from "./boardView";
import { TEXTS, TextsContext } from "./i18n";
import { BoardPage, type BoardTab } from "./pages/BoardPage";
import { DiagnosticsPage } from "./pages/DiagnosticsPage";
import { GamesPage } from "./pages/GamesPage";
import { SettingsPage, type SettingsTab } from "./pages/SettingsPage";
import { MacrosPage } from "./pages/MacrosPage";
import { OverlayPage, type OverlayTab } from "./pages/OverlayPage";
import { PagesPage } from "./pages/PagesPage";
import { SoundboardPage, SoundboardTitle } from "./pages/SoundboardPage";
import { LeaveRecordingDialog } from "./pages/SoundRecorder";
import { type Batch, NO_BATCH, SoundsPage, type SoundsTab, takeOf, useSoundsView } from "./pages/SoundsPage";
import { DisplayButton } from "./DisplayPreview";
import { HelpIcon } from "./icons";
import type { MacroForPad } from "./macros";
import { useReplayState } from "./ownSounds";
import { VirtualKnob } from "./VirtualKnob";
import { saveSettings, useSettings } from "./settings";
import { connections, PAGES, type PageId, Sidebar } from "./Sidebar";
import { useStatus } from "./status";
import { newsOfLine, newsSince } from "./news/changelog";
import { WhatsNew } from "./news/WhatsNew";
import { Tour } from "./tour/Tour";
import { useNews } from "./updates";
import { windowReady } from "./window";
import { loadWrapped, type TrophyId, type Wrapped } from "./wrapped/wrapped";
import { WrappedDialog } from "./wrapped/WrappedDialog";

const HINT_TIME = 8000;
// How often an open window asks whether a month's Wrapped is due
const WRAPPED_CHECK_EVERY = 10 * 60 * 1000;

export default function App() {
  const status = useStatus();
  const settings = useSettings();
  const replay = useReplayState();
  // Kept here, so they go on while another page is shown
  const activity = useBoardActivity(12);
  const view = useBoardView();
  const [page, setPage] = useState<PageId>("soundboard");
  const [boardTab, setBoardTab] = useState<BoardTab>("pad");
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("general");
  const [overlayTab, setOverlayTab] = useState<OverlayTab>("sounds");
  const [soundsTab, setSoundsTab] = useState<SoundsTab>("sounds");
  const [soundsView, setSoundsView] = useSoundsView();
  const [soundsBatch, setSoundsBatch] = useState<Batch>(NO_BATCH);
  // While Sounds records, leaving the page asks first: the page it would go to, and what follows once there
  const [recording, setRecording] = useState(false);
  const [leaving, setLeaving] = useState<{ page: PageId; then?: () => void } | null>(null);
  // The style meter just found: a toast leads to it for a while
  const [styleFound, setStyleFound] = useState(false);
  // A page of the user's own to open in the Pages editor, from the Soundboard page, and a pad of it to select
  const [editing, setEditing] = useState<{ page: string; pad: number | null } | null>(null);
  // A macro being made for a pad, from the pad picker: the Macros editor offers to put it there
  const [macroFor, setMacroFor] = useState<MacroForPad | null>(null);
  // Until opened or closed here, the tour shows while not seen yet: at the first start, in the first frame
  const [tour, setTour] = useState<boolean | null>(null);
  // Where to find the tour again, once it is skipped
  const [hint, setHint] = useState(false);
  // As the tour: until opened or closed here, the Macro guide shows with the section while not seen yet
  const [macroGuide, setMacroGuide] = useState<boolean | null>(null);
  // The news of the version just installed, once; or again from Settings
  const [news, dismissNews] = useNews();
  const [newsAgain, setNewsAgain] = useState<string | null>(null);
  // A month's Wrapped: the one just ended opens by itself once, a past one from Settings
  const [wrapped, setWrapped] = useState<{ month: Wrapped; due: boolean } | null>(null);
  // Trophies just won: a toast tells them for a while
  const [won, setWon] = useState<TrophyId[]>([]);
  // macOS refused the keys of a shortcut or a text: stays until closed
  const [keysRefused, setKeysRefused] = useState(false);
  const ready = status !== null && settings !== null && news !== undefined;
  const language = settings?.shownLanguage ?? "english";

  // The first frame waits for the status and the settings, so the window never shows a state that changes at once
  useEffect(() => {
    if (ready) windowReady();
  }, [ready]);

  const tourShown = settings !== null && (tour ?? !settings.tourSeen);
  // After an update, the news of every version since those last shown
  const fresh = news && settings ? newsSince(settings.newsSeen, news.version, language) : null;
  const newsVersion = newsAgain ?? (fresh && news ? news.version : null);
  let newsShown = null;
  if (newsVersion && !tourShown) newsShown = newsAgain ? newsOfLine(newsAgain, language) : fresh;

  useEffect(() => {
    if (!styleFound) return;
    const timer = setTimeout(() => setStyleFound(false), HINT_TIME * 2);
    return () => clearTimeout(timer);
  }, [styleFound]);

  // The hint waits for the news to close, so it is seen
  const hintShown = hint && !newsShown;

  // After the tour and the news, the month just ended; checked again whenever the window comes back
  const wrappedWaits = !ready || tourShown || Boolean(newsShown) || wrapped !== null || !settings?.wrapped;
  const wrappedSeen = settings?.wrappedSeen;
  useEffect(() => {
    if (wrappedWaits) return;
    // A month opened from Settings meanwhile is not replaced by the one due
    let gone = false;
    const check = () => {
      if (document.visibilityState !== "visible") return;
      invoke<string | null>("wrapped_due")
        .then((month) => (month ? loadWrapped(month) : null))
        .then((month) => month && !gone && setWrapped({ month, due: true }))
        .catch((error) => console.error("cannot read the Wrapped", error));
    };
    check();
    document.addEventListener("visibilitychange", check);
    // A window left open into the 1st
    const timer = setInterval(check, WRAPPED_CHECK_EVERY);
    return () => {
      gone = true;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", check);
    };
  }, [wrappedWaits, wrappedSeen]);

  useEffect(() => {
    const stop = listen<TrophyId[]>("trophies-won", (event) => setWon((before) => [...before, ...event.payload]));
    return () => {
      stop.then((unlisten) => unlisten());
    };
  }, []);

  useEffect(() => {
    const stop = listen("keys-need-permission", () => setKeysRefused(true));
    return () => {
      stop.then((unlisten) => unlisten());
    };
  }, []);

  // While the style meter's toast shows, the trophies wait their turn
  useEffect(() => {
    if (won.length === 0 || styleFound) return;
    const timer = setTimeout(() => setWon([]), HINT_TIME);
    return () => clearTimeout(timer);
  }, [won, styleFound]);
  useEffect(() => {
    if (!hintShown) return;
    const timer = setTimeout(() => setHint(false), HINT_TIME);
    return () => clearTimeout(timer);
  }, [hintShown]);

  // Closing the window with the tour on counts as having seen it: the window would open again at each start otherwise
  useEffect(() => {
    if (!settings || !tourShown || settings.tourSeen) return;
    const unlisten = listen("window-closed", () => {
      setTour(true);
      saveSettings({ ...settings, tourSeen: true });
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [settings, tourShown]);

  // So does closing it on the Wrapped: the board is given back, and the month does not open again
  useEffect(() => {
    if (!settings || !wrapped) return;
    const unlisten = listen("window-closed", () => {
      if (wrapped.due) saveSettings({ ...settings, wrappedSeen: wrapped.month.month });
      setWrapped(null);
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [settings, wrapped]);

  useEffect(() => {
    document.documentElement.lang = language === "italian" ? "it" : "en";
  }, [language]);

  // The recording stopped meanwhile, as at its longest: nothing left to ask
  useEffect(() => {
    if (!recording) setLeaving(null);
  }, [recording]);

  if (!status || !settings) return null;
  const texts = TEXTS[language];
  const pages: PageId[] = settings.diagnostics ? [...PAGES, "diagnostics"] : PAGES;
  // Diagnostics turned off while shown
  const shown = page === "settings" || pages.includes(page) ? page : "soundboard";
  const boardOwnPage = view && view.page < view.own ? view.ids[view.page] : null;
  const macroGuideShown = shown === "macros" && !tourShown && (macroGuide ?? !settings.macroGuideSeen);
  const go = (next: PageId, then?: () => void) => {
    setEditing(null);
    setMacroFor(null);
    setPage(next);
    // Only a recording or a file not saved yet waits in Sounds: it opens on the list otherwise, as before
    if (next !== "sounds") setSoundsView((view) => takeOf(view) ?? { kind: "list" });
    then?.();
  };
  const open = (next: PageId, then?: () => void) => {
    if (recording && next !== "sounds") setLeaving({ page: next, then });
    else go(next, then);
  };
  const sidebarLines = connections(texts, status);
  if (settings.replay.enabled) {
    const words = texts.sounds.replay;
    sidebarLines.push({
      state: replay?.failed.length ? "warning" : "ok",
      label: words.sidebar(words.length(settings.replay.seconds)),
    });
  }

  return (
    <TextsContext.Provider value={texts}>
      <div className="app">
        <Sidebar pages={pages} page={shown} connections={sidebarLines} onSelect={open} />
        <main tabIndex={-1}>
          {/* The Sounds page has its own, which changes with what it shows */}
          {shown !== "sounds" && (
            <header className="page-header">
              {shown === "soundboard" ? <SoundboardTitle status={status} playable={!!view} /> : <h1>{texts.nav[shown]}</h1>}
              {(shown === "soundboard" || shown === "games") && (
                <div className="page-tools">
                  <DisplayButton />
                  <VirtualKnob />
                </div>
              )}
              {shown === "macros" && (
                <button type="button" className="button ghost help-button" onClick={() => setMacroGuide(true)}>
                  <HelpIcon />
                  {texts.macroGuideOpen}
                </button>
              )}
            </header>
          )}
          {shown === "soundboard" && (
            <SoundboardPage
              status={status}
              settings={settings}
              view={view}
              onMakePage={() => open("pages")}
              onEditPage={(id) => {
                setEditing({ page: id, pad: null });
                setPage("pages");
              }}
            />
          )}
          {shown === "sounds" && (
            <SoundsPage
              status={status}
              tab={soundsTab}
              onTab={setSoundsTab}
              view={soundsView}
              onView={setSoundsView}
              batch={soundsBatch}
              onBatch={setSoundsBatch}
              onRecording={setRecording}
              onOpenBoard={() => open("board")}
            />
          )}
          {shown === "pages" && (
            <PagesPage
              view={view ?? null}
              open={editing?.page ?? boardOwnPage}
              openPad={editing?.pad ?? null}
              shownPages={settings.shownPages}
              pressAgainByMode={settings.pressAgainByMode}
              singleStop={status.singleSoundStop}
              preview={{ playing: status.previewing, possible: status.voicemod.state === "connected" }}
              onMakeMacro={(made) => {
                open("macros");
                setMacroFor(made);
              }}
            />
          )}
          {shown === "macros" && (
            <MacrosPage
              status={status}
              shownPages={settings.shownPages}
              guide={macroGuideShown}
              forPad={macroFor}
              onPlaced={(page, pad) => {
                open("pages");
                setEditing({ page, pad });
              }}
              onForget={() => setMacroFor(null)}
              onGuideClose={() => {
                setMacroGuide(false);
                if (!settings.macroGuideSeen) saveSettings({ ...settings, macroGuideSeen: true });
              }}
            />
          )}
          {shown === "board" && (
            <BoardPage
              settings={settings}
              status={status}
              tab={boardTab}
              onTab={setBoardTab}
              onOpenPages={() => open("pages")}
              onOpenRecording={() => {
                setSoundsTab("quick");
                // A sound not saved yet would take the page: it waits behind the tab instead
                setSoundsView((view) => {
                  const take = takeOf(view);
                  return take ? { kind: "list", take } : view;
                });
                open("sounds");
              }}
            />
          )}
          {shown === "overlay" && <OverlayPage settings={settings} status={status} tab={overlayTab} onTab={setOverlayTab} />}
          {shown === "games" && <GamesPage settings={settings} />}
          {shown === "diagnostics" && <DiagnosticsPage status={status} activity={activity} />}
          {shown === "settings" && (
            <SettingsPage
              settings={settings}
              status={status}
              onTour={() => setTour(true)}
              onNews={setNewsAgain}
              onStyleFound={() => setStyleFound(true)}
              tab={settingsTab}
              onTab={setSettingsTab}
              onWrapped={(month) =>
                loadWrapped(month)
                  .then((shown) => shown && setWrapped({ month: shown, due: false }))
                  .catch((error) => console.error("cannot read the Wrapped", error))
              }
            />
          )}
        </main>
      </div>
      {leaving && recording && (
        <LeaveRecordingDialog
          onStay={() => setLeaving(null)}
          onStop={() => {
            setLeaving(null);
            go(leaving.page, leaving.then);
          }}
        />
      )}
      {tourShown && (
        <Tour
          onClose={(finished) => {
            setTour(false);
            setHint(!finished && !settings.tourSeen);
            if (!settings.tourSeen) saveSettings({ ...settings, tourSeen: true });
          }}
        />
      )}
      {newsVersion && newsShown && (
        <WhatsNew
          version={newsVersion}
          news={newsShown}
          onClose={() => {
            if (!newsAgain && news) {
              dismissNews();
              saveSettings({ ...settings, newsSeen: news.version });
            }
            setNewsAgain(null);
          }}
        />
      )}
      {wrapped && (
        <WrappedDialog
          wrapped={wrapped.month}
          onClose={() => {
            if (wrapped.due) saveSettings({ ...settings, wrappedSeen: wrapped.month.month });
            setWrapped(null);
          }}
        />
      )}
      {keysRefused && (
        <div className="toast permission-toast" role="alert">
          <div>
            <b>{texts.keysPermission.title}</b>
            <p>{texts.keysPermission.text}</p>
          </div>
          <div className="permission-buttons">
            <button
              type="button"
              onClick={() =>
                invoke("open_accessibility_settings").catch((error) => console.error("cannot open System Settings", error))
              }
            >
              {texts.keysPermission.open}
            </button>
            <button type="button" className="quiet" onClick={() => setKeysRefused(false)}>
              {texts.keysPermission.close}
            </button>
          </div>
        </div>
      )}
      {won.length > 0 && !styleFound && (
        <div className="toast" role="status">
          {texts.wrapped.won(won.map((trophy) => texts.wrapped.names[trophy][0]).join(", "))}
          <button
            type="button"
            // Once there: a recording may keep the page instead
            onClick={() =>
              open("settings", () => {
                setWon([]);
                setSettingsTab("trophies");
              })
            }
          >
            {texts.wrapped.see}
          </button>
        </div>
      )}
      {styleFound && (
        <div className="toast style-found" role="status">
          {texts.styleMeter.found}
          <button
            type="button"
            onClick={() =>
              open("overlay", () => {
                setStyleFound(false);
                setOverlayTab("style");
              })
            }
          >
            {texts.styleMeter.open}
          </button>
        </div>
      )}
      {hintShown && !styleFound && (
        <div className="toast" role="status">
          {texts.tour.later}
          <button
            type="button"
            onClick={() => {
              setHint(false);
              setTour(true);
            }}
          >
            {texts.tour.watch}
          </button>
        </div>
      )}
    </TextsContext.Provider>
  );
}
