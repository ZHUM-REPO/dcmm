// Typed access to the Rust commands. Outside of Tauri (plain `npm run dev` in
// a browser) a mock backend is loaded instead, so the UI can be worked on
// without building the desktop app.

import { readPictures } from "./heroPictures";
import { commandWatch } from "./launchTiming";
import type { Moves } from "./moves";
import type {
  AboutFile,
  AppUpdateStatus,
  Autoexec,
  Backups,
  Bootstrap,
  CmdError,
  CommonsState,
  CompareReport,
  ConsoleKnown,
  CrashDumps,
  CrashReport,
  Crosshair,
  CrosshairView,
  DiscordPreset,
  DiscordSettings,
  DiscordStatus,
  DiscordTexts,
  DownloadItem,
  DownloadRequest,
  EffectGroup,
  EffectsRequest,
  ExportSummary,
  Finding,
  FixChoice,
  Follow,
  FollowKind,
  FoundPlayer,
  GameInfoReport,
  GameInfoRestored,
  GameStatus,
  GameUpdate,
  GbAuthor,
  GbCategory,
  CommunityServer,
  GbCollection,
  GbCollectionItems,
  GbCollectionPage,
  GbDetails,
  GbFacts,
  GbModel,
  GbPage,
  GbPostPage,
  GbQuery,
  GbSort,
  GbTopSub,
  GbUpdateNotes,
  Hero,
  HowItWorks,
  HeroNumbers,
  HeroSoundList,
  HeroStat,
  ImportDone,
  ImportOptions,
  ImportOutcome,
  ImportPreview,
  ItemRef,
  Launched,
  LibraryState,
  TakenOver,
  LinkSuggestion,
  LiveView,
  LocalAccount,
  LocalModRequest,
  LocalPreview,
  MadeMod,
  MatchData,
  MatchView,
  ModGroup,
  ModFont,
  ModSearch,
  MoveCheck,
  MoveResult,
  NetworkState,
  Link,
  PartyRating,
  PaintFrom,
  PaintRequest,
  Patch,
  PerfChange,
  PerfChoice,
  PerfConfig,
  PerfReview,
  PerfRows,
  PerfSetting,
  PerfStep,
  PerfView,
  PicturesRequest,
  PlayableMaps,
  Plugin,
  PluginAsked,
  PluginManifest,
  PluginPackage,
  Player,
  PlayerItems,
  PlayerOverview,
  PlayerPeople,
  RankedSeason,
  PreviewModel,
  PreviewWith,
  EffectChoices,
  EffectsOf,
  ProxySettings,
  ReinstallRow,
  RelayPlaces,
  ReplaceRequest,
  Said,
  SearchChanged,
  ServerCard,
  ServerNeeds,
  ServerPlayer,
  ServerStatus,
  ServerTime,
  Settings,
  SettingsSaved,
  SharedCode,
  SharedOpened,
  Site,
  SiteFound,
  SiteMod,
  SiteSearch,
  SiteVersions,
  ShareImported,
  SkinOverlap,
  SteamAccountState,
  SteamSignedOut,
  SteamStep,
  StorageState,
  Ending,
  Problem,
  SupportBundle,
  UnitFiles,
  UnmanagedFile,
  UpdateCheck,
  VpkReport,
  Which,
  WrappedStory,
  Votes,
} from "./types";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Error raised by a failed command; `code` is machine readable. */
export class AppError extends Error {
  code: string;
  constructor(code: string, message: string) {
    super(message);
    this.name = "AppError";
    this.code = code;
  }
}

/** What the backend says, as a sentence. A name in front, as in "gameinfo.gi: ...", stays as it is written. */
function sentence(text: string): string {
  const said = text.trim();
  const begun = /^[a-z]+ /.test(said) ? said.charAt(0).toUpperCase() + said.slice(1) : said;
  return /[.!?…]$/.test(begun) ? begun : `${begun}.`;
}

function toAppError(raw: unknown, command: string): AppError {
  if (raw instanceof AppError) return raw;
  if (raw && typeof raw === "object" && "message" in raw) {
    const e = raw as Partial<CmdError>;
    return new AppError(String(e.code ?? "internal"), sentence(String(e.message)));
  }
  return new AppError("internal", `${command} failed: ${String(raw)}`);
}

/** What a command is given: named values, or one block of bytes. */
type Given = Record<string, unknown> | Uint8Array;
type Invoke = <T>(command: string, args?: Given) => Promise<T>;
type Listen = <T>(event: string, handler: (payload: T) => void) => Promise<() => void>;

/** The made-up backend, for the interface in a browser. */
const madeUp = () => (__DCMM_DESKTOP__ ? Promise.reject(new Error("This is the window of the desktop app; it needs DCMM around it.")) : import("./mock"));

let invokeImpl: Promise<Invoke> | null = null;
function getInvoke(): Promise<Invoke> {
  invokeImpl ??= isTauri
    ? import("@tauri-apps/api/core").then((m) => m.invoke as Invoke)
    : madeUp().then((m) => m.mockInvoke as Invoke);
  return invokeImpl;
}

/** How a command of the interface went, for the log. */
export interface CommandEnd {
  command: string;
  /** How long it took, or has taken so far. */
  ms: number;
  /** It has not answered yet. */
  waiting?: boolean;
  error?: AppError;
  /** How many there are in a list it answered with. */
  entries?: number;
}

let tell: (how: CommandEnd) => void = () => {};

/** `listener` hears how every command went; `logCommands` writes it down. */
export function watchCommands(listener: (how: CommandEnd) => void) {
  tell = listener;
}

export async function call<T>(command: string, args?: Given): Promise<T> {
  const invoke = await getInvoke();
  const started = performance.now();
  const ms = () => Math.round(performance.now() - started);
  const late = window.setTimeout(() => tell({ command, ms: ms(), waiting: true }), commandWatch.waitingMs);
  try {
    const result = await invoke<T>(command, args);
    tell({ command, ms: ms(), entries: Array.isArray(result) ? result.length : undefined });
    return result;
  } catch (raw) {
    const error = toAppError(raw, command);
    tell({ command, ms: ms(), error });
    throw error;
  } finally {
    window.clearTimeout(late);
  }
}

