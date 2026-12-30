// What the Mods Library keeps, and what goes in and out of it.

import type { Recolor } from "../recolor";
import type { Conflict, ModHealth } from "./health";
import type { PictureKind } from "./heroes";
import type { Remote } from "./sites";
import type { StoragePlace } from "./storage";

export type ModSource =
  | {
      type: "gameBanana";
      model: string;
      itemId: number;
      fileId: number;
      fileName: string;
      fileAdded: number;
      profileUrl: string;
    }
  | {
      /** A mod source somebody added. */
      type: "site";
      site: string;
      siteName: string;
      listing: string;
      itemId: number;
      fileId: number;
      fileName: string;
      fileAdded: number;
      file: Remote;
      /** Its page on the web, if it has one. */
      page: string | null;
    }
  | { type: "local"; originalPath: string };

/** How a mod that was added from a file got its GameBanana page. */
export type LinkKind = "identical" | "otherVersion" | "unverified";

export type ModKind = "skin" | "sound" | "hud" | "map" | "effects" | "gameplay" | "other";

export interface VpkUnit {
  label: string;
  file: string;
  chunks: string[];
  enabled: boolean;
  size: number;
  entryCount: number;
  folders: Record<string, number>;
  /** The key of the mod's file (`ModFile`) this VPK came with; none for a mod from disk. */
  part?: string | null;
}

export interface UpdateInfo {
  fileId: number;
  fileName: string;
  fileAdded: number;
  fileSize: number;
  downloadUrl: string;
  version: string | null;
  checkedAt: number;
  /** GameBanana's MD5 checksum of the file. */
  md5?: string | null;
  /** For a mod of another site: the file as that site names it. */
  remote?: Remote;
}

/** One of the files a mod holds from its GameBanana page. A page is one
 *  library entry: files that change the same things are its variants. */
export interface ModFile {
  /** Names the file inside its mod. */
  key: string;
  /** GameBanana's id of the file; 0 when it is not known (a page linked by hand). */
  fileId: number;
  fileName: string;
  fileAdded: number;
  /** What the author calls the file. */
  label: string | null;
  installedAt: number;
  /** A newer upload of this file. */
  update: UpdateInfo | null;
  skippedUpdate?: number | null;
  /** A file of another site, as that site names it. */
  remote?: Remote | null;
}

/** Another submission on GameBanana that a mod needs. */
export interface NeededMod {
  model: string;
  itemId: number;
  name: string;
}

export interface InstalledMod {
  id: string;
  name: string;
  author: string | null;
  category: string | null;
  hero: string | null;
  kind: ModKind;
  thumbnail: string | null;
  images: string[];
  description: string | null;
  version: string | null;
  nsfw: boolean;
  source: ModSource;
  installedAt: number;
  updatedAt: number;
  size: number;
  units: VpkUnit[];
  hasVariants: boolean;
  notes: string | null;
  /** The first pending update among the mod's files (see `files`). */
  update: UpdateInfo | null;
  /** The files it holds from its GameBanana page; none for a mod from disk. */
  files: ModFile[];
  /** Other mods it needs, by what its page on GameBanana says. */
  requires?: NeededMod[];
  /** Set once the user renamed the mod or chose its hero; updates then keep that value. */
  nameEdited?: boolean;
  heroEdited?: boolean;
  /** Where the files came from, kept while a local mod is linked to a GameBanana page by hand. */
  localOrigin?: string | null;
  /** Set while `source` is a GameBanana page the user attached by hand. */
  linkKind?: LinkKind | null;
  /** Added switched off because Deadlock was running; DCMM switches it on
   *  when the game is closed (unless the user decides first). */
  held?: boolean;
  /** Set for a skin DCMM made from another one by changing its colors or hiding parts of its model. */
  recolored?: { from: string | null; fromName: string; model: string; recolor: Recolor; pictures: boolean; hidden?: string[] } | null;
  /** Set for a mod DCMM made of pictures the player chose for a hero. */
  pictures?: { hero: string; kinds: PictureKind[] } | null;
  /** Set for a mod DCMM made of sounds the player chose for a hero. */
  sounds?: { hero: string; count: number } | null;
  /** Set for a mod DCMM made of colors the player chose for a hero's effects. */
  effects?: { hero: string; count: number; colors: Record<string, Recolor> } | null;
  /** The mod's fonts are kept out of the game. */
  fontsOff?: boolean;
}

