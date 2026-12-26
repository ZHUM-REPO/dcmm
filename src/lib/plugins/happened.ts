// What happened between two states of the window, as plugins are told.

import { activeProfile } from "../../store/selectors";
import type { DownloadItem, InstalledMod, LibraryState } from "../types";

interface ModNamed {
  id: string;
  name: string;
}

/** What changed about the mods. */
export interface ModsHappened {
  added: ModNamed[];
  removed: ModNamed[];
  updated: ModNamed[];
  switchedOn: ModNamed[];
  switchedOff: ModNamed[];
}

const named = (mod: InstalledMod): ModNamed => ({ id: mod.id, name: mod.name });

/** What happened to the mods, or null. Another profile is no switching: it is
 *  told by itself. */
export function modsHappened(now: LibraryState, before: LibraryState): ModsHappened | null {
  const old = new Map(before.mods.map((m) => [m.id, m]));
  const there = new Set(now.mods.map((m) => m.id));
  const [here, was] = [activeProfile(now), activeProfile(before)];
  const on = (entries: { modId: string; enabled: boolean }[]) => new Set(entries.filter((e) => e.enabled).map((e) => e.modId));
  const [nowOn, wasOn] = here.id === was.id ? [on(here.entries), on(was.entries)] : [new Set<string>(), new Set<string>()];
  const happened: ModsHappened = {
    added: now.mods.filter((m) => !old.has(m.id)).map(named),
    removed: before.mods.filter((m) => !there.has(m.id)).map(named),
    updated: now.mods.filter((m) => (old.get(m.id)?.updatedAt ?? m.updatedAt) !== m.updatedAt).map(named),
    switchedOn: now.mods.filter((m) => old.has(m.id) && nowOn.has(m.id) && !wasOn.has(m.id)).map(named),
    switchedOff: now.mods.filter((m) => old.has(m.id) && !nowOn.has(m.id) && wasOn.has(m.id)).map(named),
  };
  return Object.values(happened).some((list) => list.length > 0) ? happened : null;
}

/** The profile that is used now, when it is another one. */
export function profileHappened(now: LibraryState, before: LibraryState): { id: string; name: string } | null {
  const [here, was] = [activeProfile(now), activeProfile(before)];
  return here.id === was.id ? null : { id: here.id, name: here.name };
}

/** A download as plugins see it. */
export function shownDownload(d: DownloadItem) {
  return {
    id: d.id,
    name: d.name,
    file: d.fileName,
    state: d.status,
    percent: d.total > 0 ? Math.min(100, Math.round((d.received / d.total) * 100)) : null,
    size: d.total,
    update: d.isUpdate,
    mod: d.modId,
    error: d.error,
  };
}

/** The downloads that are new or in another state. How far one has come is no
 *  news: that is asked for. */
export function downloadsHappened(now: DownloadItem[], before: DownloadItem[]): ReturnType<typeof shownDownload>[] {
  const old = new Map(before.map((d) => [d.id, d.status]));
  return now.filter((d) => old.get(d.id) !== d.status).map(shownDownload);
}
