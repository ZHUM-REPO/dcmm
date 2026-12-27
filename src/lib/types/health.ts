// Whether mods fit the game and one another, and finding the one that does not.

import type { LibraryState, ModMark } from "./library";

export interface Conflict {
  winner: string;
  loser: string;
  files: number;
  examples: string[];
  /** The game's tables among them of which the loser changes something the
   *  winner does not: DCMM can put both together. */
  tables: string[];
  /** DCMM does put them together. */
  combined: boolean;
}

/** What a skin about to be switched on shares with one of its hero that is on. */
export interface SkinOverlap {
  /** The skin that is on. */
  modId: string;
  /** Files both change, each in its own way. */
  files: number;
  examples: string[];
  /** The 3D models among them, by name. */
  models: string[];
  /** Files only the new skin changes, and only the one that is on. */
  own: number;
  theirs: number;
  /** The one that is on stands higher in the load order now. */
  above: boolean;
}

/** What to do with a mod that was made for an older version of the game. */
export type FixChoice = "ask" | "fix" | "original";

/** works: nothing known to be out of date. fixable: out of date and DCMM can
 *  fix it. fixed: DCMM fixes it in the game. originalFiles: the user keeps it
 *  as it is. needsUpdate: out of date in a way DCMM cannot fix. unchecked: it
 *  could not be compared with the game (see note). */
export type HealthStatus = "works" | "fixable" | "fixed" | "originalFiles" | "needsUpdate" | "unchecked";

/** A hero model made before one of the game's updates. */
export interface OutdatedModel {
  path: string;
  /** The hero whose former model this is. The game has another one for it
   *  now, at another place, so this one does not show. Nothing more is said
   *  of it then. */
  former: string | null;
  /** It names no animations the game still has, so nothing moves it. */
  animations: boolean;
  /** Why DCMM cannot give it the game's present ones. */
  misfit: string | null;
  /** Plays no footstep sounds (DCMM can fix this). */
  footsteps: boolean;
  /** Camera and aim points missing, or from before the update of 16 October 2026. */
  camera: boolean;
  /** ...and DCMM can convert them. */
  cameraFixable: boolean;
  /** Its bones hang on others than those of the game do now. */
  bones: boolean;
}

/** A file a mod needs that neither it, nor the game, nor a mod that is on has. */
export interface LostFile {
  path: string;
  /** One of the mod's files that name it. */
  by: string;
  /** The id of a mod that has it, but is switched off (or this mod itself:
   *  then one of its files that is not in use has it). */
  heldBy: string | null;
}

/** A skeleton of the game that a mod is not up to date with. */
export interface OutdatedSkeleton {
  path: string;
  /** The mod brings a copy of the file with other bones than the game's. */
  copy: boolean;
  /** How many of the game's bones that copy lacks. */
  lacks: number;
  /** Animations of the mod's own that are not for the game's bones. */
  clips: number;
  /** How many of those cannot be carried over to them. */
  stuck: number;
}

/** A layout of the game's interface in a mod that lacks what came to the
 *  game's since the mod was made. */
export interface OutdatedLayout {
  path: string;
  /** `Name` of a panel, `~Name` of a template, `~Template#Name` of a panel in one. */
  lacks: string[];
  /** When the first of them came to the game (unix seconds), if known. */
  since: number | null;
}

/** A text file whose copy in the mod is older than the game's. */
export interface OutdatedText {
  path: string;
  /** Lines the game has and the mod's copy lacks. */
  missing: number;
  examples: string[];
}

/** A table of heroes, abilities or items whose copy in the mod is from an
 *  older version of the game. */
export interface OutdatedTable {
  path: string;
  /** The day of the version it was made from (2026-10-14), if that can be told. */
  from: string | null;
  /** How many heroes, abilities, ... it lacks, and a few of them. */
  missing: number;
  examples: string[];
  /** Values that were changed in the game since. */
  old: number;
  /** What the mod itself changes: how many values, and where. */
  own: number;
  ownRows: string[];
  /** How many of these point to files that are gone. */
  lost: number;
}

export interface ModHealth {
  modId: string;
  status: HealthStatus;
  choice: FixChoice;
  outdatedText: OutdatedText[];
  outdatedModels: OutdatedModel[];
  outdatedTables: OutdatedTable[];
  outdatedSkeletons: OutdatedSkeleton[];
  outdatedLayouts: OutdatedLayout[];
  lostFiles: LostFile[];
  note: string | null;
}

/** The crash reports Deadlock has written. */
export interface CrashDumps {
  count: number;
  newest: { name: string; modified: number; size: number } | null;
  /** A larger crash report does not go into a bundle. */
  maxBytes: number;
}

/** A troubleshooting bundle that was written. */
export interface SupportBundle {
  path: string;
  bytes: number;
  entries: { name: string; bytes: number }[];
  /** A crash report was asked for but is not in it, and why. */
  dumpNote: string | null;
  /** For a report: the text for a chat, and the page to report it on, filled in. */
  short: { text: string; link: string } | null;
}

/** An error, as a report tells it. */
export interface Fault {
  message: string;
  /** `io`, `internal`, `window`, ... */
  code: string;
  /** Seconds since 1970. */
  at: number;
  /** The page and the window somebody had open. */
  page: string;
  /** For a developer. */
  detail: string;
}

/** What a report is made of. */
export interface Problem {
  /** What somebody did and what happened, in their words. */
  wrote: string;
  error: Fault | null;
  /** What the window is like, a line each. */
  window: string[];
  /** What happened in it lately, the newest last. */
  steps: string[];
}

/** DCMM itself crashed, or something in it broke, and nobody has answered yet. */
export interface Ending {
  at: number;
  version: string;
  /** Null when nothing could be written down any more. */
  message: string | null;
  detail: string;
  /** DCMM goes on. */
  wentOn: boolean;
  /** Only the page in the window crashed, and was loaded again. */
  page: boolean;
}

/** One result of the connection check. */
export interface Finding {
  id: string;
  result: "ok" | "slow" | "timeout" | "names" | "connect" | "tls" | "login" | "blocked" | "limited" | "server" | "http" | "restricted";
  ms: number | null;
  about: string;
  status: number | null;
  detail: string | null;
}

/** One difference to the last time the game ran well. */
export type CrashChange =
  | { type: "modsAdded"; mods: ModMark[] }
  | { type: "modsUpdated"; mods: ModMark[] }
  | { type: "modOrder" }
  | { type: "autoexec" }
  | { type: "performance"; name: string }
  | { type: "launchOptions"; added: string[]; removed: string[] }
  | { type: "otherFiles"; names: string[] }
  | { type: "gameUpdated" };

export interface CrashReport {
  seconds: number;
  /** The file the game wrote about the crash. */
  dump: string | null;
  modded: boolean;
  /** There is an earlier session it could be compared with. */
  compared: boolean;
  changes: CrashChange[];
  /** Mods whose files the crash report names. */
  suspects: ModMark[];
}

/** "Find a broken mod" at work. */
export interface ModSearch {
  mods: ModMark[];
  /** The mods that are on in this round. */
  on: string[];
  answers: number;
  /** Launches it takes in all if one mod is to blame. */
  least: number;
  most: number;
  /** Set when the search is over; empty: the problem is not the mods'. */
  culprits: ModMark[] | null;
}

export interface SearchChanged {
  search: ModSearch | null;
  library: LibraryState;
  /** The answer did not count: mods had been switched by hand. */
  again: boolean;
}