/** A font a mod brings. */
export interface ModFont {
  file: string;
  family: string;
  /** `Bold`, `Regular`, and the like. */
  style: string;
  size: number;
  /** The game has one of this name, which it takes the place of. */
  replaces: boolean;
  /** It is the game's own font. */
  same: boolean;
  /** The mod higher up whose font of the same name is used instead. */
  beatenBy: string | null;
  inGame: boolean;
  /** Why it could not be put into the game. */
  problem: string | null;
}

export interface ProfileEntry {
  modId: string;
  enabled: boolean;
}

export interface Profile {
  id: string;
  name: string;
  createdAt: number;
  /** What the profile is for; empty in profiles made before 0.67.0. */
  description?: string;
  entries: ProfileEntry[];
  /** Mods that belong together, in the order they are listed; without any it is left out. */
  groups?: ModGroup[];
}

export interface ModGroup {
  /** Empty for a new one. */
  id: string;
  name: string;
  mods: string[];
  /** One of them, another each time, is on at every "Launch modded". */
  shuffle: boolean;
}

export interface ProfilesState {
  active: string;
  profiles: Profile[];
}

export interface DeployStatus {
  inSync: boolean;
  pending: number;
  deployed: number;
  unmanaged: string[];
}

/** "Add local mod": what the chosen files hold, read before adding. */
export interface LocalPreview {
  /** The archive chosen, when it is one (read when it is added). */
  archive: string | null;
  /** Otherwise the VPKs chosen, in order. */
  parts: LocalPart[];
  /** A name to start from. */
  name: string;
  kind: ModKind | null;
  hero: string | null;
  /** Font files in the chosen folders. */
  fonts: string[];
}

export interface LocalPart {
  /** Its name in the mod: `Red/pak01_dir.vpk` for one inside a chosen folder. */
  label: string;
  path: string;
  /** Chunk files that come with it. */
  chunks: number;
  size: number;
  kind: ModKind | null;
  hero: string | null;
  entries: number | null;
  problem: string | null;
}

/** "Add local mod": what to add and the details from the form. */
export interface LocalModRequest {
  archive: string | null;
  /** In this order: the first wins where two change the same file. */
  parts: { label: string; path: string }[];
  name: string;
  category: string | null;
  hero: string | null;
  /** A cover picture as a data URL. */
  thumbnail: string | null;
  description: string | null;
  /** Each VPK becomes a mod of its own. */
  separate: boolean;
  /** Font files that go with one mod of VPKs. */
  fonts: string[];
}

/** A Mod Interchange bundle that was written. */
export interface ExportSummary {
  folder: string;
  mods: number;
  profiles: number;
  crosshairs: number;
  /** Mods left out, with why. */
  skipped: string[];
}

/** A mod in a Mod Interchange bundle, before importing. */
export interface ImportModPreview {
  key: string;
  name: string;
  enabled: boolean;
  /** "GameBanana", "Local file" or "Other source". */
  origin: string;
  link: string | null;
  hero: string | null;
  files: number;
  size: number;
  status: "new" | "inLibrary" | "missing";
  /** Why it cannot be imported, or the library entry it already is. */
  reason: string | null;
}

/** A profile in a bundle, with the DCMM profile it goes into (`null`: a new one). */
export interface ImportProfilePreview {
  key: string;
  name: string;
  active: boolean;
  mods: number;
  into: string | null;
}

