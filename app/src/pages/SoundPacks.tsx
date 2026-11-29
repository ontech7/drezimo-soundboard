import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { useTexts } from "../i18n";
import type { OwnSound } from "../ownSounds";
import { Dialog } from "./PadPicker";

export const PACK_EXTENSION = "drezimo-sounds";
/** How many of a pack's names the import shows */
const NAMES_SHOWN = 6;

/** What a pack has, before it is imported (src-tauri/src/own_sounds/pack.rs) */
export interface PackSummary {
  /** The pack opened, to import or close that one and no other */
  token: number;
  names: string[];
  /** Already among the user's sounds: left out */
  already: string[];
}

export function isPack(name: string): boolean {
  return name.toLowerCase().endsWith(`.${PACK_EXTENSION}`);
}

/** Picks the sounds to share, then where the pack goes */
export function ExportPackDialog(props: { sounds: OwnSound[]; onClose: () => void; onDone: (count: number | null) => void }) {
  const texts = useTexts().sounds.packs;
  const [picked, setPicked] = useState<Set<string>>(() => new Set(props.sounds.map((sound) => sound.id)));
  const [busy, setBusy] = useState(false);
  const all = picked.size === props.sounds.length;

  const toggle = (id: string) => {
    const next = new Set(picked);
    if (!next.delete(id)) next.add(id);
    setPicked(next);
  };

  const exportPack = async () => {
    const path = await save({
      title: texts.exportTitle,
      defaultPath: `${texts.fileName}.${PACK_EXTENSION}`,
      filters: [{ name: texts.files, extensions: [PACK_EXTENSION] }],
    }).catch(() => null);
    if (!path) return;
    setBusy(true);
    const ids = props.sounds.filter((sound) => picked.has(sound.id)).map((sound) => sound.id);
    invoke<number>("export_pack", { ids, path })
      .then((count) => props.onDone(count))
      .catch(() => props.onDone(null));
  };

  return (
    <Dialog label={texts.exportTitle} title={texts.exportTitle} className="compact pack-dialog" onClose={props.onClose}>
      <div className="dialog-body">
        <p className="muted">{texts.exportText}</p>
        <label className="check-row pack-all">
          <input
            type="checkbox"
            checked={all}
            onChange={() => setPicked(all ? new Set() : new Set(props.sounds.map((sound) => sound.id)))}
          />
          <span>{texts.all(props.sounds.length)}</span>
        </label>
        <ul className="pack-list">
          {props.sounds.map((sound) => (
            <li key={sound.id}>
              <label className="check-row">
                <input type="checkbox" checked={picked.has(sound.id)} onChange={() => toggle(sound.id)} />
                <span>{sound.name}</span>
              </label>
            </li>
          ))}
        </ul>
      </div>
      <footer>
        <p className="muted">{texts.picked(picked.size)}</p>
        <button type="button" className="button secondary" onClick={props.onClose}>
          {texts.cancel}
        </button>
        <button type="button" className="button" disabled={busy || picked.size === 0} onClick={exportPack}>
          {texts.export}
        </button>
      </footer>
    </Dialog>
  );
}

/** A pack opened: what it adds, and whether its sounds go to Voicemod at once */
export function ImportPackDialog(props: {
  summary: PackSummary;
  voicemodOpen: boolean;
  onClose: () => void;
  onDone: (count: number | null) => void;
}) {
  const texts = useTexts().sounds.packs;
  const [sendThem, setSendThem] = useState(props.voicemodOpen);
  const [busy, setBusy] = useState(false);
  const { names, already } = props.summary;
  const adding = names.filter((name) => !already.includes(name));
  const shown = adding.slice(0, NAMES_SHOWN);

  // Closed any way but by importing it, the pack read goes
  const imported = useRef(false);
  const { token } = props.summary;
  useEffect(
    () => () => {
      if (!imported.current) invoke("close_pack", { token }).catch(() => {});
    },
    [token]
  );

  const importPack = () => {
    setBusy(true);
    imported.current = true;
    invoke<number>("import_pack", { token, sendThem })
      .then((count) => props.onDone(count))
      .catch(() => props.onDone(null));
  };

  return (
    <Dialog label={texts.importTitle} title={texts.importTitle} className="compact pack-dialog" onClose={props.onClose}>
      <div className="dialog-body">
        {adding.length > 0 ? (
          <>
            <p>{texts.adds(adding.length)}</p>
            <ul className="pack-names">
              {shown.map((name, i) => (
                <li key={i}>{name}</li>
              ))}
              {adding.length > shown.length && <li className="muted">{texts.more(adding.length - shown.length)}</li>}
            </ul>
          </>
        ) : (
          <p>{texts.nothingNew}</p>
        )}
        {already.length > 0 && <p className="muted">{texts.already(already.length)}</p>}
        {adding.length > 0 && (
          <label className="check-row">
            <input type="checkbox" checked={sendThem} onChange={(event) => setSendThem(event.target.checked)} />
            <span>
              {texts.send}
              <small>{props.voicemodOpen ? texts.sendText : texts.sendLater}</small>
            </span>
          </label>
        )}
      </div>
      <footer>
        <p />
        <button type="button" className="button secondary" onClick={props.onClose}>
          {adding.length > 0 ? texts.cancel : texts.close}
        </button>
        {adding.length > 0 && (
          <button type="button" className="button" disabled={busy} onClick={importPack}>
            {texts.import}
          </button>
        )}
      </footer>
    </Dialog>
  );
}
