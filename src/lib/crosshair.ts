// What a crosshair is and how the game draws it. The distances were measured
// in the preview of the game's own reticle settings.

import type { Crosshair } from "./types";

/** As the game has it before anything is set. */
export const GAME_DEFAULT: Crosshair = {
  gap: 4,
  width: 2,
  height: 16,
  pipOpacity: 0.5,
  pipOutline: 1,
  pipOutlineGap: 0,
  pipOutlineOpacity: 0.7,
  pipGapStatic: false,
  pipGapCollapse: false,
  dotSize: 4,
  dotOpacity: 0.7,
  dotOutline: 2,
  dotOutlineGap: 0,
  dotOutlineOpacity: 0.7,
  red: 255,
  green: 255,
  blue: 255,
  outlineRed: 0,
  outlineGreen: 0,
  outlineBlue: 0,
  themed: true,
};

/** Solid lines at the same place for every hero. */
const STILL: Crosshair = { ...GAME_DEFAULT, themed: false, pipOpacity: 1, pipOutlineOpacity: 1, pipGapStatic: true, pipGapCollapse: true, dotOpacity: 1, dotOutline: 1, dotOutlineOpacity: 1 };
const NO_DOT = { dotOpacity: 0, dotOutlineOpacity: 0 };

export interface Preset {
  id: string;
  name: string;
  crosshair: Crosshair;
}

export const BUILT_IN: Preset[] = [
  { id: "builtin-default", name: "Game default", crosshair: GAME_DEFAULT },
  { id: "builtin-tight", name: "Tight cross", crosshair: { ...STILL, ...NO_DOT, gap: 3, height: 6, red: 0 } },
  { id: "builtin-dot", name: "Dot only", crosshair: { ...STILL, pipOpacity: 0, pipOutlineOpacity: 0, green: 60, blue: 60 } },
  { id: "builtin-wide", name: "Wide gap", crosshair: { ...STILL, gap: 14, height: 8, width: 3, dotOpacity: 0.6, red: 80, blue: 120 } },
  { id: "builtin-bars", name: "Short bars", crosshair: { ...STILL, ...NO_DOT, gap: 5, height: 5, width: 4, green: 210, blue: 60 } },
];

/** A saved crosshair, also one from before 0.116.0: those have fewer
 *  settings, and a border that is there or not. */
export function complete(saved: Partial<Crosshair> & { pipBorder?: boolean }): Crosshair {
  const { pipBorder, ...known } = saved;
  return { ...GAME_DEFAULT, themed: false, pipOutline: Number(pipBorder ?? true), ...known };
}

export const hex = (...rgb: number[]) => `#${rgb.map((v) => v.toString(16).padStart(2, "0")).join("")}`;

/** `#ff8800` as three numbers; null for anything else. */
export function fromHex(text: string): [number, number, number] | null {
  const found = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(text.trim());
  return found ? [Number.parseInt(found[1], 16), Number.parseInt(found[2], 16), Number.parseInt(found[3], 16)] : null;
}

/** Every weapon keeps the lines apart by itself, by so many pixels while its
 *  hero stands still. */
export const WEAPONS = { haze: 10.5, abrams: 22 };

/** That part is left out when the lines stand still and are told to. */
export const followsWeapon = (c: Crosshair) => !(c.pipGapStatic && c.pipGapCollapse);

/** From the center to the middle of a line that has no gap. */
const NEAREST = 4;

/** How far a crosshair reaches from the center. */
export function reach(c: Crosshair, weapon: number): number {
  const lines = Math.abs(NEAREST + c.gap + (followsWeapon(c) ? weapon : 0)) + c.height / 2 + c.pipOutlineGap / 2 + c.pipOutline;
  return Math.max(lines, c.dotSize / 2 + c.dotOutlineGap / 2 + c.dotOutline);
}

/** Draws a crosshair into the middle of a square, `zoom` times its size in a
 *  game that is 1080 pixels high. */
export function draw(ctx: CanvasRenderingContext2D, size: number, c: Crosshair, zoom: number, weapon: number) {
  ctx.clearRect(0, 0, size, size);
  const middle = size / 2;
  const fill = `rgb(${c.red} ${c.green} ${c.blue} / ${c.pipOpacity})`;
  const edge = (opacity: number) => `rgb(${c.outlineRed} ${c.outlineGreen} ${c.outlineBlue} / ${opacity})`;

  // The dot lies below the lines. A border's gap is that of both sides together.
  const radius = (c.dotSize / 2) * zoom;
  if (c.dotOutline > 0) {
    ctx.beginPath();
    ctx.arc(middle, middle, radius + ((c.dotOutlineGap + c.dotOutline) / 2) * zoom, 0, Math.PI * 2);
    ctx.lineWidth = c.dotOutline * zoom;
    ctx.strokeStyle = edge(c.dotOutlineOpacity);
    ctx.stroke();
  }
  ctx.beginPath();
  ctx.arc(middle, middle, radius, 0, Math.PI * 2);
  ctx.fillStyle = `rgb(${c.red} ${c.green} ${c.blue} / ${c.dotOpacity})`;
  ctx.fill();

  const away = (NEAREST + c.gap + (followsWeapon(c) ? weapon : 0)) * zoom;
  const [w, h] = [c.width * zoom, c.height * zoom];
  // The middles of the lines, in the order the game draws them.
  for (const [x, y, across] of [[0, -away, false], [away, 0, true], [0, away, false], [-away, 0, true]] as const) {
    const [wide, high] = across ? [h, w] : [w, h];
    const [left, top] = [middle + x - wide / 2, middle + y - high / 2];
    ctx.fillStyle = fill;
    ctx.fillRect(left, top, wide, high);
    if (c.pipOutline > 0) {
      const out = ((c.pipOutlineGap + c.pipOutline) / 2) * zoom;
      ctx.lineWidth = c.pipOutline * zoom;
      ctx.strokeStyle = edge(c.pipOutlineOpacity);
      ctx.strokeRect(left - out, top - out, wide + out * 2, high + out * 2);
    }
  }
}
