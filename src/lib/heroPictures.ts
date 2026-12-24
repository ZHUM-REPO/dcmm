// Pictures of a hero for the game's interface: what the game has, and how a
// picture the player chose is placed in the frame of one.

import type { HeroPicture, PictureKind } from "./types";

/** What each is called, and where the game shows it. */
export const KINDS: { kind: PictureKind; label: string; hint: string }[] = [
  { kind: "card", label: "Card", hint: "The large picture" },
  { kind: "hurt", label: "Card, hurt", hint: "With little health" },
  { kind: "gloat", label: "Card, gloating", hint: "When things go well" },
  { kind: "small", label: "Small portrait", hint: "In lists and beside names" },
  { kind: "minimap", label: "Minimap", hint: "The icon on the map" },
  { kind: "topBar", label: "Top bar", hint: "At the top of the screen" },
  { kind: "weapon", label: "Weapon", hint: "In the shop" },
];

/** A picture in the frame: where its middle is, and how large it is. */
export interface Placed {
  image: ImageBitmap;
  /** From the middle of the frame, in widths and heights of the frame. */
  x: number;
  y: number;
  /** 1 just fills the frame. */
  zoom: number;
  mirrored: boolean;
  /** Cut to a circle. */
  round: boolean;
}

export const ZOOM = { min: 0.2, max: 6 };

/** Puts a picture into a frame: it fills it, and a tall one shows its upper end, where faces are. */
export function place(image: ImageBitmap, width: number, height: number): Placed {
  const tall = (image.height * Math.max(width / image.width, height / image.height)) / height;
  return { image, x: 0, y: (tall - 1) / 2, zoom: 1, mirrored: false, round: false };
}

/** Cuts empty, see-through edges off, so that what is in the picture fills the frame. */
export async function trimmed(image: ImageBitmap): Promise<ImageBitmap> {
  const scale = Math.min(1, 512 / Math.max(image.width, image.height));
  const [w, h] = [Math.max(1, Math.round(image.width * scale)), Math.max(1, Math.round(image.height * scale))];
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [w, h];
  const pen = canvas.getContext("2d", { willReadFrequently: true })!;
  pen.drawImage(image, 0, 0, w, h);
  const { data } = pen.getImageData(0, 0, w, h);
  let [left, top, right, bottom] = [w, h, -1, -1];
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (data[(y * w + x) * 4 + 3]! < 8) continue;
      left = Math.min(left, x);
      right = Math.max(right, x);
      top = Math.min(top, y);
      bottom = Math.max(bottom, y);
    }
  }
  if (right < 0 || (left < 2 && top < 2 && right > w - 3 && bottom > h - 3)) return image;
  return createImageBitmap(image, Math.floor(left / scale), Math.floor(top / scale), Math.ceil((right - left + 1) / scale), Math.ceil((bottom - top + 1) / scale));
}

/** Takes apart what the backend sends (crates/dcmm-core/src/heropics.rs). */
export function readPictures(bytes: ArrayBuffer): HeroPicture[] {
  if (String.fromCharCode(...new Uint8Array(bytes, 0, 4)) !== "DCMP") throw new Error("These are not a hero's pictures.");
  const length = new DataView(bytes).getUint32(4, true);
  const list = JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 8, length))) as (Omit<HeroPicture, "pixels"> & { at: number })[];
  return list.map(({ at, ...p }) => ({ ...p, pixels: new Uint8ClampedArray(bytes, 8 + length + at, p.width * p.height * 4) }));
}

/** Draws the chosen picture into a frame of this size. */
export function compose(canvas: HTMLCanvasElement, p: Placed, width: number, height: number) {
  [canvas.width, canvas.height] = [width, height];
  const pen = canvas.getContext("2d", { willReadFrequently: true })!;
  pen.imageSmoothingQuality = "high";
  if (p.round) {
    pen.beginPath();
    pen.ellipse(width / 2, height / 2, width / 2, height / 2, 0, 0, Math.PI * 2);
    pen.clip();
  }
  const scale = Math.max(width / p.image.width, height / p.image.height) * p.zoom;
  pen.translate(width * (0.5 + p.x), height * (0.5 + p.y));
  pen.scale(p.mirrored ? -scale : scale, scale);
  pen.drawImage(p.image, -p.image.width / 2, -p.image.height / 2);
}

/** Moves and zooms so that the point under the pointer stays where it is. */
export function zoomAt(p: Placed, by: number, x: number, y: number): Placed {
  const zoom = Math.max(ZOOM.min, Math.min(ZOOM.max, p.zoom * by));
  const k = zoom / p.zoom;
  return { ...p, zoom, x: x - (x - p.x) * k, y: y - (y - p.y) * k };
}

/** Every pixel as base64, the way the backend wants it. */
export function pixelsOf(canvas: HTMLCanvasElement): string {
  const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
  let text = "";
  for (let i = 0; i < data.length; i += 0x8000) text += String.fromCharCode(...data.subarray(i, i + 0x8000));
  return btoa(text);
}

/** A picture for the library: the hero's picture on a quiet background. */
export function coverOf(picture: HTMLCanvasElement): string {
  const [w, h] = [640, 360];
  const page = document.createElement("canvas");
  [page.width, page.height] = [w, h];
  const pen = page.getContext("2d")!;
  const glow = pen.createRadialGradient(w / 2, h * 0.45, h * 0.1, w / 2, h / 2, w * 0.6);
  glow.addColorStop(0, "#4a4f66");
  glow.addColorStop(1, "#1b1d29");
  pen.fillStyle = glow;
  pen.fillRect(0, 0, w, h);
  pen.imageSmoothingQuality = "high";
  const scale = Math.min((h * 0.94) / picture.height, (w * 0.94) / picture.width);
  pen.drawImage(picture, (w - picture.width * scale) / 2, h - picture.height * scale - (h - picture.height * scale) / 2, picture.width * scale, picture.height * scale);
  return page.toDataURL("image/jpeg", 0.9);
}
