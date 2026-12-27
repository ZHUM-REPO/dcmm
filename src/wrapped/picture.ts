// The picture of the year to keep or share, drawn on a canvas.

import { percent } from "../lib/format";
import { logger } from "../lib/log";
import type { Hero, WrappedStory, WrappedYear } from "../lib/types";
import { STAR, chance } from "./shapes";
import { ALL_ROUNDER, TYPES, traitPhrase } from "./traits";

export type PictureShape = "wide" | "tall";
const PICTURE_SIZES: Record<PictureShape, [number, number]> = { wide: [1200, 630], tall: [1080, 1920] };

const DISPLAY = '"Fraunces Variable", Georgia, serif';
const TEXT = '"Geist Variable", system-ui, sans-serif';
const PAPER = "#f7f1e3";
const GOLD = "#f3cf86";

/** Another font takes its place then. */
const noFont = (error: unknown) => logger.warn("wrapped: a font could not be loaded", error);

/** Loads a picture so that the canvas may still be saved; `null` if it cannot be. */
function load(url: string | null | undefined): Promise<HTMLImageElement | null> {
  if (!url) return Promise.resolve(null);
  return new Promise((resolve) => {
    const image = new Image();
    image.crossOrigin = "anonymous";
    const done = window.setTimeout(() => {
      logger.warn(`wrapped: a picture took too long: ${url.slice(0, 120)}`);
      resolve(null);
    }, 8000);
    image.onload = () => {
      window.clearTimeout(done);
      resolve(image);
    };
    image.onerror = () => {
      window.clearTimeout(done);
      logger.warn(`wrapped: a picture could not be loaded: ${url.slice(0, 120)}`);
      resolve(null);
    };
    image.src = url;
  });
}

function moon(c: CanvasRenderingContext2D, x: number, y: number, r: number, lit: string) {
  c.save();
  c.translate(x, y);
  c.fillStyle = "#2b2f52";
  c.beginPath();
  c.arc(0, 0, r, 0, Math.PI * 2);
  c.fill();
  c.shadowColor = lit;
  c.shadowBlur = r * 0.5;
  c.fillStyle = lit;
  c.beginPath();
  c.arc(0, 0, r, -Math.PI / 2, Math.PI / 2);
  c.ellipse(0, 0, r * 0.62, r, 0, Math.PI / 2, -Math.PI / 2);
  c.fill();
  c.restore();
}

/** The portrait with soft sides: many are cut off there by their card. */
function softSides(image: HTMLImageElement, width: number, height: number): CanvasImageSource {
  const layer = document.createElement("canvas");
  layer.width = Math.round(width);
  layer.height = Math.round(height);
  const c = layer.getContext("2d");
  if (!c) return image;
  c.drawImage(image, 0, 0, layer.width, layer.height);
  const sides = c.createLinearGradient(0, 0, layer.width, 0);
  sides.addColorStop(0, "transparent");
  sides.addColorStop(0.09, "#000");
  sides.addColorStop(0.88, "#000");
  sides.addColorStop(1, "transparent");
  c.globalCompositeOperation = "destination-in";
  c.fillStyle = sides;
  c.fillRect(0, 0, layer.width, layer.height);
  return layer;
}

/** The largest size, at most `size`, at which `text` fits into `width`. */
function fit(c: CanvasRenderingContext2D, text: string, weight: number, family: string, size: number, width: number): number {
  let s = size;
  do {
    c.font = `${weight} ${s}px ${family}`;
    if (c.measureText(text).width <= width) break;
    s -= 2;
  } while (s > 14);
  return s;
}

/** Text in lines no wider than `width`; returns where the next line would start. */
function wrap(c: CanvasRenderingContext2D, text: string, x: number, y: number, width: number, step: number): number {
  let line = "";
  let at = y;
  for (const word of text.split(" ")) {
    const next = line ? `${line} ${word}` : word;
    if (line && c.measureText(next).width > width) {
      c.fillText(line, x, at);
      at += step;
      line = word;
    } else line = next;
  }
  c.fillText(line, x, at);
  return at + step;
}

