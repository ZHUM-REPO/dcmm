// Performance configs.

export interface PerfSetting {
  name: string;
  value: string;
  /** What stands in its block besides the value, such as `min`. */
  more?: [string, string][];
}

export interface PerfEngineSetting {
  path: string[];
  value: string;
}

export interface PerfConfig {
  id: string;
  name: string;
  author: string | null;
  page: string | null;
  addedAt: number;
  settings: PerfSetting[];
  engine: PerfEngineSetting[];
  engineOn: boolean;
  /** Settings for the game's video.txt; elsewhere they are called "video/<name>". */
  video: PerfSetting[];
  videoOn: boolean;
  /** Names of the settings that are left out. */
  off: string[];
  /** What the settings with another value came with, by name. */
  came: Record<string, string>;
}

export interface PerfRow {
  name: string;
  value: string;
  /** What the game's own file says; null: it does not mention it. */
  game: string | null;
  on: boolean;
}

export interface PerfRows {
  settings: PerfRow[];
  engine: PerfRow[];
  /** By their bare names, next to what the game's video.txt says. */
  video: PerfRow[];
}

export interface PerfReview {
  found: {
    settings: PerfSetting[];
    engine: PerfEngineSetting[];
    video: PerfSetting[];
    leftOut: string[];
    wholeFile: boolean;
    /** Names of settings that are the game's own of before an update, not the author's. */
    former: string[];
    /** The day of the game's file it was made from, when that is an older one: "2026-10-13". */
    madeFrom: string | null;
  };
  rows: PerfRows;
}

export interface PerfView {
  configs: PerfConfig[];
  active: string | null;
  /** Whether the chosen config is in gameinfo.gi as it should be. */
  inGame: "none" | "yes" | "no";
  written: number;
  skipped: string[];
  problem: string | null;
  video: PerfVideo;
  /** What was changed in gameinfo.gi outside DCMM since it last looked. */
  outside: { settings: PerfSetting[]; engine: PerfEngineSetting[] } | null;
}

/** One of the configs in a file or an archive. */
export interface PerfChoice extends PerfReview {
  /** Its path in the archive, or the file's name. */
  file: string;
  /** The video.txt whose settings came along. */
  videoFile: string | null;
  /** An earlier choice with the same settings. */
  sameAs: string | null;
}

/** How the video settings of the config in use stand in the game's video.txt. */
export interface PerfVideo {
  /** Deadlock has written the file. */
  file: boolean;
  written: number;
  /** Some wait to be written or taken back. */
  waiting: boolean;
  /** Changed in the game since they were written. */
  changed: { name: string; ours: string; now: string | null }[];
  /** When the player's own file was copied, before the first setting went in. */
  savedAt: number | null;
  problem: string | null;
}

export interface PerfChange {
  name?: string;
  author?: string;
  engineOn?: boolean;
  off?: string[];
  settings?: PerfSetting[];
  engine?: PerfEngineSetting[];
  video?: PerfSetting[];
  videoOn?: boolean;
}

/** A setting a change gave another value; null: not there, or left out. */
export interface PerfDiff {
  name: string;
  before: string | null;
  after: string | null;
}

/** Something that was done with the configs. */
export interface PerfStep {
  id: string;
  at: number;
  done: "added" | "used" | "turnedOff" | "changed" | "removed";
  name: string;
  diffs: PerfDiff[];
  /** The config is still among the kept ones. */
  kept: boolean;
  /** It is as it was before this step: nothing to bring back. */
  same: boolean;
}
