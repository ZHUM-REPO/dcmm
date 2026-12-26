// The text that "Copy mod list" puts on the clipboard, for pasting into a
// chat or a forum post: one line per mod, in the order given (the load order
// in the Mods Library), each with its page.

import { webPage } from "./sites";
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
      const page = webPage(mod);
      const where = page ? `: ${page}` : mod.source.type === "site" ? ` (from ${mod.source.siteName})` : " (local file)";
      return `${mod.name}${off}${where}`;
    })
    .join("\n");
}
