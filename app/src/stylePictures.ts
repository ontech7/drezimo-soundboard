// A picture chosen for a rank of the style meter, made ready for the overlay: a black background turned see-through,
// the empty margins cut away, no bigger than the app keeps (src-tauri/src/style_pictures.rs).

const MAX_SIDE = 600;
/** Pixels this dark, on a picture without transparency, are background; up to the next ones, partly */
const BLACK = 16;
const BLACK_EDGE = 48;
/** Below this alpha a pixel counts as empty when cutting the margins */
const EMPTY = 12;

export interface CleanPicture {
  width: number;
  height: number;
  /** In base64, RGBA */
  rgba: string;
  /** A PNG data URL, for the window's preview */
  png: string;
}

export async function cleanPicture(file: File): Promise<CleanPicture> {
  const bitmap = await createImageBitmap(file);
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("no canvas");
  context.drawImage(bitmap, 0, 0);
  bitmap.close();
  const data = context.getImageData(0, 0, canvas.width, canvas.height);
  if (isOpaque(data)) keyOutBlack(data);
  const box = inkBox(data);
  if (!box) throw new Error("empty");
  context.putImageData(data, 0, 0);

  const ratio = Math.min(1, MAX_SIDE / Math.max(box.width, box.height));
  const out = document.createElement("canvas");
  out.width = Math.max(1, Math.round(box.width * ratio));
  out.height = Math.max(1, Math.round(box.height * ratio));
  const outContext = out.getContext("2d", { willReadFrequently: true });
  if (!outContext) throw new Error("no canvas");
  outContext.imageSmoothingQuality = "high";
  outContext.drawImage(canvas, box.x, box.y, box.width, box.height, 0, 0, out.width, out.height);
  const pixels = outContext.getImageData(0, 0, out.width, out.height).data;
  return { width: out.width, height: out.height, rgba: base64(pixels), png: out.toDataURL("image/png") };
}

function isOpaque(data: ImageData): boolean {
  for (let i = 3; i < data.data.length; i += 4) if (data.data[i] < 250) return false;
  return true;
}

/** The black background see-through, the edges against it partly, their colour as it was before the black */
function keyOutBlack(data: ImageData) {
  const pixels = data.data;
  for (let i = 0; i < pixels.length; i += 4) {
    const light = Math.max(pixels[i], pixels[i + 1], pixels[i + 2]);
    const alpha = Math.min(1, Math.max(0, (light - BLACK) / (BLACK_EDGE - BLACK)));
    if (alpha < 1) {
      for (let channel = 0; channel < 3; channel += 1) {
        pixels[i + channel] = alpha > 0 ? Math.min(255, pixels[i + channel] / alpha) : 0;
      }
    }
    pixels[i + 3] = Math.round(alpha * 255);
  }
}

/** Where the picture has something, with a pixel of margin */
function inkBox(data: ImageData): { x: number; y: number; width: number; height: number } | null {
  let [left, top, right, bottom] = [data.width, data.height, -1, -1];
  for (let y = 0; y < data.height; y += 1) {
    for (let x = 0; x < data.width; x += 1) {
      if (data.data[(y * data.width + x) * 4 + 3] < EMPTY) continue;
      left = Math.min(left, x);
      right = Math.max(right, x);
      top = Math.min(top, y);
      bottom = Math.max(bottom, y);
    }
  }
  if (right < 0) return null;
  const x = Math.max(0, left - 1);
  const y = Math.max(0, top - 1);
  return { x, y, width: Math.min(data.width, right + 2) - x, height: Math.min(data.height, bottom + 2) - y };
}

function base64(bytes: Uint8ClampedArray): string {
  let text = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    text += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(text);
}
