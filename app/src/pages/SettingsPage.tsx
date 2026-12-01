import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { BackupCard } from "../BackupCard";
import { Row, Section, Segmented, Toggle } from "../controls";
import { type Texts, useTexts } from "../i18n";
import { type Language, type SettingsView, saveSettings } from "../settings";
import { newsOfLine } from "../news/changelog";
import type { FirmwareUpdate, Status } from "../status";
import { type UpdateState, useUpdateState } from "../updates";
import { Tabs } from "../Tabs";
import { TrophiesTab, WrappedTab } from "../wrapped/WrappedSettings";

export type SettingsTab = "general" | "advanced" | "trophies";
export const SETTINGS_TABS: SettingsTab[] = ["general", "advanced", "trophies"];

interface About {
  version: string;
  /** The firmware the app gives Drezimo */
  firmware: string;
}

const timeFormat = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
const dayFormat = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short" });

/** The time, and the day too when it was not today: checks wait until nobody uses the app, maybe for days */
function when(texts: Texts, millis: number): string {
  const at = new Date(millis);
  const time = timeFormat.format(at);
  return at.toDateString() === new Date().toDateString()
    ? texts.appUpdate.at(time)
    : texts.appUpdate.onDay(dayFormat.format(at), time);
}

/** A build made here does not update itself and says nothing about it */
type PublishedUpdateState = Exclude<UpdateState, { state: "local" }>;

function updateText(texts: Texts, update: PublishedUpdateState): string {
  switch (update.state) {
    case "unavailable":
    case "waiting":
    case "checking":
      return texts.appUpdate[update.state];
    case "upToDate":
      return texts.appUpdate.upToDate(when(texts, update.checkedAt));
    case "downloading":
      return texts.appUpdate.downloading(update.version);
    case "ready":
      return texts.appUpdate.ready(update.version);
    case "failed":
      return texts.appUpdate.failed(when(texts, update.at));
  }
}

/** The app's updates, with a button to look for one now, or to install at once the one downloaded */
function UpdateRow({ update }: { update: PublishedUpdateState }) {
  const texts = useTexts();
  const run = (command: string) => () => {
    invoke(command).catch((error) => console.error(`cannot ${command}`, error));
  };
  return (
    <Row label={texts.updates} text={updateText(texts, update)}>
      {update.state === "ready" ? (
        <button type="button" className="button" onClick={run("install_update")}>
          {texts.appUpdate.installNow}
        </button>
      ) : (
        update.state !== "unavailable" && (
          <button
            type="button"
            className="button secondary"
            disabled={update.state === "checking" || update.state === "downloading"}
            onClick={run("check_for_updates")}
          >
            {texts.appUpdate.checkNow}
          </button>
        )
      )}
    </Row>
  );
}

/** Under Drezimo's firmware: the update the app is giving it, or one that did not go through */
function firmwareNote(texts: Texts, update: FirmwareUpdate | null, firmware: string): string | undefined {
  if (!update) return undefined;
  return update.state === "failed" ? texts.boardFirmwareFailed(firmware) : texts.boardFirmwareUpdating(update.to);
}

export function languages(texts: Texts): { value: Language; label: string }[] {
  return [
    { value: "system", label: texts.system },
    { value: "italian", label: "Italiano" },
    { value: "english", label: "English" },
  ];
}

interface Props {
  settings: SettingsView;
  status: Status;
  onTour: () => void;
  /** Shows this version's news again, for a version that has some */
  onNews: (version: string) => void;
  /** The style meter was just found */
  onStyleFound: () => void;
  /** A month's Wrapped, again */
  onWrapped: (month: string) => void;
  /** Kept by the window, so the page opens again on it */
  tab: SettingsTab;
  onTab: (tab: SettingsTab) => void;
}

/** Clicks on the version, close together, that find the style meter */
const FIND_CLICKS = 7;
const FIND_GAP = 800;

