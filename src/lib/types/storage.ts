// Where DCMM keeps its files, and copies of them.

import type { LibraryState } from "./library";

/** Where mods, backups and unfinished downloads are. */
export interface StoragePlace {
  folder: string;
  /** DCMM's own data folder. */
  standard: boolean;
  /** The folder is there: its drive is connected. */
  ready: boolean;
}

export interface StorageUsage {
  /** mods, versions, snapshots, downloads, cache, logs, updates */
  kind: string;
  bytes: number;
  files: number;
}

export interface StorageState {
  place: StoragePlace;
  /** On Deadlock's drive, so the game folder can use links; null: not known. */
  withGame: boolean | null;
  usage: StorageUsage[];
  free: number | null;
  /** The picture cache is cleared at the next start. */
  cacheWaits: boolean;
}

/** What moving the mod files to a folder would mean. */
export interface MoveCheck {
  folder: string;
  bytes: number;
  sameDrive: boolean;
  withGame: boolean | null;
  free: number | null;
  /** The folder the player picked; DCMM makes one of its own inside it. */
  picked: string;
}

/** What can be downloaded again for a mod. */
export interface ReinstallRow {
  modId: string;
  available: "again" | "partly" | "newest" | "gone" | "unknown";
  files: string[];
  bytes: number;
}

export interface StorageProgress {
  done: number;
  total: number;
  file: string;
}

export interface MoveResult {
  /** null: cancelled, nothing changed. */
  moved: { folder: string; bytes: number; copied: boolean; leftBehind: boolean } | null;
  library: LibraryState;
}

export interface Snapshot {
  id: string;
  label: string;
  createdAt: number;
  profile: string;
  files: string[];
  size: number;
  /** Taken by DCMM before an update. */
  auto: boolean;
  /** Files in it that DCMM did not make and that restoring a snapshot took out
   *  of the game's folder. */
  takenOut?: string[];
}

export interface ModBackup {
  id: string;
  modId: string;
  name: string;
  version: string | null;
  fileName: string | null;
  createdAt: number;
  size: number;
  installed: boolean;
}

export interface Backups {
  snapshots: Snapshot[];
  modBackups: ModBackup[];
}
