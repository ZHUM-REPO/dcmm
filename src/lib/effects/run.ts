// An effect that plays: particles come, move, change and go, step by step as
// the effect's file says (`steps.ts` has what each step does). The game's own
// way of doing it is known from looking at its files and at what comes out;
// this is near enough to it, not the same to the number.

import { Flock } from "./flock";
import { HOLDS, LOOKS, MAKES, PUSHES, SETS, STARTS, WORKS } from "./steps";
import type { Limb } from "./world";
import { biased, chance, DEGREE, FIELD, isAngle, mapped, mix, noise, shade, type Moving, type Num, type Settings, type Tri, type Vec } from "./values";

/** An effect as the core describes it. */
export interface EffectInfo {
  path: string;
  own: boolean;
  settings: Settings;
  steps: Partial<Record<"before" | "make" | "start" | "work" | "push" | "hold" | "draw", Settings[]>>;
  children: { effect: number; delay: number; ending: boolean; group: number }[];
  /** The places that were saved for it, by their number. */
  kept: number | null;
}

/** Places that were saved in a file, and the bones they go along with. */
export interface Cloud {
  count: number;
  bones?: number[];
  shares?: number[];
  [list: string]: number[] | number | undefined;
}

const MATRIX = 12;
/** No step is longer than this, in seconds, unless the effect says so. */
const LONGEST = 0.1;
/** What counts as the step before the first. */
const FIRST = 0.05;
/** No more particles than this for one effect, whatever it asks for. */
const MOST = 1500;

/** A point an effect hangs on: where it is, where it was a step ago, and where its forward, left and up go. */
export class Point {
  at: Vec = [0, 0, 0];
  was: Vec = [0, 0, 0];
  turn = [1, 0, 0, 0, 1, 0, 0, 0, 1];
  /** The model moves it; otherwise a step of an effect put it there. */
  given = false;

  /** A direction seen from the point, as one of the model. */
  way(v: ArrayLike<number>, out: Vec): Vec {
    const { turn } = this;
    const [x, y, z] = [v[0]!, v[1]!, v[2]!];
    for (let k = 0; k < 3; k++) out[k] = turn[k]! * x + turn[k + 3]! * y + turn[k + 6]! * z;
    return out;
  }

  /** Goes to a place of the model as it was made, where its bone is now. */
  hang(pose: Float32Array, bone: number, place: ArrayLike<number>) {
    const at = bone * MATRIX;
    const known = bone >= 0 && at + MATRIX <= pose.length;
    const to = (row: number, column: number) =>
      known ? pose[at + row * 4]! * place[column]! + pose[at + row * 4 + 1]! * place[column + 4]! + pose[at + row * 4 + 2]! * place[column + 8]! + (column === 3 ? pose[at + row * 4 + 3]! : 0) : place[row * 4 + column]!;
    this.at = [to(0, 3), to(1, 3), to(2, 3)];
    for (let column = 0; column < 3; column++) {
      const way = [to(0, column), to(1, column), to(2, column)];
      const length = Math.hypot(...way) || 1;
      for (let k = 0; k < 3; k++) this.turn[column * 3 + k] = way[k]! / length;
    }
  }

  /** Turns its forward this way; its left stays level. */
  face(way: ArrayLike<number>) {
    const length = Math.hypot(way[0]!, way[1]!, way[2]!) || 1;
    const [x, y, z] = [way[0]! / length, way[1]! / length, way[2]! / length];
    const flat = Math.hypot(x, y);
    const [lx, ly] = flat > 1e-6 ? [-y / flat, x / flat] : [0, 1];
    this.turn = [x, y, z, lx, ly, 0, -z * ly, z * lx, x * ly - y * lx];
  }

  copy(other: Point) {
    this.at = [...other.at];
    this.was = [...other.was];
    this.turn = [...other.turn];
  }
}

