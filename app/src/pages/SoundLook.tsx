import { invoke } from "@tauri-apps/api/core";
import { type CSSProperties, useRef, useState } from "react";
import { pictureUrl } from "../boardView";
import { rgb } from "../customPages";
import { Swatches } from "../editing";
import { useTexts } from "../i18n";
import type { OwnSound } from "../ownSounds";
import { Dialog } from "./PadPicker";

/** The side of the picture kept, in pixels: twice the largest it shows */
const PICTURE_SIDE = 160;

export function soundPicture(sound: OwnSound): string | null {
  return sound.picture ? pictureUrl(`own/${sound.id}/${sound.picture}`) : null;
}

/** The round button's class for its look */
export function lookClass(sound: OwnSound): string {
  return sound.picture ? "pictured" : sound.colour ? "coloured" : "";
}

/** The look of a sound's round button: its picture, else its colour */
export function lookStyle(sound: OwnSound): CSSProperties | undefined {
  const picture = soundPicture(sound);
  if (picture) return { backgroundImage: `url("${picture}")` };
  if (sound.colour) return { "--look": rgb(sound.colour) } as CSSProperties;
  return undefined;
}

/** A sound's colour, which its pads take, and its picture */
export function LookDialog({ sound, onClose }: { sound: OwnSound; onClose: () => void }) {
  const texts = useTexts().sounds.look;
  const input = useRef<HTMLInputElement>(null);
  const [failed, setFailed] = useState(false);
  const picture = soundPicture(sound);

  const setPicture = (png: Uint8Array) =>
    invoke("set_own_sound_picture", png, { headers: { id: sound.id } }).then(() => setFailed(false));

  const picked = (file: File | undefined) => {
    if (!file) return;
    squarePng(file)
      .then(setPicture)
      .catch((reason) => {
        console.error("cannot use the picture", reason);
        setFailed(true);
      });
  };

  return (
    <Dialog label={texts.title} title={texts.title} subtitle={sound.name} className="compact look-dialog" onClose={onClose}>
      <div className="dialog-body">
        <p className="replay-label">{texts.colour}</p>
        <Swatches
          colour={sound.colour}
          onChange={(colour) => invoke("set_own_sound_colour", { id: sound.id, colour }).catch(() => {})}
        />
        <p className="muted">{texts.colourText}</p>
        <p className="replay-label">{texts.picture}</p>
        <div className="look-picture">
          <span className={`play-round look-preview ${lookClass(sound)}`} style={lookStyle(sound)} aria-hidden="true" />
          <button type="button" className="button secondary" onClick={() => input.current?.click()}>
            {picture ? texts.change : texts.choose}
          </button>
          {picture && (
            <button type="button" className="button ghost" onClick={() => setPicture(new Uint8Array()).catch(() => {})}>
              {texts.remove}
            </button>
          )}
          <input
            ref={input}
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif"
            hidden
            onChange={(event) => {
              picked(event.target.files?.[0]);
              event.target.value = "";
            }}
          />
        </div>
        {failed && (
          <p className="recorder-note failed" role="alert">
            {texts.notAPicture}
          </p>
        )}
      </div>
      <footer>
        <p />
        <button type="button" className="button" onClick={onClose}>
          {texts.done}
        </button>
      </footer>
    </Dialog>
  );
}

/** The picture's middle square, small, as a PNG */
async function squarePng(file: File): Promise<Uint8Array> {
  const url = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
  const image = new Image();
  image.src = url;
  await image.decode();
  const side = Math.min(image.naturalWidth, image.naturalHeight);
  const canvas = document.createElement("canvas");
  canvas.width = PICTURE_SIDE;
  canvas.height = PICTURE_SIDE;
  const context = canvas.getContext("2d");
  if (!context || side === 0) throw new Error("no picture");
  context.imageSmoothingQuality = "high";
  const [left, top] = [(image.naturalWidth - side) / 2, (image.naturalHeight - side) / 2];
  context.drawImage(image, left, top, side, side, 0, 0, PICTURE_SIDE, PICTURE_SIDE);
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!blob) throw new Error("no picture");
  return new Uint8Array(await blob.arrayBuffer());
}
