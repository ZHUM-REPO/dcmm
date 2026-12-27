// What the store remembers from one start to the next.

import { api } from "../lib/api";
import { calledToday } from "../lib/changelog";
import { logger } from "../lib/log";
import type { NsfwChoice } from "../lib/mature";
import { readPref } from "../lib/prefs";
import { NO_NARROWING } from "../lib/storeFilter";
import type { GbSort, GbSummary } from "../lib/types";
import { DEFAULT_STORE_FILTERS, type Facts, type Favorite, type StoreFilters } from "./state";

const STORE_SORTS: GbSort[] = ["default", "newest", "updated", "likes", "views", "downloads", "oldest", "name", "nameReverse", "comments", "latestComment"];

/** Section, sort order and category also survive a restart; the search text
 *  and the page number are for the running session only. */
/** Whether an order was remembered from the last run. Without one, the
 *  store starts with the default order from the settings. */
export let sortRemembered = false;

export function rememberedStoreFilters(): StoreFilters {
  const filters = { ...DEFAULT_STORE_FILTERS };
  const raw = readPref("store-filters");
  if (!raw) return filters;
  try {
    const saved = JSON.parse(raw) as Partial<StoreFilters>;
    if (saved.model === "Mod" || saved.model === "Sound" || saved.model === "Wip") filters.model = saved.model;
    // The Maps tab is the Mods section narrowed to one category, found by name when the store opens.
    if (saved.maps === true && filters.model === "Mod") filters.maps = true;
    if (saved.sort && STORE_SORTS.includes(saved.sort)) {
      filters.sort = saved.sort;
      sortRemembered = true;
    }
    if (typeof saved.rootId === "number" && saved.rootId > 0) filters.rootId = saved.rootId;
    if (filters.rootId !== null && typeof saved.subId === "number" && saved.subId > 0) filters.subId = saved.subId;
    if (filters.maps) Object.assign(filters, { rootId: null, subId: null });
    // The ticked categories and heroes are a lasting choice; "NSFW only" and
    // the date filters are for the session.
    const names = (value: unknown) => (Array.isArray(value) ? value.filter((v): v is string => typeof v === "string").slice(0, 100) : []);
    // Until 0.17.0 the ticks could only leave out, under other names.
    const old = (saved.narrow ?? {}) as { hideCategories?: unknown; hideHeroes?: unknown };
    filters.narrow = {
      ...NO_NARROWING,
      categories: names(saved.narrow?.categories ?? old.hideCategories),
      heroes: names(saved.narrow?.heroes ?? old.hideHeroes),
      mode: saved.narrow?.mode === "include" ? "include" : "exclude",
      hideOutdated: saved.narrow?.hideOutdated === true,
    };
  } catch (error) {
    logger.debug("the remembered store filters could not be read", error);
  }
  return filters;
}

/** Reads the saved NSFW choices, dropping anything that is not one. */
export function parseNsfwChoices(raw: unknown): Record<string, NsfwChoice> {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
  const out: Record<string, NsfwChoice> = {};
  for (const [key, value] of Object.entries(raw as Record<string, unknown>).slice(0, 2000)) {
    if (/^[A-Za-z]+:\d+$/.test(key) && (value === "show" || value === "hide")) out[key] = value;
  }
  return out;
}

export function saveNsfwChoices(choices: Record<string, NsfwChoice>): void {
  api.storeSet("nsfw-choices", choices).catch((error: unknown) => logger.error("the NSFW choices could not be saved", error));
}

/** More than this many favorites are refused (the saved list has a size limit). */
export const MAX_FAVORITES = 1000;

export const sameItem = (a: { model: string; id: number }, b: { model: string; id: number }) => a.model === b.model && a.id === b.id;