/** A command that answers with bytes. */
async function bytesOf(command: string, args: Given): Promise<ArrayBuffer> {
  const bytes = await call<ArrayBuffer | number[]>(command, args);
  // Where Windows blocks the fast way, they arrive as a list of numbers.
  return bytes instanceof ArrayBuffer ? bytes : (new Uint8Array(bytes).buffer as ArrayBuffer);
}

/** Subscribes to a backend event; resolves to an unsubscribe function. */
export const on: Listen = async (event, handler) => {
  if (isTauri) {
    const { listen } = await import("@tauri-apps/api/event");
    return listen(event, (e) => handler(e.payload as never));
  }
  const { mockListen } = await madeUp();
  return mockListen(event, handler as (payload: unknown) => void);
};

export const EVENTS = {
  downloads: "downloads://changed",
  library: "library://changed",
  taking: "library://taking",
  link: "link://open",
  toast: "app://toast",
  appUpdate: "app-update",
  /** DCMM learned where its own server is, or that there is none any more. */
  commonsServer: "commons://server",
  linkProgress: "link://progress",
  launch: "launch://progress",
  crash: "game://crashed",
  gameRunning: "game://running",
  gameStatus: "game://status",
  discord: "discord://status",
  steamAccount: "steam-account://state",
  storage: "storage://progress",
  painting: "preview://painting",
  networkCheck: "network://check",
  follows: "follow://changed",
  relayPing: "relays://ping",
  damaged: "store://damaged",
  broke: "app://broke",
  sites: "sites://progress",
  serverFiles: "servers://progress",
} as const;

