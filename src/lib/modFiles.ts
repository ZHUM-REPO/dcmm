// A GameBanana page is one library entry; the files it holds from the page
// are its `files` (variants of each other when they change the same things).
// These helpers answer the questions the interface asks about them.

import { isUnchanged } from "./recolor";
import type { InstalledMod, ModFile } from "./types";

/** The library's entry of a GameBanana page, if it has one. */
export function entryOfPage(mods: InstalledMod[], model: string, itemId: number): InstalledMod | undefined {
  return mods.find(
    (m) => m.source.type === "gameBanana" && m.source.itemId === itemId && m.source.model.toLowerCase() === model.toLowerCase(),
  );
}

/** The mod that holds the GameBanana file `fileId`, with that file. */
export function holderOf(mods: InstalledMod[], fileId: number): { mod: InstalledMod; file: ModFile } | undefined {
  if (!fileId) return undefined;
  for (const mod of mods) {
    const file = mod.files.find((f) => f.fileId === fileId);
    if (file) return { mod, file };
  }
  return undefined;
}

/** The mod and the file of it whose pending update is the upload `fileId`. */
export function updatedBy(mods: InstalledMod[], fileId: number): { mod: InstalledMod; file: ModFile } | undefined {
  for (const mod of mods) {
    const file = mod.files.find((f) => f.update?.fileId === fileId);
    if (file) return { mod, file };
  }
  return undefined;
}

/** Positions of the VPKs that came with the file `key`. */
export function unitsOfFile(mod: InstalledMod, key: string): number[] {
  return mod.units.flatMap((u, i) => (u.part === key ? [i] : []));
}

/** A file is in use when one of its VPKs is switched on. */
export function fileInUse(mod: InstalledMod, key: string): boolean {
  return mod.units.some((u) => u.part === key && u.enabled);
}

/** What to call one of a mod's files: the author's name for it, otherwise
 *  its file name without the extension and the code GameBanana appends. */
export function fileTitle(file: ModFile): string {
  const label = file.label?.trim();
  if (label) return label;
  const stem = file.fileName.replace(/\.[^.]+$/, "").replace(/_[0-9a-z]{5}$/i, "");
  return stem.replace(/_+/g, " ").trim() || file.fileName || "File";
}

/** The file a VPK came with, when the mod holds more than one file. */
export function fileOfUnit(mod: InstalledMod, index: number): ModFile | undefined {
  if (mod.files.length < 2) return undefined;
  const key = mod.units[index]?.part;
  return mod.files.find((f) => f.key === key);
}

/** Files with a newer upload on GameBanana. */
export function pendingFiles(mod: InstalledMod): ModFile[] {
  return mod.files.filter((f) => f.update);
}

/** Where a mod that is not from GameBanana came from, for its card. */
export function originMark(mod: InstalledMod): { label: string; title?: string } | null {
  if (mod.source.type === "site") return { label: mod.source.siteName, title: `From "${mod.source.siteName}", a mod source you added` };
  return mod.source.type === "local" ? { label: madeHere(mod) ?? "Local" } : null;
}

/** What a mod that was made in DCMM consists of; null for any other. */
export function madeHere(mod: InstalledMod): "Colors" | "Parts" | "Pictures" | "Sounds" | "Effects" | null {
  return mod.recolored ? (mod.recolored.hidden?.length && isUnchanged(mod.recolored.recolor) ? "Parts" : "Colors") : mod.pictures ? "Pictures" : mod.sounds ? "Sounds" : mod.effects ? "Effects" : null;
}