/** Reads the saved favorites, dropping anything that is not one. */
export function parseFavorites(stored: unknown): Favorite[] {
  if (!Array.isArray(stored)) return [];
  const out: Favorite[] = [];
  for (const raw of stored) {
    const f = raw as Partial<Favorite> | null;
    if (!f || typeof f.id !== "number" || typeof f.model !== "string" || typeof f.name !== "string") continue;
    if (out.some((o) => sameItem(o, f as Favorite))) continue;
    out.push({
      id: f.id,
      model: f.model,
      name: f.name,
      profileUrl: typeof f.profileUrl === "string" ? f.profileUrl : "",
      thumbnail: typeof f.thumbnail === "string" ? f.thumbnail : null,
      images: Array.isArray(f.images) ? f.images.filter((i): i is string => typeof i === "string").slice(0, 1) : [],
      audioUrl: typeof f.audioUrl === "string" ? f.audioUrl : null,
      author: typeof f.author === "string" ? f.author : null,
      authorAvatar: null,
      likes: Number(f.likes) || 0,
      views: Number(f.views) || 0,
      dateAdded: Number(f.dateAdded) || 0,
      dateModified: Number(f.dateModified) || 0,
      dateUpdated: Number(f.dateUpdated) || 0,
      nsfw: !!f.nsfw,
      nsfwLikely: !!f.nsfwLikely,
      hasFiles: f.hasFiles !== false,
      rootCategory: typeof f.rootCategory === "string" ? f.rootCategory : null,
      category: typeof f.category === "string" ? f.category : null,
      hero: typeof f.hero === "string" ? f.hero : null,
      comments: Number(f.comments) || 0,
      devState: typeof f.devState === "string" ? f.devState : null,
      progress: typeof f.progress === "number" ? f.progress : null,
      savedAt: Number(f.savedAt) || 0,
    });
  }
  return out;
}

/** What is kept of a mod when it is saved: one picture is enough for a card. */
export function asFavorite(mod: GbSummary, savedAt: number): Favorite {
  return {
    id: mod.id,
    model: mod.model,
    name: mod.name,
    profileUrl: mod.profileUrl,
    thumbnail: mod.thumbnail,
    images: mod.images.slice(0, 1),
    audioUrl: mod.audioUrl,
    author: mod.author,
    authorAvatar: null,
    likes: mod.likes,
    views: mod.views,
    dateAdded: mod.dateAdded,
    dateModified: mod.dateModified,
    dateUpdated: mod.dateUpdated,
    nsfw: mod.nsfw,
    nsfwLikely: mod.nsfwLikely,
    hasFiles: mod.hasFiles,
    rootCategory: mod.rootCategory,
    category: mod.category,
    hero: mod.hero,
    comments: mod.comments ?? 0,
    devState: mod.devState ?? null,
    progress: mod.progress ?? null,
    savedAt,
  };
}

/** The newest version whose notes were shown ("What's new"). */
export const WHATS_NEW_SEEN = "notes-seen";

/** The same as it was kept before 1.0.0.30, when versions were counted in
 *  another way, if there is nothing newer. */
export function notesSeen(): string | null {
  const before = readPref("whats-new-seen");
  return readPref(WHATS_NEW_SEEN) ?? (before === null ? null : calledToday(before));
}

export function parseFacts(value: unknown): Record<string, Facts> {
  const out: Record<string, Facts> = {};
  if (!value || typeof value !== "object" || Array.isArray(value)) return out;
  for (const [key, entry] of Object.entries(value as Record<string, unknown>)) {
    const e = entry as Facts | null;
    // Before 1.0.0.4 there was no scan in them.
    if (/^(Mod|Sound|Wip):\d+$/.test(key) && e && typeof e.n === "number" && typeof e.at === "number" && e.scan !== undefined && isFresh(e)) out[key] = { n: e.n, scan: e.scan, at: e.at };
  }
  return out;
}

/** Facts are remembered for a day, and for at most this many mods. What was not
 *  scanned yet may be in a few minutes. */
export const isFresh = ({ scan, at }: Facts): boolean => at >= Math.floor(Date.now() / 1000) - (scan === null || scan.state === "clean" ? 24 * 3600 : 300);

export const MOST_FACTS = 4000;