export const api = {
  // app
  bootstrap: () => call<Bootstrap>("bootstrap"),
  saveSettings: (settings: Settings) => call<SettingsSaved>("save_settings", { settings }),
  uiReady: () => call<Link[]>("ui_ready"),
  /** The links somebody clicked since the last time this was asked. */
  takeLinks: () => call<Link[]>("take_links"),
  /** A notification of the system. An error says why it stays unseen. */
  /** `true`: Windows only lists it in its notification center ("Do not disturb"). */
  notify: (title: string, body: string) => call<boolean>("notify", { title, body }),
  openFolder: (kind: string) => call<void>("open_folder", { kind }),
  openExternal: (url: string) => call<void>("open_external", { url }),

  // the player profile
  player: () => call<Player | null>("player_get"),
  /** The Steam accounts this PC remembers. */
  playerAccounts: () => call<LocalAccount[]>("player_accounts"),
  playerSearch: (query: string) => call<FoundPlayer[]>("player_search", { query }),
  /** Opens Steam's sign-in page and waits until the browser comes back from it. */
  playerSignIn: () => call<Player>("player_sign_in"),
  playerSignInCancel: () => call<void>("player_sign_in_cancel"),
  playerConnect: (accountId: number, name: string | null, fromThisPc: boolean) => call<Player>("player_connect", { accountId, name, fromThisPc }),
  playerDisconnect: () => call<void>("player_disconnect"),
  /** The story of a year (the newest with matches when `year` is null). */
  playerWrapped: (year: number | null) => call<WrappedStory>("player_wrapped", { year }),
  /** Writes a PNG to `path`; returns where it went. */
  savePicture: (path: string, data: number[]) => call<string>("save_picture", { path, data }),
  /** Its records have every kind of match; only the time in `which` counts. */
  playerOverview: (refresh: boolean, which: Which) => call<PlayerOverview>("player_overview", { refresh, which }),
  playerSeasons: () => call<RankedSeason[]>("player_seasons"),
  /** `kind` null: all kinds of matches. */
  playerHeroes: (which: Which) => call<HeroNumbers[]>("player_heroes", { which }),
  playerItems: (which: Which, hero: number | null) => call<PlayerItems>("player_items", { which, hero }),
  playerPeople: (which: Which, friends: boolean) => call<PlayerPeople>("player_people", { which, friends }),
  /** One match in detail; the error's code is `not_found` when the API lacks it. */
  matchDetails: (id: number) => call<MatchView>("match_details", { id }),
  readLog: (lines = 400) => call<string>("read_log", { lines }),
  storeGet: <T>(name: string) => call<T | null>("store_get", { name }),
  storeSet: (name: string, value: unknown) => call<void>("store_set", { name, value }),
  discordStatus: () => call<DiscordStatus>("discord_status"),
  matchDataState: () => call<MatchData>("match_data_state"),
  matchDataLook: () => call<MatchData>("match_data_look"),
  steamAccountState: () => call<SteamAccountState>("steam_account_state"),
  /** Answers when it was allowed on the phone; the code comes as an event. */
  steamAccountSignIn: () => call<SteamAccountState>("steam_account_sign_in"),
  steamAccountCancel: () => call<void>("steam_account_cancel"),
  steamAccountSignOut: () => call<SteamSignedOut>("steam_account_sign_out"),
  /** The usual texts, and how these settings would look with this hero. */
  discordTexts: (settings: DiscordSettings, hero: string) => call<DiscordTexts>("discord_texts", { settings, hero }),
  discordPresetCode: (preset: DiscordPreset) => call<string>("discord_preset_code", { preset }),
  /** What is in a code somebody gave the player; nothing is kept yet. */
  discordPresetRead: (code: string) => call<DiscordPreset>("discord_preset_read", { code }),

  /** How the match is going, read from the game's log. */
  liveView: () => call<LiveView>("live_view"),

  // the Server Picker
  /** Every place, and how it stands. `refresh` asks Valve again. */
  relayPlaces: (refresh: boolean) => call<RelayPlaces>("relay_places", { refresh }),
  /** Blocks these places and opens all others. Windows asks for permission;
   *  the error's code is `said_no` after a No. */
  relayApply: (blocked: string[], takeOver: boolean) => call<RelayPlaces>("relay_apply", { blocked, takeOver }),
  /** Each result comes as an event (`EVENTS.relayPing`). */
  relayPing: () => call<void>("relay_ping"),
  /** Matches of the last three months by place. */
  relayPlayed: () => call<Record<string, number>>("relay_played"),

  appUpdateStatus: () => call<AppUpdateStatus>("app_update_status"),
  appUpdateCheck: () => call<AppUpdateStatus>("app_update_check"),
  appUpdateInstallNow: () => call<void>("app_update_install_now"),

  // mods that are being made
  follows: () => call<Follow[]>("follows"),
  /** Without `modId` a new mod with this name is made of what is there. */
  followAdd: (path: string, kind: FollowKind, modId: string | null, name: string) => call<{ follows: Follow[]; library: LibraryState }>("follow_add", { request: { path, kind, modId, name } }),
  followSet: (modId: string, on: boolean) => call<Follow[]>("follow_set", { modId, on }),
  followAgain: (modId: string) => call<Follow[]>("follow_again", { modId }),
  followEnd: (modId: string) => call<Follow[]>("follow_end", { modId }),
  /** Shows the VPK or folder in the file manager. */
  followShow: (modId: string) => call<void>("follow_show", { modId }),

  // game
  gameStatus: () => call<GameStatus>("game_status"),
  detectGame: () => call<SettingsSaved>("detect_game"),
  setModsEnabled: (enabled: boolean) => call<GameStatus>("set_mods_enabled", { enabled }),
  /** Applies the active profile; `force` goes ahead while Deadlock runs. */
  applyMods: (force = false) => call<LibraryState>("apply_mods", { force }),
  applyAfterUpdate: () => call<LibraryState>("apply_after_update"),
  /** With `map` the game opens that map instead of its menu. */
  launchGame: (modded: boolean, map: string | null = null) => call<Launched>("launch_game", { modded, map }),
  /** What friends type to join the map the game was started with; null: not known yet. */
  mapServer: () => call<string | null>("map_server"),
  launchStep: () => call<SteamStep | null>("launch_step"),
  /** Whether Deadlock's process is running right now. */
  gameRunning: () => call<boolean>("game_running"),
  gameUpdate: () => call<GameUpdate>("game_update"),
  gameUpdateSeen: () => call<void>("game_update_seen"),
  openSteamDownloads: () => call<void>("open_steam_downloads"),
  /** A crash that has not been answered yet. */
  crashReport: () => call<CrashReport | null>("crash_report"),
  crashAnswer: (closedIt: boolean) => call<void>("crash_answer", { closedIt }),
  crashShow: () => call<void>("crash_show"),
  searchState: () => call<ModSearch | null>("search_state"),
  searchStart: (ids: string[]) => call<SearchChanged>("search_start", { ids }),
  searchAnswer: (broken: boolean) => call<SearchChanged>("search_answer", { broken }),
  searchUndo: () => call<SearchChanged>("search_undo"),
  searchEnd: (keepOff: boolean) => call<SearchChanged>("search_end", { keepOff }),
  /** Checks gameinfo.gi and lists the copies DCMM kept. */
  gameinfoReport: () => call<GameInfoReport>("gameinfo_report"),
  /** Keeps a copy of gameinfo.gi now: its name and the new report. */
  gameinfoBackUp: () => call<[string, GameInfoReport]>("gameinfo_back_up"),
  /** Puts a kept copy back (the current file is kept first). */
  gameinfoRestore: (name: string) => call<GameInfoRestored>("gameinfo_restore", { name }),
  /** Opens gameinfo.gi in a text editor. */
  gameinfoOpen: () => call<void>("gameinfo_open"),
  /** Asks Steam to verify Deadlock's files (puts back the original gameinfo.gi). */
  steamVerify: () => call<void>("steam_verify"),
  /** Stops the launch in progress before Steam is asked. */
  cancelLaunch: () => call<void>("cancel_launch"),
  /** Closes the running game; resolves to the number of processes ended. */
  stopGame: () => call<number>("stop_game"),
  setModsEnabledMany: (ids: string[], enabled: boolean) => call<LibraryState>("set_mods_enabled_many", { ids, enabled }),
  removeMods: (ids: string[]) => call<LibraryState>("remove_mods", { ids }),

  // library
  getLibrary: () => call<LibraryState>("get_library"),
  lookAtMods: () => call<LibraryState>("look_at_mods"),
  setModEnabled: (id: string, enabled: boolean) =>
    call<LibraryState>("set_mod_enabled", { id, enabled }),
  setAllEnabled: (enabled: boolean) => call<LibraryState>("set_all_enabled", { enabled }),
  /** Which of a mod's VPKs are used, all at once (one entry per file, at least one on). */
  setUnitSelection: (id: string, enabled: boolean[]) => call<LibraryState>("set_unit_selection", { id, enabled }),
  moveUnit: (id: string, from: number, to: number) => call<LibraryState>("move_unit", { id, from, to }),
  setUnitEnabled: (id: string, unit: number, enabled: boolean) =>
    call<LibraryState>("set_unit_enabled", { id, unit, enabled }),
  /** Fix outdated mods, keep their original files, or ask again. */
  setFixChoice: (ids: string[], choice: FixChoice) => call<LibraryState>("set_fix_choice", { ids, choice }),
  reorderMods: (order: string[]) => call<LibraryState>("reorder_mods", { order }),
  removeMod: (id: string) => call<LibraryState>("remove_mod", { id }),
  removeAllMods: () => call<LibraryState>("remove_all_mods"),
  patchMod: (id: string, patch: { name?: string; hero?: string; notes?: string }) =>
    call<LibraryState>("patch_mod", { id, patch }),
  selectHeroSkin: (hero: string, modId: string | null) =>
    call<LibraryState>("select_hero_skin", { hero, modId }),
  /** What a skin shares with each of its hero's skins that are on. */
  skinOverlaps: (id: string) => call<SkinOverlap[]>("skin_overlaps", { id }),
  /** Switches a skin on beside the others: above or below them in the load order, or where it stands. */
  addSkin: (id: string, onTop: boolean | null) => call<LibraryState>("add_skin", { id, onTop }),
  // sharing a profile
  shareProfile: (id: string) => call<SharedCode>("share_profile", { id }),
  shareSave: (id: string, folder: string) => call<string>("share_save", { id, folder }),
  shareOpen: (text: string | null, path: string | null) => call<SharedOpened>("share_open", { text, path }),
  shareImport: (text: string, name: string) => call<ShareImported>("share_import", { text, name }),
  /** The skins shuffled at every modded launch, by hero key. */
  shuffleGet: () => call<{ heroes: Record<string, string[]> }>("shuffle_get"),
  shuffleSet: (hero: string, mods: string[]) => call<{ heroes: Record<string, string[]> }>("shuffle_set", { hero, mods }),
  /** `ownLook`: each hero's own look takes turns with the skins. */
  shuffleAll: (on: boolean, ownLook: boolean) => call<{ heroes: Record<string, string[]> }>("shuffle_all", { on, ownLook }),
  modFiles: (id: string) => call<UnitFiles[]>("mod_files", { id }),
  /** The maps a mod brings, by the name the game knows them by. */
  modMaps: (id: string) => call<string[]>("mod_maps", { id }),
  importFiles: (paths: string[]) => call<ImportOutcome>("import_files", { paths }),
  /** "Add local mod": what the chosen files and folders hold. */
  previewLocalMod: (paths: string[]) => call<LocalPreview>("preview_local_mod", { paths }),
  /** "Add local mod": adds them with the details from the form. */
  addLocalMod: (request: LocalModRequest) => call<ImportOutcome>("add_local_mod", { request }),
  /** "Replace files" on a mod added from files (refused while Deadlock runs). */
  replaceLocalMod: (request: ReplaceRequest) => call<LibraryState>("replace_local_mod", { request }),
  importUnmanaged: (files: string[]) => call<TakenOver>("import_unmanaged", { files }),
  /** The VPKs DCMM did not put in the addons folder, with what is known about each. */
  listUnmanaged: () => call<UnmanagedFile[]>("list_unmanaged"),
  /** Deletes such VPKs with their chunk files (cannot be undone). */
  deleteUnmanaged: (files: string[]) => call<LibraryState>("delete_unmanaged", { files }),
  /** Shows such a VPK, selected, in the file manager. */
  revealUnmanaged: (file: string) => call<void>("reveal_unmanaged", { file }),
  /** Shows a mod's VPK in the game's addons folder, selected. */
  revealDeployed: (id: string) => call<void>("reveal_deployed", { id }),
  /** Saves the VPKs of a mod that are on as one file. */
  saveVpk: (id: string, path: string) => call<{ files: number; size: number; covered: number }>("save_vpk", { id, path }),
  /** Writes the library as a Mod Interchange bundle in a new folder inside `destination`. */
  exportInterchange: (destination: string, profiles: boolean, crosshairs: boolean) =>
    call<ExportSummary>("export_interchange", { destination, profiles, crosshairs }),
  /** Opens a bundle folder DCMM wrote. */
  openExportFolder: (path: string) => call<void>("open_export_folder", { path }),
  /** What a Mod Interchange bundle (its folder or mod-interchange.json) holds. */
  previewInterchange: (path: string) => call<ImportPreview>("preview_interchange", { path }),
  /** Imports the chosen mods (and profiles, crosshairs) of a bundle; refused while Deadlock runs. */
  importInterchange: (path: string, options: ImportOptions) => call<ImportDone>("import_interchange", { path, options }),
  inspectVpk: (path: string) => call<VpkReport>("inspect_vpk", { path }),

  // profiles
  createProfile: (name: string, copyFrom: string | null, activate: boolean, description: string | null = null) =>
    call<LibraryState>("create_profile", { name, copyFrom, activate, description }),
  editProfile: (id: string, name: string, description: string) => call<LibraryState>("edit_profile", { id, name, description }),
  deleteProfile: (id: string) => call<LibraryState>("delete_profile", { id }),
  setActiveProfile: (id: string) => call<LibraryState>("set_active_profile", { id }),
  /** All groups of the active profile, in their order. */
  groupsSet: (groups: ModGroup[]) => call<LibraryState>("groups_set", { groups }),
  /** Gives another profile the groups of the active one. */
  groupsCopy: (to: string) => call<LibraryState>("groups_copy", { to }),

  // GameBanana
  gbList: (query: GbQuery) => call<GbPage>("gb_list", { query }),
  gbDetails: (model: string, id: number) => call<GbDetails>("gb_details", { model, id }),
  gbCollections: (query: { page: number; perPage?: number; sort: GbSort; search: string | null }) => call<GbCollectionPage>("gb_collections", { query }),
  gbCollection: (id: number) => call<GbCollection>("gb_collection", { id }),
  gbCollectionItems: (id: number, page: number) => call<GbCollectionItems>("gb_collection_items", { id, page }),
  /** Download counts by id, for up to 200 submissions of one section. */
  gbFacts: (model: string, ids: number[]) => call<Record<string, GbFacts>>("gb_facts", { model, ids }),
  gbTop: () => call<GbTopSub[]>("gb_top"),
  gbAuthor: (id: number) => call<GbAuthor>("gb_author", { id }),
  gbUpdates: (model: string, id: number) => call<GbUpdateNotes>("gb_updates", { model, id }),
  gbPosts: (model: string, id: number, page: number) => call<GbPostPage>("gb_posts", { model, id, page }),
  gbCategories: (model: GbModel) => call<GbCategory[]>("gb_categories", { model }),

  // giving a local mod its GameBanana page
  linkSuggest: (id: string) => call<LinkSuggestion>("link_suggest", { id }),
  gbParseUrl: (text: string) => call<ItemRef | null>("gb_parse_url", { text }),
  linkCompare: (id: string, model: string, itemId: number) =>
    call<CompareReport>("link_compare", { id, model, itemId }),
  linkCompareCancel: () => call<void>("link_compare_cancel"),
  linkMod: (id: string, model: string, itemId: number) =>
    call<LibraryState>("link_mod", { id, model, itemId }),
  unlinkMod: (id: string) => call<LibraryState>("unlink_mod", { id }),

  // plugins
  plugins: () => call<Plugin[]>("plugins_list"),
  /** What is in a package; nothing is kept. */
  pluginLook: (path: string) => call<PluginPackage>("plugin_look", { path }),
  /** Adds the package that was looked at. `seen` is what was shown of it. */
  pluginAdd: (path: string, seen: PluginManifest) => call<Plugin[]>("plugin_add", { path, seen }),
  pluginEnable: (id: string, on: boolean) => call<Plugin[]>("plugin_enable", { id, on }),
  pluginRemove: (id: string) => call<Plugin[]>("plugin_remove", { id }),
  pluginKept: (id: string) => call<Record<string, unknown>>("plugin_kept", { id }),
  pluginKeep: (id: string, value: unknown) => call<void>("plugin_keep", { id, value }),
  /** Asks one of the hosts a plugin named. */
  pluginFetch: async (id: string, asked: PluginAsked) => {
    const packed = await bytesOf("plugin_fetch", { id, asked });
    const length = new DataView(packed).getUint32(0, true);
    const about = JSON.parse(new TextDecoder().decode(new Uint8Array(packed, 4, length))) as { status: number; type: string };
    return { ...about, bytes: packed.slice(4 + length) };
  },
  /** The game's own files of a kind, for a plugin that may read them. */
  pluginGameFiles: (id: string, kind: string, folder: string) => call<{ path: string; size: number }[]>("plugin_game_files", { id, kind, folder }),
  pluginGameFile: (id: string, path: string) => bytesOf("plugin_game_file", { id, path }),
  /** Adds a mod that a plugin made: the bytes of a VPK. */
  pluginAddMod: (id: string, name: string, bytes: Uint8Array) => {
    const about = new TextEncoder().encode(JSON.stringify({ id, name }));
    const packed = new Uint8Array(4 + about.length + bytes.length);
    new DataView(packed.buffer).setUint32(0, about.length, true);
    packed.set(about, 4);
    packed.set(bytes, 4 + about.length);
    return call<ImportOutcome>("plugin_add_mod", packed);
  },

  // other mod sites
  sites: () => call<Site[]>("sites_list"),
  /** What a site says about itself; nothing is kept. */
  siteLook: (url: string) => call<Site>("site_look", { url }),
  /** Adds the site that was looked at. `hosts` are the addresses that were shown. */
  siteAdd: (url: string, hosts: string[]) => call<Site[]>("site_add", { url, hosts }),
  siteRefresh: (key: string) => call<Site>("site_refresh", { key }),
  siteSet: (key: string, change: { enabled?: boolean; trusted?: boolean }) => call<Site[]>("site_set", { key, ...change }),
  siteRemove: (key: string) => call<Site[]>("site_remove", { key }),
  siteMods: (key: string, search: SiteSearch, from: number, count: number) => call<SiteFound>("site_mods", { key, search, from, count }),
  siteMod: (key: string, id: string) => call<SiteMod>("site_mod", { key, id }),
  /** Its earlier versions, to read about; `mark`: the page after the one that gave it. */
  siteVersions: (key: string, id: string, mark: string | null) => call<SiteVersions>("site_versions", { key, id, mark }),
  /** `parts`: chosen from what the author offers; the files they are in are fetched unless they are there. */
  siteInstall: (key: string, id: string, files: string[], parts: string[] | null = null) => call<DownloadItem[]>("site_install", { key, id, files, parts }),

  // downloads and updates
  listDownloads: () => call<DownloadItem[]>("list_downloads"),
  downloadMod: (request: DownloadRequest) => call<DownloadItem[]>("download_mod", { request }),
  cancelDownload: (id: string) => call<DownloadItem[]>("cancel_download", { id }),
  /** `unscanned`: also when GameBanana has no scan result for it. */
  retryDownload: (id: string, unscanned = false) => call<DownloadItem[]>("retry_download", { id, unscanned }),
  /** Stops a download and keeps what arrived; `resumeDownload` continues from there. */
  pauseDownload: (id: string) => call<DownloadItem[]>("pause_download", { id }),
  resumeDownload: (id: string) => call<DownloadItem[]>("resume_download", { id }),
  clearDownloads: () => call<DownloadItem[]>("clear_downloads"),
  checkUpdates: () => call<UpdateCheck>("check_updates"),
  /** Updates a mod (all of its files with a newer upload, or only `file`, by key); every mod when `id` is null. */
  updateMods: (id: string | null, file: string | null = null) => call<DownloadItem[]>("update_mods", { id, file }),
  /** Puts one of a mod's files in use; the files it replaces are switched off. */
  useModFile: (id: string, file: string) => call<LibraryState>("use_mod_file", { id, file }),
  /** Takes one of a mod's files out of use (another stays in use). */
  restModFile: (id: string, file: string) => call<LibraryState>("rest_mod_file", { id, file }),
  /** Removes one of a mod's files with its VPKs. */
  removeModFile: (id: string, file: string) => call<LibraryState>("remove_mod_file", { id, file }),
  /** Skips a mod's update until the author publishes a newer file. */
  skipUpdate: (id: string) => call<LibraryState>("skip_update", { id }),
  /** The newer files of the selected mods. */
  updateSelected: (ids: string[]) => call<DownloadItem[]>("update_mods", { id: null, ids }),

  // troubleshooting
  crashDumps: () => call<CrashDumps>("crash_dumps"),
  showCrashDump: () => call<void>("show_crash_dump"),
  supportBundle: (folder: string, withDump: boolean) => call<SupportBundle>("support_bundle", { folder, withDump }),
  showBundle: (path: string) => call<void>("show_bundle", { path }),
  /** `folder` null: the Downloads folder. */
  reportProblem: (problem: Problem, folder: string | null, withDump: boolean) => call<SupportBundle>("report_problem", { problem, folder, withDump }),
  /** DCMM itself crashed, or something in it broke; null: all is well, or it was answered. */
  ownEnding: () => call<Ending | null>("own_ending"),
  ownEndingAnswered: () => call<void>("own_ending_answered"),

  // the lists on DCMM's own server
  commonsState: () => call<CommonsState>("commons_state"),
  commonsVotes: (files: number[]) => call<Record<number, Votes>>("commons_votes", { files }),
  /** `kind` null: takes back what was said. */
  commonsSay: (about: AboutFile, kind: HowItWorks | null) => call<{ votes: Votes; said: Record<number, Said> }>("commons_say", { about, kind }),
  commonsTakeBack: () => call<Record<number, Said>>("commons_take_back"),

  // network
  networkState: () => call<NetworkState>("network_state"),
  /** password: null keeps the saved one, "" removes it. */
  networkSave: (proxy: ProxySettings, password: string | null) => call<Settings>("network_save", { proxy, password }),
  networkTest: (proxy: ProxySettings, password: string | null) => call<number>("network_test", { proxy, password }),
  networkCheck: () => call<Finding[]>("network_check"),
  networkServers: () => call<ServerTime[]>("network_servers"),

  // storage
  storageState: () => call<StorageState>("storage_state"),
  storageCheck: (folder: string) => call<Omit<MoveCheck, "picked">>("storage_check", { folder }),
  /** null: back into DCMM's data folder. */
  storageMove: (folder: string | null) => call<MoveResult>("storage_move", { folder }),
  storageMoveCancel: () => call<void>("storage_move_cancel"),
  /** null: look in the known place again. */
  storageFind: (folder: string | null) => call<LibraryState>("storage_find", { folder }),
  storageForget: () => call<LibraryState>("storage_forget"),
  storageClear: (kind: string) => call<StorageState>("storage_clear", { kind }),
  redeploy: () => call<LibraryState>("redeploy"),
  reinstallPlan: () => call<ReinstallRow[]>("reinstall_plan"),
  reinstallMods: (ids: string[]) => call<DownloadItem[]>("reinstall_mods", { ids }),

  // backups
  listBackups: () => call<Backups>("list_backups"),
  createSnapshot: (label: string) => call<Backups>("create_snapshot", { label }),
  restoreSnapshot: (id: string) => call<LibraryState>("restore_snapshot", { id }),
  deleteSnapshot: (id: string) => call<Backups>("delete_snapshot", { id }),
  restoreModBackup: (id: string) => call<LibraryState>("restore_mod_backup", { id }),
  deleteModBackup: (id: string) => call<Backups>("delete_mod_backup", { id }),

  // crosshair and autoexec
  readAutoexec: () => call<Autoexec>("read_autoexec"),
  saveAutoexec: (content: string) => call<Autoexec>("save_autoexec", { content }),
  /** Maps autoexec.cfg loads at every start of the game. */
  /** The saved background picture as a data URL, if there is one. */
  backgroundGet: () => call<string | null>("background_get"),
  /** Keeps a background picture: a JPEG as a data URL. */
  backgroundSet: (picture: string) => call<void>("background_set", { picture }),
  backgroundClear: () => call<void>("background_clear"),
  /** Fetches a picture from an https link, once; gives it back as a data URL. */
  backgroundFetch: (url: string) => call<string>("background_fetch", { url }),
  /** Which of these console names the installed game's files contain. */
  consoleKnown: (names: string[]) => call<ConsoleKnown>("console_known", { names }),
  perfState: () => call<PerfView>("perf_state"),
  /** Changes made outside DCMM become a config, or are left as they are. */
  perfOutside: (keep: boolean) => call<PerfView>("perf_outside", { keep }),
  /** Reads a shared text; nothing is kept or written. */
  perfRead: (text: string) => call<PerfReview>("perf_read", { text }),
  /** The configs in a gameinfo.gi, video.txt, .cfg or an archive. */
  perfReadFile: (path: string) => call<PerfChoice[]>("perf_read_file", { path }),
  /** The configs in a file of a GameBanana page: downloaded, read, deleted. */
  perfReadGb: (page: string, fileId: number, fileName: string, unscanned: boolean) => call<PerfChoice[]>("perf_read_gb", { page, fileId, fileName, unscanned }),
  perfAdd: (config: Partial<PerfConfig>) => call<PerfConfig>("perf_add", { config }),
  perfChange: (id: string, change: PerfChange) => call<PerfView>("perf_change", { id, change }),
  perfRemove: (id: string) => call<PerfView>("perf_remove", { id }),
  /** null: none, the game's own settings. */
  perfUse: (id: string | null) => call<PerfView>("perf_use", { id }),
  perfAgain: () => call<PerfView>("perf_again"),
  /** What was done with the configs, newest first. */
  perfHistory: () => call<PerfStep[]>("perf_history"),
  /** Takes the last step back. */
  perfUndo: () => call<PerfView>("perf_undo"),
  /** Gives a config back as it was before a step. */
  perfBack: (step: string) => call<PerfView>("perf_back", { step }),
  /** The video settings the game has now, without those about the screen. */
  perfVideoOwn: () => call<PerfSetting[]>("perf_video_own"),
  /** Video settings changed in the game: keep them, or write the config's again. */
  perfVideoAnswer: (names: string[], keep: boolean) => call<PerfView>("perf_video_answer", { names, keep }),
  /** Puts the player's own video.txt back. */
  perfVideoRestore: () => call<PerfView>("perf_video_restore"),
  perfRows: (id: string) => call<PerfRows>("perf_rows", { id }),
  perfText: (id: string) => call<string>("perf_text", { id }),
  autoexecMaps: () => call<string[]>("autoexec_maps"),
  autoexecMapsOff: () => call<Autoexec>("autoexec_maps_off"),
  crosshairView: () => call<CrosshairView>("crosshair_view"),
  applyCrosshair: (crosshair: Crosshair) => call<CrosshairView>("apply_crosshair", { crosshair }),
  removeCrosshair: () => call<CrosshairView>("remove_crosshair"),
  crosshairCode: (crosshair: Crosshair) => call<string>("crosshair_code", { crosshair }),
  parseCrosshair: (code: string) => call<Crosshair>("parse_crosshair", { code }),

  // servers and stats
  communityServers: () => call<CommunityServer[]>("community_servers"),
  /** `fresh`: cards are read again even if that was a moment ago. */
  queryServers: (addresses: string[], fresh = false) => call<ServerStatus[]>("query_servers", { addresses, fresh }),
  /** Reads the card of a server again. */
  serverCard: (address: string) => call<ServerCard>("server_card", { address }),
  /** Closes Deadlock, so that it can be started for a server. */
  closeForServer: () => call<void>("close_for_server"),
  /** The address in what somebody typed; it says why when it is none. */
  serverAddress: (text: string) => call<string>("server_address", { text }),
  /** `withMods`: puts the mods in place first, when the server's map is a mod. */
  /** Which files a server needs its players to have; null when it does not say. */
  serverNeeds: (address: string) => call<ServerNeeds | null>("server_needs", { address }),
  /** Those that run another version of the game than the one here. */
  serversOfOtherVersions: (addresses: string[]) => call<string[]>("servers_of_other_versions", { addresses }),
  /** `anyway`: names of files that may be another build than the server's. */
  fetchServerFiles: (address: string, anyway: string[]) => call<void>("fetch_server_files", { address, anyway }),
  cancelServerFiles: () => call<void>("cancel_server_files"),
  serverFilesKept: () => call<{ files: number; bytes: number }>("server_files_kept"),
  clearServerFiles: () => call<number>("clear_server_files"),
  /** `files`: the server has files of its own, so the game looks into their folders. */
  /** `name`: for the message when the server turns the game away. `askedAt`:
   *  where it was asked for its files; its card's address, if it has one. */
  connectServer: (address: string, name: string, password: string | null, withMods: boolean, files: boolean, askedAt: string) =>
    call<void>("connect_server", { address, name, password, withMods, files, askedAt }),
  /** A server with a card left the list: what that brought is not used any more. */
  forgetServer: (address: string) => call<void>("forget_server", { address }),
  serverPlayers: (address: string) => call<ServerPlayer[]>("server_players", { address }),
  playableMaps: () => call<PlayableMaps>("playable_maps"),
  /** The fonts a mod brings, and whether the game has them. */
  modFonts: (id: string) => call<ModFont[]>("mod_fonts", { id }),
  modFontBytes: (id: string, file: string) => bytesOf("mod_font_bytes", { id, file }),
  setModFonts: (id: string, on: boolean) => call<LibraryState>("set_mod_fonts", { id, on }),
  previewModels: (id: string) => call<PreviewModel[]>("preview_models", { id }),
  /** The model of a hero as the game has it. */
  previewHero: (hero: string) => call<PreviewModel[]>("preview_hero", { hero }),
  /** A model with everything on it, as the bytes `readScene` takes apart.
   *  `plain`: a skin with changed colors as it was before. */
  previewScene: (from: PaintFrom, path: string, look: number, shownWith: PreviewWith, plain: boolean) => bytesOf("preview_scene", { from, path, look, with: shownWith, plain }),
  /** The animations a model can be shown in; `only`: which of these it has. */
  previewMoves: (from: PaintFrom, path: string, shownWith: PreviewWith, plain: boolean, only: string[] = []) => call<Moves>("preview_moves", { from, path, with: shownWith, plain, only }),
  /** Pictures DCMM made of mods that have none. */
  covers: () => call<{ modId: string; mark: string; picture: string }[]>("covers"),
  coverSave: (modId: string, mark: string, picture: string) => call<void>("cover_save", { modId, mark, picture }),
  /** One of them, as the bytes `readMotion` takes apart. */
  previewMove: (from: PaintFrom, path: string, shownWith: PreviewWith, plain: boolean, clip: string) => bytesOf("preview_move", { from, path, with: shownWith, plain, clip }),
  /** The effects a model shows by itself, as the bytes `readEffects` takes apart. */
  previewEffects: (from: PaintFrom, path: string, shownWith: PreviewWith, plain: boolean, of: EffectsOf = {}) => bytesOf("preview_effects", { from, path, with: shownWith, plain, ...of }),
  /** The effects a hero can be shown with, ability by ability; none for other models. */
  previewChoices: (from: PaintFrom, path: string, shownWith: PreviewWith, plain: boolean) => call<EffectChoices[]>("preview_choices", { from, path, with: shownWith, plain }),
  /** Makes a skin with other colors or fewer parts; `EVENTS.painting` says how far it is. */
  paintSkin: (request: PaintRequest) => call<MadeMod>("paint_skin", { request }),
  /** The pictures of a hero as the game has them, or as a mod shows them. */
  heroPictures: async (hero: string, id: string | null) => readPictures(await bytesOf("hero_pictures", { hero, id })),
  saveHeroPictures: (request: PicturesRequest) => call<MadeMod>("save_hero_pictures", { request }),
  /** The sounds of a hero; `id`: a mod with some of them that is to be changed. */
  heroSounds: (hero: string, id: string | null) => call<HeroSoundList>("hero_sounds", { hero, id }),
  /** One of them: a mod's, or the game's. `audio` is an MP3 or a WAV. */
  heroSound: async (hero: string, id: string | null, path: string) => {
    const bytes = await bytesOf("hero_sound", { hero, id, path });
    const [looped, channels] = new Uint8Array(bytes, 0, 2);
    return { looped: looped === 1, channels: channels ?? 1, audio: bytes.slice(4) };
  },
  /** `packed`: made by packSounds. */
  saveHeroSounds: (packed: Uint8Array) => call<MadeMod>("save_hero_sounds", packed),
  /** The effects of a hero's abilities and weapon, with their colors. */
  heroEffects: (hero: string) => call<EffectGroup[]>("hero_effects", { hero }),
  /** Makes a mod with other colors for them; `EVENTS.painting` says how far it is. */
  saveHeroEffects: (request: EffectsRequest) => call<MadeMod>("save_hero_effects", { request }),
  getHeroes: () => call<Hero[]>("get_heroes"),
  /** `offers`: the heroes each player offers in the queue. */
  partyRate: (offers: number[][], days: number, minBadge: number | null) => call<PartyRating>("party_rate", { offers, days, minBadge }),
  getHeroStats: (days: number, minBadge: number | null, maxBadge: number | null) =>
    call<HeroStat[]>("get_hero_stats", { days, minBadge, maxBadge }),
  getPatches: () => call<Patch[]>("get_patches"),
};

