import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { Row, Section, Toggle } from "../controls";
import { useTexts } from "../i18n";
import { SearchSelect } from "../SearchSelect";
import { type SettingsView, saveSettings } from "../settings";
import { TrophyCard } from "./WrappedDialog";
import { loadMonths, loadTrophies, monthName, TROPHY_GROUPS, type Trophy } from "./wrapped";

/** Settings' Wrapped tab: whether it opens by itself, and the past months */
export function WrappedTab({ settings, onOpen }: { settings: SettingsView; onOpen: (month: string) => void }) {
  const words = useTexts().wrapped;
  const [months, setMonths] = useState<string[]>([]);
  const [month, setMonth] = useState<string | null>(null);

  useEffect(() => {
    const refresh = () => {
      setMonth(null);
      loadMonths()
        .then(setMonths)
        .catch((error) => console.error("cannot read the Wrapped months", error));
    };
    refresh();
    // Counts imported from a backup
    const stop = listen("stats-replaced", refresh);
    return () => {
      stop.then((unlisten) => unlisten());
    };
  }, []);

  const chosen = month ?? months[0] ?? null;

  return (
    <Section title={words.label}>
      <Row label={words.monthly} text={words.monthlyText}>
        <Toggle
          label={words.monthly}
          checked={settings.wrapped}
          onChange={(wrapped) => saveSettings({ ...settings, wrapped })}
        />
      </Row>
      <Row label={words.again} text={months.length > 0 ? words.againText : words.noneYet} disabled={months.length === 0}>
        <div className="wrapped-again">
          <SearchSelect
            label={words.whichMonth}
            options={months.map((value) => ({ value, label: monthName(value, words.locale) }))}
            value={chosen ?? ""}
            onChange={setMonth}
            searchLabel={words.searchMonth}
            disabled={months.length === 0}
          />
          <button
            type="button"
            className="button secondary"
            disabled={chosen === null}
            onClick={() => chosen && onOpen(chosen)}
          >
            {words.open}
          </button>
        </div>
      </Row>
    </Section>
  );
}

/** Settings' Trophies tab: every trophy, by its group, with the day it was won */
export function TrophiesTab() {
  const words = useTexts().wrapped;
  const [trophies, setTrophies] = useState<Trophy[]>([]);

  useEffect(() => {
    const refresh = () => {
      loadTrophies()
        .then(setTrophies)
        .catch((error) => console.error("cannot read the trophies", error));
    };
    refresh();
    // A trophy won while the tab is open shows at once, and so do those of a backup
    const stops = [listen("trophies-won", refresh), listen("stats-replaced", refresh)];
    return () => {
      stops.forEach((stop) => stop.then((unlisten) => unlisten()));
    };
  }, []);

  const won = new Map(trophies.map((trophy) => [trophy.id, trophy.won]));
  const wonCount = trophies.filter((trophy) => trophy.won).length;
  const date = (day: string) => {
    const [year, number, of] = day.split("-").map(Number);
    return new Intl.DateTimeFormat(words.locale, { day: "numeric", month: "long", year: "numeric" }).format(
      new Date(year, number - 1, of)
    );
  };

  return (
    <Section title={words.trophies} text={words.trophiesText(wonCount, trophies.length)}>
      {(Object.keys(TROPHY_GROUPS) as (keyof typeof TROPHY_GROUPS)[]).map((group) => (
        <div key={group} className="trophy-group">
          <h3>{words.groups[group]}</h3>
          <div className="trophy-grid">
            {TROPHY_GROUPS[group].map((trophy) => {
              const day = won.get(trophy);
              return (
                <TrophyCard key={trophy} trophy={trophy} won={Boolean(day)} note={day ? words.wonOn(date(day)) : undefined} />
              );
            })}
          </div>
        </div>
      ))}
    </Section>
  );
}
