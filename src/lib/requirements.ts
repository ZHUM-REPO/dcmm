// What a mod needs of others, by what its author says on GameBanana.

import { activeProfile } from "../store/selectors";
import type { InstalledMod, LibraryState, NeededMod } from "./types";

/** Something a mod needs that is not on. */
export interface Lacking {
  need: NeededMod;
  /** It is in the library, only off; null when it is not there at all. */
  mod: InstalledMod | null;
}

const isIt = (mod: InstalledMod, need: NeededMod) => mod.source.type === "gameBanana" && mod.source.itemId === need.itemId && mod.source.model === need.model;

/** What `mods` need besides each other, once each, and what those that are
 *  only off need in turn. */
export function lackingOf(library: LibraryState, mods: InstalledMod[]): Lacking[] {
  const on = new Set(activeProfile(library).entries.filter((e) => e.enabled).map((e) => e.modId));
  for (const mod of mods) on.add(mod.id);
  const lacking = new Map<string, Lacking>();
  const left = [...mods];
  for (let mod = left.shift(); mod; mod = left.shift()) {
    for (const need of mod.requires ?? []) {
      const key = `${need.model}-${need.itemId}`;
      const held = library.mods.filter((m) => isIt(m, need));
      if (lacking.has(key) || held.some((m) => on.has(m.id))) continue;
      lacking.set(key, { need, mod: held[0] ?? null });
      if (held[0]) left.push(held[0]);
    }
  }
  return [...lacking.values()];
}

/** `"A"`, `"A" and "B"`, `"A", "B" and 3 more`. */
export function named(names: string[]): string {
  const quoted = names.map((n) => `"${n}"`);
  if (quoted.length <= 2) return quoted.join(" and ");
  return `${quoted.slice(0, 2).join(", ")} and ${quoted.length - 2} more`;
}
