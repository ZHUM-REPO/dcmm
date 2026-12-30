// What the app's store holds.

import type { BackdropOptions } from "../lib/backdrop";
import type { Release } from "../lib/changelog";
import type { Covers } from "../lib/covers";
import type { NsfwChoice } from "../lib/mature";
import type { ShortcutChanges } from "../lib/shortcuts";
import { NO_NARROWING, type Narrowing } from "../lib/storeFilter";
import { DEFAULT_THEME, type Theme } from "../lib/themes";
import type { AboutFile, AppUpdateStatus, CrashReport, Damage, DownloadItem, WantedFile, FixChoice, Follow, Ending, Fault, GameStatus, GameUpdate, GbModel, GbSort, GbSummary, HowItWorks, InstalledMod, LibraryState, Link, ModGroup, ModKind, ModSearch, Player, Plugin, PluginPackage, Profile, Said, Scan, Settings, Site, SiteLink, SiteFile, SiteMod, SiteProgress, SiteSearch, SkinOverlap, TakingStep, ToastMessage, Votes, ImportOptions, ImportResult } from "../lib/types";

export type PageId =
  | "dashboard"
  | "browse"
  | "library"
  | "skins"
  | "downloads"
  | "crosshair"
  | "autoexec"
  | "servers"
  | "serverPicker"
  | "stats"
  | "performance"
  | "making"
  | "player"
  | "themes"
  | "settings"
  /** The page of a plugin; `openPlugin` says of which. */
  | "plugin";

export type SettingsSection = "game" | "launch" | "mods" | "store" | "sources" | "plugins" | "content" | "application" | "extras" | "discord" | "matches" | "shared" | "network" | "shortcuts" | "storage" | "backups" | "logging" | "information";

type LibraryView = "grid" | "list";

/** Which mods the library lists: all, or those in one state. */
type LibraryStatus = "all" | "enabled" | "disabled" | "updates" | "conflicts" | "local" | "outdated" | "missing";

interface LibraryFilters {
  text: string;
  status: LibraryStatus;
  kind: ModKind | "all";
  /** A hero's key, "" for every mod, or "none" for mods without a hero. */
  hero: string;
  /** What happens to NSFW mods in the list. */
  nsfw: "show" | "hide" | "only";
}

export const ALL_MODS: LibraryFilters = { text: "", status: "all", kind: "all", hero: "", nsfw: "show" };

/** What the Mods Store is showing. Kept here, not in the page, so leaving the
 *  store and coming back finds it as it was. */
export interface StoreFilters {
  model: GbModel;
  searchText: string;
  sort: GbSort;
  /** Top-level category, and the sub-category inside it. */
  rootId: number | null;
  subId: number | null;
  page: number;
  /** NSFW mods in the store until DCMM is closed; null follows the setting. */
  nsfw: "hide" | "show" | null;
  /** Show only the mods saved as favorites. */
  favorites: boolean;
  /** The Maps tab: mods of GameBanana's "Maps" category. */
  maps: boolean;
  /** Filters DCMM applies itself: hidden categories and heroes, outdated mods, dates. */
  narrow: Narrowing;
  /** The panel with those filters is open. */
  narrowOpen: boolean;
  /** An author's page: only this GameBanana member's submissions. */
  author: { id: number; name: string } | null;
  /** The Collections tab. */
  collections: boolean;
  /** Only what GameBanana's staff featured. */
  featured: boolean;
}

/** What the Collections tab shows: the list, or one collection. */
interface CollectionsView {
  open: number | null;
  search: string;
  sort: GbSort;
  /** Only collections with at least this many items; 0 for any size. */
  minItems: number;
  page: number;
}

/** What a bulk download of a collection did. */
export interface CollectionDownload {
  queued: number;
  /** Several files, a RAR without RAR support, mature or removed: decided on the mod's own page. */
  needChoice: GbSummary[];
  failed: GbSummary[];
}

