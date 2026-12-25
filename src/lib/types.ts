// Types mirroring the JSON the Rust side sends (camelCase).

import type { Recolor } from "./recolor";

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
  /** Where the mod files are, and whether that folder can be reached. */
  place: StoragePlace;
  applyError: string | null;
  /** Saved changes wait for Deadlock to close before they go into the game folder. */
  waitingForGame: boolean;
}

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
}

/** How DCMM reaches the internet. */
export interface Proxy {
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

/** One result of the connection check. */
export interface Finding {
  id: string;
  result: "ok" | "slow" | "timeout" | "names" | "connect" | "tls" | "blocked" | "limited" | "server" | "http" | "restricted";
  ms: number | null;
  about: string;
  status: number | null;
  detail: string | null;
}

export interface ServerTime {
  name: string;
  ms: number | null;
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
export type NsfwMode = "hide" | "blur" | "show";
export type LogLevel = "error" | "warn" | "info" | "debug" | "trace";

/** "game": as the game's own settings say. */
export type LaunchRenderer = "game" | "dx11" | "vulkan";
export type LaunchWindow = "game" | "fullscreen" | "borderless" | "window";

export interface OwnLaunchOption {
  /** May be empty. */
  name: string;
  args: string;
  on: boolean;
}

/** What is going on, for Discord. manager: only DCMM is open; playing: the
 *  game runs and writes no log that says more. */
export type DiscordPhase = "manager" | "playing" | "menu" | "hideout" | "queue" | "practice" | "match" | "ownMap" | "watching";

export interface DiscordLines {
  top: string;
  bottom: string;
}

export interface DiscordSettings {
  enabled: boolean;
  /** Also while only DCMM is open. */
  manager: boolean;
  hero: boolean;
  mods: boolean;
  /** The player's own texts; an empty line means the usual one. */
  texts: Partial<Record<DiscordPhase, DiscordLines>>;
}

/** The two lines as Discord shows them. */
export interface DiscordShown {
  top: string | null;
  bottom: string | null;
}

export interface DiscordStatus {
  state: "off" | "waiting" | "connected";
  /** The Discord account that shows it. */
  user: string | null;
  scene: { phase: DiscordPhase; hero: string | null; map: string | null } | null;
  shown: DiscordShown | null;
}

export interface DiscordTexts {
  usual: Record<DiscordPhase, DiscordLines>;
  examples: Record<DiscordPhase, DiscordShown>;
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
  /** Choices of places for the Server Picker. */
  serverPresets: ServerPreset[];
  autoApply: boolean;
  checkUpdatesOnStart: boolean;
  backupBeforeUpdate: boolean;
  /** Where the mod files were moved to; set by moving them, not by the UI. */
  filesFolder: string | null;
  proxy: Proxy;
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
}

export interface SettingsSaved {
  settings: Settings;
  game: GameStatus;
  library: LibraryState;
}

export interface Launched {
  game: GameStatus;
  library: LibraryState;
}

// -- GameBanana -------------------------------------------------------------

/** GameBanana's sections: mods, sounds, works in progress. */
export type GbModel = "Mod" | "Sound" | "Wip";
export type GbSort =
  | "default"
  | "newest"
  | "updated"
  | "likes"
  | "views"
  | "downloads"
  | "oldest"
  | "name"
  | "nameReverse"
  | "comments"
  | "latestComment";

export interface GbQuery {
  model: GbModel;
  page: number;
  perPage: number;
  sort: GbSort;
  categoryId: number | null;
  /** Matched against names, so sort order and category keep working. */
  search: string | null;
  /** Ask GameBanana's full-text search instead (relevance; no category, coarser orders). */
  fullText?: boolean;
  /** Only submissions of this GameBanana member (an author's page). */
  authorId?: number | null;
  /** Only submissions GameBanana's staff featured. */
  featured?: boolean;
}

/** One entry of GameBanana's own top lists. */
export interface GbTopSub {
  period: "today" | "week" | "month" | "3month" | "6month" | "year" | "alltime";
  /** The first words of the description, as plain text. */
  description: string | null;
  mod: GbSummary;
}

/** A collection: a list of submissions a GameBanana member put together. */
export interface GbCollection {
  id: number;
  name: string;
  profileUrl: string;
  thumbnail: string | null;
  author: string | null;
  authorId: number | null;
  /** How many items it holds, of any kind. */
  items: number;
  likes: number;
  dateAdded: number;
  dateUpdated: number;
  nsfw: boolean;
  /** Only on the collection's own page. */
  descriptionHtml: string;
}

export interface GbCollectionPage {
  records: GbCollection[];
  total: number;
  page: number;
  isComplete: boolean;
}

export interface GbCollectionItems {
  records: GbSummary[];
  /** Items on this page that DCMM cannot install (requests, tutorials, ...). */
  other: number;
  total: number;
  page: number;
  isComplete: boolean;
}

/** A GameBanana member, as shown on an author's page. */
export interface GbAuthor {
  id: number;
  name: string;
  profileUrl: string;
  avatar: string | null;
  picture: string | null;
  title: string | null;
  /** Unix seconds; 0 when unknown. */
  joined: number;
  subscribers: number;
  /** Submissions on all of GameBanana, not only for Deadlock. */
  submissions: number;
  featured: number;
  support: { url: string; description: string }[];
  banned: boolean;
}

export interface GbSummary {
  id: number;
  model: string;
  name: string;
  profileUrl: string;
  thumbnail: string | null;
  images: string[];
  audioUrl: string | null;
  author: string | null;
  /** The author's member id on GameBanana. Absent in favorites saved before 0.13.0. */
  authorId?: number | null;
  authorAvatar: string | null;
  likes: number;
  views: number;
  dateAdded: number;
  dateModified: number;
  dateUpdated: number;
  nsfw: boolean;
  /** Not marked on GameBanana, but its name says so. */
  nsfwLikely?: boolean;
  /** The author marked it as obsolete. Absent in favorites saved before 0.12.0. */
  obsolete?: boolean;
  hasFiles: boolean;
  rootCategory: string | null;
  category: string | null;
  hero: string | null;
  /** Number of comments on the GameBanana page. */
  comments?: number;
  /** Works in progress: "In Development", "On Hold" or "Completed". */
  devState?: string | null;
  /** Works in progress: how far along the author says it is, 0 to 100. */
  progress?: number | null;
}

export interface GbPage {
  records: GbSummary[];
  total: number;
  page: number;
  perPage: number;
  isComplete: boolean;
  /** Full-text results: no name contained the text, or full text was asked for. */
  fullText: boolean;
}

/** One step of starting the game, as the shell reports it. */
export interface LaunchProgress {
  step: "check" | "gameinfo" | "apply" | "steam";
  state: "active" | "done" | "failed";
  detail: string | null;
}

export interface RemoteFile {
  id: number;
  name: string;
  size: number;
  dateAdded: number;
  downloadUrl: string;
  downloads: number;
  description: string | null;
  md5: string | null;
  archived: boolean;
}

export interface GbDetails extends GbSummary {
  descriptionHtml: string;
  shortDescription: string | null;
  version: string | null;
  license: string | null;
  downloads: number;
  files: RemoteFile[];
  externalLinks: { url: string; description: string }[];
  credits: string[];
  removed: boolean;
  /** GameBanana's staff are withholding it until the author fixes something. */
  withheld: boolean;
  /** Videos the author attached: links. */
  videos: string[];
  /** The ones DCMM plays in the gallery (YouTube, Vimeo), once each. */
  embeds: GbVideo[];
  /** The author turned comments off: GameBanana refuses to list them. */
  commentsHidden: boolean;
  requirements: GbRequirement[];
  /** Ways to support the author that are links. */
  support: { url: string; description: string }[];
  licenseTerms: { allowed: string[]; ask: string[]; forbidden: string[] };
  /** How many update notes the author has posted. */
  updateCount: number;
}

/** A video DCMM can play in a mod's gallery. */
export interface GbVideo {
  provider: "youtube" | "vimeo";
  id: string;
  /** Vimeo's key for an unlisted video. */
  hash: string | null;
  /** The link as the author gave it. */
  url: string;
}

/** Something a mod needs, as its author listed it. */
export interface GbRequirement {
  name: string;
  url: string | null;
  /** Set when the link is a GameBanana mod, sound or work in progress. */
  model: string | null;
  itemId: number | null;
}

export interface GbUpdateNote {
  id: number;
  name: string;
  version: string | null;
  date: number;
  textHtml: string;
  changes: { kind: string | null; text: string }[];
}

export interface GbUpdateNotes {
  total: number;
  records: GbUpdateNote[];
}

export interface GbPost {
  id: number;
  author: string | null;
  date: number;
  textHtml: string;
  replies: number;
  pinned: boolean;
  /** The comment's own page on GameBanana, where it can be answered. */
  profileUrl: string;
}

export interface GbPostPage {
  total: number;
  page: number;
  isComplete: boolean;
  records: GbPost[];
}

export interface GbCategory {
  id: number;
  name: string;
  count: number;
  icon: string | null;
  children: GbCategory[];
}

export interface OneClick {
  model: string;
  itemId: number;
  fileId: number | null;
}

// -- downloads --------------------------------------------------------------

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
  /** Worth knowing but not an error, e.g. why the mod was added switched off. */
  note: string | null;
  modId: string | null;
  /** The file holds a performance config; `only`: and no mod. */
  config: { author: string | null; page: string; only: boolean } | null;
  isUpdate: boolean;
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

// -- linking a local mod to its GameBanana page -------------------------------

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

// -- misc -------------------------------------------------------------------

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

export interface Snapshot {
  id: string;
  label: string;
  createdAt: number;
  profile: string;
  files: string[];
  size: number;
  /** Taken by DCMM before an update. */
  auto: boolean;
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

export interface Crosshair {
  gap: number;
  width: number;
  height: number;
  pipOpacity: number;
  pipBorder: boolean;
  pipGapStatic: boolean;
  dotOpacity: number;
  dotOutlineOpacity: number;
  red: number;
  green: number;
  blue: number;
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

export interface ServerInfo {
  name: string;
  map: string;
  folder: string;
  game: string;
  players: number;
  maxPlayers: number;
  bots: number;
  password: boolean;
  vac: boolean;
  version: string;
  keywords: string | null;
}

/** Somebody playing on a server; the name is empty while they are joining. */
export interface ServerPlayer {
  name: string;
  score: number;
  seconds: number;
}

/** The maps that can be played on this PC: Deadlock's own and the mods'. */
/** A model there is something to see of in a mod. */
export interface PreviewModel {
  /** `models/heroes_staging/haze/haze.vmdl` */
  path: string;
  name: string;
  /** The mod's VPKs that change it, by number. */
  units: number[];
  /** The mod brings the model; otherwise it only repaints the game's. */
  own: boolean;
  /** The game has a model of this name to compare with. */
  inGame: boolean;
  hero: boolean;
  size: number;
  /** A hero's model as the game has it: the mod only changes effects of the hero. */
  effectsOnly: boolean;
}

/** Effects of a hero to choose from: those of one ability, or of the weapon. */
export interface EffectChoices {
  name: string;
  /** `own`: a mod changes it, or something it is made of. */
  effects: { path: string; name: string; own?: boolean }[];
}

/** Which effects of a model: those that go with an animation, or a chosen one. Without either, those it shows by itself. */
export interface EffectsOf {
  clip?: string;
  effect?: string;
}

/** What a model is shown with: this mod, every mod that is on, or none. */
export type PreviewWith = "mod" | "all" | "game";

/** The skin that is looked at or changed: a mod (and one of its
 *  VPKs), or the game's own look of a hero. */
export type PaintFrom = { type: "mod"; id: string; unit: number } | { type: "hero"; hero: string };

export interface PaintRequest {
  from: PaintFrom;
  /** The model's path. */
  model: string;
  recolor: Recolor;
  /** The parts of the model that are not to be seen, by the materials they wear. */
  hidden: string[];
  name: string;
  /** A picture of it, as a data URL. */
  cover: string | null;
  /** A skin made this way before that is changed again. */
  replace: string | null;
  /** Switch the skin it is made from off, and this one on in its place. */
  instead: boolean;
  /** Give the hero's pictures (card, icons) these colors, too. */
  pictures: boolean;
}

/** What a picture of a hero in the game's interface is for. */
export type PictureKind = "card" | "hurt" | "gloat" | "small" | "minimap" | "topBar" | "weapon";

export interface HeroPicture {
  kind: PictureKind;
  path: string;
  width: number;
  height: number;
  /** It comes from the mod, not from the game. */
  own: boolean;
  /** Red, green, blue and opacity of every pixel. */
  pixels: Uint8ClampedArray<ArrayBuffer>;
}

export interface PicturesRequest {
  hero: string;
  name: string;
  /** The new ones, every pixel as base64, in the size the game's has. */
  pictures: { kind: PictureKind; pixels: string }[];
  cover: string | null;
  /** A mod made this way before that gets them; what is not named stays. */
  replace: string | null;
  /** What goes back to the game's own picture in it. */
  drop: PictureKind[];
}

/** Something of a hero that is heard in the game. */
export interface SoundEvent {
  name: string;
  /** What a voice says. */
  text?: string;
  /** The longest of its sounds. */
  seconds: number;
  /** Its sounds; the game plays one of them each time. */
  files: string[];
  /** Where else these are heard: other heroes, items, the game itself. */
  also?: string[];
}

export interface SoundGroup {
  id: string;
  name: string;
  events: SoundEvent[];
}

export interface HeroSoundList {
  groups: SoundGroup[];
  /** The sounds a mod replaces. */
  own: { path: string; seconds: number; muted: boolean }[];
}

/** A color in an effect; `stays`: it only says where something is dark. */
export interface EffectShade {
  color: string;
  stays?: boolean;
}

export interface HeroEffect {
  path: string;
  name: string;
  kind: "effect" | "material" | "picture";
  /** Colors that belong together: what one becomes with time, or two between which chance decides. */
  colors: EffectShade[][];
}

export interface EffectGroup {
  /** An ability (`ability1` to `ability4`), `weapon`, `melee` or `other`. */
  id: string;
  name: string;
  effects: HeroEffect[];
}

export interface EffectsRequest {
  hero: string;
  name: string;
  /** By group; `all` counts for those that are not named. */
  colors: Record<string, Recolor>;
  cover: string | null;
  /** A mod made this way before that gets these colors instead of its own. */
  replace: string | null;
}

/** What a player chose for one of the game's sounds. */
export type SoundChoice =
  | {
      kind: "own";
      clip: import("./heroSounds").Clip;
      /** Louder or quieter, in decibels. */
      volume: number;
      /** As loud as the game's own. */
      match: boolean;
      /** How loud that is; null when it is not known. */
      reference: number | null;
      /** How many channels the game's has. */
      places: number;
    }
  | { kind: "silent" }
  /** Back to the game's, in a mod that had another one. */
  | { kind: "stock" };

export interface SoundsRequest {
  hero: string;
  name: string;
  cover: string | null;
  /** A mod made this way before that gets them; what is not named stays. */
  replace: string | null;
  /** What goes back to the game's own sound in it. */
  drop: string[];
}

/** A mod that was made here (a skin, pictures, sounds, effects), or changed again. */
export interface MadeMod {
  id: string;
  name: string;
  /** Deadlock is running: it is switched on when the game closes. */
  held: boolean;
  on: boolean;
}

export interface PlayableMaps {
  stock: string[];
  mods: { map: string; modId: string }[];
}

export interface ServerStatus {
  address: string;
  online: boolean;
  pingMs: number | null;
  info: ServerInfo | null;
  error: string | null;
}

export interface Hero {
  id: number;
  name: string;
  className: string;
  icon: string | null;
  card: string | null;
  /** The hero looking pleased, the art behind them, and their color. */
  pose?: string | null;
  background?: string | null;
  color?: string | null;
  role: string | null;
}

export interface HeroStat {
  heroId: number;
  matches: number;
  wins: number;
  losses: number;
  winRate: number;
  pickRate: number;
  avgKills: number;
  avgDeaths: number;
  avgAssists: number;
  avgNetWorth: number;
}

/** A mod that was on when the game started, and which files of it. */
export interface ModMark {
  id: string;
  name: string;
  files: string;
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

export interface CmdError {
  code: string;
  message: string;
}

export interface ToastMessage {
  level: "info" | "success" | "error" | "warning";
  message: string;
  /** A button in the notice. */
  action?: { label: string; run: () => void };
}

/** What Steam is doing between "start Deadlock" and the game's window (its own log says so). */
export type SteamStep = "checking" | "updating" | "shaders" | "installing" | "syncing" | "asking" | "starting" | "failed";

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

// -- the player profile --------------------------------------------------------

/** How the Steam account was connected. */
export type ConnectedBy = "signIn" | "thisPc" | "search";

/** The connected Steam account. */
export interface Player {
  accountId: number;
  name: string;
  avatar: string | null;
  connectedBy: ConnectedBy;
  connectedAt: number;
}

/** A Steam account that has been signed in on this PC. */
export interface LocalAccount {
  accountId: number;
  name: string;
  mostRecent: boolean;
  lastLogin: number;
}

export interface FoundPlayer {
  accountId: number;
  name: string;
  avatar: string | null;
  recentMatches: number;
}

export interface RankBadge {
  badge: number;
  /** "Oracle 4" */
  name: string;
  color: string;
  image: string | null;
}

export type MatchKind = "standard" | "ranked" | "streetBrawl";

export interface PlayerMatch {
  id: number;
  start: number;
  durationS: number;
  heroId: number;
  kind: MatchKind;
  won: boolean;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  lastHits: number;
  denies: number;
  heroLevel: number;
  badge: number | null;
}

export interface HeroRecord {
  heroId: number;
  matches: number;
  wins: number;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  lastHits: number;
  denies: number;
  timeS: number;
}

/** What a set of matches adds up to. */
export interface PlayerRecord {
  matches: number;
  wins: number;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  timeS: number;
  /** Won (positive) or lost (negative) in a row up to the newest match. */
  streak: number;
  longestWins: number;
  longestLosses: number;
  heroes: HeroRecord[];
}

export interface PlayerOverview {
  player: Player;
  rank: RankBadge | null;
  records: { all: PlayerRecord; standard: PlayerRecord; ranked: PlayerRecord; streetBrawl: PlayerRecord };
  /** The newest matches (at most 100), newest first. */
  matches: PlayerMatch[];
  since: number | null;
  /** Matches per day of the last 13 weeks, oldest first; the last one is today. */
  activity: number[];
  notes: string[];
}

// -- performance configs -----------------------------------------------------------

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
  found: { settings: PerfSetting[]; engine: PerfEngineSetting[]; video: PerfSetting[]; leftOut: string[]; wholeFile: boolean };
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

// -- the tabs of the player page --------------------------------------------------

/** What the match history does not say about the matches on a hero. */
export interface HeroNumbers {
  heroId: number;
  matches: number;
  damagePerMin: number;
  objectiveDamagePerMin: number;
  accuracy: number;
  headshots: number;
  /** Matches as the most valuable player, out of `rated`. */
  mvp: number;
  rated: number;
}

/** The matches in which the player bought an item. */
export interface ItemRecord {
  item: number;
  matches: number;
  wins: number;
  /** Seconds into the match, on average. */
  boughtAt: number;
}

export interface PlayerItems {
  items: ItemRecord[];
  shop: ShopItem[];
}

/** Somebody the player met more than once; `wins` are the player's own. */
export interface MetPerson {
  accountId: number;
  matches: number;
  wins: number;
  name: string | null;
  avatar: string | null;
}

export interface PlayerPeople {
  mates: MetPerson[];
  opponents: MetPerson[];
}

// -- one match in detail ----------------------------------------------------------

export type ShopSlot = "weapon" | "vitality" | "spirit";

export interface ShopItem {
  id: number;
  name: string;
  image: string | null;
  slot: ShopSlot;
  tier: number;
  cost: number;
}

/** Something a player bought; times are seconds of the match. */
export interface Purchase {
  item: number;
  at: number;
  /** When it was gone again; null: kept to the end. */
  until: number | null;
  gone: "sold" | "usedUp" | null;
}

export interface MatchSoulsAt {
  at: number;
  souls: number;
}

export interface MatchPlayer {
  accountId: number;
  heroId: number;
  team: number;
  level: number;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  lastHits: number;
  denies: number;
  heroDamage: number;
  objectiveDamage: number;
  healing: number;
  damageTaken: number;
  accuracy: number | null;
  headshots: number | null;
  /** 1 is the MVP. */
  mvp: number | null;
  leftAt: number | null;
  purchases: Purchase[];
  curve: MatchSoulsAt[];
}

export type Building = "guardian" | "walker" | "baseGuardian" | "shrine";

export interface MatchDetails {
  id: number;
  start: number;
  durationS: number;
  kind: MatchKind | null;
  winner: number | null;
  badges: [number | null, number | null];
  players: MatchPlayer[];
  souls: { at: number; teams: [number, number] }[];
  /** Buildings that fell; `team` lost them. */
  fallen: { team: number; building: Building; at: number }[];
  rejuvenators: [number, number];
}

export interface MatchPerson {
  accountId: number;
  name: string;
  avatar: string | null;
}

export interface MatchView {
  details: MatchDetails;
  items: ShopItem[];
  people: MatchPerson[];
  ranks: [RankBadge | null, RankBadge | null];
}

// -- Deadlock Wrapped ------------------------------------------------------------

export interface WrappedMonth {
  matches: number;
  wins: number;
  timeS: number;
}

/** Matches won or lost in a row. */
export interface WrappedRun {
  length: number;
  from: number;
  to: number;
  days: number;
  heroes: number[];
}

export interface RankJourney {
  matches: number;
  wins: number;
  first: number;
  peak: number;
  peakAt: number;
  last: number;
  points: { at: number; badge: number }[];
}

/** A year of Standard and Ranked matches; Street Brawl is counted apart. */
export interface WrappedYear {
  year: number;
  matches: number;
  wins: number;
  ranked: number;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  timeS: number;
  daysPlayed: number;
  months: WrappedMonth[];
  hours: number[];
  /** Monday first. */
  weekdays: number[];
  busiestDay: { at: number; matches: number };
  heroes: HeroRecord[];
  best: PlayerMatch | null;
  winRun: WrappedRun | null;
  lossRun: WrappedRun | null;
  rank: RankJourney | null;
  brawl: WrappedMonth;
}

export type PlayTrait =
  | "accuracy"
  | "headshots"
  | "damage"
  | "toughness"
  | "objectives"
  | "souls"
  | "jungle"
  | "denies"
  | "kills"
  | "assists"
  | "survival"
  | "support"
  | "sustain";

export interface Strength {
  of: PlayTrait;
  /** The player's median match. */
  value: number;
  /** The share of everybody's matches it beats, 0 to 99. */
  beats: number;
}

export interface WrappedStory {
  player: Player;
  years: number[];
  year: WrappedYear | null;
  /** The year is over; until then it is "so far". */
  complete: boolean;
  ranks: { first: RankBadge | null; peak: RankBadge | null; last: RankBadge | null } | null;
  strengths: Strength[];
  mainTrait: PlayTrait | null;
  medals: { first: number; second: number; third: number; matches: number };
  teammates: { accountId: number; name: string; avatar: string | null; matches: number; wins: number }[];
}

/** What is followed while a mod is made: a VPK, or a folder of compiled files. */
export type FollowKind = "vpk" | "folder";

/** A state that was taken into the library, or could not be. */
export interface FollowBuild {
  number: number;
  at: number;
  files: number;
  bytes: number;
  problem: string | null;
}

/** paused: not looked at. taken: the library has its last state. changing: it
 *  may still be written to. waiting: a new state waits for Deadlock to close.
 *  missing: there is nothing to take (see `why`). */
export type FollowStands = "paused" | "taken" | "changing" | "waiting" | "missing";

/** A mod that is being made, and what DCMM follows for it. */
export interface Follow {
  modId: string;
  path: string;
  kind: FollowKind;
  on: boolean;
  /** The state looked at last. */
  taken: { files: number; bytes: number; leftOut: number } | null;
  /** Newest first. */
  builds: FollowBuild[];
  stands: FollowStands;
  why: string | null;
}

// ---- the Server Picker (crates/dcmm-core/src/relays.rs) ----

export type RelayRegion = "europe" | "middleEast" | "africa" | "asia" | "china" | "oceania" | "northAmerica" | "southAmerica" | "other";

/** `dcmm`: blocked for Deadlock. `blocker`: by the Deadlock Server Blocker,
 *  for every program. `outdated`: by DCMM, but Valve has added relays since
 *  or the game has moved. */
export type RelayBlock = "open" | "dcmm" | "blocker" | "outdated";

export interface RelayPlace {
  code: string;
  name: string;
  region: RelayRegion;
  relays: number;
  block: RelayBlock;
}

export interface RelayPlaces {
  /** This PC has Windows' firewall. */
  supported: boolean;
  places: RelayPlace[];
  /** When Valve's list was fetched (seconds since 1970). */
  fetched: number;
  /** Why this is the kept list although a new one was asked for. */
  oldBecause: string | null;
  /** Networks Windows' firewall is off for. */
  firewallOff: ("private" | "public" | "domain" | "all")[];
  /** Deadlock's program; null when it was not found. */
  program: string | null;
  running: boolean;
  /** Blocks of DCMM's for places Valve does not list any more. */
  leftOver: number;
}

export interface RelayPing {
  code: string;
  ms: number | null;
}

export interface ServerPreset {
  name: string;
  blocked: string[];
}

// ---- the live view of a match (crates/dcmm-core/src/live.rs) ----

export interface LivePlayer {
  /** As the game writes it, in its language. */
  hero: string;
  name: string;
  level: number | null;
  souls: number | null;
  kills: number | null;
  deaths: number | null;
  assists: number | null;
  objectiveDamage: number | null;
  me: boolean;
  dead: boolean;
  /** Seconds until a dead player is back. */
  backIn: number | null;
  disconnected: boolean;
}

export interface LiveTeam {
  players: LivePlayer[];
  souls: number;
  kills: number;
}

export interface LiveGame {
  /** Seconds on the game's clock. */
  clock: number | null;
  /** The clock when the game last counted kills, deaths and assists: it does only while its scoreboard is open. */
  counted: number | null;
  friends: LiveTeam;
  enemies: LiveTeam;
  /** The lead of the player's team, and their own souls, every few seconds. */
  moments: { at: number; lead: number; mine: number | null }[];
  /** The player has left it: this is how it was at last. */
  over: boolean;
}

export interface LiveView {
  /** The switch is on. */
  on: boolean;
  /** Deadlock is started with its console log switched on. */
  logging: boolean;
  /** The bar with the script is in the game folder. */
  applied: boolean;
  running: boolean;
  /** Deadlock loads mods. */
  modded: boolean;
  /** null: the game writes no log, or it has not run since DCMM was opened. */
  live: { scene: { phase: DiscordPhase; hero: string | null; map: string | null }; game: LiveGame | null } | null;
}