/** What a Mod Interchange bundle holds and what importing it would do. */
export interface ImportPreview {
  path: string;
  /** "deadlock-mod-manager 2.0.0, profile Default" */
  source: string | null;
  mods: ImportModPreview[];
  profiles: ImportProfilePreview[];
  crosshairs: number;
  notes: string[];
}

export interface ImportOptions {
  keys: string[];
  profiles: boolean;
  crosshairs: boolean;
}

export interface ImportResult {
  imported: string[];
  skipped: string[];
  failed: string[];
  profilesCreated: string[];
  profilesUpdated: string[];
  crosshairs: { name: string }[];
  /** Imported mods that are local files (they can be linked to GameBanana). */
  local: number;
  /** VPKs in the addons folder that are copies of imported files. */
  strays: string[];
}

export interface ImportDone {
  result: ImportResult;
  library: LibraryState;
}

/** "Replace files" on a mod added from files. */
export interface ReplaceRequest {
  id: string;
  archive: string | null;
  parts: { label: string; path: string }[];
  fonts: string[];
}

/** A VPK in the addons folder that DCMM did not put there, for reviewing. */
export interface UnmanagedFile {
  /** `pak05_dir.vpk` */
  name: string;
  path: string;
  /** Its chunk files, which go with it. */
  chunks: string[];
  /** The directory file and its chunks together. */
  size: number;
  /** Last change, seconds since 1970 (0 when unknown). */
  modified: number;
  /** What its files look like; null when it could not be read. */
  kind: ModKind | null;
  hero: string | null;
  entries: number | null;
  problem: string | null;
}

export interface LibraryState {
  /** Grows with every snapshot the backend takes; higher means newer. */
  revision: number;
  mods: InstalledMod[];
  profiles: ProfilesState;
  deploy: DeployStatus | null;
  conflicts: Conflict[];
  /** Every installed mod checked against the current game. */
  health: ModHealth[];
  /** Ids of mods whose files were deleted outside DCMM (left out of the game). */
  missing: string[];
  /** Ids of mods that are not marked NSFW, but whose name says so. */
  nsfwByName: string[];
  /** How many mods wait for a look at them, after an update of the game for
   *  example: `health` says nothing about those yet. */
  looking: number;
  /** Where the mod files are, and whether that folder can be reached. */
  place: StoragePlace;
  applyError: string | null;
  /** Saved changes wait for Deadlock to close before they go into the game folder. */
  waitingForGame: boolean;
}

/** How far mod files of the game's folder are on their way into the library. */
export interface TakingStep {
  /** They are brought, or held against the game's own files. */
  step: "files" | "look";
  /** How many mods are done, and of how many. */
  done: number;
  of: number;
  bytes: number;
  total: number;
}

/** What became of them. */
export interface TakenOver {
  library: LibraryState;
  taken: number;
  /** The name of a file, and why it stays what it was. */
  failed: [string, string][];
}

/** A profile ready to be shared. */
export interface SharedCode {
  name: string;
  code: string;
  mods: number;
  /** Mods that are on but were added from the player's own files. */
  leftOut: number;
}

/** One mod of a shared profile, next to the library. */
export interface SharedMod {
  model: string;
  item: number;
  files: number[];
  name: string;
  installed: boolean;
}

/** A shared profile that was read, with its text for the import. */
export interface SharedOpened {
  preview: { name: string; about: string; mods: SharedMod[] };
  text: string;
}

export interface ShareImported {
  imported: { profileId: string; profileName: string; missing: SharedMod[] };
  library: LibraryState;
}

export interface UnitFiles {
  label: string;
  enabled: boolean;
  total: number;
  files: [string, number][];
}

export interface VpkReport {
  fileName: string;
  version: number;
  entries: number;
  totalSize: number;
  chunked: boolean;
  kind: ModKind;
  hero: string | null;
  folders: [string, number][];
  files: [string, number][];
}

/** A mod that was on when the game started, and which files of it. */
export interface ModMark {
  id: string;
  name: string;
  files: string;
}