export const DEFAULT_STORE_FILTERS: StoreFilters = {
  model: "Mod",
  searchText: "",
  sort: "default",
  rootId: null,
  subId: null,
  page: 1,
  nsfw: null,
  favorites: false,
  maps: false,
  narrow: NO_NARROWING,
  narrowOpen: false,
  author: null,
  collections: false,
  featured: false,
};

/** What the store shows when it looks at another site than GameBanana. */
export interface SiteView {
  /** Which site; `null`: GameBanana. */
  key: string | null;
  text: string;
  hero: string | null;
  category: string | null;
  order: SiteSearch["order"];
  /** `null` follows the setting. */
  nsfw: SiteSearch["nsfw"] | null;
  page: number;
}

export const DEFAULT_SITE_VIEW: SiteView = { key: null, text: "", hero: null, category: null, order: "newest", nsfw: null, page: 1 };

type StoreView = "grid" | "list";

/** A GameBanana mod or sound the user saved, as it looked when last seen. */
export interface Favorite extends GbSummary {
  /** When it was saved (ms), for "most recently saved first". */
  savedAt: number;
}

export type LaunchStepId = "check" | "gameinfo" | "apply" | "steam" | "wait" | "map";

export interface LaunchStep {
  id: LaunchStepId;
  label: string;
  state: "pending" | "active" | "done" | "failed";
  detail: string | null;
}

/** A map to open with the game. */
export interface LaunchMap {
  name: string;
  /** The page friends get the map from, when there is one. */
  page: string | null;
  /** `connect [A:…]`, once the game's server has an address. */
  connect: string | null;
}

/** A launch of the game, as the launch dialog shows it. */
export interface Launching {
  modded: boolean;
  steps: LaunchStep[];
  /** working: steps still run; running: the game is open; slow: it has not
   *  shown up in time; failed: a step failed; already: the game was open. */
  outcome: "working" | "running" | "slow" | "failed" | "already" | "cancelled";
  message: string | null;
  /** The map the game opens, and what friends type to join it. */
  map: LaunchMap | null;
  /** The game takes long; DCMM goes on waiting. */
  late?: string | null;
  /** Somebody has to answer before the game opens: Windows or Steam. */
  asks?: string | null;
  /** Cancel was pressed and the shell has not answered yet. */
  cancelling?: boolean;
  /** The dialog is on screen. A launch keeps going when it is hidden. */
  open: boolean;
}

/** A download that holds a performance config. */
export interface ConfigSource {
  fileId: number;
  fileName: string;
  name: string;
  author: string | null;
  page: string;
}

export const configOf = (item: DownloadItem): ConfigSource => ({ fileId: item.fileId, fileName: item.fileName, name: item.name, author: item.config?.author ?? null, page: item.config?.page ?? "" });

export interface Toast extends ToastMessage {
  id: number;
}

/** The hero whose pictures are chosen, for a new mod or for one made before. */
export interface PicturesTarget {
  hero: string;
  modId?: string;
  /** A picture to start with, from the 3D preview. */
  image?: Blob;
}

/** Whose effects get other colors; `modId`: a mod with some that is changed. */
export interface EffectsTarget {
  hero: string;
  modId?: string;
}

/** Whose sounds are chosen; `modId`: a mod with some of them that is changed. */
export interface SoundsTarget {
  hero: string;
  modId?: string;
}

/** What the 3D preview shows: a mod or the game's own look of a hero. */
interface PreviewTarget {
  modId?: string;
  unit?: number;
  hero?: string;
  /** Opens with the colors, to change them. */
  colors?: boolean;
}

interface ConfirmOptions {
  title: string;
  message: string;
  confirmLabel?: string;
  danger?: boolean;
  /** A second way to go on, shown between Cancel and the main button. */
  altLabel?: string;
  /** A tick box below the question ("Don't ask again"), and what it does
   *  when the question is answered with it ticked. Cancel does nothing. */
  tickLabel?: string;
  onTick?: () => void;
}

