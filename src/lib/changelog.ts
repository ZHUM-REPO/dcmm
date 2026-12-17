// What each DCMM version added, changed and fixed, for the "What's new" window.
// The notes live in changelog.json (newest first); every release adds its own
// entry there, and the interface checks make sure the running version has one.

import { logger } from "./log";
import notes from "./changelog.json";

export interface Release {
  version: string;
  /** Release day, YYYY-MM-DD. */
  date: string;
  added: string[];
  changed: string[];
  fixed: string[];
}

/** Every version with notes, newest first. */
export const RELEASES: Release[] = [...(notes as Release[])].sort((a, b) => compareVersions(b.version, a.version));

/** The numbers of "1.2.3" (missing or odd parts count as 0). */
function parts(version: string): number[] {
  return version
    .trim()
    .replace(/^v/i, "")
    .split(/[.+-]/)
    .slice(0, 3)
    .map((p) => (/^\d+$/.test(p) ? Number(p) : 0));
}

/** Negative when a is older than b, positive when newer, 0 when equal. */
export function compareVersions(a: string, b: string): number {
  const x = parts(a);
  const y = parts(b);
  for (let i = 0; i < 3; i++) {
    const d = (x[i] ?? 0) - (y[i] ?? 0);
    if (d !== 0) return d;
  }
  return 0;
}

/** Versions newer than `from` up to and including `to`, newest first. */
export function releasesBetween(from: string, to: string): Release[] {
  return RELEASES.filter((r) => compareVersions(r.version, from) > 0 && compareVersions(r.version, to) <= 0);
}

/** Versions up to and including `to`, newest first. */
export function releasesUpTo(to: string): Release[] {
  return RELEASES.filter((r) => compareVersions(r.version, to) <= 0);
}

export interface WhatsNewPlan {
  /** The versions to show; empty when there is nothing to tell. */
  releases: Release[];
  /** The version the notes start after. */
  from: string | null;
}

/**
 * Whether this start should show what is new, and since which version.
 *
 * - `updatedFrom` is set when this start finished an update: the notes since
 *   that version are shown, whatever was seen before (another copy of DCMM
 *   that uses the same storage may already have shown them).
 * - Otherwise the last version whose notes were seen counts, which covers a
 *   newer version installed by hand.
 * - Neither known (a new user, or the first version with this window and no
 *   update just done): nothing is shown and the current version is recorded.
 */
export function planWhatsNew(input: {
  current: string;
  lastSeen: string | null;
  updatedFrom: string | null;
  firstRun: boolean;
}): WhatsNewPlan {
  const { current, lastSeen, updatedFrom, firstRun } = input;
  if (firstRun) return { releases: [], from: null };
  const from = updatedFrom ?? lastSeen;
  if (!from) return { releases: [], from: null };
  const releases = releasesBetween(from, current);
  logger.debug(
    `what's new: running ${current}, updated from ${updatedFrom ?? "-"}, last seen ${lastSeen ?? "-"}: ${releases.length} version(s) to show`,
  );
  return { releases, from };
}

/** The newer of two versions (either may be missing). */
export function newerOf(a: string | null, b: string): string {
  return a && compareVersions(a, b) > 0 ? a : b;
}
