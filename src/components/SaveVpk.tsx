// A mod as one VPK file, which is how mods are passed on.

import { api, pickVpkPath } from "../lib/api";
import { formatBytes, plural } from "../lib/format";
import { logger } from "../lib/log";
import type { InstalledMod } from "../lib/types";
import { useApp } from "../store/app";

/** Asks where to, and saves the VPKs of the mod that are switched on as one. */
export async function saveAsVpk(mod: InstalledMod): Promise<void> {
  const name = mod.name.replace(/[\\/:*?"<>|\p{Cc}]+/gu, " ").replace(/\s+/g, " ").replace(/[. ]+$/, "").trim() || "mod";
  const path = await pickVpkPath(`${name}.vpk`);
  if (!path) return;
  const { run, toast } = useApp.getState();
  const done = await run(`vpk:${mod.id}`, () => api.saveVpk(mod.id, path));
  if (!done) return;
  logger.info(`"${mod.name}" was saved as one VPK: ${done.files} files, ${done.size} bytes, ${done.covered} covered`);
  const off = mod.units.length - mod.units.filter((u) => u.enabled).length;
  toast("success", `Saved ${plural(done.files, "file")}, ${formatBytes(done.size)}.${off > 0 ? ` ${plural(off, "VPK")} that ${off === 1 ? "is" : "are"} switched off ${off === 1 ? "was" : "were"} left out.` : ""}`);
}