/** How a question was answered: the main button, the second one, or neither. */
export type Choice = "confirm" | "alt" | "cancel";

/** What to do with a skin whose hero has others on. */
export type SkinChoice = { what: "cancel" } | { what: "only" } | { what: "both"; onTop: boolean | null };

/** A skin is to be switched on beside others of its hero. */
export interface SkinQuestion {
  mod: InstalledMod;
  hero: string;
  /** The ones that are on; `overlap` is null when it could not be found out. */
  others: { mod: InstalledMod; overlap: SkinOverlap | null }[];
  resolve: (choice: SkinChoice) => void;
}

interface ConfirmRequest extends ConfirmOptions {
  resolve: (choice: Choice) => void;
}

interface BootInfo {
  version: string;
  platform: string;
  dataDir: string;
  logDir: string;
  rarSupported: boolean;
  heroNames: string[];
}

export const EMPTY_LIBRARY: LibraryState = {
  revision: 0,
  mods: [],
  profiles: { active: "default", profiles: [{ id: "default", name: "Default", createdAt: 0, entries: [] }] },
  deploy: null,
  conflicts: [],
  health: [],
  missing: [],
  nsfwByName: [],
  looking: 0,
  place: { folder: "", standard: true, ready: true },
  applyError: null,
  waitingForGame: false,
};

export const DEFAULT_SETTINGS: Settings = {
  gamePath: null,
  steamPath: null,
  launch: { skipIntro: false, console: false, consoleLog: false, highPriority: false, noController: false, noVsync: false, autoexec: false, renderer: "game", window: "game", own: [], withoutMods: true },
  autoApply: true,
  checkUpdatesOnStart: true,
  updateBadges: true,
  backupBeforeUpdate: true,
  filesFolder: null,
  proxy: { mode: "system", kind: "http", host: "", port: 0, user: "", bypass: "" },
  fileServer: "",
  maxSnapshots: 5,
  autoSnapshot: "several",
  keptVersions: 2,
  deployMethod: "auto",
  nsfwMode: "blur",
  nsfwLikely: true,
  nsfwBlur: 18,
  nsfwRemember: true,
  zoom: 100,
  theme: DEFAULT_THEME.id,
  logLevel: "info",
  concurrentDownloads: 2,
  fasterDownloads: false,
  onboarded: false,
  autoUpdateApp: true,
  updateChannel: "stable",
  holdWhileGameRuns: true,
  releaseHeldMods: true,
  waitWhileGameRuns: true,
  vanillaFromSteam: false,
  enableNewMods: true,
  makeCovers: true,
  heroConflictWarning: true,
  discord: { enabled: false, manager: true, hero: true, mods: true, party: true, texts: {}, buttons: [], inList: "name", presets: [] },
  liveView: false,
  shareMatches: false,
  commons: { asked: false, reports: false },
  pluginsOn: false,
  onlyMods: false,
  extrasOff: [],
  notifications: false,
  serverPresets: [],
  skinsTogether: true,
  mapModWarning: true,
  needsWarning: true,
  crashCheck: true,
  storeMapsTab: false,
  outdatedBefore: "2026-10-16",
  storeScrolling: false,
  storeDefaultSort: "default",
  storeDownloadCounts: true,
  autoFixMods: false,
  combineTables: false,
};

export const EMPTY_GAME: GameStatus = {
  found: false,
  path: null,
  manual: false,
  steamPath: null,
  steamManual: false,
  addonsPath: null,
  gameinfo: null,
  problem: null,
};

export interface AppStore {
  phase: "loading" | "ready" | "error";
  fatal: string | null;
  boot: BootInfo | null;
  settings: Settings;
  game: GameStatus;
  library: LibraryState;
  /** How far mods of the game's folder, or of another mod manager, are on
   *  their way into the library. */
  taking: TakingStep | null;
  /** DCMM's own updates; null until the backend has answered. */
  appUpdate: AppUpdateStatus | null;
  /** The downloaded version whose bar was closed with "Later". */
  appUpdateLater: string | null;
  downloads: DownloadItem[];
  customThemes: Theme[];

