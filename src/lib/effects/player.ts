// Plays effects on a model: those it shows by itself, those that go with a
// movement, or one that was chosen. The description comes from the backend
// (`crates/dcmm-core/src/particles.rs`) as one block of bytes: "DCME", the
// length of a JSON description, the description, and then pictures.

import { Look, type Camera, type Cards, type FrameRun } from "./cards";
import { Point, Run, type Cloud, type EffectInfo, type Stage } from "./run";
import type { Limb } from "./world";

/** An effect that plays, and the points of it that go along with the model. */
export interface Root {
  effect: number;
  points: { number: number; bone: number; place: number[]; stays?: boolean }[];
  /** It begins so many seconds after the movement it goes with. */
  start?: number;
  /** It begins anew with each round of that movement. */
  again?: boolean;
}

export interface EffectsInfo {
  roots: Root[];
  effects: EffectInfo[];
  pictures: { name: string; own: boolean; width: number; height: number; at: number; runs?: FrameRun[] }[];
  kept: Cloud[];
  /** The shapes of the model's body, when an effect needs them. */
  body?: Record<string, Limb[]>;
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

const STEP = 1 / 30;
/** After so long with nothing to be seen they start over, in seconds. */
const PAUSE = 1;
/** What was told to end is gone after this, even if some of it would stay forever. */
const LAST = 4;
/** No more effects at once than these for one that plays, with those in it. */
const MOST_RUNS = 200;
/** Of one effect no more than these still end while the next one plays. */
const MOST_ENDING = 2;

/** One time an effect plays. */
interface Take {
  run: Run;
  looks: Look[];
  points: { point: Point; bone: number; place: number[]; stays: boolean }[];
  /** Seconds since it was told to end; -1: it was not. */
  ending: number;
}

/** An effect that plays again and again. */
interface Play {
  root: Root;
  now: Take;
  before: Take[];
  /** How long nothing of it has been seen. */
  empty: number;
}

const countOf = (take: Take) => {
  let count = 0;
  for (const run of take.run.all()) count += run.flock.count;
  return count;
};

export class Player {
  readonly stage: Stage;
  private plays: Play[] = [];

  /** `rounds`: what would go on forever is told to end after so many seconds and starts over. */
  constructor(readonly info: EffectsInfo, private rounds = Infinity) {
    let seeds = 1;
    this.stage = { effects: info.effects, clouds: info.kept, body: info.body ?? {}, pose: new Float32Array(0), seed: () => seeds++, strange: new Set(), left: 0 };
    this.plays = info.roots.map((root) => ({ root, now: this.take(root), before: [], empty: 0 }));
  }

  /** Whether there is anything that could be seen. */
  get any(): boolean {
    return this.plays.some((play) => play.now.looks.length > 0);
  }

  /** How many particles there are now. */
  get count(): number {
    let count = 0;
    for (const take of this.takes()) count += countOf(take);
    return count;
  }

  private *takes(): Generator<Take> {
    for (const { now, before } of this.plays) {
      yield* before;
      yield now;
    }
  }

  private looks(runs: Iterable<Run>): Look[] {
    return [...runs].flatMap((run) => run.draws.map((step) => new Look(run, step, this.info))).filter((look) => look.layers.length > 0);
  }

  private take(root: Root): Take {
    this.stage.left = MOST_RUNS;
    const run = new Run(this.stage, this.info.effects[root.effect]!, null, root.start ?? 0);
    const points = root.points.map(({ number, bone, place, stays }) => {
      const point = run.own(number);
      point.given = true;
      return { point, bone, place, stays: stays === true };
    });
    return { run, looks: this.looks(run.all()), points, ending: -1 };
  }

  private end(take: Take) {
    if (take.ending >= 0) return;
    take.ending = 0;
    this.stage.left = MOST_RUNS;
    take.looks.push(...this.looks(take.run.end()));
  }

  /** The next time an effect plays. What there is of the last one may end. */
  private next(play: Play) {
    this.end(play.now);
    play.before = [...play.before, play.now].filter((take) => countOf(take) > 0).slice(-MOST_ENDING);
    play.now = this.take(play.root);
    play.empty = 0;
    this.place(play.now, true);
  }

  /** Starts everything over and lets it play for so many seconds at once. */
  begin(pose: Float32Array, ahead: number) {
    this.stage.pose = pose;
    for (const play of this.plays) {
      play.now = this.take(play.root);
      play.before = [];
      play.empty = 0;
      this.place(play.now, true);
    }
    for (let time = 0; time < ahead; time += STEP) for (const take of this.takes()) take.run.advance(Math.min(STEP, ahead - time));
  }

  /** The movement starts over. */
  again() {
    for (const play of this.plays) if (play.root.again) this.next(play);
  }

  /** Puts the points of the effects where the bones are. After a `cut` they were always there. */
  follow(pose: Float32Array, cut = false) {
    this.stage.pose = pose;
    for (const take of this.takes()) this.place(take, cut);
  }

  private place(take: Take, cut: boolean) {
    const { pose } = this.stage;
    for (const { point, bone, place, stays } of take.points) {
      point.was = point.at;
      if (stays && take.run.age > 0) continue;
      point.hang(pose, bone, place);
      if (cut) point.was = point.at;
    }
  }

  /** Lets time pass. `goes`: a movement goes round, and tells with `again` when it starts over. */
  advance(seconds: number, goes = false) {
    for (const play of this.plays) {
      for (const take of [...play.before, play.now]) {
        take.run.advance(seconds);
        if (take.ending >= 0) take.ending += seconds;
      }
      play.before = play.before.filter((take) => take.ending < LAST && !take.run.over);
      if (goes && play.root.again) continue;
      if (play.now.run.age > this.rounds) this.end(play.now);
      play.empty = play.now.run.over || play.now.ending > LAST ? play.empty + seconds : 0;
      if (play.empty > PAUSE) this.next(play);
    }
  }

  /** Adds the triangles there are to be drawn now. */
  build(cards: Cards, camera: Camera) {
    for (const take of this.takes()) for (const look of take.looks) look.build(cards, camera);
  }
}
