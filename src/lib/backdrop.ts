// The picture behind the app: how it is shown, and making a picked picture
// small enough to keep.

import { logger } from "./log";
import { readPref, writePref } from "./prefs";

export interface BackdropOptions {
  /** How much of the picture comes through, in percent (5 to 100). */
  strength: number;
  /** Blur in pixels (0 to 30). */
  blur: number;
  /** Also behind the sidebar and the bars at the top and bottom. */
  bars: boolean;
}

export const BACKDROP_DEFAULTS: BackdropOptions = { strength: 35, blur: 4, bars: false };
export const STRENGTH = { min: 5, max: 100, step: 5 } as const;
export const BLUR = { min: 0, max: 30, step: 1 } as const;

/** The longest side a kept picture has, in pixels: enough for a 1440p window. */
const LONGEST = 2560;

const clamp = (value: unknown, min: number, max: number, fallback: number) => (typeof value === "number" && Number.isFinite(value) ? Math.min(max, Math.max(min, Math.round(value))) : fallback);

/** The options as they were left, or the defaults. */
export function readBackdropOptions(): BackdropOptions {
  const text = readPref("backdrop");
  if (!text) return { ...BACKDROP_DEFAULTS };
  try {
    const raw = JSON.parse(text) as Partial<Record<keyof BackdropOptions, unknown>>;
    return {
      strength: clamp(raw.strength, STRENGTH.min, STRENGTH.max, BACKDROP_DEFAULTS.strength),
      blur: clamp(raw.blur, BLUR.min, BLUR.max, BACKDROP_DEFAULTS.blur),
      bars: raw.bars === true,
    };
  } catch (error) {
    logger.debug("the background picture's options could not be read", error);
    return { ...BACKDROP_DEFAULTS };
  }
}

export function saveBackdropOptions(options: BackdropOptions): void {
  writePref("backdrop", JSON.stringify(options));
}

/**
 * Tells the styles whether a picture is shown: "off", "page" (behind the
 * pages) or "all" (also behind the sidebar and the bars).
 */
export function markBackdrop(picture: string | null, options: BackdropOptions): void {
  document.documentElement.dataset.backdrop = picture ? (options.bars ? "all" : "page") : "off";
}

/**
 * Draws a picture (a picked file, or a data URL) no larger than 2560 pixels
 * and gives it back as a JPEG data URL. Whatever the browser can show goes
 * in; an animation becomes its first frame, and see-through parts get a
 * dark ground.
 */
export async function scalePicture(source: Blob | string): Promise<string> {
  const url = typeof source === "string" ? source : URL.createObjectURL(source);
  try {
    const image = new Image();
    image.decoding = "async";
    await new Promise<void>((resolve, reject) => {
      image.onload = () => resolve();
      image.onerror = () => reject(new Error("That file is not a picture DCMM can read."));
      image.src = url;
    });
    if (image.naturalWidth === 0 || image.naturalHeight === 0) throw new Error("That picture is empty.");
    const scale = Math.min(1, LONGEST / Math.max(image.naturalWidth, image.naturalHeight));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
    const context = canvas.getContext("2d");
    if (!context) throw new Error("The picture could not be drawn.");
    context.fillStyle = "#0b0d11";
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    const jpeg = canvas.toDataURL("image/jpeg", 0.86);
    if (!jpeg.startsWith("data:image/jpeg;base64,")) throw new Error("The picture could not be turned into a JPEG.");
    logger.info(`background picture: ${image.naturalWidth}x${image.naturalHeight} drawn as ${canvas.width}x${canvas.height}, ${Math.round((jpeg.length * 3) / 4 / 1024)} KB`);
    return jpeg;
  } finally {
    if (typeof source !== "string") URL.revokeObjectURL(url);
  }
}