  page: PageId;
  /** The sidebar shows icons only. */
  sidebarCollapsed: boolean;
  /** How the library lists mods: cards, or rows in load order. */
  libraryView: LibraryView;
  /** What the library is narrowed to. Kept while DCMM is open, but not longer:
   *  a filter from yesterday would look like missing mods. */
  libraryFilters: LibraryFilters;
  /** Which part of the Settings page is open. */
  settingsSection: SettingsSection;
  /** Section, search, category, order and page of the Mods Store. */
  storeFilters: StoreFilters;
  /** What the store showed when an author's page was opened, for the way back. */
  storeBeforeAuthor: StoreFilters | null;
  plugins: Plugin[];
  /** Whose page is open while `page` is "plugin". */
  openPlugin: string | null;
  /** The other mod sites somebody added. */
  sites: Site[];
  /** How far the lists that are being read are, by site. */
  siteReading: Record<string, SiteProgress>;
  siteView: SiteView;
  /** The mod of another site whose page is open. */
  /** `file`: the one a link means. */
  openSiteMod: { key: string; id: string; file?: string | null } | null;
  /** The source a link leads to, until somebody has looked at it. */
  siteLink: SiteLink | null;
  /** The launch in progress or just finished, for the launch dialog. */
  launching: Launching | null;
  /** Deadlock is running right now (asked every few seconds). */
  gameRunning: boolean;
  /** Steam at work on the game, and whether it was updated since. */
  gameUpdate: GameUpdate;
  /** The connected Steam account (the player profile), if there is one. */
  player: Player | null;
  /** The year review (Deadlock Wrapped) is open over the app. */
  wrappedOpen: boolean;
  showWrapped: (open: boolean) => void;
  /** Steam's sign-in page is open in the browser and DCMM waits for it. */
  steamSigningIn: boolean;
  /** Mods and sounds saved with the heart, newest first. */
  favorites: Favorite[];
  /** The keyboard shortcuts the player changed (see lib/shortcuts.ts). */
  shortcutChanges: ShortcutChanges;
  setShortcutChanges: (changes: ShortcutChanges) => void;
  /** The player's own picture behind the app, as a data URL. */
  backdrop: string | null;
  backdropOptions: BackdropOptions;
  /** Keeps a new picture (a JPEG data URL), or removes it with `null`. */
  setBackdrop: (picture: string | null) => Promise<void>;
  setBackdropOptions: (options: BackdropOptions) => void;
  /** "Show" or "Hide" chosen for single NSFW mods, by `model:id`. */
  nsfwChoices: Record<string, NsfwChoice>;
  /** `null`: back to what the setting does. */
  setNsfwChoice: (key: string, choice: NsfwChoice | null) => void;
  clearNsfwChoices: () => void;
  /** GameBanana mod shown in the details dialog. */
  openMod: { model: string; id: number; fileId?: number | null } | null;
  /** Installed mod shown in the details dialog. */
  openInstalled: string | null;
  /** Installed mod (or one of its VPKs), or a hero as the game has it, shown in 3D. */
  previewing: PreviewTarget | null;
  /** The hero whose pictures are being chosen. */
  picturing: PicturesTarget | null;
  /** The hero whose sounds are being chosen. */
  sounding: SoundsTarget | null;
  /** The hero whose effects get other colors. */
  shining: EffectsTarget | null;
  /** A download whose performance config is to be looked at. */
  configSource: ConfigSource | null;
  /** Local mod whose GameBanana page is being looked for. */
  openLink: string | null;
  welcomeOpen: boolean;
  /** DCMM's own files that could not be read at this start, until the notice is closed. */
  damaged: Damage[];
  /** The "What's new" window, when open. */
  whatsNew: WhatsNewView | null;
  /** Deadlock crashed and the player has not answered yet. */
  crash: CrashReport | null;
  /** DCMM itself crashed or something in it broke, and nobody has answered yet. */
  ending: Ending | null;
  /** The last error that can be reported. */
  lastFault: Fault | null;
  /** The window that makes a report. `asked`: it was opened for this error. */
  reporting: { id: number; about: Fault | null; asked: boolean } | null;
  /** Where DCMM's own server is; null: there is none, and nothing of the
   *  shared lists shows. */
  commonsServer: string | null;
  /** How many people said what about files of mods, by file; filled as files
   *  come into view. */
  votes: Record<number, Votes>;
  /** What was said on this PC, by file. */
  said: Record<number, Said>;
  /** The window to say how a file works. */
  telling: { about: AboutFile; kind: HowItWorks | null } | null;
  /** Pictures DCMM made of mods without one; null until they are read. */
  covers: Covers | null;
  /** Mods that are being made; null until asked for. */
  follows: Follow[] | null;
  /** The game was closed for a new build of this mod, and starts with it. */
  restartFor: string | null;
  /** The search for a broken mod that is going on. */
  search: ModSearch | null;
  /** The window that starts one is open. */
  searchSetup: boolean;
  /** Opens "What's new" with every version (Settings > Application). */
  openWhatsNew: () => void;
  /** Closes it and remembers that this version's notes were seen. */
  closeWhatsNew: () => void;
  /** Store item ("Mod:123") -> file id queued through its card. */
  quickQueued: Record<string, number>;
  toasts: Toast[];
  confirm: ConfirmRequest | null;
  skinQuestion: SkinQuestion | null;
  busy: Record<string, boolean>;