/** What all effects on a model share. */
export interface Stage {
  effects: EffectInfo[];
  clouds: Cloud[];
  /** The shapes that stand for the model's body, by the names of their sets. */
  body: Record<string, Limb[]>;
  /** For each bone a matrix of three rows: where the animation has it. Empty: as the model was made. */
  pose: Float32Array;
  /** Another number for chance each time, always the same row of them. */
  seed(): number;
  /** Steps that are not known here, by name. */
  strange: Set<string>;
  /** How many effects may still begin; one that holds the same one many times over must not get out of hand. */
  left: number;
}

export type Maker = (count: (births: number[]) => void) => void;
export type Starter = (from: number, to: number) => void;
export type Worker = (seconds: number, strength: number) => void;
export type Pusher = (force: Float32Array, strength: number) => void;

interface Timed<T> {
  run: T;
  strength: () => number;
}

/** The settings of a step, with what they are when the file leaves them out. */
export class Asked {
  constructor(private run: Run, readonly all: Settings) {}

  num(name: string, other: number): Num {
    return this.run.number(this.all[name], other);
  }
  tri(name: string, other: Vec): Tri {
    return this.run.triple(this.all[name], other);
  }
  flag(name: string, other = false): boolean {
    const v = this.all[name];
    return typeof v === "boolean" ? v : typeof v === "number" ? v !== 0 : other;
  }
  fixed(name: string, other: number): number {
    const v = this.all[name];
    return typeof v === "number" ? v : typeof v === "boolean" ? Number(v) : other;
  }
  text(name: string, other = ""): string {
    const v = this.all[name];
    return typeof v === "string" ? v : other;
  }
  vec(name: string, other: Vec): Vec {
    const v = this.all[name];
    return Array.isArray(v) && v.length >= 3 ? [Number(v[0]), Number(v[1]), Number(v[2])] : other;
  }
  /** The point a step looks at; the game writes it as an object or as a bare number. */
  point(name = "m_TransformInput", other = 0): () => Point {
    const v = this.all[name];
    if (typeof v === "number") return () => this.run.point(v);
    if (!v || typeof v !== "object") return () => this.run.point(other);
    const input = v as { m_nType?: string; m_nControlPoint?: number; m_bUseOrientation?: boolean | number };
    if (input.m_nType === "PT_TYPE_INVALID") return () => NOWHERE;
    const number = input.m_nControlPoint ?? 0;
    if (input.m_bUseOrientation === false || input.m_bUseOrientation === 0) {
      const straight = new Point();
      return () => {
        const { at, was } = this.run.point(number);
        straight.at = at;
        straight.was = was;
        return straight;
      };
    }
    return () => this.run.point(number);
  }
}

const NOWHERE = new Point();

export class Run {
  readonly flock: Flock;
  readonly children: Run[] = [];
  /** Seconds since it began; less than 0: it has not yet. */
  age: number;
  /** How long this step is and the one before was, and when this one began. */
  step = 0;
  before = FIRST;
  from = 0;
  /** It was told to end: nothing new comes, what is there lives on. */
  ended = false;
  /** How many particles went away in the last step. */
  lost = 0;
  /** While particles come: the place of the first new one, and how many came before it in all. */
  coming = -1;
  made = 0;
  readonly gone: Uint8Array;
  readonly draws: Settings[];
  private points = new Map<number, Point>();
  private begun = false;
  private longest: number;
  private ahead: number;
  private initial: number;
  private sets: Timed<Worker>[];
  private makes: Timed<Maker>[];
  private starts: Timed<Starter>[];
  private works: Timed<Worker>[];
  readonly pushes: Timed<Pusher>[];
  readonly holds: Timed<Worker>[];

