// The times of the year for which DCMM can dress up: when each begins and
// ends, its colors, and what was decided, found and played in it. That is kept
// in this window's preferences.

import { create } from "zustand";
import { isTauri } from "./api";
import { logger } from "./log";
import { readPref, writePref } from "./prefs";
import { applyTheme, type Theme } from "./themes";

export type SeasonId = "halloween" | "christmas" | "newYear" | "lunarNewYear" | "easter";

export interface Season {
  id: SeasonId;
  /** This one among those of all years ("christmas-2026"): what is decided holds for it alone. */
  key: string;
  /** Its first and last day, and the one it is about. */
  from: Date;
  to: Date;
  day: Date;
}

/** What each is called, and what it brings, in one sentence. */
export const SEASONS: Record<SeasonId, { name: string; brings: string; thing: string; things: string }> = {
  halloween: { name: "Halloween", brings: "a dark city with lights that wander through it, pumpkins hidden on DCMM's pages, and a house full of ghosts", thing: "pumpkin", things: "pumpkins" },
  christmas: { name: "Christmas", brings: "snow, lights along the top, stars hidden on DCMM's pages, and an Advent calendar", thing: "star", things: "stars" },
  newYear: { name: "New Year", brings: "fireworks over the city, lucky clovers hidden on DCMM's pages, and a sky to light up yourself", thing: "clover", things: "clovers" },
  lunarNewYear: { name: "Lunar New Year", brings: "lanterns rising into the night, red envelopes hidden on DCMM's pages, and a game of pairs", thing: "red envelope", things: "red envelopes" },
  easter: { name: "Easter", brings: "a meadow with petals in the air, eggs hidden on DCMM's pages, and one to paint yourself", thing: "egg", things: "eggs" },
};

/** So many things are hidden in each, one on each of these many pages. */
const HIDDEN = 8;

const at = (year: number, month: number, day: number) => new Date(year, month - 1, day);
const plus = (date: Date, days: number) => new Date(date.getFullYear(), date.getMonth(), date.getDate() + days);

/** Easter Sunday (the anonymous Gregorian algorithm). */
function easterSunday(year: number): Date {
  const a = year % 19;
  const b = Math.floor(year / 100);
  const c = year % 100;
  const h = (19 * a + b - Math.floor(b / 4) - Math.floor((b - Math.floor((b + 8) / 25) + 1) / 3) + 15) % 30;
  const l = (32 + 2 * (b % 4) + 2 * Math.floor(c / 4) - h - (c % 4)) % 7;
  const m = Math.floor((a + 11 * h + 22 * l) / 451);
  const n = h + l - 7 * m + 114;
  return at(year, Math.floor(n / 31), (n % 31) + 1);
}

/** The first day of the lunar year. A list, because it goes by the new moon in
 *  Beijing, and the browser's calendar is a day off in some years (2027, 2030). */
const LUNAR: Record<number, [month: number, day: number]> = {
  2026: [2, 17], 2027: [2, 6], 2028: [1, 26], 2029: [2, 13], 2030: [2, 3], 2031: [1, 23], 2032: [2, 11], 2033: [1, 31],
  2034: [2, 19], 2035: [2, 8], 2036: [1, 28], 2037: [2, 15], 2038: [2, 4], 2039: [1, 24], 2040: [2, 12],
};

/** The twelve animals of the lunar years, with their signs; the year decides which. */
export const ANIMALS = [
  ["Rat", "鼠"], ["Ox", "牛"], ["Tiger", "虎"], ["Rabbit", "兔"], ["Dragon", "龍"], ["Snake", "蛇"],
  ["Horse", "馬"], ["Goat", "羊"], ["Monkey", "猴"], ["Rooster", "雞"], ["Dog", "狗"], ["Pig", "豬"],
] as const;
export const animalOf = (year: number) => ANIMALS[(year - 4) % 12];

/** The seasons that begin in a year, in their order. */
function seasonsOf(year: number): Season[] {
  const found: Season[] = [];
  const lunar = LUNAR[year];
  if (lunar) {
    const day = at(year, ...lunar);
    // A week before, and then until the Lantern Festival.
    found.push({ id: "lunarNewYear", key: `lunarNewYear-${year}`, day, from: plus(day, -7), to: plus(day, 14) });
  }
  const easter = easterSunday(year);
  found.push(
    { id: "easter", key: `easter-${year}`, day: easter, from: plus(easter, -14), to: plus(easter, 1) },
    { id: "halloween", key: `halloween-${year}`, day: at(year, 10, 31), from: at(year, 10, 10), to: at(year, 11, 1) },
    { id: "christmas", key: `christmas-${year}`, day: at(year, 12, 25), from: at(year, 12, 1), to: at(year, 12, 26) },
    { id: "newYear", key: `newYear-${year + 1}`, day: at(year + 1, 1, 1), from: at(year, 12, 27), to: at(year + 1, 1, 3) },
  );
  return found.sort((x, y) => x.from.getTime() - y.from.getTime());
}

