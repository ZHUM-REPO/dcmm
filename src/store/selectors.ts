// What the pages ask of the library.

import type { DownloadItem, InstalledMod, LibraryState, Profile } from "../lib/types";

export function activeProfile(library: LibraryState): Profile {
  return (
    library.profiles.profiles.find((p) => p.id === library.profiles.active) ??
    library.profiles.profiles[0]
  );
}

/** Mods in load order (highest priority first) with their enabled flag. */
export function orderedMods(library: LibraryState): { mod: InstalledMod; enabled: boolean }[] {
  const byId = new Map(library.mods.map((m) => [m.id, m]));
  const seen = new Set<string>();
  const out: { mod: InstalledMod; enabled: boolean }[] = [];
  for (const entry of activeProfile(library).entries) {
    const mod = byId.get(entry.modId);
    if (mod && !seen.has(mod.id)) {
      seen.add(mod.id);
      out.push({ mod, enabled: entry.enabled });
    }
  }
  for (const mod of library.mods) {
    if (!seen.has(mod.id)) out.push({ mod, enabled: false });
  }
  return out;
}

export function isSkin(mod: InstalledMod): boolean {
  return mod.kind === "skin" || /skin/i.test(mod.category ?? "");
}

export function activeDownloads(downloads: DownloadItem[]): number {
  return downloads.filter((d) => ["queued", "downloading", "waiting", "installing"].includes(d.status)).length;
}

export function updateCount(library: LibraryState): number {
  return library.mods.filter((m) => m.update).length;
}
