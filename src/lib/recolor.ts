// Changing the colors on a model, for what the window shows. The saved
// textures are painted by crates/dcmm-core/src/recolor.rs, and this has to
// give the same colors: once here (swatches, a model's main colors) and once
// in the preview's drawing program (`PAINTER`). An interface check compares
// both with examples from the Rust side (tests/fixtures/recolor.json).

import { MAX_COLORS, PATTERN, patternNumber, type Pattern } from "./patterns";

export interface ColorChange {
  /** `#rrggbb`, as it is on the model. */
  from: string;
  to: string;
  /** How far around the color others change with it. */
  reach: number;
  /** Only on this texture; `null`: on all. */
  only: string | null;
  /** It becomes a pattern, of which `to` is the first color. */
  pattern?: Pattern;
}

export interface Shift {
  /** Around the color circle, in degrees; with `one` the place on it that every color gets. */
  hue: number;
  strength: number;
  light: number;
  one?: boolean;
}

export interface Recolor {
  all: Shift;
  changes: ColorChange[];
}

export const MAX_CHANGES = 12;
export const UNCHANGED: Recolor = { all: { hue: 0, strength: 1, light: 1 }, changes: [] };
/** Enough for one color with its shadows, and little else. */
export const USUAL_REACH = 0.12;

type Rgb = [number, number, number];
type Lab = [number, number, number];

const clamp = (v: number, low: number, high: number) => Math.max(low, Math.min(high, v));

export function rgbOf(hex: string): Rgb {
  const v = parseInt(hex.slice(1), 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}

export const hexOf = (rgb: readonly number[]) => `#${rgb.map((v) => clamp(Math.round(v), 0, 255).toString(16).padStart(2, "0")).join("")}`;

/** What a screen's number (0 to 255) stands for in light. */
export const toLight = (v: number) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4);
export const toScreen = (light: number) => {
  const v = clamp(light, 0, 1);
  return Math.floor((v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055) * 255 + 0.5);
};

/** OKLab, from light. */
function labOfLight(r: number, g: number, b: number): Lab {
  const l = Math.cbrt(0.41222147 * r + 0.53633254 * g + 0.051445993 * b);
  const m = Math.cbrt(0.2119035 * r + 0.68069955 * g + 0.10739696 * b);
  const s = Math.cbrt(0.08830246 * r + 0.28171884 * g + 0.6299787 * b);
  return [0.21045426 * l + 0.7936178 * m - 0.004072047 * s, 1.9779985 * l - 2.4285922 * m + 0.4505937 * s, 0.025904037 * l + 0.78277177 * m - 0.80867577 * s];
}

const labOf = (rgb: Rgb): Lab => labOfLight(toLight(rgb[0]), toLight(rgb[1]), toLight(rgb[2]));

function rgbOfLab([light, a, b]: Lab): Rgb {
  const l = (light + 0.39633778 * a + 0.21580376 * b) ** 3;
  const m = (light - 0.105561346 * a - 0.06385417 * b) ** 3;
  const s = (light - 0.08948418 * a - 1.2914855 * b) ** 3;
  return [toScreen(4.0767417 * l - 3.3077116 * m + 0.23096993 * s), toScreen(-1.268438 * l + 2.6097574 * m - 0.3413194 * s), toScreen(-0.004196086 * l - 0.7034186 * m + 1.7076147 * s)];
}

function smooth(from: number, to: number, v: number) {
  const t = clamp((v - from) / (to - from), 0, 1);
  return t * t * (3 - 2 * t);
}

/** Hue and strength in relation to the lightness; in the dark they fade out. */
function toneOf([light, a, b]: Lab): [number, number] {
  const sure = smooth(0.04, 0.2, light) / Math.max(light, 0.02);
  return [a * sure, b * sure];
}

/** A change with everything worked out that does not depend on the pixel. */
interface Ready {
  from: Lab;
  fromTone: [number, number];
  to: Lab;
  toTone: [number, number];
  reach: number;
  byLight: number;
  turn: [number, number];
  scale: number;
}

/** The colors of what a change makes, in OKLab. */
const palette = (change: ColorChange): Lab[] => [change.to, ...(change.pattern?.colors ?? []).slice(0, MAX_COLORS - 1)].map((c) => labOf(rgbOf(c)));