  constructor(readonly stage: Stage, readonly info: EffectInfo, readonly parent: Run | null = null, delay = 0, readonly group = 0) {
    const { settings, steps } = info;
    const number = (name: string, other: number) => (typeof settings[name] === "number" ? (settings[name] as number) : other);
    this.flock = new Flock(Math.min(MOST, Math.max(0, number("m_nMaxParticles", 1000))), settings);
    this.gone = new Uint8Array(this.flock.room);
    this.age = -delay;
    this.longest = Math.min(0.2, Math.max(0.005, number("m_flMaximumTimeStep", LONGEST)));
    this.ahead = Math.min(10, number("m_flPreSimulationTime", 0));
    this.initial = number("m_nInitialParticles", 0);
    const taken = <T>(list: Settings[] | undefined, known: Record<string, (run: Run, s: Asked) => T>): Timed<T>[] =>
      (list ?? []).flatMap((step) => {
        const name = String(step._class ?? "").replace(/^C_(OP|INIT)_/, "");
        const make = Object.hasOwn(known, name) ? known[name] : undefined;
        if (!make) {
          stage.strange.add(name);
          return [];
        }
        const asked = new Asked(this, step);
        return [{ run: make(this, asked), strength: this.strength(asked) }];
      });
    this.sets = taken(steps.before, SETS);
    this.makes = taken(steps.make, MAKES);
    this.starts = taken(steps.start, STARTS);
    this.works = taken(steps.work, WORKS);
    this.pushes = taken(steps.push, PUSHES);
    this.holds = taken(steps.hold, HOLDS);
    this.draws = (steps.draw ?? []).filter((step) => {
      const known = LOOKS.has(String(step._class ?? "").replace("C_OP_", ""));
      if (!known) stage.strange.add(String(step._class).replace("C_OP_", ""));
      return known;
    });
    for (const child of info.children) {
      if (!child.ending && stage.left-- > 0) this.children.push(new Run(stage, stage.effects[child.effect]!, this, child.delay, child.group));
    }
  }

  /** How much a step does at the moment, from 0 to 1. */
  private strength(s: Asked): () => number {
    const most = s.num("m_flOpStrength", 1);
    const when = s.text("m_nOpEndCapState");
    if (when.endsWith("ENDCAP_ON")) return () => (this.ended ? most(-1) : 0);
    if (when.endsWith("ENDCAP_OFF")) {
      const before = this.fading(s, most);
      return () => (this.ended ? 0 : before());
    }
    return this.fading(s, most);
  }

  /** The same without the end: it can come and go with time. */
  private fading(s: Asked, most: Num): () => number {
    const [inFrom, inTo, outFrom, outTo] = ["StartFadeIn", "EndFadeIn", "StartFadeOut", "EndFadeOut"].map((n) => s.fixed(`m_flOp${n}Time`, 0)) as [number, number, number, number];
    const again = s.fixed("m_flOpFadeOscillatePeriod", 0);
    if (inFrom === 0 && inTo === 0 && outFrom === 0 && outTo === 0) return () => most(-1);
    return () => {
      const time = again > 0 ? (this.age / again) % 1 : this.age;
      if (time < inFrom || (outTo > 0 && time > outTo)) return 0;
      let much = most(-1);
      if (time < inTo && inTo > inFrom) much *= (time - inFrom) / (inTo - inFrom);
      const late = Math.max(outFrom, inTo);
      if (time > late && outTo > late) much *= (outTo - time) / (outTo - late);
      return much;
    };
  }

  /** The point with a number: its own, or that of the effect it is part of. */
  point(number: number): Point {
    return this.points.get(number) ?? this.parent?.point(number) ?? NOWHERE;
  }

  /** The same, for one of its steps to move. */
  own(number: number): Point {
    let point = this.points.get(number);
    if (!point) {
      point = new Point();
      point.copy(this.point(number));
      this.points.set(number, point);
    }
    return point;
  }

  /** The places that were saved for a point of this effect or of one it is part of. */
  cloud(): Cloud | null {
    return this.info.kept !== null ? (this.stage.clouds[this.info.kept] ?? null) : (this.parent?.cloud() ?? null);
  }