// -- native dialogs ---------------------------------------------------------

/** In the browser preview, the interface checks can say what the next
 *  picker returns (`window.__dcmmNextPick`). */
function previewPick(): string[] | null {
  const w = window as unknown as { __dcmmNextPick?: string[] };
  const next = w.__dcmmNextPick ?? null;
  delete w.__dcmmNextPick;
  return next;
}

/** Folder picker; `null` when cancelled. */
export async function pickFolder(title: string): Promise<string | null> {
  if (!isTauri) {
    const next = previewPick();
    if (next) return next[0] ?? null;
    return window.prompt(`${title} (browser preview: type a path)`) || null;
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}

/** File picker for mod archives; empty when cancelled. */
export async function pickModFiles(): Promise<string[]> {
  if (!isTauri) return previewPick() ?? ["/preview/My Local Skin.vpk"];
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({
    multiple: true,
    title: "Choose mod files",
    filters: [{ name: "Mods (.vpk, .zip, .7z, .rar)", extensions: ["vpk", "zip", "7z", "rar"] }],
  });
  if (!picked) return [];
  return Array.isArray(picked) ? picked : [picked];
}

/** File picker for a bundle's mod-interchange.json; `null` when cancelled. */
/** File picker for a shared profile; `null` when cancelled. */
export async function pickProfileFile(): Promise<string | null> {
  if (!isTauri) return previewPick()?.[0] ?? null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ multiple: false, title: "Choose a shared profile", filters: [{ name: "Shared DCMM profile", extensions: ["json"] }] });
  return typeof picked === "string" ? picked : null;
}

