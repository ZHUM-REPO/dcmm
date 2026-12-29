// Downloads, updates, and linking a local mod to its GameBanana page.

import type { GbModel, RemoteFile, Scan } from "./gamebanana";
import type { LibraryState } from "./library";

export type DownloadStatus =
  | "queued"
  | "downloading"
  /** Stopped on purpose (or by closing DCMM); what arrived is kept for Resume. */
  | "paused"
  /** Downloaded; the update is installed once Deadlock has been closed. */
  | "waiting"
  | "installing"
  | "done"
  | "failed"
  | "cancelled";

export interface DownloadItem {
  id: string;
  name: string;
  fileId: number;
  fileName: string;
  thumbnail: string | null;
  nsfw: boolean;
  /** Not marked, but its name says so. */
  nsfwLikely: boolean;
  status: DownloadStatus;
  received: number;
  total: number;
  speed: number;
  /** The server sending the file (its host), while it downloads. */
  server: string | null;
  /** Connections the file comes over: more than 1 with "faster downloads". */
  pieces: number;
  /** The last move to another server, in words. */
  switched: string | null;
  /** Seconds the server has sent nothing, while it downloads. */
  quiet: number;
  /** The download is slow right now. */
  slow: boolean;
  error: string | null;
  /** The error may be a fault of DCMM's: it can be reported. */
  fault?: boolean;
  /** What GameBanana's scan says, when that is why the file was not fetched. */
  scan: Scan | null;
  /** Worth knowing but not an error, e.g. why the mod was added switched off. */
  note: string | null;
  modId: string | null;
  /** The file holds a performance config; `only`: and no mod. */
  config: { author: string | null; page: string; only: boolean } | null;
  isUpdate: boolean;
  /** The site it comes from; `null`: GameBanana. */
  site: string | null;
  /** Which of its VPKs are used was said before. */
  chosen: boolean;
  startedAt: number;
  finishedAt: number | null;
}

export interface DownloadRequest {
  model: string;
  itemId: number;
  fileId: number;
  fileName: string;
  fileSize: number;
  fileAdded: number;
  name: string;
  author: string | null;
  category: string | null;
  hero: string | null;
  thumbnail: string | null;
  images: string[];
  description: string | null;
  version: string | null;
  nsfw: boolean;
  replaceModId: string | null;
  /** With `replaceModId`: the key of the mod's file this download replaces. */
  replacesFile: string | null;
  /** What the author calls the file; it names the file among the mod's files. */
  fileLabel: string | null;
  /** Put the file in use once it has arrived ("Use this one" on a file not downloaded yet). */
  useAfter: boolean;
  /** GameBanana's MD5 checksum of the file, compared once it has arrived. */
  md5: string | null;
  /** Somebody was told that the file was not scanned, and wants it. */
  unscanned?: boolean;
}

/** A file somebody wants, with what the scan said when its page was read. */
export interface WantedFile extends DownloadRequest {
  scan: Scan;
}

export interface UpdateCheck {
  library: LibraryState;
  checked: number;
  updates: number;
  failed: number;
}

export interface ImportOutcome {
  installed: string[];
  errors: string[];
  /** The mods were added switched off because Deadlock is running. */
  held: boolean;
  /** "Switch new mods on" is off: the mods were added switched off. */
  keptOff?: boolean;
}

export interface LinkSuggestion {
  /** Search texts worth trying, most specific first. */
  terms: string[];
  model: GbModel;
}

export interface ItemRef {
  model: GbModel;
  id: number;
}

/** How a local mod relates to one download, worst to best. */
export type Verdict = "different" | "samePaths" | "mostlySame" | "identical";

export interface Comparison {
  verdict: Verdict;
  /** Packed files in the local mod. */
  localFiles: number;
  /** Of those, how many the download holds with the same contents. */
  sameFiles: number;
  /** Of those, how many the download holds under the same path. */
  sharedPaths: number;
  matchedUnit: string | null;
}

export type CompareSkip = "tooLarge" | "limit";

export interface FileComparison {
  file: RemoteFile;
  comparison: Comparison | null;
  skipped: CompareSkip | null;
  error: string | null;
}

export interface CompareReport {
  model: string;
  itemId: number;
  name: string;
  files: FileComparison[];
  /** Index into `files` of the download that fits best. */
  best: number | null;
  verdict: Verdict | null;
}

export interface CompareProgress {
  modId: string;
  step: "details" | "download" | "read";
  fileName: string | null;
  index: number;
  count: number;
  received: number;
  total: number;
}
