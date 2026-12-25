// Deadlock on this PC: its folder, its settings files and its start.

import type { LibraryState } from "./library";

export interface SearchPath {
  key: string;
  value: string;
}

export interface GameInfoStatus {
  patched: boolean;
  managed: boolean;
  manual: boolean;
  searchPaths: SearchPath[];
}

export interface GameStatus {
  found: boolean;
  path: string | null;
  manual: boolean;
  /** The Steam folder DCMM uses (chosen by hand, found through, or the first found). */
  steamPath: string | null;
  /** The Steam folder was chosen by hand. */
  steamManual: boolean;
  addonsPath: string | null;
  gameinfo: GameInfoStatus | null;
  problem: string | null;
}

/** One thing a check of gameinfo.gi found. */
export interface GameInfoFinding {
  level: "ok" | "info" | "warning" | "problem";
  message: string;
}

/** A copy of gameinfo.gi DCMM kept. */
export interface GameInfoBackup {
  name: string;
  /** Seconds since 1970. */
  created: number;
  size: number;
  /** Whether that copy loads the addons folder; null if it cannot be read. */
  patched: boolean | null;
}

export interface GameInfoReport {
  path: string;
  findings: GameInfoFinding[];
  backups: GameInfoBackup[];
}

export interface GameInfoRestored {
  game: GameStatus;
  report: GameInfoReport;
}

export type DeployMethod = "auto" | "copy";

/** "game": as the game's own settings say. */
export type LaunchRenderer = "game" | "dx11" | "vulkan";

export type LaunchWindow = "game" | "fullscreen" | "borderless" | "window";

export interface OwnLaunchOption {
  /** May be empty. */
  name: string;
  args: string;
  on: boolean;
}

export interface LaunchOptions {
  skipIntro: boolean;
  console: boolean;
  consoleLog: boolean;
  highPriority: boolean;
  noController: boolean;
  noVsync: boolean;
  autoexec: boolean;
  renderer: LaunchRenderer;
  window: LaunchWindow;
  own: OwnLaunchOption[];
  /** "Launch without mods" uses the options, too. */
  withoutMods: boolean;
}

export interface Launched {
  game: GameStatus;
  library: LibraryState;
}

/** One step of starting the game, as the shell reports it. */
export interface LaunchProgress {
  step: "check" | "gameinfo" | "apply" | "steam";
  state: "active" | "done" | "failed";
  detail: string | null;
}

/** What the game's reticle settings can change. Sizes are in pixels of a game
 *  that is 1080 high, opacities from 0 to 1. */
export interface Crosshair {
  gap: number;
  width: number;
  height: number;
  pipOpacity: number;
  pipOutline: number;
  pipOutlineGap: number;
  pipOutlineOpacity: number;
  /** The lines stand still, whatever the aim does. */
  pipGapStatic: boolean;
  /** Without the gap a hero's weapon adds; only when they stand still. */
  pipGapCollapse: boolean;
  dotSize: number;
  dotOpacity: number;
  dotOutline: number;
  dotOutlineGap: number;
  dotOutlineOpacity: number;
  red: number;
  green: number;
  blue: number;
  outlineRed: number;
  outlineGreen: number;
  outlineBlue: number;
  /** Heroes that have a reticle of their own shape keep it. */
  themed: boolean;
}

/** How the crosshair in the game's settings stands. */
export interface CrosshairView {
  /** The game has written its settings, so a crosshair can go in. */
  file: boolean;
  /** DCMM's crosshair that is to be in the game. */
  wanted: Crosshair | null;
  /** Something still has to be written. */
  waiting: boolean;
  /** It was changed in the game since. */
  changed: boolean;
  /** The one in the game's settings now. */
  game: Crosshair | null;
  /** Heroes with a crosshair of their own there, which goes before it. */
  heroes: string[];
  /** One that an older DCMM put into autoexec.cfg. */
  old: Crosshair | null;
  /** Why the game's settings could not be read. */
  problem: string | null;
}

export interface AutoexecBlock {
  id: string;
  lines: string[];
}

/** What the installed game knows of the console names it was asked about. */
export interface ConsoleKnown {
  /** false: the game's program files could not be read, nothing is known. */
  checked: boolean;
  /** The game's version, as its steam.inf writes it. */
  build: string | null;
  buildDate: string | null;
  /** The names the game's files do not contain. */
  missing: string[];
  /** Those the game does not take from gameinfo.gi: it keeps its own value. */
  refused: string[];
  /** Those the game saves with the player's own settings: that value counts. */
  saved: string[];
}

export interface Autoexec {
  path: string;
  exists: boolean;
  userContent: string;
  blocks: AutoexecBlock[];
}

/** The maps that can be played on this PC: Deadlock's own and the mods'. */
export interface PlayableMaps {
  stock: string[];
  mods: { map: string; modId: string }[];
}

/** What Steam is doing with the game's files. */
export interface GameUpdate {
  state: "none" | "waiting" | "running" | "paused";
  percent: number | null;
  /** Another version is installed than the player last knew of. */
  updated: boolean;
}

export interface Patch {
  title: string;
  date: string;
  link: string;
  excerpt: string;
}

/** What Steam is doing between "start Deadlock" and the game's window (its own log says so). */
export type SteamStep = "checking" | "updating" | "shaders" | "installing" | "syncing" | "asking" | "starting" | "failed";