const around = (now: Date) => [-1, 0, 1].flatMap((by) => seasonsOf(now.getFullYear() + by));

/** The season on this day, if there is one. */
const seasonOn = (now: Date): Season | null => around(now).find((s) => now >= s.from && now < plus(s.to, 1)) ?? null;

/** The next one that has not begun. */
export const seasonAfter = (now: Date): Season => around(now).find((s) => s.from > now) as Season;

/** The one of a kind that is on, or comes next: to look at it at any time. */
const seasonOfKind = (id: SeasonId, now: Date): Season => around(now).find((s) => s.id === id && now < plus(s.to, 1)) as Season;

/** Whole days until a day; 0 on it, less than 0 after it. */
export const daysTo = (day: Date, now: Date): number => Math.round((day.getTime() - at(now.getFullYear(), now.getMonth() + 1, now.getDate()).getTime()) / 86_400_000);

/** Now. The preview takes a day of its own from its address (`?date=2026-12-10`). */
export function today(): Date {
  const fake = isTauri ? null : new URLSearchParams(window.location.search).get("date");
  if (!fake) return new Date();
  const [year, month, day] = fake.split("-").map(Number);
  return new Date(year, month - 1, day, 20, 0);
}

const night = (id: string, bg: string, surface: string, text: string, accent: string, highlight: string): Theme => ({ id: `season-${id}`, name: id, mode: "dark", bg, surface, text, accent, highlight, radius: 9, font: "sans" });
const bright = (id: string, bg: string, surface: string, text: string, accent: string, highlight: string): Theme => ({ ...night(id, bg, surface, text, accent, highlight), mode: "light" });

/** Its colors, for those who like it dark and for those who like it light. */
const COLORS: Record<SeasonId, { dark: Theme; light: Theme }> = {
  halloween: { dark: night("halloween", "#130e17", "#1e1624", "#f7ebdc", "#ff8f33", "#b7f07a"), light: bright("halloween", "#f3eadf", "#fdf7ee", "#2c2030", "#c2570c", "#e6d3f2") },
  christmas: { dark: night("christmas", "#0e1a18", "#152622", "#f6f0e2", "#ff6f61", "#f4d88f"), light: bright("christmas", "#eef3ee", "#fbfdfa", "#1f2f29", "#b3362b", "#f4dfa6") },
  newYear: { dark: night("newYear", "#0a0f24", "#131a38", "#edf0ff", "#f4cf6d", "#cdbdff"), light: bright("newYear", "#edeff8", "#fbfcff", "#1c2340", "#7a5c0e", "#d9d0ff") },
  lunarNewYear: { dark: night("lunarNewYear", "#1b0b0c", "#2a1213", "#fff0da", "#f5ba45", "#ff8a70"), light: bright("lunarNewYear", "#f9ede1", "#fffaf2", "#3a1514", "#a8231c", "#f8d58a") },
  easter: { dark: night("easter", "#131b17", "#1c2721", "#f2f6ea", "#f6a9c5", "#ffe584"), light: bright("easter", "#f1f6e8", "#fefff9", "#27331f", "#a63d6b", "#ffeaa0") },
};

/** What is kept of one season. */
interface Kept {
  /** Whether DCMM dresses up for it; null: not decided. */
  wanted: boolean | null;
  /** Which of the hidden things were found. */
  found: number[];
  /** What its game keeps: a best result, doors that were opened. */
  game: Record<string, unknown>;
}

export type SeasonMode = "ask" | "always" | "never";

interface SeasonState {
  season: Season | null;
  /** It is not its time: somebody wants to see it. */
  trying: boolean;
  mode: SeasonMode;
  /** With its colors, or in those of the theme. */
  colors: boolean;
  kept: Kept;
  open: boolean;
  /** Something was found or won: the sky has something to show (counts up). */
  cheers: number;
}

const NOTHING: Kept = { wanted: null, found: [], game: {} };
/** So many are kept; the oldest go. */
const YEARS = 10;

interface Saved {
  mode?: SeasonMode;
  colors?: boolean;
  kept?: Record<string, Partial<Kept>>;
}

function readSaved(): Saved {
  try {
    const saved: unknown = JSON.parse(readPref("seasons") ?? "{}");
    return saved && typeof saved === "object" ? (saved as Saved) : {};
  } catch (error) {
    logger.warn("what was kept of the seasons cannot be read, it starts anew", error);
    return {};
  }
}

const keptOf = (saved: Saved, key: string | undefined): Kept => {
  const kept = key ? saved.kept?.[key] : undefined;
  return {
    wanted: typeof kept?.wanted === "boolean" ? kept.wanted : null,
    found: Array.isArray(kept?.found) ? kept.found.filter((n) => Number.isInteger(n) && n >= 0 && n < HIDDEN) : [],
    game: kept?.game && typeof kept.game === "object" ? kept.game : {},
  };
};

