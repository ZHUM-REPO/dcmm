// The settings of an effect's steps. Most of them can be more than a number:
// something between two others for each particle, something that follows a
// curve over a particle's life, a part of a point on the model. The core
// writes them down short (`crates/dcmm-core/src/particles.rs`); here they
// become functions that give the number for a particle.

export type Vec = [number, number, number];
export type Settings = Record<string, unknown>;

/** The number for a particle by its place in the list; -1: for the effect as a whole. */
export type Num = (i: number) => number;
/** The same with three numbers, which it writes into `out`. */
export type Tri = (i: number, out: Vec) => void;

/** Numbers of a particle, by the numbers the game's files have for them. */
export const FIELD = {
  place: 0,
  life: 1,
  /** Where it was a step ago: that is how fast it is. */
  was: 2,
  radius: 3,
  roll: 4,
  rollSpeed: 5,
  color: 6,
  alpha: 7,
  born: 8,
  run: 9,
  trail: 10,
  id: 11,
  yaw: 12,
  secondRun: 13,
  alpha2: 16,
  pitch: 20,
  normal: 21,
  force: 34,
  frame: 38,
  extra1: 39,
  extra2: 40,
} as const;

const TRIPLE = new Set([0, 2, 6, 15, 17, 21, 22, 30, 32]);
const ANGLE = new Set([4, 5, 12, 20]);
const SHARE = new Set([7, 16, 23]);
/** Whether a field is three numbers, an angle (kept as such, set in degrees), or never more than whole. */
export const isTriple = (field: number) => TRIPLE.has(field);
export const isAngle = (field: number) => ANGLE.has(field);
export const isShare = (field: number) => SHARE.has(field);

export const DEGREE = Math.PI / 180;
export const clamp = (v: number, low: number, high: number) => (v < low ? low : v > high ? high : v);
export const mix = (a: number, b: number, t: number) => a + (b - a) * t;
/** From 0 at `low` to 1 at `high`, without corners. */
export const smooth = (low: number, high: number, v: number) => {
  const t = high === low ? (v < low ? 0 : 1) : clamp((v - low) / (high - low), 0, 1);
  return t * t * (3 - 2 * t);
};

/** A number from 0 to 1 that is always the same for the same two. */
export function chance(id: number, seed: number): number {
  let h = Math.imul(id + 1, 0x9e3779b1) ^ Math.imul(seed + 7, 0x85ebca77);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

function corner(x: number, y: number, z: number): number {
  let h = Math.imul(x, 0x27d4eb2d) ^ Math.imul(y, 0x165667b1) ^ Math.imul(z, 0x9e3779b1);
  h = Math.imul(h ^ (h >>> 15), 0x85ebca77);
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae3d);
  return ((h ^ (h >>> 16)) >>> 0) / 2147483648 - 1;
}

/** Something between -1 and 1 that changes evenly from place to place. */
export function noise(x: number, y: number, z: number): number {
  const [ix, iy, iz] = [Math.floor(x), Math.floor(y), Math.floor(z)];
  const [fx, fy, fz] = [x - ix, y - iy, z - iz];
  const row = (dy: number, dz: number) => mix(corner(ix, iy + dy, iz + dz), corner(ix + 1, iy + dy, iz + dz), fx);
  return mix(mix(row(0, 0), row(1, 0), fy), mix(row(0, 1), row(1, 1), fy), fz);
}

/** A direction that swirls from place to place. */
export function swirl(x: number, y: number, z: number, out: Vec): void {
  const at = (shift: number) => noise(x + shift, y - shift * 1.7, z + shift * 0.6);
  out[0] = at(43.2) - at(171.9);
  out[1] = at(310.4) - at(77.6);
  out[2] = at(219.8) - at(501.3);
}

/** Bends a share towards one of its ends; 0.5 leaves it as it is. */
export function bent(x: number, by: number): number {
  if (by <= 0) return 0;
  if (by >= 1) return 1;
  return x / ((1 - x) * (1 / by - 2) + 1);
}

export function biased(x: number, [kind, by]: [string, number]): number {
  if (kind === "EXPONENTIAL") {
    const power = by >= 0 ? 1 - clamp(by, 0, 1) : 20 - clamp(by + 1, 0, 1) * 19;
    return power <= 0 ? 1 : Math.pow(clamp(x, 0, 1), power);
  }
  const to = clamp((by + 1) / 2, 0, 1);
  if (kind !== "GAIN") return bent(x, to);
  return x < 0.5 ? bent(x * 2, to) / 2 : 1 - bent(2 - x * 2, to) / 2;
}