  number(value: unknown, other: number): Num {
    if (typeof value === "number") return () => value;
    if (typeof value === "boolean") return () => Number(value);
    if (!value || typeof value !== "object" || Array.isArray(value)) return () => other;
    const m = value as Moving;
    const { flock } = this;
    const field = m.field ?? 0;
    const unit = isAngle(field) ? 1 / DEGREE : 1;
    const of = (list: Float32Array): Num => (i) => mapped(i < 0 ? 0 : list[i]! * unit, m);
    const part = (list: Float32Array): Num => (i) => mapped(i < 0 ? 0 : (list[i * 3 + (m.part ?? 0)] ?? 0), m);
    const [born, life] = [flock.list(FIELD.born), flock.list(FIELD.life)];
    switch (m.is) {
      case "RANDOM": {
        const seed = this.stage.seed();
        const [low, high] = [m.low ?? 0, m.high ?? 1];
        const id = flock.list(FIELD.id);
        let drawn = 0;
        return (i) => {
          const who = m.anew ? drawn++ : i < 0 ? 0x10000 : id[i]!;
          const share = chance(who, seed);
          const v = mix(low, high, m.bias ? biased(share, m.bias) : share);
          return m.either && chance(who, seed + 37) < 0.5 ? -v : v;
        };
      }
      case "COLLECTION_AGE":
        return () => mapped(this.age, m);
      case "PARTICLE_AGE":
        return (i) => mapped(i < 0 ? 0 : this.age - born[i]!, m);
      case "PARTICLE_AGE_NORMALIZED":
        return (i) => mapped(i < 0 || life[i]! <= 0 ? 0 : (this.age - born[i]!) / life[i]!, m);
      case "PARTICLE_FLOAT":
        return of(flock.list(field));
      case "PARTICLE_INITIAL_FLOAT":
        return of(flock.first(field));
      case "PARTICLE_VECTOR_COMPONENT":
        return part(flock.list(field));
      case "PARTICLE_INITIAL_VECTOR_COMPONENT":
        return part(flock.first(field));
      case "PARTICLE_SPEED": {
        const [at, was] = [flock.list(FIELD.place), flock.list(FIELD.was)];
        return (i) => mapped(i < 0 || this.step <= 0 ? 0 : Math.hypot(at[i * 3]! - was[i * 3]!, at[i * 3 + 1]! - was[i * 3 + 1]!, at[i * 3 + 2]! - was[i * 3 + 2]!) / this.step, m);
      }
      case "PARTICLE_NUMBER":
        return (i) => mapped(this.coming >= 0 ? this.made + i - this.coming : Math.max(0, i), m);
      case "PARTICLE_NUMBER_NORMALIZED":
        return (i) => mapped(Math.max(0, i) / Math.max(1, flock.count - 1), m);
      case "PARTICLE_NOISE": {
        const list = flock.list(field);
        const size = (m.scale ?? 0.1) * 0.1;
        const [low, high, start] = [m.low ?? 0, m.high ?? 1, m.offset ?? 0];
        return (i) => {
          const at = (k: number) => ((i < 0 ? 0 : (list[i * 3 + k] ?? 0)) + 1) * size + (m.rate?.[k] ?? 0) * this.age * 0.1 + start;
          return mapped(mix(low, high, noise(at(0), at(1), at(2)) / 2 + 0.5), m);
        };
      }
      case "CONTROL_POINT_COMPONENT":
        return () => mapped(this.point(m.point ?? 0).at[m.part ?? 0] ?? 0, m);
      case "CONTROL_POINT_SPEED":
        return () => {
          const { at, was } = this.point(m.point ?? 0);
          return mapped(this.step > 0 ? Math.hypot(at[0] - was[0], at[1] - was[1], at[2] - was[2]) / this.step : 0, m);
        };
      default:
        this.stage.strange.add(m.is);
        return () => other;
    }
  }

