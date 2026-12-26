// The parts of a mod of another site, where its author lets people choose.

import type { InstalledMod, SiteChoices, SiteFile, SiteGroup, SiteRelease } from "./types";

/** The parts that are in use: those whose VPKs are all switched on. */
export function partsInUse(choices: SiteChoices, mod: InstalledMod): string[] {
  const fileOf = new Map(mod.files.map((f) => [f.key, f.remote?.id]));
  const used = new Set(mod.units.filter((u) => u.enabled && u.part).map((u) => `${fileOf.get(u.part as string)}\n${u.label.toLowerCase()}`));
  return choices.parts.filter((p) => !choices.always.includes(p.id) && p.vpks.every(([file, path]) => used.has(`${file}\n${path.toLowerCase()}`))).map((p) => p.id);
}

/** How many parts of a group are chosen. */
const countOf = (group: SiteGroup, chosen: string[]): number => group.parts.filter((id) => chosen.includes(id)).length;

/** The first group that does not have as many parts as its author wants. */
export const unfinished = (choices: SiteChoices, chosen: string[]): SiteGroup | undefined => choices.groups.find((g) => countOf(g, chosen) < g.least || countOf(g, chosen) > g.most);

/** "choose 1", "up to 2", "as you like" */
export function rule({ least, most, parts }: SiteGroup): string {
  if (least === most) return `choose ${least}`;
  if (least === 0) return most >= parts.length ? "as you like" : `up to ${most}`;
  return `${least} to ${most}`;
}

/** The choice after a click on a part. Where one takes the place of the other, it does. */
export function turned(group: SiteGroup, chosen: string[], id: string): string[] {
  const others = chosen.filter((c) => !group.parts.includes(c));
  const count = countOf(group, chosen);
  if (group.most === 1) return group.least === 0 && count === 1 && chosen.includes(id) ? others : [...others, id];
  if (chosen.includes(id)) return chosen.filter((c) => c !== id);
  return count >= group.most ? chosen : [...chosen, id];
}

/** The files that what always belongs to the mod and these parts are in. */
export function filesOf(release: SiteRelease, chosen: string[]): SiteFile[] {
  const { choices, files } = release;
  if (!choices) return files;
  const wanted = choices.parts.filter((p) => choices.always.includes(p.id) || chosen.includes(p.id)).flatMap((p) => p.vpks.map(([file]) => file));
  return files.filter((f) => wanted.includes(f.id));
}

/** The files among these that are not in the library in this version. */
export const missingOf = (files: SiteFile[], release: SiteRelease, mod: InstalledMod | undefined): SiteFile[] =>
  files.filter((f) => !mod?.files.some((h) => h.remote?.id === f.id && h.remote.revision === release.revision));
