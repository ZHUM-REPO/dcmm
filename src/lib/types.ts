// Types mirroring the JSON the Rust side sends (camelCase).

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

export type ModKind = "skin" | "sound" | "hud" | "map" | "effects" | "gameplay" | "other";

export interface VpkUnit {
  label: string;
  file: string;
  chunks: string[];
  enabled: boolean;
  size: number;
  entryCount: number;
  folders: Record<string, number>;
}

export interface UpdateInfo {
  fileId: number;
  fileName: string;
  fileAdded: number;
  fileSize: number;
  downloadUrl: string;
  version: string | null;
  checkedAt: number;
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
  update: UpdateInfo | null;
  /** Set once the user renamed the mod or chose its hero; updates then keep that value. */
  nameEdited?: boolean;
  heroEdited?: boolean;
}

export interface ProfileEntry {
  modId: string;
  enabled: boolean;
}

export interface Profile {
  id: string;
  name: string;
  createdAt: number;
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

export interface Conflict {
  winner: string;
  loser: string;
  files: number;
  examples: string[];
}

export interface LibraryState {
  /** Grows with every snapshot the backend takes; higher means newer. */
  revision: number;
  mods: InstalledMod[];
  profiles: ProfilesState;
  deploy: DeployStatus | null;
  conflicts: Conflict[];
  applyError: string | null;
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
  addonsPath: string | null;
  gameinfo: GameInfoStatus | null;
  problem: string | null;
}

export type DeployMethod = "auto" | "copy";
export type NsfwMode = "hide" | "blur" | "show";
export type LogLevel = "error" | "warn" | "info" | "debug" | "trace";

export interface Settings {
  gamePath: string | null;
  launchOptions: string;
  autoApply: boolean;
  checkUpdatesOnStart: boolean;
  backupBeforeUpdate: boolean;
  maxSnapshots: number;
  deployMethod: DeployMethod;
  nsfwMode: NsfwMode;
  theme: string;
  logLevel: LogLevel;
  concurrentDownloads: number;
  onboarded: boolean;
  /** Fetch new DCMM versions in the background and install them at the next start. */
  autoUpdateApp: boolean;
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

export type GbModel = "Mod" | "Sound";
export type GbSort = "default" | "newest" | "updated" | "likes" | "views";

export interface GbQuery {
  model: GbModel;
  page: number;
  perPage: number;
  sort: GbSort;
  categoryId: number | null;
  search: string | null;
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
  authorAvatar: string | null;
  likes: number;
  views: number;
  dateAdded: number;
  dateModified: number;
  dateUpdated: number;
  nsfw: boolean;
  hasFiles: boolean;
  rootCategory: string | null;
  category: string | null;
  hero: string | null;
}

export interface GbPage {
  records: GbSummary[];
  total: number;
  page: number;
  perPage: number;
  isComplete: boolean;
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
  error: string | null;
  modId: string | null;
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
}

/** What is known about DCMM's own updates (see `services/updater.rs`). */
export type AppUpdatePhase = "idle" | "checking" | "upToDate" | "available" | "downloading" | "ready" | "failed";

export interface AppUpdateStatus {
  current: string;
  /** This copy installs updates by itself (installed with the setup program on Windows). */
  canInstall: boolean;
  cannotInstallReason: string | null;
  phase: AppUpdatePhase;
  /** The newest version known. */
  version: string | null;
  notes: string | null;
  error: string | null;
  checkedAt: number | null;
  /** Set when this start finished an update: the version before it. */
  updatedFrom: string | null;
  /** Set when a downloaded update had to be dropped at start. */
  startProblem: string | null;
}