  triple(value: unknown, other: Vec): Tri {
    const same = (v: ArrayLike<number>): Tri => (_, out) => {
      out[0] = v[0]!;
      out[1] = v[1]!;
      out[2] = v[2]!;
    };
    if (Array.isArray(value)) return same([0, 1, 2].map((k) => Number(value[k] ?? 0)));
    if (!value || typeof value !== "object") return same(other);
    const m = value as { is: string; field?: number; times?: number[]; point?: number; other?: number; at?: number[]; x?: unknown; y?: unknown; z?: unknown; by?: unknown; from?: [number, number]; to?: [number[], number[]]; stops?: number[][]; low?: number[]; high?: number[] };
    const { flock } = this;
    const times = (k: number) => m.times?.[k] ?? 1;
    const of = (list: Float32Array): Tri => (i, out) => {
      for (let k = 0; k < 3; k++) out[k] = i < 0 ? 0 : list[i * 3 + k]! * times(k);
    };
    const drawn = (): Tri => {
      const seeds = [this.stage.seed(), this.stage.seed(), this.stage.seed()];
      let count = 0;
      return (_, out) => {
        count++;
        for (let k = 0; k < 3; k++) out[k] = mix(m.low?.[k] ?? 0, m.high?.[k] ?? 0, chance(count, seeds[k]!));
      };
    };
    switch (m.is) {
      case "PARTICLE_VECTOR":
        return of(flock.list(m.field ?? 0));
      case "PARTICLE_INITIAL_VECTOR":
        return of(flock.first(m.field ?? 0));
      case "PARTICLE_VELOCITY": {
        const [at, was] = [flock.list(FIELD.place), flock.list(FIELD.was)];
        return (i, out) => {
          for (let k = 0; k < 3; k++) out[k] = i < 0 || this.step <= 0 ? 0 : ((at[i * 3 + k]! - was[i * 3 + k]!) / this.step) * times(k);
        };
      }
      case "CP_VALUE":
        return (_, out) => {
          const { at } = this.point(m.point ?? 0);
          for (let k = 0; k < 3; k++) out[k] = at[k]! * times(k);
        };
      case "CP_DELTA":
        return (_, out) => {
          const [a, b] = [this.point(m.point ?? 0).at, this.point(m.other ?? 0).at];
          for (let k = 0; k < 3; k++) out[k] = a[k]! - b[k]!;
        };
      case "CP_RELATIVE_DIR":
        return (_, out) => void this.point(m.point ?? 0).way(m.at ?? [0, 0, 0], out);
      case "CP_RELATIVE_POSITION":
        return (_, out) => {
          const point = this.point(m.point ?? 0);
          point.way(m.at ?? [0, 0, 0], out);
          for (let k = 0; k < 3; k++) out[k] = out[k]! + point.at[k]!;
        };
      case "FLOAT_COMPONENTS": {
        const [x, y, z] = [this.number(m.x, 0), this.number(m.y, 0), this.number(m.z, 0)];
        return (i, out) => {
          out[0] = x(i);
          out[1] = y(i);
          out[2] = z(i);
        };
      }
      case "FLOAT_INTERP_CLAMPED":
      case "FLOAT_INTERP_OPEN":
      case "FLOAT_INTERP_GRADIENT": {
        const by = this.number(m.by, 0);
        const [a, b] = m.from ?? [0, 1];
        const { stops, to } = m;
        const open = m.is === "FLOAT_INTERP_OPEN";
        return (i, out) => {
          const t = b === a ? 0 : (by(i) - a) / (b - a);
          if (stops) return shade(stops, t, out);
          const share = open ? t : Math.min(1, Math.max(0, t));
          for (let k = 0; k < 3; k++) out[k] = mix(to?.[0][k] ?? 0, to?.[1][k] ?? 0, share);
        };
      }
      case "RANDOM_UNIFORM":
        return drawn();
      case "RANDOM_UNIFORM_OFFSET": {
        const [any, base] = [drawn(), of(flock.list(m.field ?? 0))];
        const add: Vec = [0, 0, 0];
        return (i, out) => {
          any(i, out);
          base(i, add);
          for (let k = 0; k < 3; k++) out[k] = out[k]! + add[k]!;
        };
      }
      case "CP_RELATIVE_RANDOM_DIR": {
        const any = drawn();
        const way: Vec = [0, 0, 0];
        return (i, out) => {
          any(i, way);
          this.point(m.point ?? 0).way(way, out);
        };
      }
      default:
        this.stage.strange.add(m.is);
        return same(other);
    }
  }

