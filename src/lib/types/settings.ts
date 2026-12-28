// Settings, and DCMM itself: its window, its updates, Discord.

import type { CommonsSettings } from "./commons";
import type { DeployMethod, GameStatus, LaunchOptions } from "./game";
import type { GbSort } from "./gamebanana";
import type { Fault } from "./health";
import type { LibraryState } from "./library";
import type { ServerPreset } from "./servers";

/** How DCMM reaches the internet. */
export interface ProxySettings {
  mode: "system" | "direct" | "own";
  kind: "http" | "https" | "socks5";
  host: string;
  port: number;
  user: string;
  /** Hosts reached without the proxy, separated by commas. */
  bypass: string;
}

export interface NetworkState {
  /** A password for the proxy is saved (it is never sent here). */
  hasPassword: boolean;
  servers: string[];
}

export type NsfwMode = "hide" | "blur" | "show";

export type LogLevel = "error" | "warn" | "info" | "debug" | "trace";

/** What is going on, for Discord. manager: only DCMM is open; playing: the
 *  game runs and writes no log that says more; after: a match is over. */
export type DiscordPhase = "manager" | "playing" | "menu" | "hideout" | "queue" | "practice" | "match" | "after" | "ownMap" | "watching";

/** A picture of the status. usual: the hero with DCMM's logo beside it, and
 *  without a hero the logo alone. Only the small one can be missing. */
export type DiscordPicture = { kind: "usual" | "hero" | "logo" | "game" | "none" } | { kind: "link"; link: string };

/** What is wanted in one scope. What is empty is taken from the next wider
 *  one, and in the end the usual. */
export interface DiscordOwn {
  top: string;
  bottom: string;
  large: DiscordPicture;
  largeText: string;
  small: DiscordPicture;
  smallText: string;
}

export interface DiscordButton {
  label: string;
  link: string;
}

export interface DiscordSetup {
  /** By scope: "all", a part of the game, or a hero ("hero:Haze"). */
  texts: Record<string, DiscordOwn>;
  buttons: DiscordButton[];
  /** What stands beside the name in the list of a server's members. */
  inList: "name" | "top" | "bottom";
}

export interface DiscordPreset extends DiscordSetup {
  name: string;
}

export interface DiscordSettings extends DiscordSetup {
  enabled: boolean;
  /** Also while only DCMM is open. */
  manager: boolean;
  /** Whether these may be told. */
  hero: boolean;
  mods: boolean;
  party: boolean;
  presets: DiscordPreset[];
}

/** The status as Discord shows it. */
export interface DiscordShown {
  top: string | null;
  bottom: string | null;
  large: DiscordPicture;
  largeText: string | null;
  small: DiscordPicture;
  smallText: string | null;
  buttons: DiscordButton[];
  inList: DiscordSetup["inList"];
}

export interface DiscordStatus {
  state: "off" | "waiting" | "connected";
  /** The Discord account that shows it. */
  user: string | null;
  scene: { phase: DiscordPhase; hero: string | null; map: string | null; party: number | null } | null;
  shown: DiscordShown | null;
  /** Why Discord did not take the last one, in its own words. */
  refused: string | null;
}

export interface DiscordTexts {
  usual: Record<DiscordPhase, { top: string; bottom: string }>;
  examples: Record<DiscordPhase, DiscordShown>;
  /** Where Deadlock's own picture is. */
  gamePicture: string;
}