/** For a pattern: as if all became its first color. */
function ready(change: ColorChange): Ready {
  const [from, to] = [labOf(rgbOf(change.from)), labOf(rgbOf(change.to))];
  const [f, t] = [toneOf(from), toneOf(to)];
  const [a, b] = [Math.hypot(...f), Math.hypot(...t)];
  // Between grays there is no direction to turn.
  const turn: [number, number] = a < 0.02 || b < 0.02 ? [1, 0] : [(f[0] * t[0] + f[1] * t[1]) / (a * b), (f[0] * t[1] - f[1] * t[0]) / (a * b)];
  const share = Math.min(b / Math.max(a, 0.02), 1);
  return {
    from,
    fromTone: f,
    to,
    toTone: t,
    reach: clamp(change.reach, 0.02, 1),
    // White, gray and black differ in nothing but their lightness.
    byLight: 0.6 + (0.12 - 0.6) * smooth(0.03, 0.12, a),
    turn: [turn[0] * share, turn[1] * share],
    scale: clamp(to[0] / Math.max(from[0], 0.02), 0.4, 1.6),
  };
}

const shifts = (all: Shift) => !!all.one || !(((all.hue % 360) + 360) % 360 < 0.01 && Math.abs(all.strength - 1) < 0.001 && Math.abs(all.light - 1) < 0.001);

/** Whether nothing would be painted. */
export const isUnchanged = (recolor: Recolor) => !shifts(recolor.all) && !recolor.changes.some(changesSomething);

export const changesSomething = (change: ColorChange) => change.from !== change.to || !!change.pattern;

/** The changes that count for a texture, with their place in the list. */
const forTexture = (recolor: Recolor, texture: string | null) =>
  recolor.changes.map((change, index) => ({ change, index })).filter(({ change }) => texture === null || change.only === null || change.only.toLowerCase() === texture.toLowerCase());

/** The new color of a pixel, and how much each change has to do with it. */
export function paintColor(recolor: Recolor, rgb: Rgb, texture: string | null = null): { color: Rgb; weights: number[] } {
  const lab = labOf(rgb);
  const tone = toneOf(lab);
  let out: Lab = lab;
  const shifted = shifts(recolor.all);
  if (shifted) {
    const turn = (recolor.all.hue * Math.PI) / 180;
    const l = clamp(lab[0] * recolor.all.light, 0, 1);
    const k = (recolor.all.strength * l) / Math.max(lab[0], 1e-4);
    // For one hue the color is first turned to where the circle begins.
    const [a, b] = recolor.all.one ? [Math.hypot(lab[1], lab[2]), 0] : [lab[1], lab[2]];
    out = [l, (a * Math.cos(turn) - b * Math.sin(turn)) * k, (a * Math.sin(turn) + b * Math.cos(turn)) * k];
  }
  const weights = recolor.changes.map(() => 0);
  let touched = shifted;
  for (const { change, index } of forTexture(recolor, texture)) {
    const c = ready(change);
    const [x, y, dl] = [tone[0] - c.fromTone[0], tone[1] - c.fromTone[1], (lab[0] - c.from[0]) * c.byLight];
    const w = 1 - smooth(c.reach * 0.6, c.reach, Math.hypot(x, y, dl));
    weights[index] = w;
    if (w <= 0) continue;
    touched = true;
    const l = clamp(c.to[0] + (lab[0] - c.from[0]) * c.scale, 0, 1);
    const next: Lab = [l, (c.toTone[0] + x * c.turn[0] - y * c.turn[1]) * l, (c.toTone[1] + x * c.turn[1] + y * c.turn[0]) * l];
    out = [out[0] + (next[0] - out[0]) * w, out[1] + (next[1] - out[1]) * w, out[2] + (next[2] - out[2]) * w];
  }
  return { color: touched ? rgbOfLab(out) : rgb, weights };
}

/** How far two colors are apart, measured the way a change's reach is. */
export function distance(a: Rgb, b: Rgb): number {
  const [one, two] = [labOf(a), labOf(b)];
  const [s, t] = [toneOf(one), toneOf(two)];
  const byLight = 0.6 + (0.12 - 0.6) * smooth(0.03, 0.12, Math.hypot(...s));
  return Math.hypot(s[0] - t[0], s[1] - t[1], (one[0] - two[0]) * byLight);
}

/** The main colors among many, the one with the most weight first; what is like one of them counts for it. */
export function mainOf(colors: { rgb: Rgb; weight: number }[], most: number, least = 0.004): Rgb[] {
  const groups: { rgb: Rgb; weight: number; light: Rgb }[] = [];
  let whole = 0;
  for (const { rgb, weight } of [...colors].sort((a, b) => b.weight - a.weight)) {
    whole += weight;
    const light = rgb.map((v) => toLight(v) * weight) as Rgb;
    const near = groups.find((g) => distance(g.rgb, rgb) < 0.1);
    if (near) {
      near.weight += weight;
      light.forEach((v, c) => (near.light[c]! += v));
    } else groups.push({ rgb, weight, light });
  }
  return groups
    .filter((g) => g.weight > whole * least)
    .sort((a, b) => b.weight - a.weight)
    .slice(0, most)
    .map((g) => g.light.map((v) => toScreen(v / g.weight)) as Rgb);
}