  init: () => Promise<void>;
  /** Connects the account signed in on Steam's own page. */
  signInWithSteam: () => Promise<void>;
  cancelSteamSignIn: () => Promise<void>;
  /** Connects an account of this PC, or one that was searched for. */
  connectPlayer: (accountId: number, name: string, fromThisPc: boolean) => Promise<void>;
  disconnectPlayer: () => Promise<void>;
  /** A newer name or picture of the connected account arrived. */
  setPlayer: (player: Player) => void;
  navigate: (page: PageId) => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  setLibraryView: (view: LibraryView) => void;
  setLibraryFilters: (patch: Partial<LibraryFilters>) => void;
  /** Opens the library on the mods in one state, whatever it was narrowed to before. */
  openLibrary: (status: LibraryStatus) => void;
  openSettings: (section: SettingsSection) => void;
  browseFor: (search: string, model?: GbModel) => void;
  /** Opens the store on the mods for one hero. */
  browseHero: (hero: string) => Promise<void>;
  showMod: (target: { model: string; id: number; fileId?: number | null } | null) => void;
  showInstalled: (id: string | null) => void;
  showPreview: (target: PreviewTarget | null) => void;
  showPictures: (target: PicturesTarget | null) => void;
  showSounds: (target: SoundsTarget | null) => void;
  showEffects: (target: EffectsTarget | null) => void;
  /** Opens the Performance page with the configs of a download; null: looked at. */
  showConfigIn: (source: ConfigSource | null) => void;
  showLink: (id: string | null) => void;
  setWelcome: (open: boolean) => void;
  closeDamaged: () => void;

  loadPlugins: () => Promise<void>;
  /** Adds the package that was looked at, or updates the plugin that is there. */
  addPlugin: (path: string, seen: PluginPackage) => Promise<boolean>;
  enablePlugin: (id: string, on: boolean) => Promise<void>;
  removePlugin: (plugin: Plugin) => Promise<void>;
  showPlugin: (id: string) => void;

