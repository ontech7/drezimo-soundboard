import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import { AnchorPicker, Row, Section, Slider, Toggle } from "../controls";
import { useTexts } from "../i18n";
import { type SettingsView, saveSettings, type StyleSettings } from "../settings";
import { cleanPicture } from "../stylePictures";
import fontUrl from "../../src-tauri/src/overlay/PirataOne-Regular.ttf?url";

const RANKS = ["D", "C", "B", "A", "S", "SS", "SSS"];

/** The letters as the overlay draws them, for the window's preview */
const face = new FontFace("Drezimo Rank", `url(${fontUrl})`);
document.fonts.add(face);

/** The style meter, once found: on or off, where and how big, and a picture of the user's for any rank */
export function StyleTab({ settings }: { settings: SettingsView }) {
  const texts = useTexts();
  const words = texts.styleMeter;
  const style = settings.style;
  const change = (part: Partial<StyleSettings>) => saveSettings({ ...settings, style: { ...style, ...part } });
  // Null until read
  const [pictures, setPictures] = useState<(string | null)[] | null>(null);
  const [failed, setFailed] = useState<number | null>(null);
  const read = () =>
    invoke<(string | null)[]>("style_pictures")
      .then(setPictures)
      .catch((error) => console.error("cannot read the rank pictures", error));
  useEffect(() => {
    read();
    face.load().catch(() => {});
  }, []);

  const choose = async (rank: number, file: File) => {
    setFailed(null);
    try {
      const picture = await cleanPicture(file);
      await invoke("set_style_picture", { rank, ...picture });
      await read();
    } catch (error) {
      console.error("cannot use the picture", error);
      setFailed(rank);
    }
  };
  const remove = (rank: number) =>
    invoke("clear_style_picture", { rank })
      .then(read)
      .catch((error) => console.error("cannot remove the picture", error));

  return (
    <>
      <Section title={words.title} text={words.text}>
        <Row label={words.show} text={words.showText}>
          <Toggle label={words.show} checked={style.enabled} onChange={(enabled) => change({ enabled })} />
        </Row>
        <Row label={texts.position} text={words.screenText} disabled={!style.enabled}>
          <AnchorPicker
            label={texts.position}
            names={texts.anchors}
            value={style.anchor}
            disabled={!style.enabled}
            onChange={(anchor) => change({ anchor })}
          />
        </Row>
        <Row label={texts.size} disabled={!style.enabled}>
          <Slider
            label={texts.size}
            value={style.size}
            min={60}
            max={160}
            step={10}
            disabled={!style.enabled}
            onCommit={(size) => change({ size })}
          />
        </Row>
        <div className="actions">
          <button type="button" className="button" onClick={() => invoke("preview_style").catch(() => {})}>
            {texts.preview}
          </button>
        </div>
      </Section>

      <Section title={words.pictures} text={words.picturesText}>
        <div className="rank-pictures">
          {RANKS.map((rank, index) => (
            <RankSlot
              key={rank}
              rank={rank}
              index={index}
              picture={pictures?.[index] ?? null}
              failed={failed === index}
              onChoose={(file) => choose(index, file)}
              onRemove={() => remove(index)}
            />
          ))}
        </div>
      </Section>
    </>
  );
}

function RankSlot(props: {
  rank: string;
  index: number;
  picture: string | null;
  failed: boolean;
  onChoose: (file: File) => void;
  onRemove: () => void;
}) {
  const texts = useTexts();
  const words = texts.styleMeter;
  const input = useRef<HTMLInputElement>(null);
  return (
    <div className="rank-slot">
      <div className="rank-picture">
        {props.picture ? (
          <img src={props.picture} alt={props.rank} />
        ) : (
          <span className={`rank-letters rank-${props.index}`}>{props.rank}</span>
        )}
      </div>
      <input
        ref={input}
        type="file"
        accept="image/png,image/jpeg,image/webp,image/gif"
        hidden
        onChange={(event) => {
          const file = event.target.files?.[0];
          event.target.value = "";
          if (file) props.onChoose(file);
        }}
      />
      <div className="rank-buttons">
        <button type="button" className="link" onClick={() => input.current?.click()}>
          {props.picture ? words.change : words.choose}
        </button>
        {props.picture && (
          <button type="button" className="link" onClick={props.onRemove}>
            {words.remove}
          </button>
        )}
      </div>
      {props.failed && <p className="rank-failed">{words.failed}</p>}
    </div>
  );
}
