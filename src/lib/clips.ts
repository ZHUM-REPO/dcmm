// The sound clip of a mod, played from its card. One at a time, at the volume
// from Settings > Mods Store.

import { create } from "zustand";
import { logger } from "./log";
import { readPreviewVolume } from "./motion";

interface Clip {
  /** The mod the clip belongs to, like "Sound:123"; null: nothing plays. */
  key: string | null;
  state: "loading" | "playing" | "paused";
  /** Seconds. */
  at: number;
  length: number;
}

const NOTHING: Clip = { key: null, state: "paused", at: 0, length: 0 };

export const useClip = create<Clip>(() => NOTHING);

let player: HTMLAudioElement | null = null;

/** Ends what plays. `key`: only when it is this one. */
export function stopClip(key?: string): void {
  if (key !== undefined && useClip.getState().key !== key) return;
  player?.pause();
  player = null;
  useClip.setState(NOTHING);
}

/** Plays a mod's clip, or pauses it and goes on. `find` says where it is.
 *  Throws when there is none or it cannot be played. */
export async function toggleClip(key: string, find: () => Promise<string | null>): Promise<void> {
  const now = useClip.getState();
  if (now.key === key) {
    if (now.state === "playing") player?.pause();
    else if (now.state === "paused") await player?.play();
    return;
  }
  stopClip();
  useClip.setState({ ...NOTHING, key, state: "loading" });
  try {
    const url = await find();
    // Another one was started, or its card went away, while it was looked up.
    if (useClip.getState().key !== key) return;
    if (!url) throw new Error("its page has no clip");
    const audio = new Audio(url);
    const say = (change: Partial<Clip>) => {
      if (player === audio) useClip.setState(change);
    };
    audio.volume = readPreviewVolume() / 100;
    audio.addEventListener("timeupdate", () => say({ at: audio.currentTime }));
    audio.addEventListener("durationchange", () => say({ length: Number.isFinite(audio.duration) ? audio.duration : 0 }));
    audio.addEventListener("playing", () => say({ state: "playing" }));
    audio.addEventListener("pause", () => say({ state: "paused" }));
    audio.addEventListener("ended", () => player === audio && stopClip());
    player = audio;
    await audio.play();
    logger.debug(`listening to ${key}`);
  } catch (error) {
    // Stopped before it began: nothing went wrong.
    if (useClip.getState().key !== key) return;
    stopClip();
    throw error;
  }
}

/** 0:07 */
export function clipTime(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}