  loadSites: () => Promise<void>;
  /** Adds a site that was looked at and reads its list. */
  addSite: (site: Site) => Promise<boolean>;
  /** Reads a site's list again; `null` when it could not be read. */
  readSite: (key: string) => Promise<Site | null>;
  setSite: (key: string, change: { enabled?: boolean; trusted?: boolean }) => Promise<void>;
  removeSite: (site: Site) => Promise<void>;
  /** Opens the store at a site; `null`: at GameBanana. */
  openSite: (key: string | null) => void;
  /** Shows what a link of a website leads to. */
  followLink: (link: Link) => void;
  /** After somebody added the source a link led to: the mod it means. */
  followedSite: (site: Site) => void;
  setSiteView: (patch: Partial<SiteView>) => void;
  showSiteMod: (target: { key: string; id: string; file?: string | null } | null) => void;
  /** Installs files of a mod, after a question unless the site is trusted. */
  installFromSite: (site: Site, mod: SiteMod, files: SiteFile[], parts?: string[]) => Promise<void>;
  /** Which of these mods may be updated: those of a site that DCMM is to ask
   *  about need a yes. `null`: none, somebody called it off. */
  mayUpdate: (mods: InstalledMod[]) => Promise<InstalledMod[] | null>;
  /** Fetches what a mod of the library has from its site once more. */
  reinstallFromSite: (mod: InstalledMod) => Promise<void>;

  setAppUpdate: (status: AppUpdateStatus) => void;
  /** Looks for a newer DCMM now. */
  checkAppUpdate: () => Promise<void>;
  /** Closes the bar; the version is installed at the next start. */
  putOffAppUpdate: () => void;
  /** Closes DCMM and installs the downloaded update. */
  installAppUpdate: () => Promise<void>;
  /** `whilePlaying`: it is only true until Deadlock is closed, so it is not
   *  told again afterwards. */
  toast: (level: ToastMessage["level"], message: string, action?: ToastMessage["action"], whilePlaying?: boolean, fault?: Fault) => void;
  /** Says that something did not work, with a button to report it if it is a
   *  fault. `message`: when the error's own words are not enough. */
  fail: (error: unknown, message?: string) => void;
  /** Opens "Report a problem": about this error, or offering the last one. */
  openReport: (about?: Fault) => void;
  loadCommons: () => Promise<void>;
  /** Asks what others say about files that were not asked about yet. */
  loadVotes: (files: number[]) => Promise<void>;
  useReports: (on: boolean) => Promise<void>;
  openTelling: (about: AboutFile, kind?: HowItWorks) => void;
  closeTelling: () => void;
  /** False: it did not work, and the reason was shown. */
  tellHowItWorks: (about: AboutFile, kind: HowItWorks | null) => Promise<boolean>;
  takeAllBack: () => Promise<void>;
  closeReport: () => void;
  loadEnding: () => Promise<void>;
  /** The bar about DCMM's own crash goes away for good. */
  answerEnding: () => Promise<void>;
  /** Says that these files are on their way, and how far, in one message. What
   *  is said when the last of them is done takes its place. */
  downloadToast: (message: string, files: number[]) => void;
  dismissToast: (id: number) => void;
  /** Tells somebody who looks at another window, when they want that. During a
   *  game it is kept until the game is over. */
  tell: (level: ToastMessage["level"], message: string) => void;
  ask: (options: ConfirmOptions) => Promise<boolean>;
  /** Like `ask`, for a question with two ways to go on (`altLabel`). */
  choose: (options: ConfirmOptions) => Promise<Choice>;
  answer: (choice: Choice | boolean) => void;

  /** Runs an async action with a busy flag and uniform error reporting. */
  run: <T>(key: string, action: () => Promise<T>, success?: string) => Promise<T | undefined>;
  setLibrary: (library: LibraryState) => void;
  /** Saves changed settings. A function gets the settings as the saves before
   *  it left them: for a change that depends on them, like one in a list. */
  saveSettings: (change: Partial<Settings> | ((now: Settings) => Partial<Settings>)) => Promise<boolean>;
  /** A change of the settings that the shell makes itself, in turn with the
   *  saves: neither undoes the other. `change` gives nothing when it failed. */
  alterSettings: (change: () => Promise<{ settings: Settings; game?: GameStatus; library?: LibraryState } | undefined>) => Promise<boolean>;
  setCustomThemes: (themes: Theme[]) => Promise<void>;