/** A color made lighter or darker, stronger or weaker, and turned around the color circle. */
export function shadeOf(hex: string, light: number, strength = 1, turn = 0): string {
  const [l, a, b] = labOf(rgbOf(hex));
  const [angle, next] = [(turn * Math.PI) / 180, clamp(l + light, 0.12, 0.97)];
  // As much color as before for its light, as a shade has it.
  const k = (strength * next) / Math.max(l, 0.05);
  return hexOf(rgbOfLab([next, (a * Math.cos(angle) - b * Math.sin(angle)) * k, (a * Math.sin(angle) + b * Math.cos(angle)) * k]));
}

export const lightOf = (hex: string) => labOf(rgbOf(hex))[0];
export const isGray = (hex: string) => Math.hypot(...toneOf(labOf(rgbOf(hex)))) < 0.03;

/** The place of a color on the color circle, in degrees. */
export function hueOf(rgb: Rgb): number {
  const [, a, b] = labOf(rgb);
  return Math.round((Math.atan2(b, a) * 180) / Math.PI);
}

/** Everything in the hue of `to`, as strong and as bright as makes `main` become it. */
export function allLike(main: Rgb | null, to: Rgb): Shift {
  const [was, now] = [labOf(main ?? to), labOf(to)];
  const [before, after] = [Math.hypot(...toneOf(was)), Math.hypot(...toneOf(now))];
  const share = (v: number, low: number, high: number) => Math.round(clamp(v, low, high) * 50) / 50;
  // A gray has no strength that could be compared.
  return { hue: hueOf(to), strength: after < 0.02 ? 0 : before < 0.03 ? 1 : share(after / before, 0.2, 2), light: share(now[0] / Math.max(was[0], 0.02), 0.4, 1.6), one: true };
}

/** The numbers the drawing program needs for one texture. */
export interface PainterValues {
  on: boolean;
  count: number;
  from: Float32Array;
  to: Float32Array;
  turn: Float32Array;
  /** For each change the number of its pattern or -1, how many colors it has, and its size. */
  pattern: Float32Array;
  palette: Float32Array;
  shift: Float32Array;
  shifted: boolean;
  /** One hue for everything. */
  one: boolean;
  /** Which entry is the change that is shown alone, or -1. */
  shown: number;
}

/** `patterned`: there is room for a pattern on the texture. */
export function painterValues(recolor: Recolor | null, texture: string, shown: number | null, patterned = true): PainterValues {
  const [from, to, turn] = [new Float32Array(MAX_CHANGES * 4), new Float32Array(MAX_CHANGES * 4), new Float32Array(MAX_CHANGES * 4)];
  const [pattern, colors] = [new Float32Array(MAX_CHANGES * 4).fill(-1), new Float32Array(MAX_CHANGES * MAX_COLORS * 3)];
  const list = recolor ? forTexture(recolor, texture).slice(0, MAX_CHANGES) : [];
  list.forEach(({ change }, i) => {
    const c = ready(change);
    from.set([c.from[0], ...c.fromTone, c.reach], i * 4);
    to.set([c.to[0], ...c.toTone, c.byLight], i * 4);
    turn.set([...c.turn, c.scale, 0], i * 4);
    if (!change.pattern || !patterned) return;
    const own = palette(change);
    pattern.set([patternNumber(change.pattern.kind), own.length, clamp(change.pattern.size, 0.1, 10), 0], i * 4);
    colors.set(own.flat(), i * MAX_COLORS * 3);
  });
  const all = recolor?.all ?? UNCHANGED.all;
  const angle = (all.hue * Math.PI) / 180;
  const shifted = shifts(all);
  return { on: shifted || list.length > 0, count: list.length, from, to, turn, pattern, palette: colors, shift: new Float32Array([Math.cos(angle), Math.sin(angle), all.strength, all.light]), shifted, one: !!all.one, shown: list.findIndex(({ index }) => index === shown) };
}

/** Hands the numbers to a drawing program; `at` finds its uniforms. */
export function setPainter(gl: WebGL2RenderingContext, at: (name: string) => WebGLUniformLocation | null, values: PainterValues, span: readonly [number, number]) {
  gl.uniform1i(at("uPainted"), values.on ? 1 : 0);
  if (!values.on) return;
  gl.uniform1i(at("uShifted"), values.shifted ? 1 : 0);
  gl.uniform1i(at("uOne"), values.one ? 1 : 0);
  gl.uniform1i(at("uChanges"), values.count);
  gl.uniform1i(at("uShown"), values.shown);
  gl.uniform4fv(at("uShift"), values.shift);
  gl.uniform4fv(at("uFrom"), values.from);
  gl.uniform4fv(at("uTo"), values.to);
  gl.uniform4fv(at("uTurn"), values.turn);
  gl.uniform4fv(at("uPattern"), values.pattern);
  gl.uniform3fv(at("uPalette"), values.palette);
  gl.uniform2fv(at("uSpan"), span);
}

