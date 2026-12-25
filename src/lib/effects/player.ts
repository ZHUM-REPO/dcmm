// Plays all effects a model shows by itself. The description comes from the
// backend (`crates/dcmm-core/src/particles.rs`) as one block of bytes: "DCME",
// the length of a JSON description, the description, and then pictures.

import { Cards, Look, type Camera, type FrameRun } from "./cards";
import { Point, Run, type Cloud, type EffectInfo, type Stage } from "./run";

export interface EffectsInfo {
  /** The effects that play, and the points of each that go along with the model. */
  roots: { effect: number; points: { number: number; bone: number; place: number[] }[] }[];
  effects: EffectInfo[];
  pictures: { name: string; own: boolean; width: number; height: number; at: number; runs?: FrameRun[] }[];
  kept: Cloud[];
  missing: string[];
}

export interface Effects {
  info: EffectsInfo;
  bytes: ArrayBuffer;
  /** Where the pictures start in `bytes`. */
  data: number;
}

export function readEffects(bytes: ArrayBuffer): Effects {
  const head = new Uint8Array(bytes, 0, Math.min(8, bytes.byteLength));
  if (String.fromCharCode(...head.subarray(0, 4)) !== "DCME") throw new Error("These are no effects.");
  const length = new DataView(bytes).getUint32(4, true);
  return { info: JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 8, length))) as EffectsInfo, bytes, data: 8 + length };
}

/** So long effects have played already when they are first seen, in seconds. */
const AHEAD = 3;
const STEP = 1 / 30;
/** After so long with nothing to be seen they start over. */
const PAUSE = 1;

/** No more effects at once than these, with those in them. */
const MOST_RUNS = 200;

const MATRIX = 12;

export class Player {
  readonly stage: Stage;
  readonly cards = new Cards();
  private runs: Run[] = [];
  private looks: Look[] = [];
  private points: { point: Point; bone: number; place: number[] }[] = [];
  private empty = 0;

  constructor(readonly info: EffectsInfo) {
    let seeds = 1;
    this.stage = { effects: info.effects, clouds: info.kept, pose: new Float32Array(0), seed: () => seeds++, strange: new Set(), left: 0 };
    this.begin();
  }

  /** Whether there is anything that could be seen. */
  get any(): boolean {
    return this.looks.length > 0;
  }

  /** How many particles there are now. */
  get count(): number {
    let count = 0;
    for (const root of this.runs) for (const run of root.all()) count += run.flock.count;
    return count;
  }

  private begin() {
    this.points = [];
    this.stage.left = MOST_RUNS;
    this.runs = this.info.roots.map((root) => {
      const run = new Run(this.stage, this.info.effects[root.effect]!);
      for (const { number, bone, place } of root.points) {
        const point = run.own(number);
        point.given = true;
        this.points.push({ point, bone, place });
      }
      return run;
    });
    const frames = (picture: number) => this.info.pictures[picture]?.runs;
    this.looks = this.runs.flatMap((root) => [...root.all()].flatMap((run) => run.draws.map((step) => new Look(run, step, frames)))).filter((look) => look.layers.length > 0);
    this.empty = 0;
  }

  /** Starts everything over and lets it play until it looks as it does later on. */
  settle(pose: Float32Array) {
    this.begin();
    this.follow(pose, true);
    for (let time = 0; time < AHEAD; time += STEP) for (const run of this.runs) run.advance(STEP);
  }

  /** Puts the points of the effects where the bones are. After a `cut` they were always there. */
  follow(pose: Float32Array, cut = false) {
    this.stage.pose = pose;
    for (const { point, bone, place } of this.points) {
      point.was = point.at;
      const at = bone * MATRIX;
      const known = bone >= 0 && at + MATRIX <= pose.length;
      const to = (row: number, column: number) =>
        known ? pose[at + row * 4]! * place[column]! + pose[at + row * 4 + 1]! * place[column + 4]! + pose[at + row * 4 + 2]! * place[column + 8]! + (column === 3 ? pose[at + row * 4 + 3]! : 0) : place[row * 4 + column]!;
      point.at = [to(0, 3), to(1, 3), to(2, 3)];
      for (let column = 0; column < 3; column++) {
        const way = [to(0, column), to(1, column), to(2, column)];
        const length = Math.hypot(...way) || 1;
        for (let k = 0; k < 3; k++) point.turn[column * 3 + k] = way[k]! / length;
      }
      if (cut) point.was = point.at;
    }
  }

  advance(seconds: number) {
    for (const run of this.runs) run.advance(seconds);
    this.empty = this.count > 0 ? 0 : this.empty + seconds;
    if (this.empty > PAUSE && this.runs.length > 0) {
      const { pose } = this.stage;
      this.begin();
      this.follow(pose, true);
    }
  }

  /** The triangles there are to be drawn now. */
  build(camera: Camera): Cards {
    this.cards.clear();
    for (const look of this.looks) look.build(this.cards, camera);
    return this.cards;
  }
}
