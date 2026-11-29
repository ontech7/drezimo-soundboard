import { type Key, language, onLanguage, t } from "./i18n";
import recordings from "./recording.json";
import { type Part, type Playing, playCut } from "./sound";

type Source = "computer" | "microphone" | "both";

interface Recording {
  seconds: number;
  /** Where the sound starts and ends, in seconds, before it is cut again */
  cut: [number, number];
  parts: Part[];
  /** Its wave, 1 to 100 */
  peaks: number[];
}

/** Three made-up recordings of the page's own sounds, and their waves (private/site-recording makes them) */
const RECORDINGS = recordings as unknown as Record<Source, Recording>;

const NAMES: Record<Source, Key> = {
  computer: "soundNameComputer",
  microphone: "soundNameMicrophone",
  both: "soundNameBoth",
};

/** As the app's editor allows, in seconds */
const SHORTEST = 0.3;
const STEP = 0.1;
const BAR = 6;
const LIT = "#ffb020";
const UNLIT = "#3a3a42";
const SENDING_MS = 1100;

type Saved = "no" | "sending" | "yes" | "changed";

const round = (seconds: number) => Math.round(seconds / STEP) * STEP;

function seconds(value: number) {
  const number = new Intl.NumberFormat(language(), { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  return t("macroSeconds", { value: number.format(value) });
}

/** The largest peak of each stretch, so the wave fits the width it has */
function fitPeaks(peaks: number[], count: number) {
  if (count >= peaks.length) return peaks;
  return Array.from({ length: count }, (_, i) =>
    Math.max(...peaks.slice(Math.floor((i * peaks.length) / count), Math.floor(((i + 1) * peaks.length) / count)))
  );
}

/** The Sounds section's editor: pick what was recorded, drag the handles, listen, save it onto a pad */
export function buildRecorder() {
  const editor = document.getElementById("cutter");
  if (!editor) return;
  const sources = [...editor.querySelectorAll<HTMLButtonElement>("[data-source]")];
  const wave = editor.querySelector<HTMLElement>(".wave")!;
  const canvas = wave.querySelector("canvas")!;
  const handles = [...wave.querySelectorAll<HTMLElement>(".handle")];
  const head = wave.querySelector<HTMLElement>(".cut-head")!;
  const times = editor.querySelector<HTMLElement>(".times")!;
  const listen = editor.querySelector<HTMLButtonElement>("#cut-listen")!;
  const length = editor.querySelector<HTMLElement>("#cut-length")!;
  const save = editor.querySelector<HTMLButtonElement>("#cut-save")!;
  const state = editor.querySelector<HTMLElement>("#cut-state")!;
  const pad = editor.querySelector<HTMLButtonElement>("#cut-pad")!;
  const note = editor.querySelector<HTMLElement>("#cut-note")!;

  let source: Source = "computer";
  let [start, end] = RECORDINGS.computer.cut;
  let saved: Saved = "no";
  let padCut: [number, number] = [start, end];
  let listening: Playing | null = null;
  let padPlaying: Playing | null = null;
  let frame = 0;
  let sending = 0;

  const recording = () => RECORDINGS[source];
  const percent = (at: number) => `${(at / recording().seconds) * 100}%`;

  const drawWave = () => {
    const width = wave.clientWidth;
    const height = wave.clientHeight;
    const ratio = devicePixelRatio || 1;
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    const context = canvas.getContext("2d");
    if (!context || width === 0) return;
    context.scale(ratio, ratio);
    const peaks = fitPeaks(recording().peaks, Math.floor(width / BAR));
    const step = width / peaks.length;
    peaks.forEach((peak, i) => {
      const at = ((i + 0.5) / peaks.length) * recording().seconds;
      const bar = Math.max(2, (peak / 100) * (height - 24));
      context.fillStyle = at >= start && at <= end ? LIT : UNLIT;
      context.beginPath();
      context.roundRect(i * step + 1, (height - bar) / 2, Math.max(2, step - 2.5), bar, 1.5);
      context.fill();
    });
  };

  const drawHandles = () => {
    handles.forEach((handle, i) => {
      const at = i === 0 ? start : end;
      handle.style.left = percent(at);
      handle.querySelector(".tag")!.textContent = seconds(at);
      handle.setAttribute("aria-valuemin", String(i === 0 ? 0 : round(start + SHORTEST)));
      handle.setAttribute("aria-valuemax", String(i === 0 ? round(end - SHORTEST) : recording().seconds));
      handle.setAttribute("aria-valuenow", at.toFixed(1));
      handle.setAttribute("aria-valuetext", seconds(at));
    });
    length.textContent = t("cutLength", { value: seconds(end - start) });
  };

  const drawTimes = () => {
    const marks = 4;
    times.replaceChildren(
      ...Array.from({ length: marks + 1 }, (_, i) => {
        const mark = document.createElement("span");
        mark.textContent = seconds((recording().seconds * i) / marks);
        return mark;
      })
    );
  };

  const drawSaved = () => {
    save.disabled = saved === "sending" || saved === "yes";
    save.textContent = t(saved === "yes" ? "cutSaved" : saved === "changed" ? "cutUpdate" : "cutSave");
    state.hidden = saved === "no" || saved === "changed";
    state.classList.toggle("sending", saved === "sending");
    state.querySelector("span")!.textContent = t(saved === "sending" ? "cutSending" : "cutInVoicemod");
    pad.hidden = saved === "no" || saved === "sending";
    pad.textContent = t(NAMES[source]);
    pad.setAttribute("aria-label", t("cutPadLabel", { name: t(NAMES[source]) }));
    note.textContent = t(saved === "yes" ? "cutOnPad" : saved === "changed" ? "cutChanged" : "cutHint");
  };

  const drawAll = () => {
    for (const button of sources) button.setAttribute("aria-checked", String(button.dataset.source === source));
    drawWave();
    drawHandles();
    drawTimes();
    drawSaved();
    listen.querySelector("span")!.textContent = t(listening ? "cutStop" : "cutListen");
  };

  const stopListening = () => {
    listening?.stop();
    listening = null;
    cancelAnimationFrame(frame);
    editor.classList.remove("running");
    listen.querySelector("span")!.textContent = t("cutListen");
  };

  const stopPad = () => {
    padPlaying?.stop();
    padPlaying = null;
    pad.classList.remove("on");
  };

  const tick = () => {
    const at = listening ? Math.max(0, listening.elapsed()) : Infinity;
    if (at > end - start) return stopListening();
    head.style.left = percent(start + at);
    frame = requestAnimationFrame(tick);
  };

  listen.addEventListener("click", () => {
    if (listening) return stopListening();
    stopPad();
    listening = playCut(recording().parts, start, end);
    if (!listening) return;
    editor.classList.add("running");
    listen.querySelector("span")!.textContent = t("cutStop");
    frame = requestAnimationFrame(tick);
  });

  pad.addEventListener("click", () => {
    if (padPlaying) return stopPad();
    stopListening();
    const [from, to] = padCut;
    const playing = playCut(recording().parts, from, to);
    if (!playing) return;
    padPlaying = playing;
    pad.classList.add("on");
    window.setTimeout(() => padPlaying === playing && stopPad(), (to - from + 0.1) * 1000);
  });

  save.addEventListener("click", () => {
    saved = "sending";
    drawSaved();
    // Voicemod takes a moment to have it; the page only shows that moment
    window.clearTimeout(sending);
    sending = window.setTimeout(() => {
      saved = "yes";
      padCut = [start, end];
      drawSaved();
    }, SENDING_MS);
  });

  const setCut = (edge: number, at: number) => {
    if (edge === 0) start = Math.min(Math.max(0, round(at)), round(end - SHORTEST));
    else end = Math.max(Math.min(recording().seconds, round(at)), round(start + SHORTEST));
    stopListening();
    if (saved === "yes" && (start !== padCut[0] || end !== padCut[1])) saved = "changed";
    drawWave();
    drawHandles();
    drawSaved();
  };

  const timeAt = (clientX: number) => {
    const box = wave.getBoundingClientRect();
    return ((clientX - box.left) / box.width) * recording().seconds;
  };

  handles.forEach((handle, edge) => {
    handle.addEventListener("pointerdown", (event) => {
      event.preventDefault();
      event.stopPropagation();
      handle.setPointerCapture(event.pointerId);
      handle.focus();
    });
    handle.addEventListener("pointermove", (event) => {
      if (handle.hasPointerCapture(event.pointerId)) setCut(edge, timeAt(event.clientX));
    });
    handle.addEventListener("keydown", (event) => {
      const now = edge === 0 ? start : end;
      const step = event.shiftKey ? 1 : STEP;
      const moves: Record<string, number> = {
        ArrowLeft: now - step,
        ArrowDown: now - step,
        ArrowRight: now + step,
        ArrowUp: now + step,
        Home: 0,
        End: recording().seconds,
      };
      if (!(event.key in moves)) return;
      event.preventDefault();
      setCut(edge, moves[event.key]);
    });
  });

  // A click on the wave brings the nearer handle there
  wave.addEventListener("click", (event) => {
    if ((event.target as HTMLElement).closest(".handle")) return;
    const at = timeAt(event.clientX);
    setCut(Math.abs(at - start) <= Math.abs(at - end) ? 0 : 1, at);
  });

  for (const button of sources) {
    button.addEventListener("click", () => {
      const next = button.dataset.source as Source;
      if (next === source) return;
      stopListening();
      stopPad();
      window.clearTimeout(sending);
      source = next;
      [start, end] = recording().cut;
      saved = "no";
      drawAll();
    });
  }

  new ResizeObserver(drawWave).observe(wave);
  drawAll();
  onLanguage(drawAll);
}

/** The card's small wave: the computer recording, its cut lit */
export function buildMiniCut() {
  const box = document.getElementById("mini-cut");
  if (!box) return;
  const { peaks, cut, seconds: total } = RECORDINGS.computer;
  const bars = fitPeaks(peaks, 32);
  box.replaceChildren(
    ...bars.map((peak, i) => {
      const bar = document.createElement("i");
      const at = ((i + 0.5) / bars.length) * total;
      bar.style.setProperty("--p", String(Math.max(8, peak)));
      bar.style.setProperty("--d", String(i));
      if (at >= cut[0] && at <= cut[1]) bar.className = "lit";
      return bar;
    })
  );
}
