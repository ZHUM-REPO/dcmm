// Hooks around lib/mature.ts: what the NSFW setting and the choices made for
// single mods mean for an item.

import { isMature, itemKey, veilOf, type Veil } from "./mature";
import type { InstalledMod, NsfwMode } from "./types";
import { useApp } from "../store/app";

/** For lists: what happens to an item under the setting, or under `mode`
 *  where a page has its own NSFW switch. */
export function useVeil(mode?: NsfwMode): (item: { model: string; id: number; nsfw: boolean; nsfwLikely?: boolean }) => Veil {
  const setting = useApp((s) => s.settings.nsfwMode);
  const likely = useApp((s) => s.settings.nsfwLikely);
  const choices = useApp((s) => s.nsfwChoices);
  return (item) => (isMature(item, likely) ? veilOf(mode ?? setting, choices[itemKey(item.model, item.id)]) : "shown");
}

/** Whether the picture of a mod in the library is blurred. */
export function useInstalledBlur(mod: InstalledMod): boolean {
  const mode = useApp((s) => s.settings.nsfwMode);
  const choice = useApp((s) => (mod.source.type === "gameBanana" ? s.nsfwChoices[itemKey(mod.source.model, mod.source.itemId)] : undefined));
  return mod.nsfw && veilOf(mode, choice) !== "shown";
}
