// What the Mods Library says about a mod.

import { plural, timeAgo } from "../../lib/format";
import { formerHeroes, isOld } from "../../lib/health";
import { fileInUse, fileTitle } from "../../lib/modFiles";
import { listWords } from "../../lib/tables";
import type { InstalledMod, ModHealth } from "../../lib/types";

export const HELD_TITLE =
  "Added switched off because Deadlock was running. DCMM switches it on when the game is closed; switching it yourself cancels that.";

export const MISSING_TITLE =
  "Some of this mod's files were deleted from DCMM's storage outside DCMM, so it is left out of the game. Open it to download them again or remove it.";

/** Made for an older game version (whatever was decided about it). */
export const isOutdated = (health: ModHealth | undefined) =>
  !!health && (health.status === "fixable" || health.status === "fixed" || health.status === "originalFiles" || health.status === "needsUpdate");

/** "37 lines of the game's text missing, a model without footstep sounds". */
export function problemsText(health: ModHealth): string {
  const parts: string[] = [];
  const lines = health.outdatedText.reduce((n, t) => n + t.missing, 0);
  if (lines > 0) parts.push(`${plural(lines, "line")} of the game's text missing`);
  const former = formerHeroes(health.outdatedModels);
  if (former) parts.push(`made for a former model of ${former}`);
  const stiff = health.outdatedModels.filter((m) => m.animations).length;
  if (stiff > 0) parts.push(stiff === 1 ? "a skin that does not move" : `${stiff} skins that do not move`);
  const copies = health.outdatedSkeletons.filter((s) => s.copy).length;
  if (copies > 0) parts.push(copies === 1 ? "an old copy of a skeleton" : `old copies of ${copies} skeletons`);
  const clips = health.outdatedSkeletons.reduce((n, s) => n + s.clips, 0);
  if (clips > 0) parts.push(`${plural(clips, "animation")} for an older skeleton`);
  const silent = health.outdatedModels.filter((m) => m.footsteps).length;
  if (silent > 0) parts.push(silent === 1 ? "a model without footstep sounds" : `${silent} models without footstep sounds`);
  const camera = health.outdatedModels.filter((m) => m.camera).length;
  if (camera > 0) parts.push(camera === 1 ? "old camera and aim points" : `old camera and aim points in ${camera} models`);
  const layouts = health.outdatedLayouts.length;
  if (layouts > 0) parts.push(`${layouts === 1 ? "an old layout" : `${layouts} old layouts`} of the interface`);
  parts.push(...health.outdatedTables.map((t) => `an old ${listWords(t.path)}`));
  if (health.lostFiles.length > 0) parts.push(`${plural(health.lostFiles.length, "file")} it needs ${health.lostFiles.length === 1 ? "is" : "are"} missing`);
  return parts.join(", ");
}

/** What an update of the mod would do and DCMM cannot. */
export function cannot(health: ModHealth): string {
  const { outdatedModels: models, outdatedSkeletons: skeletons } = health;
  if (!isOld(health)) return "bring those back";
  if (skeletons.some((s) => s.stuck > 0)) return "carry its animations over";
  if (models.some((m) => m.misfit && m.former)) return "put it in the place of the present model";
  if (models.length === 0 && health.outdatedLayouts.length > 0) return "put the new parts into its layouts";
  return models.some((m) => m.misfit) ? "give it the game's animations" : "convert its camera points";
}

/** "downloaded 3 hours ago" (a mod added from a file was "added"). */
/** The files of a mod that are in use, by name: "Winter Frontier, Voice lines". */
export function filesInUse(mod: InstalledMod): string {
  const names = mod.files.filter((f) => fileInUse(mod, f.key)).map(fileTitle);
  return names.length > 0 ? names.join(", ") : "none of its files";
}

export function downloadedText(mod: InstalledMod): string {
  return `${mod.source.type === "local" ? "added" : "downloaded"} ${timeAgo(mod.updatedAt)}`;
}