export async function drawPicture(canvas: HTMLCanvasElement, shape: PictureShape, story: WrappedStory, year: WrappedYear, hero: Hero | undefined): Promise<void> {
  const [w, h] = PICTURE_SIZES[shape];
  canvas.width = w;
  canvas.height = h;
  const c = canvas.getContext("2d");
  if (!c) throw new Error("this window cannot draw pictures");
  const [portrait, avatar] = await Promise.all([
    load(hero?.pose ?? hero?.card),
    load(story.player.avatar),
    document.fonts?.load(`700 80px ${DISPLAY}`).catch(noFont),
    document.fonts?.load(`600 30px ${TEXT}`).catch(noFont),
  ]);
  const tall = shape === "tall";
  const tint = hero?.color ?? "#8f86c9";

  // Night, with the hero's color rising from below.
  const night = c.createLinearGradient(0, 0, tall ? 0 : w * 0.3, h);
  night.addColorStop(0, "#0b0d20");
  night.addColorStop(0.62, "#1b1a3d");
  night.addColorStop(1, "#262052");
  c.fillStyle = night;
  c.fillRect(0, 0, w, h);
  const glowAt = tall ? [w * 0.5, h * 0.36, w * 0.78] : [w * 0.8, h * 0.62, h * 0.95];
  const glow = c.createRadialGradient(glowAt[0], glowAt[1], 0, glowAt[0], glowAt[1], glowAt[2]);
  glow.addColorStop(0, `${tint}cc`);
  glow.addColorStop(1, `${tint}00`);
  c.fillStyle = glow;
  c.fillRect(0, 0, w, h);
  for (let i = 0; i < (tall ? 150 : 90); i++) {
    c.save();
    c.translate(chance(i + 3) * w, chance(i * 5 + 1) * h);
    c.fillStyle = `rgba(247, 241, 227, ${0.25 + chance(i * 9) * 0.55})`;
    const s = i % 8 === 0 ? 1.6 : 0.36 + chance(i * 11) * 0.3;
    c.scale(s, s);
    c.fill(new Path2D(STAR));
    c.restore();
  }

  // The hero, in front of a large moon.
  const pad = tall ? 84 : 64;
  if (tall) moon(c, w / 2, 660, 320, GOLD);
  else moon(c, w - 268, 318, 208, GOLD);
  if (portrait) {
    const height = tall ? 780 : 540;
    const width = (portrait.naturalWidth / portrait.naturalHeight) * height;
    const x = tall ? (w - width) / 2 : w - 268 - width / 2;
    const y = tall ? 300 : h - height;
    c.save();
    c.shadowColor = "rgba(5, 6, 20, 0.7)";
    c.shadowBlur = 40;
    c.drawImage(softSides(portrait, width, height), x, y, width, height);
    c.restore();
    if (tall) {
      // The portrait ends in the night instead of at an edge.
      const fade = c.createLinearGradient(0, 860, 0, 1090);
      fade.addColorStop(0, "rgba(27, 26, 61, 0)");
      fade.addColorStop(1, "rgba(29, 27, 64, 1)");
      c.fillStyle = fade;
      c.fillRect(0, 860, w, 232);
      c.fillStyle = "rgba(29, 27, 64, 1)";
      c.fillRect(0, 1090, w, 10);
    }
  }

  const room = tall ? w - pad * 2 : 640;
  c.textBaseline = "alphabetic";
  // Who and when.
  let y = tall ? 150 : 96;
  if (avatar) {
    const s = tall ? 92 : 62;
    c.save();
    c.beginPath();
    c.roundRect(pad, y - s * 0.72, s, s, 12);
    c.clip();
    c.drawImage(avatar, pad, y - s * 0.72, s, s);
    c.restore();
  }
  const from = avatar ? pad + (tall ? 116 : 80) : pad;
  c.fillStyle = PAPER;
  fit(c, story.player.name, 700, TEXT, tall ? 44 : 30, room - (from - pad));
  c.fillText(story.player.name, from, y - (tall ? 12 : 8));
  c.fillStyle = GOLD;
  c.font = `600 ${tall ? 32 : 21}px ${TEXT}`;
  c.fillText(`Deadlock Wrapped ${year.year}`, from, y + (tall ? 30 : 20));

  // How they play.
  const type = story.strengths.length > 0 ? (story.mainTrait ? TYPES[story.mainTrait] : ALL_ROUNDER) : null;
  const best = story.strengths[0];
  const title = type?.name ?? hero?.name ?? "A year in the city";
  y = tall ? 1230 : 236;
  c.fillStyle = PAPER;
  const size = fit(c, title, 700, DISPLAY, tall ? 128 : 84, room);
  c.fillText(title, pad, y);
  c.font = `500 ${tall ? 36 : 23}px ${TEXT}`;
  c.fillStyle = "rgba(247, 241, 227, 0.82)";
  const line = type
    ? story.mainTrait && best
      ? `A typical match beats ${Math.floor(best.beats)}% of all matches ${traitPhrase(best.of)}.`
      : type.line
    : `${hero?.name ?? "One hero"} more than anyone else.`;
  y = wrap(c, line, pad, y + (tall ? 72 : size * 0.2 + 30), tall ? room : 590, tall ? 48 : 32);

  // The numbers.
  const longest = year.winRun?.length ?? 0;
  const facts: [string, string][] = [
    [year.matches.toLocaleString("en-US"), year.matches === 1 ? "match" : "matches"],
    [Math.round(year.timeS / 3600).toLocaleString("en-US"), "hours"],
    [percent(year.wins / year.matches, 0), "won"],
    [String(longest), longest === 1 ? "win at best" : "wins in a row"],
  ];
  const top = tall ? 1480 : 400;
  const cell = (tall ? room : 620) / (tall ? 2 : 4);
  facts.forEach(([value, label], i) => {
    const x = pad + (tall ? i % 2 : i) * cell;
    const at = top + (tall ? Math.floor(i / 2) * 170 : 0);
    c.fillStyle = PAPER;
    fit(c, value, 700, DISPLAY, tall ? 92 : 56, cell - 16);
    c.fillText(value, x, at);
    c.fillStyle = "rgba(247, 241, 227, 0.7)";
    fit(c, label, 500, TEXT, tall ? 32 : 20, cell - 14);
    c.fillText(label, x, at + (tall ? 44 : 30));
  });
  c.fillStyle = PAPER;
  const most = hero ? `Most played: ${hero.name}, ${year.heroes[0].matches.toLocaleString("en-US")} ${year.heroes[0].matches === 1 ? "match" : "matches"}` : "";
  c.font = `600 ${tall ? 34 : 22}px ${TEXT}`;
  c.fillText(most, pad, tall ? 1790 : 512);
  c.fillStyle = "rgba(247, 241, 227, 0.55)";
  c.font = `500 ${tall ? 26 : 16}px ${TEXT}`;
  c.fillText("Made with Deadlock Custom Mod Manager · match data: deadlock-api.com", pad, tall ? 1850 : 574);
}

export function toPng(canvas: HTMLCanvasElement): Promise<Blob> {
  return new Promise((resolve, reject) => canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error("the picture could not be made"))), "image/png"));
}
