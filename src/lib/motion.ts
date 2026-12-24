// How much the interface moves, and how loud sound previews start.
//
// Movement follows Windows' own setting ("Animation effects") unless the
// player says otherwise here. With less movement, transitions and
// animations are cut short and nothing advances by itself.

import { readPref, writePref } from "./prefs";

export type MotionPref = "system" | "reduced" | "full";

export function readMotion(): MotionPref {
  const value = readPref("motion");
  return value === "reduced" || value === "full" ? value : "system";
}

/** Tells the styles which choice holds. */
export function applyMotion(pref: MotionPref): void {
  document.documentElement.dataset.motion = pref;
}

export function saveMotion(pref: MotionPref): void {
  writePref("motion", pref);
  applyMotion(pref);
}

/** Whether movement is to be left out now. */
export function isCalm(): boolean {
  const pref = document.documentElement.dataset.motion;
  if (pref === "reduced") return true;
  if (pref === "full") return false;
  return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
}

/** Sound previews start at this volume, in percent. */
export const PREVIEW_VOLUME = { min: 0, max: 100, step: 5, initial: 70 } as const;

export function readPreviewVolume(): number {
  const value = Number(readPref("preview-volume") ?? NaN);
  return Number.isFinite(value) ? Math.min(PREVIEW_VOLUME.max, Math.max(PREVIEW_VOLUME.min, Math.round(value))) : PREVIEW_VOLUME.initial;
}

export function savePreviewVolume(percent: number): void {
  writePref("preview-volume", String(Math.min(PREVIEW_VOLUME.max, Math.max(PREVIEW_VOLUME.min, Math.round(percent)))));
}
