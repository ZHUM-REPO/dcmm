// The effects that are seen on a model: those it shows by itself, and those
// that go with what it does or were chosen. Keeps what plays and draws them.

import { Cards, type Camera } from "./cards";
import { Painter, type View } from "./paint";
import { Player, type Effects } from "./player";

/** `own`: the model shows them by itself. `more`: everything else. */
export type Which = "own" | "more";

export interface How {
  /** They have played for so many seconds already when they are first seen. */
  ahead?: number;
  /** What would go on forever starts over after so many seconds. */
  rounds?: number;
  /** They go with the movement, and are as far as it is. */
  along?: boolean;
}

/** The effects a model shows by itself have played for so long when they are first seen, in seconds. */
export const AHEAD = 3;

interface Playing extends How {
  effects: Effects;
  player: Player;
}

/** What came of effects: whether there is anything to see, and the steps in them that are not known here. */
export interface Outcome {
  any: boolean;
  strange: string[];
}

export class Show {
  private painter: Painter | null = null;
  private cards = new Cards();
  private playing = new Map<Which, Playing>();

  /** `broken` hears of effects that cannot go on; the model is shown without them. */
  constructor(private gl: WebGL2RenderingContext, private broken: (e: unknown) => void) {}

  get any(): boolean {
    return this.playing.size > 0;
  }

  /** Puts effects in the place of others, or with `null` none. `at`: how far the movement is, in seconds. */
  put(which: Which, effects: Effects | null, pose: Float32Array, at: number, how: How = {}): Outcome {
    this.drop(which);
    if (!effects || effects.info.roots.length === 0) return { any: false, strange: [] };
    const player = new Player(effects.info, how.rounds);
    if (player.any) {
      this.painter ??= new Painter(this.gl);
      this.painter.take(effects);
      player.begin(pose, how.along ? at : (how.ahead ?? 0));
      this.playing.set(which, { ...how, effects, player });
    }
    return { any: player.any, strange: [...player.stage.strange].sort() };
  }

  private drop(which: Which) {
    const old = this.playing.get(which);
    this.playing.delete(which);
    if (old && ![...this.playing.values()].some((other) => other.effects === old.effects)) this.painter?.drop(old.effects.info);
  }

  /** Does something with each of them. */
  private each(run: (playing: Playing) => void) {
    for (const [which, playing] of [...this.playing]) {
      try {
        run(playing);
      } catch (e) {
        this.drop(which);
        this.broken(e);
      }
    }
  }

  /** The canvas was lost and is there again: everything that draws has to be made anew. */
  renew() {
    this.painter = null;
    this.each(({ effects }) => (this.painter ??= new Painter(this.gl)).take(effects));
  }

  /** The model does something else now: all start over. */
  begin(pose: Float32Array) {
    this.each(({ player, ahead }) => player.begin(pose, ahead ?? 0));
  }

  /** Lets time pass. `cut`: a movement that `goes` round has just started over. */
  pass(pose: Float32Array, seconds: number, cut: boolean, goes: boolean) {
    this.each(({ player }) => {
      player.follow(pose, cut);
      if (cut) player.again();
      player.advance(seconds, goes);
    });
  }

  /** Draws them over what the canvas shows. Gives back whether there was anything. */
  draw(camera: Camera, view: Omit<View, "camera">, width: number, height: number, body: () => void): boolean {
    this.cards.clear();
    this.each(({ player }) => player.build(this.cards, camera));
    if (this.cards.count > 0) this.painter?.draw(this.cards, { ...view, camera }, width, height, body);
    return this.cards.count > 0;
  }

  dispose() {
    this.playing.clear();
    this.painter?.dispose();
    this.painter = null;
  }
}
