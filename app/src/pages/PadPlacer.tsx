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
  pad: CustomPad;
  pages: CustomPage[];
  /** The pages with it on its pad, and where it went */
  onPlace: (pages: CustomPage[], page: string, pad: number) => void;
  onClose: () => void;
}

/** Puts a sound in Voicemod, or a macro, on a pad of the user's own pages */
export function PadPlacer({ name, pad, pages, onPlace, onClose }: Props) {
  const all = useTexts();
  // A macro is no sound: its own words where they would say so
  const texts = pad.kind === "macro" ? { ...all.sounds.picker, ...all.macroPlacer } : all.sounds.picker;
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
    const placed = placedOn(page, index, pad);
    onPlace(
      pages.map((one) => (one.id === page.id ? placed.page : one)),
      page.name,
      placed.at
    );
  };

  return (
    <Dialog label={texts.title(name)} title={texts.title(name)} subtitle={texts.text} className="placer" onClose={onClose}>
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
                return (
                  <button
                    key={i}
                    type="button"
                    className={current ? "pad placer-pad used" : "pad placer-pad empty"}
                    title={current ? texts.replace(i + 1, currentName) : texts.free(i + 1)}
                    aria-label={current ? texts.replace(i + 1, currentName) : texts.free(i + 1)}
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
                made.pads[0] = pad;
                onPlace([made], made.name, 0);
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