export interface Settings {
  gamePath: string | null;
  /** Steam folder chosen by hand; null: found automatically. */
  steamPath: string | null;
  /** What Deadlock is started with. */
  launch: LaunchOptions;
  /** What friends see in Discord. */
  discord: DiscordSettings;
  /** The game's top bar writes what it shows into the log. */
  liveView: boolean;
  /** The keys to the data of matches go to deadlock-api.com. */
  shareMatches: boolean;
  /** The lists on DCMM's own server. */
  commons: CommonsSettings;
  /** Plugins, small programs by other people, may run in the window. */
  pluginsOn: boolean;
  /** Every extra is away, and what runs beside the mods pauses. */
  onlyMods: boolean;
  /** Extras that are put away one by one (`lib/extras`). */
  extrasOff: string[];
  /** Messages while another window is in front are shown by the system as well. */
  notifications: boolean;
  /** Choices of places for the Server Picker. */
  serverPresets: ServerPreset[];
  autoApply: boolean;
  checkUpdatesOnStart: boolean;
  /** Mods with a newer file say so on their cards and in the list. */
  updateBadges: boolean;
  backupBeforeUpdate: boolean;
  /** Where the mod files were moved to; set by moving them, not by the UI. */
  filesFolder: string | null;
  proxy: ProxySettings;
  /** File server downloads are tried from first; empty: GameBanana's pick. */
  fileServer: string;
  /** Snapshots kept: of the player's own, and of the automatic ones. */
  maxSnapshots: number;
  /** When a snapshot is taken before an update. */
  autoSnapshot: "never" | "several" | "always";
  /** Previous versions kept of each mod. */
  keptVersions: number;
  deployMethod: DeployMethod;
  nsfwMode: NsfwMode;
  /** Mods whose name says they are NSFW are treated like marked ones. */
  nsfwLikely: boolean;
  /** Blur of hidden pictures, in pixels (4 to 32). */
  nsfwBlur: number;
  /** "Show" and "Hide" on single mods are kept across restarts. */
  nsfwRemember: boolean;
  /** The size everything in the window is drawn at, in percent. */
  zoom: number;
  theme: string;
  logLevel: LogLevel;
  concurrentDownloads: number;
  /** Large files come in several pieces at once from the same server. */
  fasterDownloads: boolean;
  onboarded: boolean;
  /** Fetch new DCMM versions in the background and install them at the next start. */
  autoUpdateApp: boolean;
  /** Which versions of DCMM are fetched. */
  updateChannel: UpdateChannel;
  /** While Deadlock is running: new mods are added switched off, updates wait. */
  holdWhileGameRuns: boolean;
  /** Switch held mods on once Deadlock has been closed. */
  releaseHeldMods: boolean;
  /** While Deadlock is running, changes are saved and applied when it closes. */
  waitWhileGameRuns: boolean;
  /** gameinfo.gi is the game's own while Deadlock is closed: started from
   *  Steam, it has no mods. */
  vanillaFromSteam: boolean;
  /** A newly installed mod is switched on. */
  enableNewMods: boolean;
  /** Skins without a picture get one of their 3D model. */
  makeCovers: boolean;
  /** Switching on a second skin for a hero says what both change and asks
   *  whether to use both or only the new one. */
  heroConflictWarning: boolean;
  /** On the Hero Skins page each skin is a switch of its own. */
  skinsTogether: boolean;
  /** Launching with a map mod switched on asks first. */
  mapModWarning: boolean;
  /** Say so when a mod that is switched on needs another one that is not. */
  needsWarning: boolean;
  /** Notice when the game crashes soon after its start. */
  crashCheck: boolean;
  /** The Mods Store has a tab for custom maps. */
  storeMapsTab: boolean;
  /** "Hide outdated mods" leaves out what was not updated since this day (YYYY-MM-DD). */
  outdatedBefore: string;
  /** The store adds the next mods at its end, in place of page numbers. */
  storeScrolling: boolean;
  /** The store's order until another is chosen, and what Reset goes back to. */
  storeDefaultSort: GbSort;
  /** Cards show how often a mod was downloaded (asked from GameBanana separately). */
  storeDownloadCounts: boolean;
  /** Mods a game update left out of date are fixed without asking. */
  autoFixMods: boolean;
  /** Where several mods change the same list of the game, their changes are
   *  put together. */
  combineTables: boolean;
}

export interface Bootstrap {
  version: string;
  platform: string;
  dataDir: string;
  logDir: string;
  rarSupported: boolean;
  settings: Settings;
  game: GameStatus;
  library: LibraryState;
  heroNames: string[];
  /** Files of DCMM's own that could not be read at this start. */
  damaged: Damage[];
  /** Somebody started DCMM as an administrator. */
  elevated: boolean;
}

/** A file of DCMM's own that could not be read (crates/dcmm-core/src/keeping.rs). */
export interface Damage {
  what: "mods" | "profiles" | "settings" | "favorites" | "servers" | "crosshairs" | "themes" | "shortcuts" | "player-pages" | "nsfw-choices" | "counts" | "ui";
  /** When the copy was made that took its place. */
  copy: number | null;
  /** So many entries were left out. */
  lost: number;
  /** Where the damaged file is now. */
  kept: string;
}

export interface SettingsSaved {
  settings: Settings;
  game: GameStatus;
  library: LibraryState;
}

export interface CmdError {
  code: string;
  message: string;
}

export interface ToastMessage {
  level: "info" | "success" | "error" | "warning";
  message: string;
  /** A button in the notice. */
  action?: { label: string; run: () => void };
  /** The error it tells of, when it can be reported. */
  fault?: Fault;
  /** Downloads it is about, by their GameBanana numbers: it shows how far they
   *  are and stays until they are done. */
  files?: number[];
}

/** Stable: finished versions that were tried in the running game. Experimental: every version. */
export type UpdateChannel = "stable" | "experimental";

/** What is known about DCMM's own updates (see `services/updater.rs`). */
export type AppUpdatePhase = "idle" | "checking" | "upToDate" | "available" | "downloading" | "ready" | "failed";

export interface AppUpdateStatus {
  current: string;
  /** The channel the last check looked at. */
  channel: UpdateChannel;
  /** This copy installs updates by itself (installed with the setup program on Windows). */
  canInstall: boolean;
  cannotInstallReason: string | null;
  phase: AppUpdatePhase;
  /** The newest version of the channel. With "upToDate" it can be older than the running one, or missing: nothing is Stable yet. */
  version: string | null;
  notes: string | null;
  error: string | null;
  checkedAt: number | null;
  /** Set when this start finished an update: the version before it. */
  updatedFrom: string | null;
  /** Set when a downloaded update had to be dropped at start. */
  startProblem: string | null;
}
