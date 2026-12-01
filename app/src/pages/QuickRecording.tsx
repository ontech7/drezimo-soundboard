import { Segmented, Toggle } from "../controls";
import { useTexts } from "../i18n";
import { BoardIcon, SoundIcon } from "../icons";
import type { Devices, Kind } from "../ownSounds";
import { SearchSelect } from "../SearchSelect";
import { type QuickRecording, type QuickSources, type SettingsView, saveSettings } from "../settings";

const SOURCES: QuickSources[] = ["computer", "microphone", "both"];

/** What is recorded: a Mac that cannot record what it plays takes the microphone (src-tauri/src/own_sounds/quick.rs) */
export function recordedSources(quick: QuickRecording, devices: Devices | null): QuickSources {
  return (devices?.computerAudio ?? true) ? quick.sources : "microphone";
}

export function recordedKinds(sources: QuickSources): Kind[] {
  return sources === "both" ? ["microphone", "computer"] : [sources];
}

function deviceList(devices: Devices | null, kind: Kind) {
  return (kind === "microphone" ? devices?.microphones : devices?.outputs) ?? [];
}

/** The device a source records from: the one picked while it is there, else the one the system gives */
export function recordedDevice(quick: QuickRecording, devices: Devices | null, kind: Kind) {
  const list = deviceList(devices, kind);
  const picked = kind === "microphone" ? quick.microphone : quick.output;
  return list.find((device) => device.id === picked) ?? list.find((device) => device.suggested) ?? null;
}

/** The Quick recording tab's first card: what the instant replay and a pad held to record take, from which devices */
export function SourcesCard({ settings, devices }: { settings: SettingsView; devices: Devices | null }) {
  const all = useTexts();
  const texts = all.sounds.quick;
  const quick = settings.quickRecording;
  const computerAudio = devices?.computerAudio ?? true;
  const sources = recordedSources(quick, devices);

  const change = (next: Partial<QuickRecording>) => saveSettings({ ...settings, quickRecording: { ...quick, ...next } });

  return (
    <section className="card replay-card">
      <div className="replay-head">
        <span className="replay-icon sources" aria-hidden="true">
          <SoundIcon />
        </span>
        <div>
          <h2>{texts.title}</h2>
          <p className="muted">{texts.text}</p>
        </div>
      </div>
      <div>
        <Segmented<QuickSources>
          label={texts.title}
          options={SOURCES.filter((option) => computerAudio || option === "microphone").map((option) => ({
            value: option,
            label: texts.sources[option],
          }))}
          value={sources}
          onChange={(picked) => change({ sources: picked })}
        />
        {!computerAudio && <p className="muted replay-note">{all.sounds.recorder.noComputerAudio}</p>}
        <div className="replay-devices">
          {recordedKinds(sources).map((kind) => {
            const suggested = deviceList(devices, kind).find((device) => device.suggested)?.id ?? "";
            const picked = kind === "microphone" ? quick.microphone : quick.output;
            return (
              <SearchSelect
                key={kind}
                label={all.sounds.recorder[kind]}
                options={deviceList(devices, kind).map((device) => ({
                  value: device.id,
                  label: device.default ? all.sounds.recorder.systemDefault(device.name) : device.name,
                }))}
                value={picked ?? suggested}
                onChange={(choice) => {
                  // The suggested one stays the system's choice, so it follows a change of the default
                  const device = choice === suggested ? null : choice;
                  change(kind === "microphone" ? { microphone: device } : { output: device });
                }}
              />
            );
          })}
        </div>
      </div>
    </section>
  );
}

/** The Quick recording tab's card for an empty pad held down, also switched on the Drezimo page */
export function PadRecordingCard({ settings }: { settings: SettingsView }) {
  const texts = useTexts();
  const recording = settings.padRecording;
  return (
    <section className="card replay-card">
      <div className="replay-head">
        <span className="replay-icon pad" aria-hidden="true">
          <BoardIcon />
        </span>
        <div>
          <h2>{texts.recordOnPads}</h2>
          <p className="muted">{texts.recordOnPadsText}</p>
        </div>
        <Toggle
          label={texts.recordOnPadsRow}
          checked={recording.enabled}
          onChange={(enabled) => saveSettings({ ...settings, padRecording: { ...recording, enabled } })}
        />
      </div>
    </section>
  );
}