/** File picker for a performance config; `null` when cancelled. */
export async function pickConfigFile(): Promise<string | null> {
  if (!isTauri) return previewPick()?.[0] ?? null;
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ multiple: false, title: "Choose a performance config", filters: [{ name: "gameinfo.gi, video.txt, .cfg or an archive with them", extensions: ["gi", "cfg", "txt", "vcfg", "zip", "7z", "rar"] }] });
  return typeof picked === "string" ? picked : null;
}

export async function pickInterchangeFile(): Promise<string | null> {
  if (!isTauri) {
    const next = previewPick();
    return next ? (next[0] ?? null) : "/preview/bundle/mod-interchange.json";
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({
    multiple: false,
    title: "Choose the bundle's mod-interchange.json",
    filters: [{ name: "Mod Interchange document", extensions: ["json"] }],
  });
  return typeof picked === "string" ? picked : null;
}

/** Asks where to save a picture; `null` when cancelled. */
export async function pickPicturePath(suggested: string): Promise<string | null> {
  if (!isTauri) return previewPick()?.[0] ?? `/preview/${suggested}`;
  const { save } = await import("@tauri-apps/plugin-dialog");
  return await save({ title: "Save your picture", defaultPath: suggested, filters: [{ name: "Picture", extensions: ["png"] }] });
}

/** Asks where to save a mod as one VPK; `null` when cancelled. */
export async function pickVpkPath(suggested: string): Promise<string | null> {
  if (!isTauri) {
    const next = previewPick();
    return next ? (next[0] ?? null) : `/preview/${suggested}`;
  }
  const { save } = await import("@tauri-apps/plugin-dialog");
  return await save({ title: "Save the mod as one VPK", defaultPath: suggested, filters: [{ name: "Valve pak", extensions: ["vpk"] }] });
}

/** File picker for a single .vpk; `null` when cancelled. */
export async function pickVpk(): Promise<string | null> {
  if (!isTauri) return previewPick()?.[0] ?? "/preview/sample_dir.vpk";
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({
    multiple: false,
    title: "Choose a .vpk file",
    filters: [{ name: "Valve pak", extensions: ["vpk"] }],
  });
  return typeof picked === "string" ? picked : null;
}

/** File picker for the package of a plugin; `null` when cancelled. */
export async function pickPlugin(): Promise<string | null> {
  if (!isTauri) return previewPick()?.[0] ?? "/preview/souls-diary.zip";
  const { open } = await import("@tauri-apps/plugin-dialog");
  const picked = await open({ multiple: false, title: "Choose a plugin", filters: [{ name: "Plugin", extensions: ["zip"] }] });
  return typeof picked === "string" ? picked : null;
}

type DropHandler = (event: { type: "enter" | "leave" | "drop"; paths: string[] }) => void;

/** Reports files dragged onto the window (Tauri only). */
export async function onFileDrop(handler: DropHandler): Promise<() => void> {
  if (!isTauri) return () => {};
  const { getCurrentWebview } = await import("@tauri-apps/api/webview");
  return getCurrentWebview().onDragDropEvent((event) => {
    const payload = event.payload;
    if (payload.type === "enter") handler({ type: "enter", paths: payload.paths });
    else if (payload.type === "drop") handler({ type: "drop", paths: payload.paths });
    else if (payload.type === "leave") handler({ type: "leave", paths: [] });
  });
}

// ---- the window itself ------------------------------------------------------
// The window has no native frame; the title bar in components/TitleBar.tsx
// draws its own buttons and calls these. In the browser preview they do
// nothing.

export type WindowAction = "minimize" | "toggleMaximize" | "close";

export async function windowAction(action: WindowAction): Promise<void> {
  if (!isTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const win = getCurrentWindow();
  if (action === "minimize") await win.minimize();
  else if (action === "toggleMaximize") await win.toggleMaximize();
  else await win.close();
}

/** Reports whether the window is maximized, now and after every resize. */
export async function onMaximizedChange(handler: (maximized: boolean) => void): Promise<() => void> {
  if (!isTauri) return () => {};
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const win = getCurrentWindow();
  const report = () =>
    win
      .isMaximized()
      .then(handler)
      .catch((raw: unknown) => tell({ command: "window.isMaximized", ms: 0, error: toAppError(raw, "window.isMaximized") }));
  report();
  return win.onResized(report);
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // quiet: the old way is tried, for a window without permission for the clipboard.
    const area = document.createElement("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand("copy");
    area.remove();
    return ok;
  }
}

/** What to say about something that went wrong. */
export function describeError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