/** A setting that is more than a number, as the core writes it. */
export interface Moving {
  is: string;
  point?: number;
  part?: number;
  field?: number;
  low?: number;
  high?: number;
  /** Up or down, by chance. */
  either?: boolean;
  /** Another one each time it is asked for. */
  anew?: boolean;
  bias?: [string, number];
  scale?: number;
  offset?: number;
  rate?: number[];
  times?: number;
  from?: [number, number];
  to?: [number, number];
  around?: boolean;
  /** Place, height, and how steep it comes in and goes out. */
  curve?: [number, number, number, number][];
  least?: number;
  most?: number;
  length?: number;
  /** From, to, outside of that, inside. */
  notch?: [number, number, number, number];
  round?: string;
  min?: number;
  max?: number;
  mod?: number;
}

/** What comes out for what was looked at. */
export function mapped(v: number, m: Moving): number {
  if (m.times !== undefined) return v * m.times;
  if (m.from && m.to) {
    const [a, b] = m.from;
    const at = m.around && b !== 0 ? b * (v / b - Math.floor(v / b)) : v;
    let t = b === a ? (at >= a ? 1 : 0) : (at - a) / (b - a);
    if (m.bias) t = biased(Math.min(t, 1), m.bias);
    const [low, high] = m.to;
    return clamp(mix(low, high, t), Math.min(low, high), Math.max(low, high));
  }
  if (m.curve) return along(m.curve, m.length ? (v / m.length - Math.floor(v / m.length)) * m.length : v, m.least ?? -Infinity, m.most ?? Infinity);
  if (m.notch) return v >= Math.min(m.notch[0], m.notch[1]) && v <= Math.max(m.notch[0], m.notch[1]) ? m.notch[3] : m.notch[2];
  if (m.round !== undefined) return m.round === "FLOOR" ? Math.floor(v) : m.round === "CEIL" ? Math.ceil(v) : Math.round(v);
  if (m.min !== undefined) return Math.min(v, m.min);
  if (m.max !== undefined) return Math.max(v, m.max);
  if (m.mod !== undefined) return m.mod === 0 ? v : v % m.mod;
  return v;
}

/** The height of a curve at a place. */
export function along(curve: [number, number, number, number][], x: number, least: number, most: number): number {
  if (curve.length < 2) return 0;
  let end = 1;
  while (end < curve.length - 1 && curve[end]![0] < x) end++;
  const [x0, y0, , out] = curve[end - 1]!;
  const [x1, y1, into] = curve[end]!;
  const wide = x1 - x0;
  const t = clamp(wide > 0 ? (x - x0) / wide : 1, 0, 1);
  const [t2, t3] = [t * t, t * t * t];
  const y = y0 * (2 * t3 - 3 * t2 + 1) + out * wide * (t3 - 2 * t2 + t) + y1 * (3 * t2 - 2 * t3) + into * wide * (t3 - t2);
  return clamp(y, least, most);
}

/** A color of a gradient, each part from 0 to 1. */
export function shade(stops: number[][], t: number, out: Vec): void {
  if (stops.length === 0) return void (out[0] = out[1] = out[2] = 1);
  let end = 0;
  while (end < stops.length && stops[end]![0]! < t) end++;
  const a = stops[Math.max(0, end - 1)]!;
  const b = stops[Math.min(stops.length - 1, end)]!;
  const share = b[0]! > a[0]! ? clamp((t - a[0]!) / (b[0]! - a[0]!), 0, 1) : 0;
  for (let k = 0; k < 3; k++) out[k] = mix(a[k + 1]!, b[k + 1]!, share) / 255;
}

/** How a new value is put on top of what a particle has, and had when it came. */
export type Put = (now: number, first: number, value: number, seconds: number) => number;
export function putter(how: string): Put {
  switch (how.replace("PARTICLE_SET_", "")) {
    case "SCALE_INITIAL_VALUE":
      return (_, first, value) => first * value;
    case "ADD_TO_INITIAL_VALUE":
      return (_, first, value) => first + value;
    case "SCALE_CURRENT_VALUE":
      return (now, _, value) => now * value;
    case "ADD_TO_CURRENT_VALUE":
      return (now, _, value) => now + value;
    case "RAMP_CURRENT_VALUE":
      return (now, _, value, seconds) => now + value * seconds;
    default:
      return (_now, _first, value) => value;
  }
}
/** Whether it matters what the value was at first. */
export const looksBack = (how: string) => how.includes("INITIAL");
