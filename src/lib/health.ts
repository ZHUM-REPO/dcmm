import type { ModHealth, OutdatedModel, OutdatedSkeleton } from "./types";

/** Something in the mod is from an older version of the game. */
export const isOld = (h: ModHealth) => h.outdatedText.length + h.outdatedModels.length + h.outdatedTables.length + h.outdatedSkeletons.length + h.outdatedLayouts.length > 0;

/** When all the files a mod lacks are there, but switched off: what to say
 *  of it. Then no update is needed. */
export function needsWhat(h: ModHealth | undefined): string | null {
  if (!h || h.status !== "needsUpdate" || isOld(h) || !h.lostFiles.every((f) => f.heldBy)) return null;
  return h.lostFiles.every((f) => f.heldBy === h.modId) ? "Needs another file" : "Needs another mod";
}

/** The game's own file can take the place of the mod's old copy, and the
 *  mod's own animations go along to its bones. */
export const canReplace = (s: OutdatedSkeleton) => s.copy && s.stuck === 0;

/** A part of a layout, as its page names it. */
export function partName(part: string): string {
  const [first, inner] = part.split("#");
  if (!first.startsWith("~")) return part;
  return inner ? `${inner} in ${first.slice(1)}` : `${first.slice(1)} (a template)`;
}

/** "Abrams", "Abrams and Dynamo": the heroes whose former models these are. */
export function formerHeroes(models: OutdatedModel[]): string {
  const names = [...new Set(models.flatMap((m) => (m.former ? [m.former] : [])))];
  return names.length <= 1 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** What goes wrong in the game with mods made for an older version of it:
 *  "a skin does not move, and its camera is stuck, or new heroes ...". */
export function effectsOf(mods: ModHealth[]): string {
  const models = mods.flatMap((h) => h.outdatedModels);
  const wrong = mods.some((h) => h.outdatedSkeletons.length > 0);
  const parts = [
    mods.some((h) => h.outdatedText.length > 0) && "some text can show up as raw names (of new heroes or items, for example)",
    models.some((m) => m.former) && "a skin does not show",
    models.some((m) => m.animations) && "a skin does not move and its camera is stuck",
    wrong && "a hero's animations move the wrong bones",
    models.some((m) => m.footsteps || m.camera) && "a skin can be silent or have its camera in the wrong place",
    mods.some((h) => h.outdatedLayouts.length > 0) && "parts of the interface can be missing",
    mods.some((h) => h.outdatedTables.length > 0) && "new heroes, abilities or items can be missing or have old values",
  ].filter((p): p is string => !!p);
  return parts.length <= 1 ? parts.join("") : `${parts.slice(0, -1).join(", ")}, and ${parts[parts.length - 1]}`;
}
