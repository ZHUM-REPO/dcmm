// Groups of mods in a profile: what a change makes of them. The shell gets
// the whole list each time, tidies it and keeps it.

import type { LibraryState, ModGroup } from "./types";

const NONE: ModGroup[] = [];

/** The groups of the active profile. */
export const groupsOf = (library: LibraryState): ModGroup[] => library.profiles.profiles.find((p) => p.id === library.profiles.active)?.groups ?? NONE;

/** The group a mod is in. */
export const groupOf = (groups: ModGroup[], mod: string): ModGroup | undefined => groups.find((g) => g.mods.includes(mod));

/** The groups once these mods are in one of them; null: in none. */
export const placed = (groups: ModGroup[], mods: string[], into: string | null): ModGroup[] =>
  groups.map((g) => {
    const rest = g.mods.filter((id) => !mods.includes(id));
    return { ...g, mods: g.id === into ? [...rest, ...mods] : rest };
  });

/** The groups with these mods in a new one. The shell gives it its id. */
export const withNew = (groups: ModGroup[], name: string, mods: string[]): ModGroup[] => [...placed(groups, mods, null), { id: "", name, mods, shuffle: false }];

/** The groups with something else about one of them. */
export const changed = (groups: ModGroup[], id: string, change: Partial<ModGroup>): ModGroup[] => groups.map((g) => (g.id === id ? { ...g, ...change } : g));

/** The groups after one went up (-1) or down (1). */
export function moved(groups: ModGroup[], id: string, by: -1 | 1): ModGroup[] {
  const from = groups.findIndex((g) => g.id === id);
  const next = [...groups];
  const [group] = next.splice(from, 1);
  next.splice(from + by, 0, group);
  return next;
}
