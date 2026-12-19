// The text that "Copy mod list" puts on the clipboard, for pasting into a
// chat or a forum post: one line per mod, in the order given (the load order
// in the Mods Library), each with its GameBanana page.

import type { InstalledMod } from "./types";

export interface ListedMod {
  mod: InstalledMod;
  enabled: boolean;
}

/** "Neon Infernus: https://gamebanana.com/mods/5001", one line per mod. With
 *  `markDisabled` a mod that is off says so; a mod added from a file has no
 *  page and says that instead. */
export function modListText(mods: ListedMod[], markDisabled: boolean): string {
  return mods
    .map(({ mod, enabled }) => {
      const off = markDisabled && !enabled ? " (disabled)" : "";
      const where = mod.source.type === "gameBanana" ? `: ${mod.source.profileUrl}` : " (local file)";
      return `${mod.name}${off}${where}`;
    })
    .join("\n");
}