export const useSeason = create<SeasonState>(() => {
  const saved = readSaved();
  // The preview has a season only on a day that was asked for.
  const season = isTauri || new URLSearchParams(window.location.search).has("date") ? seasonOn(today()) : null;
  const mode = saved.mode === "always" || saved.mode === "never" ? saved.mode : "ask";
  return { season, trying: false, mode, colors: saved.colors !== false, kept: keptOf(saved, season?.key), open: false, cheers: 0 };
});

/** Is DCMM dressed up? */
export const isDressed = (s: SeasonState): boolean => s.season !== null && (s.trying || (s.mode !== "never" && (s.kept.wanted ?? s.mode === "always")));

/** Is there something to ask? */
export const isAsking = (s: SeasonState): boolean => s.season !== null && !s.trying && s.mode === "ask" && s.kept.wanted === null;

function save(): void {
  const { season, trying, mode, colors, kept } = useSeason.getState();
  const saved = readSaved();
  const all = { ...saved.kept };
  // What is only tried on leaves nothing behind.
  if (season && !trying) {
    delete all[season.key];
    all[season.key] = kept;
  }
  writePref("seasons", JSON.stringify({ mode, colors, kept: Object.fromEntries(Object.entries(all).slice(-YEARS)) } satisfies Saved));
}

/** The theme somebody chose, or the colors of the season over it. */
let own: Theme | null = null;
export function wear(theme: Theme): void {
  own = theme;
  const s = useSeason.getState();
  applyTheme(s.season && s.colors && isDressed(s) ? COLORS[s.season.id][theme.mode] : theme);
}

function change(to: Partial<SeasonState>): void {
  useSeason.setState(to);
  save();
  if (own) wear(own);
}

/** Dress up for this season, or not until it comes again. */
export function decide(wanted: boolean): void {
  const { season, kept, trying } = useSeason.getState();
  if (!season) return;
  logger.info(`season ${season.key}: ${wanted ? "dressed up" : "not this time"}`);
  if (trying && !wanted) endTrying();
  // Dressed up it is whole, also when a theme had taken the place of the colors last time.
  else change({ kept: { ...kept, wanted }, open: false, ...(wanted ? { colors: true } : {}) });
}

export function setSeasonMode(mode: SeasonMode): void {
  logger.info(`seasons: ${mode}`);
  if (useSeason.getState().trying) endTrying();
  // A new rule also counts for the one that is on.
  change({ mode, kept: { ...useSeason.getState().kept, wanted: null } });
}

export function setSeasonColors(colors: boolean): void {
  change({ colors });
}

/** A theme that is picked is to be seen: the season's colors make way for it. */
export function makeWayForTheme(): void {
  const now = useSeason.getState();
  if (now.colors && isDressed(now)) setSeasonColors(false);
}

/** Shows a season outside its time, until DCMM is closed or it is put away. */
export function trySeason(id: SeasonId): void {
  // The one that is on is no trial: what is found in it counts.
  if (seasonOn(today())?.id === id) {
    if (useSeason.getState().trying) endTrying();
    decide(true);
    return;
  }
  const season = seasonOfKind(id, today());
  logger.info(`season ${season.key}: tried on`);
  change({ season, trying: true, kept: { ...NOTHING, wanted: true } });
}

export function endTrying(): void {
  const season = isTauri || new URLSearchParams(window.location.search).has("date") ? seasonOn(today()) : null;
  change({ season, trying: false, kept: keptOf(readSaved(), season?.key), open: false });
}

export const openSeason = (open: boolean): void => useSeason.setState({ open });

/** One of the hidden things. True when it was the last of `all` that can be reached. */
export function find(which: number, all: number[]): boolean {
  const { kept, season, cheers } = useSeason.getState();
  if (!season || kept.found.includes(which)) return false;
  const found = [...kept.found, which];
  logger.info(`season ${season.key}: found ${found.length} of ${all.length}`);
  change({ kept: { ...kept, found }, cheers: cheers + 1 });
  return all.every((i) => found.includes(i));
}

/** What the game of the season keeps. */
export function keepGame(game: Record<string, unknown>): void {
  const { kept } = useSeason.getState();
  change({ kept: { ...kept, game: { ...kept.game, ...game } } });
}

export const cheer = (): void => useSeason.setState((s) => ({ cheers: s.cheers + 1 }));

// DCMM can stay open over midnight: the day is looked at now and then.
if (isTauri) {
  window.setInterval(() => {
    const { season, trying } = useSeason.getState();
    const now = seasonOn(today());
    if (trying || now?.key === season?.key) return;
    logger.info(`seasons: ${now ? `${now.key} begins` : `${season?.key} is over`}`);
    useSeason.setState({ season: now, kept: keptOf(readSaved(), now?.key), open: false });
    if (own) wear(own);
  }, 10 * 60_000);
}
