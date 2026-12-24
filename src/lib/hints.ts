// "Did you know": now and then one thing that is easy to miss, shown where it
// is. What has been used is not pointed at any more. What was shown and used is
// a preference of this window.
import { create } from "zustand";
import type { AppStore } from "../store/state";
import { logger } from "./log";
import { readPref, writePref } from "./prefs";

const HOUR = 3_600_000;
/** In milliseconds. The preview makes them shorter (`?hints`). */
export const hintTiming = {
  /** None in the first hours with DCMM. */
  quiet: 3 * HOUR,
  /** Between two of them. */
  pause: 12 * HOUR,
  /** Nobody has clicked or typed for this long. */
  still: 5000,
  /** How often it is looked whether one may come. */
  look: 2500,
};
/** Closed this often without an answer, one does not come again. */
const IGNORED = 2;

export interface Hint {
  id: string;
  title: string;
  text: string;
  /** Finds the control it is about. */
  at: string;
  /** What "Show me" does; a click on the control without one. */
  show?: (control: HTMLElement) => void;
  /** What counts as having used it; a click on the control without one. */
  used?: "contextmenu" | "input";
  /** Whether it is worth telling now. */
  when: (s: AppStore, progress: Progress) => boolean;
}

export interface Progress {
  on: boolean;
  /** The first start with hints. */
  since: number;
  /** When the last one was shown. */
  last: number;
  /** Used, or answered with "Got it". */
  done: string[];
  ignored: Record<string, number>;
  /** How often a page was opened. */
  visits: Record<string, number>;
}

const enabled = (s: AppStore) => s.library.profiles.profiles.find((p) => p.id === s.library.profiles.active)?.entries.filter((e) => e.enabled).length ?? 0;
const nav = (label: string) => `.nav-item[aria-label="${label}"]`;

/** The ones on a page come before those in the sidebar, which could show
 *  anywhere. */
export const HINTS: Hint[] = [
  {
    id: "load-order",
    title: "You decide which mod wins",
    text: "Some of your mods change the same files. In the list view you can drag them: the higher one wins.",
    at: '.view-toggle [aria-label="List view"]:not(.active)',
    when: (s) => s.library.conflicts.length > 0,
  },
  {
    id: "mod-menu",
    title: "Right-click a mod",
    text: "Its menu has everything you can do with it, such as looking at it in 3D, opening its folder or saving it as one VPK.",
    at: ".mod-card, .mod-row",
    used: "contextmenu",
    show: (control) => {
      const box = control.getBoundingClientRect();
      control.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: box.left + Math.min(60, box.width / 2), clientY: box.top + Math.min(40, box.height / 2) }));
    },
    when: (s) => s.library.mods.length >= 2,
  },
  {
    id: "find-broken",
    title: "DCMM can find the mod that breaks something",
    text: "It switches your mods off in rounds and asks you each time whether the problem is still there.",
    at: '[data-hint="find-broken"]',
    when: (s) => enabled(s) >= 5,
  },
  {
    id: "several",
    title: "Change several mods at once",
    text: "Tick mods to switch, update, copy or remove them together. With Shift you tick all of them in between.",
    at: '[data-hint="several"]',
    when: (s) => s.library.mods.length >= 8,
  },
  {
    id: "hero-own",
    title: "Make a hero your own",
    text: "Change the colors of a hero's look and abilities, or put in your own pictures and sounds. Each becomes a mod you can switch off.",
    at: '[data-hint="hero-own"]',
    when: () => true,
  },
  {
    id: "settings-search",
    title: "Search the settings",
    text: "Type a word, such as \"proxy\" or \"backup\", and only what has to do with it stays.",
    at: '[aria-label="Search settings"]',
    used: "input",
    show: (control) => control.focus(),
    when: (_, progress) => (progress.visits.settings ?? 0) >= 3,
  },
  {
    id: "profiles",
    title: "Keep several sets of mods",
    text: "A profile remembers which mods are on and in which order, for example one with everything and one for serious matches.",
    at: ".profile-button",
    when: (s) => s.library.mods.length >= 6 && s.library.profiles.profiles.length === 1,
  },
  {
    id: "performance",
    title: "Looking for more frames?",
    text: "On this page you can use the performance settings that other players share, look at each before, and take them out again.",
    at: nav("Performance"),
    when: () => true,
  },
  {
    id: "stats",
    title: "Your matches, and your Deadlock Wrapped",
    text: "Connect your Steam profile, and this page shows your heroes, items and matches, and a look back at your year.",
    at: nav("Stats"),
    when: (s) => s.player === null,
  },
  {
    id: "server-picker",
    title: "Too many matches far away?",
    text: "Choose where Deadlock may look for servers. One click closes a whole region, and your ping to each place is shown.",
    at: nav("Server Picker"),
    when: () => true,
  },
  {
    id: "servers",
    title: "Play on custom servers",
    text: "Keep a list of servers here, see who is on them, and join with the right map mod switched on.",
    at: nav("Server Browser"),
    when: () => true,
  },
  {
    id: "making",
    title: "Do you make mods?",
    text: "DCMM can follow your editor's VPK or a folder, and puts each new version into the game.",
    at: nav("Making Mods"),
    when: () => true,
  },
];

const PREF = "hints";

function readProgress(now = Date.now()): Progress {
  const start: Progress = { on: true, since: now, last: 0, done: [], ignored: {}, visits: {} };
  try {
    const kept = JSON.parse(readPref(PREF) ?? "null") as Partial<Progress> | null;
    if (kept && typeof kept.since === "number") return { ...start, ...kept };
  } catch (e) {
    logger.debug("hints: what was shown so far could not be read", e);
  }
  writePref(PREF, JSON.stringify(start));
  return start;
}

/** What was shown and used; kept for this window. */
export const useHintProgress = create<Progress>(() => readProgress());

export function changeProgress(change: Partial<Progress> | ((now: Progress) => Partial<Progress>)): void {
  useHintProgress.setState(change);
  writePref(PREF, JSON.stringify(useHintProgress.getState()));
}

export const hintDone = (id: string) => changeProgress((p) => (p.done.includes(id) ? {} : { done: [...p.done, id] }));

/** The hints that may come now, the most important first. */
export function hintsFor(s: AppStore, progress: Progress, now = Date.now()): Hint[] {
  if (!progress.on || now - progress.since < hintTiming.quiet || now - progress.last < hintTiming.pause) return [];
  return HINTS.filter((h) => !progress.done.includes(h.id) && (progress.ignored[h.id] ?? 0) < IGNORED && h.when(s, progress));
}
