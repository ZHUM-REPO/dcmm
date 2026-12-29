// NSFW mods: what counts as one, and what happens to its picture and its
// place in a list. The setting decides; "Show" and "Hide" on a single mod
// override it for that mod.

import type { InstalledMod, NsfwMode } from "./types";

export type NsfwChoice = "show" | "hide";
/** Shown as it is, with its picture blurred, or left out of lists. */
export type Veil = "shown" | "blurred" | "leftOut";

export const itemKey = (model: string, id: number) => `${model}:${id}`;

/** Under which key "Show" and "Hide" are remembered for a mod in the library. */
export const keyOfMod = ({ source }: InstalledMod): string => (source.type === "local" ? "" : itemKey(source.type === "site" ? "Site" : source.model, source.itemId));

/** Marked on GameBanana, or (if the setting says so) NSFW by its name. */
export function isMature(item: { nsfw: boolean; nsfwLikely?: boolean }, likely: boolean): boolean {
  return item.nsfw || (likely && !!item.nsfwLikely);
}

/** The same for a mod in the library. `byName`: the ones whose name says so. */
export function isMatureMod(mod: InstalledMod, byName: string[], likely: boolean): boolean {
  return mod.nsfw || (likely && byName.includes(mod.id));
}

export function veilOf(mode: NsfwMode, choice: NsfwChoice | undefined): Veil {
  if (choice === "show") return "shown";
  if (choice === "hide") return mode === "hide" ? "leftOut" : "blurred";
  return mode === "show" ? "shown" : mode === "blur" ? "blurred" : "leftOut";
}

/** The choice that turns an item's veil around, or `null` when that is what
 *  the setting does anyway (then nothing has to be remembered). */
export function flipped(mode: NsfwMode, show: boolean): NsfwChoice | null {
  if (show) return mode === "show" ? null : "show";
  return mode === "show" ? "hide" : null;
}

/** The blur of hidden pictures, as the setting says. */
export function applyNsfwBlur(px: number): void {
  document.documentElement.style.setProperty("--nsfw-blur", `${Math.min(32, Math.max(4, Math.round(px) || 18))}px`);
}