  /** Holds mods that changed, or all after an update of the game, against
   *  the game's files. */
  lookAtMods: () => Promise<void>;
  /** Takes mod files of the game's folder into the library. Says which could
   *  not be taken, and gives how many were. */
  takeFiles: (files: string[]) => Promise<number>;
  /** Brings mods from another mod manager. */
  importBundle: (path: string, options: ImportOptions) => Promise<ImportResult | null>;
  toggleMod: (id: string, enabled: boolean) => Promise<void>;
  /** Puts a mod's fonts into the game with it, or keeps them out. */
  setModFonts: (id: string, on: boolean) => Promise<void>;
  /** Fix outdated mods, keep their original files, or ask again. */
  setFixChoice: (ids: string[], choice: FixChoice) => Promise<boolean>;
  removeMod: (mod: InstalledMod) => Promise<void>;
  reorder: (order: string[]) => Promise<void>;
  applyNow: () => Promise<void>;
  /** `map`: opens this map instead of the menu. */
  launch: (modded: boolean, map?: { name: string; page: string | null }) => Promise<void>;
  /** Hides the launch dialog; a launch that is still going keeps going. */
  hideLaunch: () => void;
  /** Stops the launch: before Steam is asked, or the waiting after it. */
  cancelLaunch: () => Promise<void>;
  /** Asks, then closes the running game. */
  stopGame: () => Promise<void>;
  refreshGameRunning: () => Promise<void>;
  setGameRunning: (running: boolean) => void;
  refreshGameUpdate: () => Promise<void>;
  /** The player knows that the game was updated: the bar goes away. */
  dismissGameUpdate: () => Promise<void>;
  loadCrash: () => Promise<void>;
  openSearchSetup: (open: boolean) => void;
  startSearch: (ids: string[]) => Promise<void>;
  /** Is the problem still there? */
  answerSearch: (broken: boolean) => Promise<void>;
  undoSearch: () => Promise<void>;
  /** Puts the mods back; `keepOff`: without the ones that were found. */
  endSearch: (keepOff: boolean) => Promise<void>;
  loadFollows: () => Promise<void>;
  setFollows: (follows: Follow[]) => void;
  /** Closes Deadlock, and starts it again once the waiting build is in it. */
  restartWith: (modId: string) => Promise<void>;
  /** Closes the crash window. `closedIt`: it was no crash after all. */
  answerCrash: (closedIt: boolean) => Promise<void>;
  /** Switches the selected mods on or off together; switching on asks
   *  first when it leaves a hero with two skins on. */
  setManyEnabled: (ids: string[], enabled: boolean) => Promise<boolean>;
  /** Says what a mod that was just added needs and does not find. */
  tellNeeds: (id: string) => void;
  /** Sets the groups of the active profile. `said`: a message, which can take
   *  the change back. */
  setGroups: (groups: ModGroup[], said?: string) => Promise<boolean>;
  /** Gives another profile the groups of the active one. */
  copyGroups: (to: Profile) => Promise<boolean>;
  removeMany: (mods: InstalledMod[]) => Promise<boolean>;
  /** Downloads the newer files of the selected mods. */
  updateSelected: (ids: string[]) => Promise<void>;
  /** Downloads the installed file of a GameBanana mod again. */
  reinstallMod: (mod: InstalledMod) => Promise<void>;
  setStoreFilters: (patch: Partial<StoreFilters>) => void;
  /** Saves a mod as a favorite, or takes it out again. */
  toggleFavorite: (mod: GbSummary) => void;
  /** Brings saved favorites up to date with what a list just showed. */
  refreshFavorites: (seen: GbSummary[]) => void;
  resetStoreFilters: () => void;
  collectionsView: CollectionsView;
  setCollectionsView: (patch: Partial<CollectionsView>) => void;
  /** Queues every mod of a collection that has exactly one file to install. */
  downloadCollection: (mods: GbSummary[], progress: (done: number) => void) => Promise<CollectionDownload>;
  /** Download counts and scan results by "Model:id", remembered for a day. */
  facts: Record<string, Facts>;
  /** A card asks for what the list does not say about its mod; asks are gathered and sent together. */
  wantFacts: (model: string, id: number) => void;
  /** Mods that are shown although the virus scan found something, by "Model:id". */
  shownAnyway: Record<string, true>;
  showAnyway: (key: string) => void;
  /** Files as GameBanana's scan lets them through: without what it objected to,
   *  and after a question about what was not scanned. */
  passScan: <T extends { fileName: string; scan: Scan }>(files: T[]) => Promise<T[]>;
  /** Opens the Mods Store on what GameBanana's staff featured. */
  browseFeatured: () => void;
  /** Opens the Mods Store as it starts, with a dashboard row's own category and order. */
  browseStore: (patch: Partial<StoreFilters>) => void;
  /** Opens the Mods Store on one author's submissions. */
  showAuthor: (author: { id: number; name: string }) => void;
  /** Back from there to what the store showed before. */
  leaveAuthor: () => void;
  storeView: StoreView;
  setStoreView: (view: StoreView) => void;
  setModsEnabled: (enabled: boolean) => Promise<void>;
  importPaths: (paths: string[]) => Promise<void>;
  queueDownload: (request: WantedFile) => Promise<void>;
  /** Several files of one mod at once (the mod page's "Download selected"). */
  queueDownloads: (requests: WantedFile[], modName: string) => Promise<void>;
  /** Every file of a mod that is in the library, asked for with one click:
   *  one message when all have arrived, and no question about each. */
  queueAllFiles: (requests: WantedFile[], modName: string) => Promise<void>;
  /** Mods just installed whose archive held several VPKs: the picker asks which to use. */
  /** Downloads that arrived and may ask which of their VPKs to use: the mod and the GameBanana file. */
  filePicks: { modId: string; fileId: number }[];
  /** The picker is done with this mod (chosen, or kept as it was). */
  donePicking: (modId: string, fileId: number) => void;
  /** Stops a download and keeps what arrived. */
  pauseDownload: (id: string) => Promise<void>;
  /** Continues a paused download where it stopped. */
  resumeDownload: (id: string) => Promise<void>;
  /** The install button on a store card: installs right away when the mod has
   *  exactly one file to choose from, otherwise opens its details. */
  quickInstall: (mod: GbSummary) => Promise<void>;
  checkUpdates: (quiet?: boolean) => Promise<void>;
  /** Updates a mod (every file of it with a newer upload, or only the file `file`, by key); every mod when `id` is null. */
  updateMods: (id: string | null, file?: string | null) => Promise<void>;
  switchProfile: (id: string) => Promise<void>;
}

/** What the "What's new" window lists. */
export interface WhatsNewView {
  /** "update": opened by itself at start; "all": opened from Settings. */
  reason: "update" | "all";
  /** Newest first. */
  releases: Release[];
  /** The version the notes start after (for "update"). */
  from: string | null;
  /** Set when this start finished an update: the version before it. */
  updatedFrom: string | null;
}

export interface Facts {
  /** Downloads; -1: GameBanana did not say. */
  n: number;
  scan: Scan | null;
  /** When it was asked for (Unix seconds). */
  at: number;
}

/** Reads the store, and changes it: what its parts are given. */
export type GetApp = () => AppStore;
export type SetApp = (change: Partial<AppStore> | ((state: AppStore) => Partial<AppStore>)) => void;
