// Narrowing the Mods Store by things GameBanana's list cannot filter itself:
// categories and heroes to leave out, mods that have not been updated since
// the last big game update, and when a mod was added or updated. These are
// applied to the list in DCMM, while it reads GameBanana's pages one by one.

import type { GbSummary } from "./types";

export type DatePeriod = "any" | "day" | "week" | "month" | "quarter" | "year" | "custom";

export interface DateFilter {
  period: DatePeriod;
  /** For "custom": first and last day, as YYYY-MM-DD (either may be empty). */
  from: string;
  to: string;
}

export const ANY_DATE: DateFilter = { period: "any", from: "", to: "" };

export const DATE_PERIODS: { value: DatePeriod; label: string }[] = [
  { value: "any", label: "Any time" },
  { value: "day", label: "Last 24 hours" },
  { value: "week", label: "Last 7 days" },
  { value: "month", label: "Last 30 days" },
  { value: "quarter", label: "Last 90 days" },
  { value: "year", label: "Last 12 months" },
  { value: "custom", label: "Between two days" },
];

export interface Narrowing {
  /** Top-level categories to leave out, by name. */
  hideCategories: string[];
  /** Heroes to leave out, by name (Skins > hero). */
  hideHeroes: string[];
  /** Leave out mods not updated since the "outdated before" day. */
  hideOutdated: boolean;
  added: DateFilter;
  updated: DateFilter;
}

export const NO_NARROWING: Narrowing = { hideCategories: [], hideHeroes: [], hideOutdated: false, added: ANY_DATE, updated: ANY_DATE };

const DAY = 86_400;
const PERIOD_DAYS: Partial<Record<DatePeriod, number>> = { day: 1, week: 7, month: 30, quarter: 90, year: 365 };

/** Start of a YYYY-MM-DD day in local time, in seconds; null if it is not a date. */
export function dayStart(day: string): number | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day.trim());
  if (!match) return null;
  const time = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3])).getTime();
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
  return n.hideCategories.length + n.hideHeroes.length + (n.hideOutdated ? 1 : 0) + (dateActive(n.added) ? 1 : 0) + (dateActive(n.updated) ? 1 : 0);
}

/** When a mod was last changed, as GameBanana reports it. */
export const updatedAt = (mod: GbSummary): number => mod.dateUpdated || mod.dateModified || mod.dateAdded;

const within = (time: number, [from, to]: [number | null, number | null]) => (from === null || time >= from) && (to === null || time <= to);
const same = (a: string | null | undefined, b: string) => !!a && a.trim().toLowerCase() === b.trim().toLowerCase();

/** Whether a mod stays in the list. `outdatedBefore` and `now` are in seconds. */
export function keeps(mod: GbSummary, n: Narrowing, outdatedBefore: number | null, now: number): boolean {
  if (n.hideCategories.some((name) => same(mod.rootCategory, name))) return false;
  if (n.hideHeroes.some((name) => same(mod.hero, name) || same(mod.category, name))) return false;
  if (n.hideOutdated && outdatedBefore !== null && updatedAt(mod) < outdatedBefore) return false;
  if (dateActive(n.added) && !within(mod.dateAdded, dateRange(n.added, now))) return false;
  if (dateActive(n.updated) && !within(updatedAt(mod), dateRange(n.updated, now))) return false;
  return true;
}