/** The same work for the graphics card; `color` is light, not a screen's
 *  numbers, and `place` where on the model it is. */
export const PAINTER = `
uniform bool uPainted, uShifted, uOne;
uniform int uChanges, uShown;
uniform vec4 uFrom[${MAX_CHANGES}], uTo[${MAX_CHANGES}], uTurn[${MAX_CHANGES}], uPattern[${MAX_CHANGES}], uShift;
uniform vec3 uPalette[${MAX_CHANGES * MAX_COLORS}];
// From where to where the model reaches in height.
uniform vec2 uSpan;
${PATTERN}

vec3 toLab(vec3 c) {
  c = max(vec3(dot(c, vec3(0.41222147, 0.53633254, 0.051445993)), dot(c, vec3(0.2119035, 0.68069955, 0.10739696)), dot(c, vec3(0.08830246, 0.28171884, 0.6299787))), 0.0);
  c = pow(c, vec3(1.0 / 3.0));
  return vec3(dot(c, vec3(0.21045426, 0.7936178, -0.004072047)), dot(c, vec3(1.9779985, -2.4285922, 0.4505937)), dot(c, vec3(0.025904037, 0.78277177, -0.80867577)));
}

vec3 fromLab(vec3 c) {
  vec3 k = vec3(c.x + 0.39633778 * c.y + 0.21580376 * c.z, c.x - 0.105561346 * c.y - 0.06385417 * c.z, c.x - 0.08948418 * c.y - 1.2914855 * c.z);
  k = k * k * k;
  return clamp(vec3(dot(k, vec3(4.0767417, -3.3077116, 0.23096993)), dot(k, vec3(-1.268438, 2.6097574, -0.3413194)), dot(k, vec3(-0.004196086, -0.7034186, 1.7076147))), 0.0, 1.0);
}

vec2 toneOf(vec3 lab) { return lab.yz * (smoothstep(0.04, 0.2, lab.x) / max(lab.x, 0.02)); }

// What a color of a pattern makes of the old one, as uTo and uTurn say it for a single color.
void becomes(vec3 from, vec3 to, out vec3 goal, out vec3 turn) {
  vec2 t = toneOf(to);
  float a = length(from.yz), b = length(t);
  vec2 w = a < 0.02 || b < 0.02 ? vec2(1.0, 0.0) : vec2(dot(from.yz, t), from.y * t.y - from.z * t.x) / (a * b);
  goal = vec3(to.x, t);
  turn = vec3(w * min(b / max(a, 0.02), 1.0), clamp(to.x / max(from.x, 0.02), 0.4, 1.6));
}

vec3 painted(vec3 color, vec3 place, out float mark) {
  mark = 0.0;
  vec3 lab = toLab(color);
  vec2 tone = toneOf(lab);
  vec3 result = lab;
  bool touched = uShifted;
  if (uShifted) {
    float l = clamp(lab.x * uShift.w, 0.0, 1.0);
    float k = uShift.z * l / max(lab.x, 1e-4);
    vec2 c = uOne ? vec2(length(lab.yz), 0.0) : lab.yz;
    result = vec3(l, (c.x * uShift.x - c.y * uShift.y) * k, (c.x * uShift.y + c.y * uShift.x) * k);
  }
  for (int i = 0; i < uChanges; i++) {
    vec2 d = tone - uFrom[i].yz;
    float w = 1.0 - smoothstep(uFrom[i].w * 0.6, uFrom[i].w, length(vec3(d, (lab.x - uFrom[i].x) * uTo[i].w)));
    if (i == uShown) mark = w;
    if (w <= 0.0) continue;
    touched = true;
    vec3 goal = uTo[i].xyz, turn = uTurn[i].xyz;
    if (uPattern[i].x >= 0.0) {
      vec3 at = patternAt(int(uPattern[i].x), place, uPattern[i].y, uPattern[i].z, uSpan);
      int first = i * ${MAX_COLORS};
      becomes(uFrom[i].xyz, mix(uPalette[first + int(at.x)], uPalette[first + int(at.y)], at.z), goal, turn);
    }
    float l = clamp(goal.x + (lab.x - uFrom[i].x) * turn.z, 0.0, 1.0);
    vec2 t = goal.yz + vec2(d.x * turn.x - d.y * turn.y, d.x * turn.y + d.y * turn.x);
    result = mix(result, vec3(l, t * l), w);
  }
  return touched ? fromLab(result) : color;
}
`;