export function SettingsPage({ settings, status, onTour, onNews, onStyleFound, onWrapped, tab, onTab }: Props) {
  const texts = useTexts();
  const clicks = useRef<number[]>([]);
  const clickVersion = () => {
    if (settings.style.found) return;
    const now = Date.now();
    const close = clicks.current.filter((at) => now - at < FIND_GAP * FIND_CLICKS);
    clicks.current = [...close, now];
    if (clicks.current.length < FIND_CLICKS) return;
    clicks.current = [];
    saveSettings({ ...settings, style: { ...settings.style, found: true, enabled: true } });
    onStyleFound();
  };
  // Undefined until known; null where the app cannot change it
  const [startAtLogin, setStartAtLogin] = useState<boolean | null>();
  const [loginFailed, setLoginFailed] = useState(false);
  const [about, setAbout] = useState<About>();
  const update = useUpdateState();
  const { board } = status;

  useEffect(() => {
    invoke<boolean | null>("start_at_login").then(setStartAtLogin);
    invoke<About>("about").then(setAbout);
  }, []);

  const changeStartAtLogin = (enabled: boolean) => {
    setLoginFailed(false);
    invoke("set_start_at_login", { enabled })
      .catch((error) => console.error("cannot change the login item", error))
      .then(() => invoke<boolean | null>("start_at_login"))
      .then((now) => {
        setStartAtLogin(now);
        setLoginFailed(now !== enabled);
      });
  };

  return (
    <Tabs label={texts.nav.settings} tabs={SETTINGS_TABS} names={texts.settingsTabs} tab={tab} onTab={onTab}>
      {tab === "general" && (
        <Section>
          <Row label={texts.language}>
            <Segmented
              label={texts.language}
              options={languages(texts)}
              value={settings.language}
              onChange={(language) => saveSettings({ ...settings, language })}
            />
          </Row>
          {startAtLogin !== undefined && (
            <Row
              label={texts.startAtLogin}
              text={startAtLogin === null ? texts.onlyInstalled : texts.startAtLoginText}
              note={loginFailed ? texts.startAtLoginFailed : undefined}
              disabled={startAtLogin === null}
            >
              <Toggle
                label={texts.startAtLogin}
                checked={startAtLogin === true}
                disabled={startAtLogin === null}
                onChange={changeStartAtLogin}
              />
            </Row>
          )}
          <Row label={texts.tour.label} text={texts.tour.settingText}>
            <button type="button" className="button secondary" onClick={onTour}>
              {texts.tour.watch}
            </button>
          </Row>
        </Section>
      )}

      {tab === "general" && about && (
        <Section title={texts.about}>
          <Row label={texts.version}>
            {/* Clicked seven times, it finds the style meter */}
            <span className="value" onClick={clickVersion}>
              {about.version}
            </span>
          </Row>
          {newsOfLine(about.version, settings.shownLanguage) && (
            <Row label={texts.news.label} text={texts.news.settingText}>
              <button type="button" className="button secondary" onClick={() => onNews(about.version)}>
                {texts.news.open}
              </button>
            </Row>
          )}
          <Row label={texts.boardFirmware} text={firmwareNote(texts, status.firmwareUpdate, about.firmware)}>
            <span className="value">{board.state === "connected" ? board.firmware : "—"}</span>
          </Row>
          <Row label={texts.voicemodVersion}>
            <span className="value">{status.voicemodVersion ?? "—"}</span>
          </Row>
          <Row label={texts.voicemodLicense}>
            <span className="value">{status.license ? texts.license(status.license) : "—"}</span>
          </Row>
          {update && update.state !== "local" && <UpdateRow update={update} />}
        </Section>
      )}
      {tab === "advanced" && <WrappedTab settings={settings} onOpen={onWrapped} />}
      {tab === "advanced" && <BackupCard />}
      {tab === "advanced" && (
        <Section>
          <Row label={texts.showDiagnostics} text={texts.diagnosticsText}>
            <Toggle
              label={texts.showDiagnostics}
              checked={settings.diagnostics}
              onChange={(diagnostics) => saveSettings({ ...settings, diagnostics })}
            />
          </Row>
        </Section>
      )}

      {tab === "trophies" && <TrophiesTab />}
    </Tabs>
  );
}
