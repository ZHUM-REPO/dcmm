// What the steps of an effect have in common.

import type { Asked, Point, Run, Worker } from "./run";
import { chance, clamp, DEGREE, FIELD, isShare, isTriple, mix, type Vec } from "./values";

export type Make<T> = (run: Run, s: Asked) => T;

export const lengthOf = (v: ArrayLike<number>) => Math.hypot(v[0]!, v[1]!, v[2]!);
export function unit(v: Vec): Vec {
  const l = lengthOf(v);
  if (l > 1e-9) for (let k = 0; k < 3; k++) v[k] = v[k]! / l;
  return v;
}

/** Any place in a ball around nothing, as far out as `share` says. */
export function inBall(any: () => number, out: Vec): number {
  const z = any() * 2 - 1;
  const around = any() * Math.PI * 2;
  const share = Math.cbrt(any());
  const flat = Math.sqrt(1 - z * z);
  out[0] = Math.cos(around) * flat;
  out[1] = Math.sin(around) * flat;
  out[2] = z;
  return share;
}

/** Chance for a step: another number each time, the same row of them each time. */
export function dice(run: Run): () => number {
  const seed = run.stage.seed();
  let count = 0;
  return () => chance(count++, seed);
}

/** Where a point was when a particle came, between where it is and where it was. */
export function when(run: Run, point: Point, born: number, k: number): number {
  const share = run.step > 0 ? clamp((born - run.from) / run.step, 0, 1) : 1;
  return mix(point.was[k]!, point.at[k]!, share);
}

/** Turns a direction around another, by an angle. */
export function around(v: Float32Array | Vec, at: number, axis: Vec, angle: number, middle: ArrayLike<number> = [0, 0, 0], much = 1) {
  const [c, s] = [Math.cos(angle), Math.sin(angle)];
  const [x, y, z] = [v[at]! - middle[0]!, v[at + 1]! - middle[1]!, v[at + 2]! - middle[2]!];
  const along = (axis[0] * x + axis[1] * y + axis[2] * z) * (1 - c);
  const to = [
    x * c + (axis[1] * z - axis[2] * y) * s + axis[0] * along,
    y * c + (axis[2] * x - axis[0] * z) * s + axis[1] * along,
    z * c + (axis[0] * y - axis[1] * x) * s + axis[2] * along,
  ];
  for (let k = 0; k < 3; k++) v[at + k] = mix(v[at + k]!, to[k]! + middle[k]!, much);
}

/** Pitch, yaw and roll in degrees as three directions. */
export function facing([pitch, yaw, roll]: Vec): number[] {
  const [sp, cp, sy, cy, sr, cr] = [pitch, yaw, roll].flatMap((a) => [Math.sin(a * DEGREE), Math.cos(a * DEGREE)]) as [number, number, number, number, number, number];
  return [cp * cy, cp * sy, -sp, sr * sp * cy - cr * sy, sr * sp * sy + cr * cy, sr * cp, cr * sp * cy + sr * sy, cr * sp * sy - sr * cy, cr * cp];
}

/** Which place of a cloud a particle has, and where that is before anything moves. */
export const ROW = 14;

/** Puts a place of the model where its bones are now. */
export function hung(run: Run, bones: number[], shares: number[], row: number, v: ArrayLike<number>, out: Vec, way = false) {
  const { pose } = run.stage;
  out[0] = out[1] = out[2] = 0;
  let whole = 0;
  for (let j = 0; j < 4; j++) {
    const [bone, share] = [bones[row * 4 + j] ?? -1, shares[row * 4 + j] ?? 0];
    if (share <= 0) continue;
    whole += share;
    const at = bone * 12;
    const known = bone >= 0 && at + 12 <= pose.length;
    for (let k = 0; k < 3; k++) {
      const r = at + k * 4;
      out[k] = out[k]! + share * (known ? pose[r]! * v[0]! + pose[r + 1]! * v[1]! + pose[r + 2]! * v[2]! + (way ? 0 : pose[r + 3]!) : v[k]!);
    }
  }
  if (whole <= 0) for (let k = 0; k < 3; k++) out[k] = v[k]!;
}

/** The share of its life a particle has behind it. */
export const lived = (run: Run) => {
  const [born, life] = [run.flock.list(FIELD.born), run.flock.list(FIELD.life)];
  return (i: number) => (life[i]! > 0 ? (run.age - born[i]!) / life[i]! : 1);
};

/** Changes one number of each particle; nothing for fields that have three. */
export function each(run: Run, field: number, first: boolean, change: (i: number, now: number, first: number, much: number, seconds: number) => number): Worker {
  if (isTriple(field)) return () => {};
  const list = run.flock.list(field);
  const begun = first ? run.flock.first(field) : list;
  return (seconds, much) => {
    for (let i = 0; i < run.flock.count; i++) {
      const v = change(i, list[i]!, begun[i]!, much, seconds);
      list[i] = isShare(field) ? clamp(v, 0, 1) : v;
    }
  };
}

/** Two vectors made into one. */
export function combine(what: string, a: Vec, b: Vec, share: number): Vec {
  const by = (f: (x: number, y: number) => number): Vec => [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])];
  switch (what) {
    case "SUBTRACT":
      return by((x, y) => x - y);
    case "MUL":
      return by((x, y) => x * y);
    case "DIVIDE":
      return by((x, y) => (y === 0 ? 0 : x / y));
    case "INPUT_1":
      return [...a];
    case "MIN":
      return by(Math.min);
    case "MAX":
      return by(Math.max);
    case "MOD":
      return by((x, y) => (y === 0 ? 0 : x % y));
    case "LERP":
      return by((x, y) => mix(x, y, share));
    case "CROSSPRODUCT":
      return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    case "ADD":
    case "":
      return by((x, y) => x + y);
    default:
      return [...a];
  }
}
