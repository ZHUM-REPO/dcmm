import type { ModHealth, OutdatedModel } from "./types";

/** "Abrams", "Abrams and Dynamo": the heroes whose former models these are. */
export function formerHeroes(models: OutdatedModel[]): string {
  const names = [...new Set(models.flatMap((m) => (m.former ? [m.former] : [])))];
  return names.length <= 1 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** What goes wrong in the game with mods made for an older version of it:
 *  "a skin does not move, and its camera is stuck, or new heroes ...". */
export function effectsOf(mods: ModHealth[]): string {
  const models = mods.flatMap((h) => h.outdatedModels);
  const parts = [
    mods.some((h) => h.outdatedText.length > 0) && "some text can show up as raw names (of new heroes or items, for example)",
    models.some((m) => m.former) && "a skin does not show",
    models.some((m) => m.animations) && "a skin does not move and its camera is stuck",
    models.some((m) => !m.animations && !m.former) && "a skin can be silent or have its camera in the wrong place",
    mods.some((h) => h.outdatedTables.length > 0) && "new heroes, abilities or items can be missing or have old values",
  ].filter((p): p is string => !!p);
  return parts.length <= 1 ? parts.join("") : `${parts.slice(0, -1).join(", ")}, and ${parts[parts.length - 1]}`;
}