  /** Lets time pass for it and for the effects in it. */
  advance(seconds: number) {
    if (seconds <= 0) return;
    if (this.age < 0) {
      if (!this.ended) this.age = Math.min(0, this.age + seconds);
      return;
    }
    if (!this.begun) this.begin();
    let left = Math.min(seconds, this.longest * 10);
    while (left > 1e-6) {
      const step = Math.min(left, this.longest);
      left -= step;
      this.tick(step);
    }
    for (const child of this.children) child.advance(seconds);
  }

  private begin() {
    this.begun = true;
    for (const { run, strength } of this.sets) {
      const much = strength();
      if (much > 0) run(0, much);
    }
    if (this.initial > 0) this.come(new Array<number>(Math.min(this.initial, this.flock.room)).fill(this.age));
    for (let gone = 0; gone < this.ahead; gone += this.longest) this.tick(this.longest);
  }

  private tick(step: number) {
    if (this.step > 0) this.before = this.step;
    this.from = this.age;
    this.age += step;
    this.step = step;
    for (const point of this.points.values()) if (!point.given) point.was = [...point.at];
    for (const { run, strength } of this.sets) {
      const much = strength();
      if (much > 0) run(step, much);
    }
    if (!this.ended) for (const { run, strength } of this.makes) if (strength() > 0) run((births) => this.come(births));
    this.lost = 0;
    if (this.flock.count === 0) return;
    for (const { run, strength } of this.works) {
      const much = strength();
      if (much <= 0) continue;
      run(step, much);
      this.sweep();
      if (this.flock.count === 0) break;
    }
  }

  /** Takes away what a step has marked. */
  private sweep() {
    const { gone, flock } = this;
    let any = 0;
    for (let i = 0; i < flock.count; i++) any += gone[i]!;
    if (any === 0) return;
    this.lost += any;
    flock.drop(gone);
    gone.fill(0);
  }

  /** New particles, by the times they come at. */
  private come(births: number[]) {
    const { flock } = this;
    const from = flock.count;
    for (const born of births) if (flock.add(born) < 0) break;
    const to = flock.count;
    if (to === from) return;
    this.coming = from;
    for (const { run, strength } of this.starts) if (strength() > 0) run(from, to);
    flock.remember(from);
    this.coming = -1;
    this.made += to - from;
  }

  /** Lets it end, and everything in it. Gives back the effects that only play then. */
  end(): Run[] {
    if (this.ended) return [];
    this.ended = true;
    const last = this.children.flatMap((child) => child.end());
    if (!this.begun) return last;
    const { stage } = this;
    for (const child of this.info.children) {
      if (!child.ending || stage.left-- <= 0) continue;
      const run = new Run(stage, stage.effects[child.effect]!, this, child.delay, child.group);
      this.children.push(run);
      last.push(...run.all());
    }
    return last;
  }

  /** Whether there is nothing left of it, and nothing still to come. */
  get over(): boolean {
    return this.flock.count === 0 && (this.age >= 0 || this.ended) && this.children.every((child) => child.over);
  }

  /** Everything that is drawn, this effect's own first. */
  *all(): Generator<Run> {
    yield this;
    for (const child of this.children) yield* child.all();
  }
}
