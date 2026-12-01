import { useState } from "react";
import { type CustomPad, type CustomPage, emptyPage, PAD_COUNT, placedOn } from "../customPages";
import { useTexts } from "../i18n";
import { PlusIcon } from "../icons";
import { useMacros } from "../macros";
import { SearchSelect } from "../SearchSelect";
import { Dialog } from "./PadPicker";

interface Props {
  /** What goes on the pad, as the title calls it */
  name: string;
  /** None for a sound still waiting for Voicemod: then only a free pad, kept for when it is there */
  pad: CustomPad | null;
  pages: CustomPage[];
  /** The pages with it on its pad, and where it went */
  onPlace: (pages: CustomPage[], page: string, pad: number) => void;
  /** Waiting for Voicemod: the free pad it goes on once there, and the pages to save first when one was made for it */
  onWait?: (page: CustomPage, pad: number, made: CustomPage[] | null) => void;
  onClose: () => void;
}

/** Puts a sound in Voicemod, or a macro, on a pad of the user's own pages; a sound waiting for Voicemod, on a free pad
 * once there */
export function PadPlacer({ name, pad, pages, onPlace, onWait, onClose }: Props) {
  const all = useTexts();
  // A macro is no sound: its own words where they would say so
  const texts = pad?.kind === "macro" ? { ...all.sounds.picker, ...all.macroPlacer } : all.sounds.picker;
  const [macros] = useMacros();
  const [pageId, setPageId] = useState(pages[0]?.id ?? "");
  const page = pages.find((one) => one.id === pageId) ?? pages[0];
  // An action, without a name of its own, shows as a dot
  const nameOf = (current: CustomPad) => {
    if (current.label) return current.label;
    if ("name" in current) return current.name;
    if (current.kind === "macro") return macros?.find((macro) => macro.id === current.id)?.name ?? "";
    return "•";
  };

  const placeAt = (index: number) => {
    // A page without gaps takes it on its first free pad
    if (!pad) {
      onWait?.(page, page.compact ? page.pads.indexOf(null) : index, null);
      return;
    }
    const placed = placedOn(page, index, pad);
    onPlace(
      pages.map((one) => (one.id === page.id ? placed.page : one)),
      page.name,
      placed.at
    );
  };

  return (
    <Dialog
      label={texts.title(name)}
      title={texts.title(name)}
      subtitle={pad ? texts.text : all.sounds.picker.waitText}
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
                const currentName = current ? nameOf(current) : "";
                let label = texts.free(i + 1);
                if (current) label = pad ? texts.replace(i + 1, currentName) : all.sounds.picker.used(i + 1, currentName);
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
                  onWait?.(made, 0, [made]);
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
