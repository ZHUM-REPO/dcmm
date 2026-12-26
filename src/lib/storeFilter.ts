// Narrowing the Mods Store by things GameBanana's list cannot filter itself:
// several categories and heroes (left out, or the only ones shown), mature
// mods only, mods that have not been updated since the last big game update,
// and when a mod was added or updated. These are applied to the list in DCMM,
// while it reads GameBanana's pages one by one.

import { isMature } from "./mature";
import type { GbCategory, GbSummary } from "./types";

export type DatePeriod = "any" | "day" | "week" | "month" | "quarter" | "year" | "custom";

export interface DateFilter {
  period: DatePeriod;
  /** For "custom": first and last day, as YYYY-MM-DD (either may be empty). */
  from: string;
  to: string;
}

const ANY_DATE: DateFilter = { period: "any", from: "", to: "" };

export const DATE_PERIODS: { value: DatePeriod; label: string }[] = [
  { value: "any", label: "Any time" },
  { value: "day", label: "Last 24 hours" },
  { value: "week", label: "Last 7 days" },
  { value: "month", label: "Last 30 days" },
  { value: "quarter", label: "Last 90 days" },
  { value: "year", label: "Last 12 months" },
  { value: "custom", label: "Between two days" },
];

/** What the ticked categories and heroes do: leave them out, or show only them. */
type PickMode = "exclude" | "include";

export interface Narrowing {
  /** Top-level categories, by name: left out, or the only ones shown (`mode`). */
  categories: string[];
  /** Heroes, by name (Skins > hero): left out, or the only ones shown (`mode`). */
  heroes: string[];
  mode: PickMode;
  /** Only what GameBanana marks as mature (NSFW). */
  nsfwOnly: boolean;
  /** Leave out mods not updated since the "outdated before" day. */
  hideOutdated: boolean;
  added: DateFilter;
  updated: DateFilter;
}

export const NO_NARROWING: Narrowing = { categories: [], heroes: [], mode: "exclude", nsfwOnly: false, hideOutdated: false, added: ANY_DATE, updated: ANY_DATE };

const DAY = 86_400;
const PERIOD_DAYS: Partial<Record<DatePeriod, number>> = { day: 1, week: 7, month: 30, quarter: 90, year: 365 };

/** Start of a YYYY-MM-DD day (or of one `later`) in local time, in seconds; null if it is not a date. */
export function dayStart(day: string, later = 0): number | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day.trim());
  if (!match) return null;
  const time = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]) + later).getTime();
  return Number.isNaN(time) ? null : Math.floor(time / 1000);
}

/** The filter as [from, to] in seconds; null means open on that side. */
export function dateRange(filter: DateFilter, now: number): [number | null, number | null] {
  if (filter.period === "custom") {
    const from = dayStart(filter.from);
    const to = dayStart(filter.to);
    // The last day counts in full.
    return [from, to === null ? null : to + DAY - 1];
  }
  const days = PERIOD_DAYS[filter.period];
  return days ? [now - days * DAY, null] : [null, null];
}

export function dateActive(filter: DateFilter): boolean {
  return filter.period !== "any" && (filter.period !== "custom" || dayStart(filter.from) !== null || dayStart(filter.to) !== null);
}

/** How many of the narrowing filters are in use (for the button's count). */
export function narrowingCount(n: Narrowing): number {
  return n.categories.length + n.heroes.length + (n.nsfwOnly ? 1 : 0) + (n.hideOutdated ? 1 : 0) + (dateActive(n.added) ? 1 : 0) + (dateActive(n.updated) ? 1 : 0);
}

const sameName = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase();

/** The narrowing as it applies to one section of the store. Ticks are kept
 *  across the Mods, Sounds and Works in progress tabs, but a category that a
 *  section does not have cannot be shown "only" there: it would empty the
 *  list. So only the ticks that exist in this section count. In the Maps tab
 *  (one category already) none do. `sectionCategories` is null while the
 *  section's categories are still loading: then the ticks count as they are. */
export function effectiveNarrowing(n: Narrowing, sectionCategories: string[] | null, sectionHeroes: string[], maps: boolean): Narrowing {
  if (maps) return { ...n, categories: [], heroes: [] };
  if (sectionCategories === null) return n;
  return {
    ...n,
    categories: n.categories.filter((name) => sectionCategories.some((c) => sameName(c, name))),
    heroes: n.heroes.filter((name) => sectionHeroes.some((h) => sameName(h, name))),
  };
}

/** For "show only": the one GameBanana category that holds everything ticked,
 *  so that GameBanana's list does most of the filtering. `exact` means the
 *  category holds nothing else, so DCMM has nothing left to filter for the
 *  ticks. Null when the ticks span several top-level categories. */
export function includedCategory(n: Narrowing, categories: GbCategory[]): { id: number; exact: boolean } | null {
  if (n.mode !== "include" || n.categories.length + n.heroes.length === 0) return null;
  const skins = categories.find((c) => sameName(c.name, "skins")) ?? null;
  const byName = (name: string) => categories.find((c) => sameName(c.name, name)) ?? null;
  if (n.categories.length === 0) {
    if (!skins) return null;
    if (n.heroes.length === 1) {
      const hero = skins.children.find((c) => sameName(c.name, n.heroes[0]));
      return hero ? { id: hero.id, exact: true } : null;
    }
    return { id: skins.id, exact: false };
  }
  if (n.categories.length === 1) {
    const only = byName(n.categories[0]);
    if (!only) return null;
    // Heroes are skins: with Skins ticked they add nothing.
    if (n.heroes.length === 0 || (skins && only.id === skins.id)) return { id: only.id, exact: true };
  }
  return null;
}

/** When a mod was last changed, as GameBanana reports it. */
export const updatedAt = (mod: GbSummary): number => mod.dateUpdated || mod.dateModified || mod.dateAdded;

const within = (time: number, [from, to]: [number | null, number | null]) => (from === null || time >= from) && (to === null || time <= to);
const same = (a: string | null | undefined, b: string) => !!a && a.trim().toLowerCase() === b.trim().toLowerCase();

/** Whether a mod stays in the list. `outdatedBefore` and `now` are in seconds;
 *  `likelyOn`: mods that are NSFW by their name count as NSFW. */
export function keeps(mod: GbSummary, n: Narrowing, outdatedBefore: number | null, now: number, likelyOn: boolean): boolean {
  if (n.categories.length + n.heroes.length > 0) {
    const ticked = n.categories.some((name) => same(mod.rootCategory, name)) || n.heroes.some((name) => same(mod.hero, name) || same(mod.category, name));
    if (n.mode === "include" ? !ticked : ticked) return false;
  }
  if (n.nsfwOnly && !isMature(mod, likelyOn)) return false;
  if (n.hideOutdated && outdatedBefore !== null && updatedAt(mod) < outdatedBefore) return false;
  if (dateActive(n.added) && !within(mod.dateAdded, dateRange(n.added, now))) return false;
  if (dateActive(n.updated) && !within(updatedAt(mod), dateRange(n.updated, now))) return false;
  return true;
}
