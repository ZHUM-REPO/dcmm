// Application state. Pages read from here and call the actions below; every
// action that can fail reports through a toast and the log file.

import { create } from "zustand";
import { api, AppError, EVENTS, on, setCommandTracing } from "../lib/api";
import { upToDateLine } from "../lib/appUpdate";
import { formatBytes, heroKey, plural } from "../lib/format";
import type { Covers } from "../lib/covers";
import { effectsOf } from "../lib/health";
import { buildDownloadRequest } from "../lib/install";
import { gameWatch, launchTiming } from "../lib/launchTiming";
import { NO_NARROWING, type Narrowing } from "../lib/storeFilter";
import { newerOf, planWhatsNew, releasesUpTo, type Release } from "../lib/changelog";
import { logger } from "../lib/log";
import { readBackdropOptions, saveBackdropOptions, type BackdropOptions } from "../lib/backdrop";
import { parseChanges, type ShortcutChanges } from "../lib/shortcuts";
import { readPref, writePref } from "../lib/prefs";
import { applyNsfwBlur, isMature, itemKey, veilOf, type NsfwChoice } from "../lib/mature";
import { applyTheme, DEFAULT_THEME, findTheme, parseTheme, type Theme } from "../lib/themes";
import type {
  SkinOverlap,
  SteamStep,
  AppUpdateStatus,
  CrashReport,
  DownloadItem,
  Follow,
  DownloadRequest,
  FixChoice,
  GameStatus,
  GameUpdate,
  GbModel,
  GbSort,
  GbSummary,
  InstalledMod,
  LaunchProgress,
  LibraryState,
  ModSearch,
  OneClick,
  Player,
  Profile,
  SearchChanged,
  Settings,
  ToastMessage,
} from "../lib/types";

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
  | "settings";

export type SettingsSection = "game" | "launch" | "mods" | "store" | "content" | "application" | "discord" | "network" | "shortcuts" | "storage" | "backups" | "logging" | "information";
export type LibraryView = "grid" | "list";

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
export interface CollectionsView {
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

const STORE_SORTS: GbSort[] = ["default", "newest", "updated", "likes", "views", "downloads", "oldest", "name", "nameReverse", "comments", "latestComment"];

/** Section, sort order and category also survive a restart; the search text
 *  and the page number are for the running session only. */
/** Whether an order was remembered from the last run. Without one, the
 *  store starts with the default order from the settings. */
let sortRemembered = false;

export type StoreView = "grid" | "list";

function rememberedStoreFilters(): StoreFilters {
  const filters = { ...DEFAULT_STORE_FILTERS };
  const raw = readPref("store-filters");
  if (!raw) return filters;
  try {
    const saved = JSON.parse(raw) as Partial<StoreFilters>;
    if (saved.model === "Mod" || saved.model === "Sound" || saved.model === "Wip") filters.model = saved.model;
    // The Maps tab is the Mods section narrowed to one category, found by name when the store opens.
    if (saved.maps === true && filters.model === "Mod") filters.maps = true;
    if (saved.sort && STORE_SORTS.includes(saved.sort)) {
      filters.sort = saved.sort;
      sortRemembered = true;
    }
    if (typeof saved.rootId === "number" && saved.rootId > 0) filters.rootId = saved.rootId;
    if (filters.rootId !== null && typeof saved.subId === "number" && saved.subId > 0) filters.subId = saved.subId;
    if (filters.maps) Object.assign(filters, { rootId: null, subId: null });
    // The ticked categories and heroes are a lasting choice; "NSFW only" and
    // the date filters are for the session.
    const names = (value: unknown) => (Array.isArray(value) ? value.filter((v): v is string => typeof v === "string").slice(0, 100) : []);
    // Until 0.17.0 the ticks could only leave out, under other names.
    const old = (saved.narrow ?? {}) as { hideCategories?: unknown; hideHeroes?: unknown };
    filters.narrow = {
      ...NO_NARROWING,
      categories: names(saved.narrow?.categories ?? old.hideCategories),
      heroes: names(saved.narrow?.heroes ?? old.hideHeroes),
      mode: saved.narrow?.mode === "include" ? "include" : "exclude",
      hideOutdated: saved.narrow?.hideOutdated === true,
    };
  } catch (error) {
    logger.debug("the remembered store filters could not be read", error);
  }
  return filters;
}

/** A GameBanana mod or sound the user saved, as it looked when last seen. */
export interface Favorite extends GbSummary {
  /** When it was saved (ms), for "most recently saved first". */
  savedAt: number;
}

/** Reads the saved NSFW choices, dropping anything that is not one. */
function parseNsfwChoices(raw: unknown): Record<string, NsfwChoice> {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
  const out: Record<string, NsfwChoice> = {};
  for (const [key, value] of Object.entries(raw as Record<string, unknown>).slice(0, 2000)) {
    if (/^[A-Za-z]+:\d+$/.test(key) && (value === "show" || value === "hide")) out[key] = value;
  }
  return out;
}

function saveNsfwChoices(choices: Record<string, NsfwChoice>): void {
  api.storeSet("nsfw-choices", choices).catch((error: unknown) => logger.error("the NSFW choices could not be saved", error));
}

/** More than this many favorites are refused (the saved list has a size limit). */
export const MAX_FAVORITES = 1000;
const sameItem = (a: { model: string; id: number }, b: { model: string; id: number }) => a.model === b.model && a.id === b.id;

/** Reads the saved favorites, dropping anything that is not one. */
function parseFavorites(stored: unknown): Favorite[] {
  if (!Array.isArray(stored)) return [];
  const out: Favorite[] = [];
  for (const raw of stored) {
    const f = raw as Partial<Favorite> | null;
    if (!f || typeof f.id !== "number" || typeof f.model !== "string" || typeof f.name !== "string") continue;
    if (out.some((o) => sameItem(o, f as Favorite))) continue;
    out.push({
      id: f.id,
      model: f.model,
      name: f.name,
      profileUrl: typeof f.profileUrl === "string" ? f.profileUrl : "",
      thumbnail: typeof f.thumbnail === "string" ? f.thumbnail : null,
      images: Array.isArray(f.images) ? f.images.filter((i): i is string => typeof i === "string").slice(0, 1) : [],
      audioUrl: typeof f.audioUrl === "string" ? f.audioUrl : null,
      author: typeof f.author === "string" ? f.author : null,
      authorAvatar: null,
      likes: Number(f.likes) || 0,
      views: Number(f.views) || 0,
      dateAdded: Number(f.dateAdded) || 0,
      dateModified: Number(f.dateModified) || 0,
      dateUpdated: Number(f.dateUpdated) || 0,
      nsfw: !!f.nsfw,
      nsfwLikely: !!f.nsfwLikely,
      hasFiles: f.hasFiles !== false,
      rootCategory: typeof f.rootCategory === "string" ? f.rootCategory : null,
      category: typeof f.category === "string" ? f.category : null,
      hero: typeof f.hero === "string" ? f.hero : null,
      comments: Number(f.comments) || 0,
      devState: typeof f.devState === "string" ? f.devState : null,
      progress: typeof f.progress === "number" ? f.progress : null,
      savedAt: Number(f.savedAt) || 0,
    });
  }
  return out;
}

/** What is kept of a mod when it is saved: one picture is enough for a card. */
function asFavorite(mod: GbSummary, savedAt: number): Favorite {
  return {
    id: mod.id,
    model: mod.model,
    name: mod.name,
    profileUrl: mod.profileUrl,
    thumbnail: mod.thumbnail,
    images: mod.images.slice(0, 1),
    audioUrl: mod.audioUrl,
    author: mod.author,
    authorAvatar: null,
    likes: mod.likes,
    views: mod.views,
    dateAdded: mod.dateAdded,
    dateModified: mod.dateModified,
    dateUpdated: mod.dateUpdated,
    nsfw: mod.nsfw,
    nsfwLikely: mod.nsfwLikely,
    hasFiles: mod.hasFiles,
    rootCategory: mod.rootCategory,
    category: mod.category,
    hero: mod.hero,
    comments: mod.comments ?? 0,
    devState: mod.devState ?? null,
    progress: mod.progress ?? null,
    savedAt,
  };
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

/** Before a launch with mods: switched-on mods that DCMM could fix are
 *  offered a fix. False when the user cancels. */
async function askAboutOutdatedMods(get: () => AppStore): Promise<boolean> {
  const { library } = get();
  const on = new Set(activeProfile(library).entries.filter((e) => e.enabled).map((e) => e.modId));
  const fixable = library.health.filter((h) => h.status === "fixable" && on.has(h.modId));
  if (fixable.length === 0) return true;
  const names = fixable.map((h) => `"${library.mods.find((m) => m.id === h.modId)?.name ?? h.modId}"`);
  const listed = names.length <= 3 ? names.join(", ") : `${names.slice(0, 3).join(", ")} and ${names.length - 3} more`;
  const answer = await get().choose({
    title: fixable.length === 1 ? "Fix an outdated mod first?" : `Fix ${fixable.length} outdated mods first?`,
    message: `${listed} ${fixable.length === 1 ? "was" : "were"} made for an older version of Deadlock, so in the game ${effectsOf(fixable)}. DCMM can fix this without changing the mod files. To stop this question for a mod, choose "Use original files" on its page.`,
    confirmLabel: "Fix and launch",
    altLabel: "Launch as they are",
  });
  if (answer === "cancel") {
    logger.info("launch with mods: cancelled at the question about outdated mods");
    return false;
  }
  if (answer === "alt") {
    logger.info(`launch with mods: ${plural(fixable.length, "outdated mod")} launched as they are`);
    return true;
  }
  return get().setFixChoice(
    fixable.map((h) => h.modId),
    "fix",
  );
}

/** With an update waiting, Steam installs it before the game starts. That can
 *  put gameinfo.gi back after DCMM has just switched the mods on, and the
 *  game opens without them. */
async function askAboutSteamUpdate(get: () => AppStore): Promise<boolean> {
  await get().refreshGameUpdate();
  const { state } = get().gameUpdate;
  if (state === "none") return true;
  const answer = await get().choose({
    title: state === "running" ? "Steam is updating Deadlock" : "Steam has an update for Deadlock",
    message: "Steam finishes the update before the game starts, and an update can switch your mods off: the game would open without them. Let Steam finish first, then launch.",
    confirmLabel: "Open Steam's downloads",
    altLabel: "Launch anyway",
  });
  if (answer === "alt") {
    logger.info(`launch with mods: goes on although an update is ${state}`);
    return true;
  }
  logger.info(`launch with mods: not started, an update is ${state}`);
  if (answer === "confirm") await get().run("steam-downloads", () => api.openSteamDownloads());
  return false;
}

/** Two things keep Deadlock from starting where the player expects: a command
 *  in autoexec.cfg that loads a map, and mods that change maps. Both are asked
 *  about before a launch; `false`: do not launch. */
async function askAboutMaps(get: () => AppStore, modded: boolean): Promise<boolean> {
  // The question is a service: if the file cannot be read, the launch goes on.
  const maps = await api.autoexecMaps().catch((e: unknown) => {
    logger.warn("launch: autoexec.cfg could not be checked for maps", e);
    return [] as string[];
  });
  if (maps.length > 0) {
    const answer = await get().choose({
      title: "autoexec.cfg loads a map",
      message: `Your autoexec.cfg has the command "map ${maps[0]}"${maps.length > 1 ? ` and ${plural(maps.length - 1, "other map command")}` : ""}, so Deadlock opens that map at every start instead of its menu. Switching it off turns the line into a comment; the rest of the file stays as it is.`,
      confirmLabel: "Switch off and launch",
      altLabel: "Launch anyway",
    });
    if (answer === "cancel") {
      logger.info(`launch: cancelled at the question about ${maps.join(", ")} in autoexec.cfg`);
      return false;
    }
    if (answer === "confirm" && !(await get().run("autoexec", () => api.autoexecMapsOff(), "The map command in autoexec.cfg is off"))) return false;
    if (answer === "alt") logger.info(`launch: autoexec.cfg still loads ${maps.join(", ")}`);
  }
  if (!modded || !get().settings.mapModWarning) return true;
  const { library } = get();
  const on = new Set(activeProfile(library).entries.filter((e) => e.enabled).map((e) => e.modId));
  const mods = library.mods.filter((m) => m.kind === "map" && on.has(m.id));
  if (mods.length === 0) return true;
  const one = mods.length === 1;
  const names = mods.map((m) => `"${m.name}"`);
  const listed = names.length <= 3 ? names.join(", ") : `${names.slice(0, 3).join(", ")} and ${names.length - 3} more`;
  const answer = await get().choose({
    title: one ? "A map mod is switched on" : `${mods.length} map mods are switched on`,
    message: `${listed} ${one ? "is a mod that changes or adds a map" : "are mods that change or add maps"}. ${one ? "It" : "They"} can cause trouble when you join a normal match.`,
    confirmLabel: one ? "Switch it off and launch" : "Switch them off and launch",
    altLabel: "Launch anyway",
    tickLabel: "Don't ask again",
    onTick: () => void get().saveSettings({ mapModWarning: false }),
  });
  if (answer === "cancel") {
    logger.info(`launch with mods: cancelled at the question about ${plural(mods.length, "map mod")}`);
    return false;
  }
  if (answer === "alt") {
    logger.info(`launch with mods: ${plural(mods.length, "map mod")} left on`);
    return true;
  }
  return get().setManyEnabled(
    mods.map((m) => m.id),
    false,
  );
}

/** Switching on a skin while its hero has another one on: says what both
 *  change and asks. `null` when no other skin is on. */
async function askAboutSkins(get: () => AppStore, set: (change: Partial<AppStore>) => void, id: string): Promise<SkinChoice | null> {
  const { library } = get();
  const mod = library.mods.find((m) => m.id === id);
  if (!mod?.hero || !isSkin(mod)) return null;
  const { hero } = mod;
  const key = heroKey(hero);
  const on = new Set(activeProfile(library).entries.filter((e) => e.enabled).map((e) => e.modId));
  const beside = library.mods.filter((m) => m.id !== id && on.has(m.id) && isSkin(m) && !!m.hero && heroKey(m.hero) === key);
  if (beside.length === 0) return null;
  // Not known (a file is missing, for example): the question comes all the same.
  const overlaps = await api.skinOverlaps(id).catch((error) => {
    logger.warn(`what "${mod.name}" shares with the hero's other skins could not be found out`, error);
    return [];
  });
  const others = beside.map((m) => ({ mod: m, overlap: overlaps.find((o) => o.modId === m.id) ?? null }));
  const choice = await new Promise<SkinChoice>((resolve) => {
    get().skinQuestion?.resolve({ what: "cancel" });
    set({ skinQuestion: { mod, hero, others, resolve } });
  });
  set({ skinQuestion: null });
  logger.info(
    `skins for ${hero}: "${mod.name}" beside ${others.map((o) => `"${o.mod.name}" (${o.overlap ? plural(o.overlap.files, "file") : "unknown"})`).join(", ")}: ${choice.what}${choice.what === "both" && choice.onTop !== null ? (choice.onTop ? ", the new one counts" : ", the others count") : ""}`,
  );
  return choice;
}

/** The one message after "Download all". */
function batchDone(batch: Batch, show: (modId: string) => void): [Toast["level"], string, Toast["action"]] {
  const { modName, size, arrived, off, modId } = batch;
  logger.info(`"${modName}": ${arrived} of ${size} files arrived, ${off} switched off`);
  const there = arrived === size ? `All ${size} files of "${modName}" are there.` : `${arrived} of ${size} files of "${modName}" are there.`;
  const rest = off === 0 ? "" : ` ${off === 1 ? "One changes" : `${off} change`} the same things as what is in use and ${off === 1 ? "is" : "are"} switched off.`;
  return [arrived === 0 ? "warning" : "success", there + rest, modId ? { label: "Choose", run: () => show(modId) } : undefined];
}

/** Before several mods are switched on together: asks once when a hero
 *  would then have more than one skin on. True to go ahead. */
async function askAboutHeroDoubles(get: () => AppStore, ids: string[]): Promise<boolean> {
  const { library } = get();
  const before = new Set(activeProfile(library).entries.filter((e) => e.enabled).map((e) => e.modId));
  const after = new Set([...before, ...ids]);
  const heroes = new Map<string, { hero: string; names: string[]; added: boolean }>();
  for (const mod of library.mods) {
    if (!after.has(mod.id) || !mod.hero || !isSkin(mod)) continue;
    const key = heroKey(mod.hero);
    const entry = heroes.get(key) ?? { hero: mod.hero, names: [], added: false };
    entry.names.push(mod.name);
    if (!before.has(mod.id)) entry.added = true;
    heroes.set(key, entry);
  }
  const doubled = [...heroes.values()].filter((h) => h.names.length > 1 && h.added);
  if (doubled.length === 0) return true;
  const quoted = (names: string[]) =>
    names.length <= 3 ? names.map((n) => `"${n}"`).join(", ") : `${names.slice(0, 3).map((n) => `"${n}"`).join(", ")} and ${names.length - 3} more`;
  const listed = doubled.slice(0, 3).map((h) => `${h.hero} (${quoted(h.names)})`);
  const rest = doubled.length > 3 ? ` and ${doubled.length - 3} more heroes` : "";
  const go = await get().ask({
    title: doubled.length === 1 ? `Two ${doubled[0].hero} skins would be on` : "Some heroes would have two skins on",
    message: `Afterwards ${doubled.length === 1 ? "this hero has" : "these heroes have"} more than one skin switched on: ${listed.join("; ")}${rest}. Where two skins change the same files, the one higher in the Mods Library wins. Settings > Mods can turn this question off.`,
    confirmLabel: `Enable ${plural(ids.length, "mod")}`,
  });
  logger.info(`hero conflict when enabling ${plural(ids.length, "selected mod")}: ${doubled.map((h) => `${h.hero} ${h.names.length}`).join(", ")}: ${go ? "enabled anyway" : "cancelled"}`);
  return go;
}

/** Counts launches, so an older one stops waiting when a newer one starts. */
let launchNo = 0;
/** One step of the search for a broken mod: runs it and shows the outcome. */
async function searchStep(get: () => AppStore, set: (state: Partial<AppStore>) => void, step: () => Promise<SearchChanged>): Promise<SearchChanged | null> {
  const changed = await get().run("search", step);
  if (!changed) return null;
  set({ search: changed.search });
  get().setLibrary(changed.library);
  const { search } = changed;
  if (search) logger.info(`search: ${search.answers} answer(s), ${search.culprits ? `over, ${search.culprits.length} found` : `${search.on.length} of ${search.mods.length} on`}`);
  return changed;
}

/** The questions before a launch are being asked. */
let askingToLaunch = false;
const sleep = (ms: number) => new Promise<void>((resolve) => window.setTimeout(resolve, ms));

/** What Steam does before the game opens, for the launch window. */
const STEAM_SAYS: Record<SteamStep, string> = {
  checking: "Steam is checking the game",
  updating: "Steam is installing an update of the game",
  shaders: "Steam is preparing shaders",
  installing: "Steam is installing what Deadlock needs",
  syncing: "Steam is synchronizing your settings",
  asking: "Steam is waiting for your answer",
  starting: "Steam is starting the game",
  failed: "Steam reports an error",
};

function launchSteps(modded: boolean, map: string | null): LaunchStep[] {
  const step = (id: LaunchStepId, label: string): LaunchStep => ({ id, label, state: "pending", detail: null });
  return [
    step("check", "Making sure Deadlock is closed"),
    step("gameinfo", modded ? "Switching mods on in gameinfo.gi" : "Switching mods off in gameinfo.gi"),
    ...(modded ? [step("apply", "Putting your mods into the addons folder")] : []),
    step("steam", "Asking Steam to start Deadlock"),
    step("wait", "Waiting for Deadlock to open"),
    ...(map ? [step("map", `Waiting for ${map} to be ready`)] : []),
  ];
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
export interface PreviewTarget {
  modId?: string;
  unit?: number;
  hero?: string;
  /** Opens with the colors, to change them. */
  colors?: boolean;
}

export interface ConfirmOptions {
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

export interface BootInfo {
  version: string;
  platform: string;
  dataDir: string;
  logDir: string;
  rarSupported: boolean;
  heroNames: string[];
}

/** Tail of the chain of settings saves (see saveSettings). */
let settingsQueue: Promise<unknown> = Promise.resolve();

const EMPTY_LIBRARY: LibraryState = {
  revision: 0,
  mods: [],
  profiles: { active: "default", profiles: [{ id: "default", name: "Default", createdAt: 0, entries: [] }] },
  deploy: null,
  conflicts: [],
  health: [],
  missing: [],
  place: { folder: "", standard: true, ready: true },
  applyError: null,
  waitingForGame: false,
};

const DEFAULT_SETTINGS: Settings = {
  gamePath: null,
  steamPath: null,
  launch: { skipIntro: false, console: false, consoleLog: false, highPriority: false, noController: false, noVsync: false, autoexec: false, renderer: "game", window: "game", own: [], withoutMods: true },
  autoApply: true,
  checkUpdatesOnStart: true,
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
  enableNewMods: true,
  makeCovers: true,
  heroConflictWarning: true,
  discord: { enabled: false, manager: true, hero: true, mods: true, texts: {} },
  liveView: false,
  serverPresets: [],
  skinsTogether: true,
  mapModWarning: true,
  crashCheck: true,
  storeMapsTab: false,
  outdatedBefore: "2026-10-16",
  storeScrolling: false,
  storeDefaultSort: "default",
  storeDownloadCounts: true,
  autoFixMods: false,
  combineTables: false,
};

const EMPTY_GAME: GameStatus = {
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
  /** Which part of the Settings page is open. */
  settingsSection: SettingsSection;
  /** Section, search, category, order and page of the Mods Store. */
  storeFilters: StoreFilters;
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
  /** The "What's new" window, when open. */
  whatsNew: WhatsNewView | null;
  /** Deadlock crashed and the player has not answered yet. */
  crash: CrashReport | null;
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

  setAppUpdate: (status: AppUpdateStatus) => void;
  /** Looks for a newer DCMM now. */
  checkAppUpdate: () => Promise<void>;
  /** Closes DCMM and installs the downloaded update. */
  /** Closes the bar; the version is installed at the next start. */
  putOffAppUpdate: () => void;
  installAppUpdate: () => Promise<void>;
  toast: (level: ToastMessage["level"], message: string, action?: ToastMessage["action"]) => void;
  dismissToast: (id: number) => void;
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
  setCustomThemes: (themes: Theme[]) => Promise<void>;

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
  /** Download counts by "Model:id", remembered for a day. */
  downloadCounts: Record<string, DownloadCount>;
  /** A card asks for its mod's download count; asks are gathered and sent together. */
  wantCount: (model: string, id: number) => void;
  /** Opens the Mods Store on what GameBanana's staff featured. */
  browseFeatured: () => void;
  /** Opens the Mods Store as it starts, with a dashboard row's own category and order. */
  browseStore: (patch: Partial<StoreFilters>) => void;
  /** Opens the Mods Store on one author's submissions. */
  showAuthor: (author: { id: number; name: string }) => void;
  storeView: StoreView;
  setStoreView: (view: StoreView) => void;
  setModsEnabled: (enabled: boolean) => Promise<void>;
  importPaths: (paths: string[]) => Promise<void>;
  queueDownload: (request: DownloadRequest) => Promise<void>;
  /** Several files of one mod at once (the mod page's "Download selected"). */
  queueDownloads: (requests: DownloadRequest[], modName: string) => Promise<void>;
  /** Every file of a mod that is in the library, asked for with one click:
   *  one message when all have arrived, and no question about each. */
  queueAllFiles: (requests: DownloadRequest[], modName: string) => Promise<void>;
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

let toastId = 0;
/** React's StrictMode runs effects twice in development; start only once. */
let started = false;
/** Downloads whose completion we have already announced. */
const announced = new Set<string>();
/** Files asked for together with "Download all", by their GameBanana number. */
interface Batch {
  modName: string;
  /** Still on their way. */
  left: Set<number>;
  size: number;
  arrived: number;
  /** Arrived switched off, because they change what is in use. */
  off: number;
  modId: string | null;
}
const batches = new Map<number, Batch>();
/** Updates we have already said are waiting for the game to close. */
const announcedWaiting = new Set<string>();

/** Download counts are remembered for a day, and for at most this many mods. */
const COUNT_MAX_AGE = 24 * 3600;
const COUNT_ENTRIES = 4000;
/** Cards ask one by one; the asks of a moment go out as one request per section. */
const countQueue = new Map<string, { model: string; id: number }>();
/** Counts asked for and not answered yet: a card shown again meanwhile waits for that answer. */
const countAsked = new Set<string>();
let countTimer: number | null = null;
let countSaveTimer: number | null = null;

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

/** The newest version whose notes were shown ("What's new"). */
const WHATS_NEW_SEEN = "whats-new-seen";

export interface DownloadCount {
  n: number;
  /** When it was asked for (Unix seconds). */
  at: number;
}

export function parseCounts(value: unknown): Record<string, DownloadCount> {
  const out: Record<string, DownloadCount> = {};
  if (!value || typeof value !== "object" || Array.isArray(value)) return out;
  const oldest = Math.floor(Date.now() / 1000) - COUNT_MAX_AGE;
  for (const [key, entry] of Object.entries(value as Record<string, unknown>)) {
    const e = entry as Partial<DownloadCount> | null;
    if (/^(Mod|Sound|Wip):\d+$/.test(key) && e && typeof e.n === "number" && typeof e.at === "number" && e.at >= oldest) out[key] = { n: e.n, at: e.at };
  }
  return out;
}
let lastApplyError: string | null = null;
/** Saved changes waited for the game in the last snapshot (said once). */
let lastWaiting = false;

function describeError(error: unknown): string {
  if (error instanceof AppError) return error.message;
  if (error instanceof Error) return error.message;
  return String(error);
}

export const useApp = create<AppStore>((set, get) => ({
  phase: "loading",
  fatal: null,
  boot: null,
  settings: DEFAULT_SETTINGS,
  game: EMPTY_GAME,
  library: EMPTY_LIBRARY,
  appUpdate: null,
  appUpdateLater: null,
  downloads: [],
  customThemes: [],
  page: "dashboard",
  quickQueued: {},
  sidebarCollapsed: readPref("sidebar") === "collapsed",
  libraryView: readPref("library-view") === "list" ? "list" : "grid",
  storeView: readPref("store-view") === "list" ? "list" : "grid",
  collectionsView: { open: null, search: "", sort: "default", minItems: 0, page: 1 },
  settingsSection: "game",
  storeFilters: rememberedStoreFilters(),
  launching: null,
  gameRunning: false,
  gameUpdate: { state: "none", percent: null, updated: false },
  favorites: [],
  shortcutChanges: {},
  setShortcutChanges: (shortcutChanges) => {
    logger.info(`shortcuts: ${Object.keys(shortcutChanges).length} changed from the defaults`);
    set({ shortcutChanges });
    api.storeSet("shortcuts", shortcutChanges).catch((error) => {
      logger.error("the keyboard shortcuts could not be saved", error);
      get().toast("error", "The shortcuts could not be saved; they last until DCMM closes.");
    });
  },
  backdrop: null,
  backdropOptions: readBackdropOptions(),
  setBackdrop: async (picture) => {
    if (picture) await api.backgroundSet(picture);
    else await api.backgroundClear();
    logger.info(picture ? `background picture set (${Math.round((picture.length * 3) / 4 / 1024)} KB)` : "background picture removed");
    set({ backdrop: picture });
  },
  setBackdropOptions: (backdropOptions) => {
    saveBackdropOptions(backdropOptions);
    set({ backdropOptions });
  },
  nsfwChoices: {},
  setNsfwChoice: (key, choice) => {
    const { [key]: _before, ...rest } = get().nsfwChoices;
    const nsfwChoices = choice ? { ...rest, [key]: choice } : rest;
    logger.info(`NSFW: ${key} ${choice ? `is always ${choice === "show" ? "shown" : "hidden"}` : "follows the setting again"}`);
    set({ nsfwChoices });
    if (get().settings.nsfwRemember) saveNsfwChoices(nsfwChoices);
  },
  clearNsfwChoices: () => {
    logger.info(`NSFW: ${Object.keys(get().nsfwChoices).length} choice(s) cleared`);
    set({ nsfwChoices: {} });
    saveNsfwChoices({});
  },
  downloadCounts: {},
  openMod: null,
  openInstalled: null,
  previewing: null,
  picturing: null,
  sounding: null,
  shining: null,
  configSource: null,
  openLink: null,
  welcomeOpen: false,
  whatsNew: null,
  crash: null,
  covers: null,
  follows: null,
  restartFor: null,
  search: null,
  searchSetup: false,
  filePicks: [],
  player: null,
  steamSigningIn: false,
  wrappedOpen: false,
  showWrapped: (open) => {
    logger.info(`wrapped: ${open ? "opened" : "closed"}`);
    set({ wrappedOpen: open });
  },
  toasts: [],
  confirm: null,
  skinQuestion: null,
  busy: {},

  init: async () => {
    if (started) return;
    started = true;
    try {
      // Subscribe first so nothing emitted during start-up is missed.
      await Promise.all([
        on<DownloadItem[]>(EVENTS.downloads, (downloads) => {
          for (const item of downloads) {
            if (item.status === "waiting" && !announcedWaiting.has(item.id)) {
              // Deadlock is running: the update is installed once it is closed.
              announcedWaiting.add(item.id);
              logger.info(`update for "${item.name}" waits until Deadlock is closed`);
              get().toast("info", `The update for "${item.name}" will be installed when you close Deadlock`);
            }
            if (announced.has(item.id)) continue;
            const batch = batches.get(item.fileId);
            if (batch && ["done", "failed", "cancelled"].includes(item.status)) {
              announced.add(item.id);
              batches.delete(item.fileId);
              batch.left.delete(item.fileId);
              if (item.status === "done") {
                batch.arrived += 1;
                batch.off += item.note ? 1 : 0;
                batch.modId = item.modId ?? batch.modId;
              } else if (item.status === "failed") {
                get().toast("error", `${item.fileName} of "${batch.modName}" failed: ${item.error ?? "unknown error"}`);
              }
              if (batch.left.size === 0) get().toast(...batchDone(batch, (id) => get().showInstalled(id)));
              continue;
            }
            if (item.status === "done") {
              announced.add(item.id);
              // A new mod may hold several VPKs: the picker asks which to use
              // (it lets go of mods that turn out to have one).
              const modId = item.modId;
              if (!item.isUpdate && modId && !get().filePicks.some((p) => p.modId === modId && p.fileId === item.fileId)) {
                set((s) => ({ filePicks: [...s.filePicks, { modId, fileId: item.fileId }] }));
              }
              const { config } = item;
              const look = config ? { label: "Look at the config", run: () => get().showConfigIn(configOf(item)) } : undefined;
              if (config) logger.info(`"${item.name}" ${config.only ? "is" : "brings"} a performance config`);
              if (config && !config.only) get().toast("info", `"${item.name}" has settings for gameinfo.gi with it that differ from your game's.`, look);
              if (item.note) {
                // Added switched off because the game is running: say that
                // instead of the usual "Installed".
                logger.info(`"${item.name}": ${item.note}`);
                get().toast("info", `"${item.name}": ${item.note}`, config?.only ? look : undefined);
              } else {
                get().toast("success", `${item.isUpdate ? "Updated" : "Installed"} "${item.name}"`);
              }
            } else if (item.status === "failed") {
              announced.add(item.id);
              get().toast("error", `"${item.name}" failed: ${item.error ?? "unknown error"}`);
            }
          }
          set({ downloads });
        }),
        on<LibraryState>(EVENTS.library, (library) => get().setLibrary(library)),
        on<OneClick>(EVENTS.installLink, (link) =>
          set({ openMod: { model: link.model, id: link.itemId, fileId: link.fileId } }),
        ),
        on<ToastMessage>(EVENTS.toast, (t) => get().toast(t.level, t.message)),
        // The shell reports each step of a launch as it happens.
        on<LaunchProgress>(EVENTS.launch, ({ step, state, detail }) => {
          const launching = get().launching;
          if (!launching || launching.outcome !== "working") return;
          logger.debug(`launch: ${step} ${state}${detail ? ` (${detail})` : ""}`);
          // Events and the command's answer travel separately, so an event
          // can arrive late: a step never goes back (done stays done).
          const rank = { pending: 0, active: 1, done: 2, failed: 2 } as const;
          set({
            launching: {
              ...launching,
              steps: launching.steps.map((s) =>
                s.id === step ? { ...s, state: rank[state] >= rank[s.state] ? state : s.state, detail: detail ?? s.detail } : s,
              ),
            },
          });
        }),
        on<AppUpdateStatus>(EVENTS.appUpdate, (status) => get().setAppUpdate(status)),
        on<null>(EVENTS.crash, () => void get().loadCrash()),
        on<Follow[]>(EVENTS.follows, (follows) => get().setFollows(follows)),
      ]);

      // Whether Deadlock runs decides between "Launch" and "Stop game".
      if (gameWatch.everyMs > 0) {
        window.setInterval(() => {
          if (document.visibilityState !== "visible") return;
          void get().refreshGameRunning();
          void get().refreshGameUpdate();
        }, gameWatch.everyMs);
        document.addEventListener("visibilitychange", () => {
          if (document.visibilityState === "visible") void get().refreshGameRunning();
        });
        void get().refreshGameRunning();
        void get().refreshGameUpdate();
      }

      const boot = await api.bootstrap();
      const stored = (await api.storeGet<unknown[]>("themes").catch(() => null)) ?? [];
      const customThemes = (Array.isArray(stored) ? stored : [])
        .map(parseTheme)
        .filter((t): t is Theme => t !== null);
      const favorites = parseFavorites(await api.storeGet<unknown>("favorites").catch(() => null));
      if (favorites.length > 0) logger.info(`${favorites.length} favorite(s) loaded`);
      const player = await api.player().catch((error) => {
        logger.warn("the connected Steam account could not be read", error);
        return null;
      });
      if (player) logger.info(`a Steam account is connected (${player.connectedBy})`);
      set({ player, favorites, downloadCounts: parseCounts(await api.storeGet<unknown>("counts").catch(() => null)) });
      if (boot.settings.nsfwRemember) set({ nsfwChoices: parseNsfwChoices(await api.storeGet<unknown>("nsfw-choices").catch(() => null)) });
      set({ shortcutChanges: parseChanges(await api.storeGet<unknown>("shortcuts").catch(() => null)) });
      applyNsfwBlur(boot.settings.nsfwBlur);
      applyTheme(findTheme(boot.settings.theme, customThemes));
      // The picture behind the app is not needed to start: it follows.
      void api
        .backgroundGet()
        .then((backdrop) => {
          if (backdrop) logger.info(`background picture loaded (${Math.round((backdrop.length * 3) / 4 / 1024)} KB)`);
          set({ backdrop });
        })
        .catch((error) => logger.warn("the background picture could not be read", error));
      setCommandTracing(boot.settings.logLevel === "debug" || boot.settings.logLevel === "trace");

      set({
        phase: "ready",
        boot: {
          version: boot.version,
          platform: boot.platform,
          dataDir: boot.dataDir,
          logDir: boot.logDir,
          rarSupported: boot.rarSupported,
          heroNames: boot.heroNames,
        },
        settings: boot.settings,
        // No order remembered from the last run: the default order applies.
        ...(sortRemembered ? {} : { storeFilters: { ...get().storeFilters, sort: boot.settings.storeDefaultSort } }),
        game: boot.game,
        library: boot.library,
        customThemes,
        welcomeOpen: !boot.settings.onboarded,
      });
      // A search for a broken mod goes on where it was.
      set({ search: await api.searchState().catch(() => null) });
      // A crash while DCMM was closed, or one that was not answered.
      void get().loadCrash();
      // Downloads that finished before this window opened are old news.
      const downloads = await api.listDownloads().catch(() => [] as DownloadItem[]);
      for (const item of downloads) {
        if (item.status === "done" || item.status === "failed") announced.add(item.id);
        if (item.status === "waiting") announcedWaiting.add(item.id);
      }
      set({ downloads });
      logger.info(
        `ready: ${boot.library.mods.length} mod(s), game ${boot.game.found ? "found" : "not found"}`,
      );

      const links = await api.uiReady();
      const last = links.at(-1);
      if (last) set({ openMod: { model: last.model, id: last.itemId, fileId: last.fileId } });

      if (boot.settings.checkUpdatesOnStart && boot.library.mods.length > 0) {
        void get().checkUpdates(true);
      }

      // DCMM's own updates: what the start found, then live through the event.
      const appUpdate = await api.appUpdateStatus().catch((error) => {
        logger.warn("could not read the update state", error);
        return null;
      });
      const updatedFrom = appUpdate?.updatedFrom ?? null;
      if (appUpdate) {
        // An event may already have delivered something newer.
        if (!get().appUpdate) set({ appUpdate });
        if (updatedFrom) logger.info(`DCMM was updated from ${updatedFrom} to ${appUpdate.current}`);
        if (appUpdate.startProblem) get().toast("error", appUpdate.startProblem);
      }

      // What changed since the version this person had, once per version.
      const seen = readPref(WHATS_NEW_SEEN);
      const plan = planWhatsNew({ current: boot.version, lastSeen: seen, updatedFrom, firstRun: !boot.settings.onboarded });
      if (plan.releases.length > 0) {
        logger.info(`what's new: showing ${plan.releases.map((r) => r.version).join(", ")} (since ${plan.from})`);
        set({ whatsNew: { reason: "update", releases: plan.releases, from: plan.from, updatedFrom } });
      } else {
        writePref(WHATS_NEW_SEEN, newerOf(seen, boot.version));
        // No notes for this step (or none known): the plain message instead.
        if (updatedFrom) get().toast("success", `DCMM was updated from ${updatedFrom} to ${boot.version}`);
      }
    } catch (error) {
      logger.error("start-up failed", error);
      set({ phase: "error", fatal: describeError(error) });
    }
  },

  navigate: (page) => set({ page }),
  setSidebarCollapsed: (sidebarCollapsed) => {
    writePref("sidebar", sidebarCollapsed ? "collapsed" : "open");
    set({ sidebarCollapsed });
  },
  openSettings: (settingsSection) => {
    set({ settingsSection });
    get().navigate("settings");
  },
  setLibraryView: (libraryView) => {
    writePref("library-view", libraryView);
    set({ libraryView });
  },
  // Another page asks the store to search for something (e.g. a hero's skins):
  // the text replaces the search, the category is cleared, the order stays.
  browseFor: (search, model = "Mod") => {
    get().setStoreFilters({ model, searchText: search, rootId: null, subId: null, page: 1, maps: false, collections: false, author: null });
    set({ page: "browse" });
  },

  // GameBanana files hero mods under a category of the hero's name (Skins >
  // Haze). That category also lists mods whose name does not mention the
  // hero, so it is used when it exists; otherwise the names are searched.
  browseHero: async (hero) => {
    let target: Partial<StoreFilters> = { searchText: hero, rootId: null, subId: null };
    try {
      const wanted = hero.trim().toLowerCase();
      for (const root of await api.gbCategories("Mod")) {
        const own = root.children.find((c) => c.name.trim().toLowerCase() === wanted);
        if (own) {
          target = { searchText: "", rootId: root.id, subId: own.id };
          break;
        }
      }
    } catch (error) {
      logger.warn(`the categories could not be loaded; searching mod names for "${hero}" instead`, error);
    }
    get().setStoreFilters({ ...target, model: "Mod", page: 1, maps: false, collections: false, author: null });
    set({ page: "browse" });
  },

  toggleFavorite: (mod) => {
    const before = get().favorites;
    const saved = before.some((f) => sameItem(f, mod));
    if (!saved && before.length >= MAX_FAVORITES) {
      get().toast("warning", `The favorites list is full (${MAX_FAVORITES}). Remove one to save another.`);
      return;
    }
    const favorites = saved ? before.filter((f) => !sameItem(f, mod)) : [asFavorite(mod, Date.now()), ...before];
    logger.info(`favorite ${saved ? "removed" : "saved"}: "${mod.name}" (${mod.model} ${mod.id}); ${favorites.length} in the list`);
    set({ favorites });
    api.storeSet("favorites", favorites).catch((error: unknown) => {
      logger.error("the favorites could not be saved", error);
      get().toast("error", `The favorites could not be saved: ${describeError(error)}`);
    });
  },

  refreshFavorites: (seen) => {
    const before = get().favorites;
    if (before.length === 0 || seen.length === 0) return;
    let changed = false;
    const favorites = before.map((f) => {
      const fresh = seen.find((m) => sameItem(m, f));
      if (!fresh) return f;
      const next = asFavorite(fresh, f.savedAt);
      if (JSON.stringify(next) === JSON.stringify(f)) return f;
      changed = true;
      return next;
    });
    if (!changed) return;
    logger.debug("favorites brought up to date with a store list");
    set({ favorites });
    api.storeSet("favorites", favorites).catch((error: unknown) => logger.warn("refreshed favorites could not be saved", error));
  },

  setStoreFilters: (patch) => {
    const storeFilters = { ...get().storeFilters, ...patch };
    const { model, sort, rootId, subId, maps, narrow } = storeFilters;
    const { categories, heroes, mode, hideOutdated } = narrow;
    // The default order is not written down, so the store follows the
    // setting when that changes; any other order is remembered.
    const kept = sort === get().settings.storeDefaultSort ? undefined : sort;
    writePref("store-filters", JSON.stringify({ model, sort: kept, rootId, subId, maps, narrow: { categories, heroes, mode, hideOutdated } }));
    set({ storeFilters });
  },

  wantCount: (model, id) => {
    const key = `${model}:${id}`;
    const known = get().downloadCounts[key];
    if (known && known.at >= Math.floor(Date.now() / 1000) - COUNT_MAX_AGE) return;
    if (countQueue.has(key) || countAsked.has(key)) return;
    countQueue.set(key, { model, id });
    if (countTimer !== null) return;
    countTimer = window.setTimeout(async () => {
      countTimer = null;
      const wanted = [...countQueue.values()];
      countQueue.clear();
      // Marked at once, also for the parts sent later, so no card asks again meanwhile.
      for (const w of wanted) countAsked.add(`${w.model}:${w.id}`);
      const bySection = new Map<string, number[]>();
      for (const w of wanted) bySection.set(w.model, [...(bySection.get(w.model) ?? []), w.id]);
      const at = Math.floor(Date.now() / 1000);
      for (const [section, ids] of bySection) {
        for (let start = 0; start < ids.length; start += 200) {
          const part = ids.slice(start, start + 200);
          const keys = part.map((one) => `${section}:${one}`);
          try {
            const counts = await api.gbDownloadCounts(section, part);
            const fresh: Record<string, DownloadCount> = {};
            // What GameBanana did not answer for is remembered too (as unknown), so it is not asked again at once.
            for (const one of part) fresh[`${section}:${one}`] = { n: counts[String(one)] ?? -1, at };
            set((s) => ({ downloadCounts: { ...s.downloadCounts, ...fresh } }));
          } catch (error) {
            logger.warn(`download counts for ${part.length} ${section} item(s) could not be loaded`, error);
          } finally {
            for (const k of keys) countAsked.delete(k);
          }
        }
      }
      // Written a little later, once, however many pages were looked at meanwhile.
      if (countSaveTimer !== null) window.clearTimeout(countSaveTimer);
      countSaveTimer = window.setTimeout(() => {
        countSaveTimer = null;
        const newest = Object.entries(get().downloadCounts)
          .sort((a, b) => b[1].at - a[1].at)
          .slice(0, COUNT_ENTRIES);
        void api.storeSet("counts", Object.fromEntries(newest)).catch((e: unknown) => logger.warn("download counts could not be saved", e));
      }, 2000);
    }, 120);
  },

  browseFeatured: () => get().browseStore({ featured: true }),

  // A "See all" of the dashboard: the store as it starts, plus what the row showed.
  browseStore: (patch) => {
    logger.debug(`store opened from the dashboard: ${JSON.stringify(patch)}`);
    get().setStoreFilters({ ...DEFAULT_STORE_FILTERS, sort: get().settings.storeDefaultSort, nsfw: get().storeFilters.nsfw, ...patch });
    set({ page: "browse" });
  },

  setCollectionsView: (patch) => set((s) => ({ collectionsView: { ...s.collectionsView, ...patch } })),

  downloadCollection: async (mods, progress) => {
    const result: CollectionDownload = { queued: 0, needChoice: [], failed: [] };
    const rarSupported = get().boot?.rarSupported ?? true;
    const veiled = (mod: GbSummary) => isMature(mod, get().settings.nsfwLikely) && veilOf(get().settings.nsfwMode, get().nsfwChoices[itemKey(mod.model, mod.id)]) !== "shown";
    let done = 0;
    for (const mod of mods) {
      try {
        const details = await api.gbDetails(mod.model, mod.id);
        const files = details.files.filter((f) => !f.archived);
        const only = files.length === 1 ? files[0] : null;
        if (!only || details.removed || veiled(mod) || (/\.rar$/i.test(only.name) && !rarSupported)) {
          logger.info(`collection download: "${mod.name}" is left for its own page (${files.length} file(s))`);
          result.needChoice.push(mod);
        } else {
          set({ downloads: await api.downloadMod(buildDownloadRequest(details, only)) });
          result.queued += 1;
        }
      } catch (error) {
        logger.warn(`collection download: "${mod.name}" failed`, error);
        result.failed.push(mod);
      }
      done += 1;
      progress(done);
    }
    logger.info(`collection download: ${result.queued} queued, ${result.needChoice.length} need a choice, ${result.failed.length} failed`);
    return result;
  },

  // An author's page is the store narrowed to one member, with that member's
  // details on top. It starts without search and category.
  showAuthor: (author) => {
    logger.debug(`author page: ${author.name} (#${author.id})`);
    get().setStoreFilters({ author, page: 1, searchText: "", rootId: null, subId: null, favorites: false, maps: false, collections: false });
    set({ openMod: null, page: "browse" });
  },

  setStoreView: (storeView) => {
    writePref("store-view", storeView);
    set({ storeView });
  },

  // Reset keeps the tab: the section, and whether it is the Maps tab.
  resetStoreFilters: () =>
    get().setStoreFilters({
      ...DEFAULT_STORE_FILTERS,
      sort: get().settings.storeDefaultSort,
      // Reset keeps the author's page too; "Back to the store" leaves it.
      author: get().storeFilters.author,
      model: get().storeFilters.model,
      maps: get().storeFilters.maps,
      narrowOpen: get().storeFilters.narrowOpen,
    }),
  showMod: (openMod) => set({ openMod }),
  showInstalled: (openInstalled) => set({ openInstalled }),
  showConfigIn: (configSource) => set(configSource ? { configSource, page: "performance" } : { configSource }),
  showPreview: (previewing) => {
    if (previewing) logger.debug(`preview: opened for ${previewing.modId ?? previewing.hero}${previewing.unit === undefined ? "" : `, VPK ${previewing.unit + 1}`}${previewing.colors ? ", to change its colors" : ""}`);
    set({ previewing });
  },
  showPictures: (picturing) => {
    if (picturing) logger.debug(`pictures: opened for ${picturing.hero}${picturing.modId ? ` (${picturing.modId})` : ""}`);
    set({ picturing });
  },
  showSounds: (sounding) => {
    if (sounding) logger.debug(`sounds: opened for ${sounding.hero}${sounding.modId ? ` (${sounding.modId})` : ""}`);
    set({ sounding });
  },
  showEffects: (shining) => {
    if (shining) logger.debug(`effects: opened for ${shining.hero}${shining.modId ? ` (${shining.modId})` : ""}`);
    set({ shining });
  },
  // The finder takes the place of the mod's own dialog and gives it back when closed.
  showLink: (openLink) => set(openLink ? { openLink, openInstalled: null } : { openLink: null }),
  setWelcome: (welcomeOpen) => set({ welcomeOpen }),
  openWhatsNew: () => {
    const version = get().boot?.version;
    if (!version) return;
    logger.info("what's new: opened with every version");
    set({ whatsNew: { reason: "all", releases: releasesUpTo(version), from: null, updatedFrom: null } });
  },
  closeWhatsNew: () => {
    const version = get().boot?.version;
    if (version) writePref(WHATS_NEW_SEEN, newerOf(readPref(WHATS_NEW_SEEN), version));
    logger.info("what's new: closed");
    set({ whatsNew: null });
  },

  setAppUpdate: (status) => {
    const before = get().appUpdate;
    set({ appUpdate: status });
    // Say it once, when the state is reached.
    if (status.phase === before?.phase && status.version === before?.version) return;
    if (status.phase === "ready") {
      // The bar under the title bar says so.
      logger.info(`DCMM ${status.version} is downloaded and waits for a restart`);
    } else if (status.phase === "available") {
      get().toast("info", `DCMM ${status.version} is available`);
    }
  },
  checkAppUpdate: async () => {
    const status = await get().run("app-update", () => api.appUpdateCheck());
    if (!status) return;
    get().setAppUpdate(status);
    if (status.phase === "upToDate") get().toast("success", upToDateLine(status));
    else if (status.phase === "failed") get().toast("error", `Could not check for a new DCMM version: ${status.error ?? "unknown error"}`);
  },
  putOffAppUpdate: () => {
    const version = get().appUpdate?.version ?? null;
    logger.info(`DCMM ${version} is installed at the next start`);
    set({ appUpdateLater: version });
  },
  installAppUpdate: async () => {
    await get().run("app-update-install", () => api.appUpdateInstallNow());
  },

  toast: (level, message, action) => {
    const id = ++toastId;
    // At most three at a time, so a burst of messages cannot cover the page.
    set((s) => ({ toasts: [...s.toasts.slice(-2), { id, level, message, action }] }));
    const lifetime = action ? 15_000 : level === "error" ? 9000 : level === "warning" ? 7000 : 4000;
    window.setTimeout(() => get().dismissToast(id), lifetime);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  ask: async (options) => (await get().choose(options)) === "confirm",
  choose: (options) =>
    new Promise<Choice>((resolve) => {
      get().confirm?.resolve("cancel");
      set({ confirm: { ...options, resolve } });
    }),
  answer: (choice) => {
    get().confirm?.resolve(choice === true ? "confirm" : choice === false ? "cancel" : choice);
    set({ confirm: null });
  },

  signInWithSteam: async () => {
    if (get().steamSigningIn) return;
    set({ steamSigningIn: true });
    logger.info("steam sign-in: asked for");
    try {
      const player = await api.playerSignIn();
      set({ player, page: "player" });
      get().toast("success", `Signed in as "${player.name}"`);
    } catch (error) {
      // Cancelling is not a failure.
      if (error instanceof AppError && error.code === "cancelled") logger.info("steam sign-in: cancelled");
      else {
        logger.error("steam sign-in failed", error);
        get().toast("error", describeError(error));
      }
    } finally {
      set({ steamSigningIn: false });
    }
  },

  cancelSteamSignIn: async () => {
    await api.playerSignInCancel().catch((error) => logger.warn("the sign-in could not be cancelled", error));
  },

  connectPlayer: async (accountId, name, fromThisPc) => {
    const player = await get().run(`player:${accountId}`, () => api.playerConnect(accountId, name, fromThisPc));
    if (player) {
      logger.info(`a Steam account was connected (${player.connectedBy})`);
      set({ player });
      get().toast("success", `Connected "${player.name}"`);
    }
  },

  disconnectPlayer: async () => {
    const player = get().player;
    if (!player) return;
    const ok = await get().ask({
      title: `Disconnect "${player.name}"?`,
      message: "DCMM forgets this Steam account. Nothing changes on Steam, and you can connect it again at any time.",
      confirmLabel: "Disconnect",
    });
    if (!ok) return;
    const done = await get().run("player-disconnect", async () => {
      await api.playerDisconnect();
      return true;
    });
    if (done) {
      logger.info("the Steam account was disconnected");
      set({ player: null });
    }
  },

  setPlayer: (player) => {
    const now = get().player;
    if (now && now.accountId === player.accountId && (now.name !== player.name || now.avatar !== player.avatar)) set({ player });
  },

  run: async (key, action, success) => {
    set((s) => ({ busy: { ...s.busy, [key]: true } }));
    try {
      const result = await action();
      if (success) get().toast("success", success);
      return result;
    } catch (error) {
      logger.error(`action "${key}" failed`, error);
      get().toast("error", describeError(error));
      return undefined;
    } finally {
      set((s) => {
        const { [key]: _done, ...busy } = s.busy;
        return { busy };
      });
    }
  },

  setLibrary: (library) => {
    // Answers can overtake each other (an install finishing while a toggle is
    // on its way back); an older snapshot must not undo a newer one.
    if (library.revision < get().library.revision) {
      logger.debug(`ignored library snapshot ${library.revision} (already at ${get().library.revision})`);
      return;
    }
    set({ library });
    // Saved but not applied (usually: the game is running). Say so once.
    if (library.applyError && library.applyError !== lastApplyError) {
      get().toast("warning", `Saved, but not applied to the game yet: ${library.applyError}`);
    }
    lastApplyError = library.applyError;
    if (library.waitingForGame && !lastWaiting) {
      logger.info("changes wait for Deadlock to close");
      get().toast("info", "Deadlock is running: your changes are saved and go into the game when you close it.");
    }
    lastWaiting = library.waitingForGame;
  },

  saveSettings: (change) => {
    // Saves run one after another. Each sends the complete settings object,
    // so it has to start from what the previous save returned; two quick
    // changes would otherwise overwrite each other.
    const job = settingsQueue.then(async () => {
      const patch = typeof change === "function" ? change(get().settings) : change;
      const next = { ...get().settings, ...patch };
      const saved = await get().run("settings", () => api.saveSettings(next));
      if (!saved) return false;
      setCommandTracing(saved.settings.logLevel === "debug" || saved.settings.logLevel === "trace");
      set({ settings: saved.settings, game: saved.game });
      // A new default order shows in the store at once.
      if (patch.storeDefaultSort !== undefined) get().setStoreFilters({ sort: saved.settings.storeDefaultSort, page: 1 });
      // Pages and continuous scrolling count the page differently: start at the top.
      if (patch.storeScrolling !== undefined) get().setStoreFilters({ page: 1 });
      get().setLibrary(saved.library);
      if (patch.theme !== undefined) {
        applyTheme(findTheme(saved.settings.theme, get().customThemes));
      }
      if (patch.nsfwBlur !== undefined) applyNsfwBlur(saved.settings.nsfwBlur);
      // Not remembered: nothing stays on disk. Remembered: what was chosen
      // since the start is kept from now on.
      if (patch.nsfwRemember !== undefined) saveNsfwChoices(saved.settings.nsfwRemember ? get().nsfwChoices : {});
      return true;
    });
    settingsQueue = job.catch(() => false);
    return job;
  },

  setCustomThemes: async (customThemes) => {
    set({ customThemes });
    await get().run("themes", () => api.storeSet("themes", customThemes));
    applyTheme(findTheme(get().settings.theme, customThemes));
  },

  toggleMod: async (id, enabled) => {
    const choice = enabled && get().settings.heroConflictWarning ? await askAboutSkins(get, set, id) : null;
    if (choice?.what === "cancel") return;
    if (choice) {
      const mod = get().library.mods.find((m) => m.id === id);
      const library = await (choice.what === "only"
        ? get().run(`mod:${id}`, () => api.selectHeroSkin(mod?.hero ?? "", id), `"${mod?.name}" is on for ${mod?.hero}`)
        : get().run(`mod:${id}`, () => api.addSkin(id, choice.onTop)));
      if (library) get().setLibrary(library);
      return;
    }
    const library = await get().run(`mod:${id}`, () => api.setModEnabled(id, enabled));
    if (library) get().setLibrary(library);
  },

  setModFonts: async (id, on) => {
    const library = await get().run(`fonts:${id}`, () => api.setModFonts(id, on));
    if (library) get().setLibrary(library);
  },

  setFixChoice: async (ids, choice) => {
    if (ids.length === 0) return false;
    logger.info(`mod health: ${plural(ids.length, "mod")} set to "${choice}"`);
    const done =
      choice === "fix" ? `${plural(ids.length, "mod")} fixed` : choice === "original" ? `${plural(ids.length, "mod")} use their original files again` : undefined;
    const library = await get().run("fix", () => api.setFixChoice(ids, choice), done);
    if (library) get().setLibrary(library);
    return !!library;
  },

  setManyEnabled: async (ids, enabled) => {
    if (ids.length === 0) return false;
    if (enabled && get().settings.heroConflictWarning && !(await askAboutHeroDoubles(get, ids))) return false;
    const library = await get().run("selection", () => api.setModsEnabledMany(ids, enabled), `${plural(ids.length, "mod")} ${enabled ? "enabled" : "disabled"}`);
    if (library) get().setLibrary(library);
    return !!library;
  },

  updateSelected: async (ids) => {
    if (ids.length === 0) return;
    const downloads = await get().run("selection", () => api.updateSelected(ids), `Downloading ${plural(ids.length, "update")}`);
    if (downloads) set({ downloads });
  },

  removeMany: async (mods) => {
    if (mods.length === 0) return false;
    const confirmed = await get().ask({
      title: `Remove ${plural(mods.length, "mod")}?`,
      message: `${mods.slice(0, 6).map((m) => `"${m.name}"`).join(", ")}${mods.length > 6 ? ` and ${mods.length - 6} more` : ""}: the files are deleted from DCMM's storage and from the game's addons folder.`,
      confirmLabel: `Remove ${mods.length}`,
      danger: true,
    });
    if (!confirmed) return false;
    const ids = mods.map((m) => m.id);
    const library = await get().run("selection", () => api.removeMods(ids), `Removed ${plural(mods.length, "mod")}`);
    if (library) {
      get().setLibrary(library);
      const open = get().openInstalled;
      if (open && ids.includes(open)) set({ openInstalled: null });
    }
    return !!library;
  },

  reinstallMod: async (mod) => {
    if (mod.source.type !== "gameBanana") return;
    const source = mod.source;
    const details = await get().run(`mod:${mod.id}`, () => api.gbDetails(source.model, source.itemId));
    if (!details) return;
    // Each file the mod holds, if GameBanana still has it. A mod whose only
    // file is gone from the page gets the newest one instead.
    const current = mod.files.flatMap((held) => {
      const file = details.files.find((f) => f.id === held.fileId);
      return file ? [{ held, file }] : [];
    });
    const fallback = mod.files.length === 1 ? (details.files.filter((f) => !f.archived)[0] ?? details.files[0]) : undefined;
    const jobs = current.length > 0 ? current : fallback ? [{ held: mod.files[0], file: fallback }] : [];
    if (jobs.length === 0 || details.removed) {
      get().toast("error", `"${mod.name}" has no file on GameBanana any more, so it cannot be downloaded again.`);
      return;
    }
    const gone = mod.files.length - current.length;
    const size = jobs.reduce((n, j) => n + j.file.size, 0);
    const first = jobs[0].file;
    const confirmed = await get().ask({
      title: `Reinstall "${mod.name}"?`,
      message:
        current.length === 0
          ? `The installed file is no longer on GameBanana. The newest one, ${first.name} (${formatBytes(first.size)}), is downloaded instead and replaces the installed files.`
          : jobs.length === 1 && gone === 0
            ? `${first.name} (${formatBytes(first.size)}) is downloaded from GameBanana again and replaces the installed files. Its place in the load order and its on/off state stay.`
            : `${plural(jobs.length, "file")} of this mod (${formatBytes(size)}) ${jobs.length === 1 ? "is" : "are"} downloaded from GameBanana again and ${jobs.length === 1 ? "replaces" : "replace"} the installed ones. The mod's place in the load order, its on/off state and which files are in use stay.${gone > 0 ? ` ${plural(gone, "file")} of it ${gone === 1 ? "is" : "are"} no longer on GameBanana and ${gone === 1 ? "stays" : "stay"} as ${gone === 1 ? "it is" : "they are"}.` : ""}`,
      confirmLabel: "Reinstall",
    });
    if (!confirmed) return;
    logger.info(`reinstalling "${mod.name}" from ${jobs.map((j) => j.file.name).join(", ")}`);
    const requests = jobs.map((j) => buildDownloadRequest(details, j.file, { modId: mod.id, fileKey: j.held.key }));
    if (requests.length === 1) await get().queueDownload(requests[0]);
    else await get().queueDownloads(requests, mod.name);
  },

  refreshGameRunning: async () => {
    try {
      const running = await api.gameRunning();
      if (running !== get().gameRunning) {
        logger.info(`Deadlock is ${running ? "running" : "closed"}`);
        set({ gameRunning: running });
      }
    } catch (error) {
      logger.debug("could not ask whether Deadlock is running", error);
    }
  },

  refreshGameUpdate: async () => {
    try {
      const next = await api.gameUpdate();
      const before = get().gameUpdate;
      if (next.state === before.state && next.percent === before.percent && next.updated === before.updated) return;
      if (next.state !== before.state || next.updated !== before.updated) {
        logger.info(`Steam and Deadlock: ${next.state === "none" ? "nothing to update" : `update ${next.state}`}${next.updated ? ", a new version is installed" : ""}`);
      }
      set({ gameUpdate: next });
      // Steam is done: gameinfo.gi may be the original again, and mods may
      // not fit the new version.
      const done = (next.updated && !before.updated) || (next.state === "none" && before.state !== "none");
      if (done && get().phase === "ready") {
        set({ game: await api.gameStatus() });
        get().setLibrary(await api.getLibrary());
        // Repaired mods are made from the game's files, so they are made again.
        if (get().library.deploy?.inSync === false && get().settings.autoApply) {
          logger.info("the game was updated: applying what is made from its files");
          get().setLibrary(await api.applyAfterUpdate());
        }
      }
    } catch (error) {
      logger.debug("could not ask what Steam is doing with Deadlock", error);
    }
  },

  loadCrash: async () => {
    try {
      const crash = await api.crashReport();
      const search = get().search;
      if (crash && search && !search.culprits) {
        // During a search a crash is an answer, not something to look into.
        logger.info("crash check: counts as an answer of the search");
        await api.crashAnswer(false);
        get().toast("info", "Deadlock crashed: counted as still broken");
        await get().answerSearch(true);
        return;
      }
      if (crash) logger.info(`crash check: shown (${crash.changes.length} change(s), ${crash.suspects.length} mod(s) named)`);
      set({ crash });
    } catch (error) {
      logger.warn("the crash check's report could not be read", error);
    }
  },

  openSearchSetup: (searchSetup) => set({ searchSetup }),
  startSearch: async (ids) => {
    if (await searchStep(get, set, () => api.searchStart(ids))) set({ searchSetup: false });
  },
  answerSearch: async (broken) => {
    const changed = await searchStep(get, set, () => api.searchAnswer(broken));
    if (changed?.again) get().toast("warning", "Some of the mods were switched by hand, so the round is set up again: launch once more, then answer.");
  },
  undoSearch: async () => {
    await searchStep(get, set, () => api.searchUndo());
  },
  endSearch: async (keepOff) => {
    if (await searchStep(get, set, () => api.searchEnd(keepOff))) {
      get().toast("success", keepOff ? "The mod that was found is off, the others are back on" : "Your mods are back as they were");
    }
  },

  answerCrash: async (closedIt) => {
    set({ crash: null });
    await api.crashAnswer(closedIt).catch((e: unknown) => logger.warn("the answer to the crash check could not be saved", e));
  },

  dismissGameUpdate: async () => {
    set({ gameUpdate: { ...get().gameUpdate, updated: false } });
    await api.gameUpdateSeen().catch((e: unknown) => logger.warn("the game's new version could not be noted", e));
  },

  loadFollows: async () => {
    try {
      get().setFollows(await api.follows());
    } catch (error) {
      logger.warn("the mods that are being made could not be read", error);
      set({ follows: [] });
    }
  },

  setFollows: (follows) => {
    const before = get().follows;
    set({ follows });
    const last = (f: Follow | undefined) => f?.builds.find((b) => !b.problem);
    for (const f of follows) {
      const [was, now] = [last(before?.find((o) => o.modId === f.modId)), last(f)];
      if (!was || !now || now.number === was.number) continue;
      const name = get().library.mods.find((m) => m.id === f.modId)?.name ?? "Your mod";
      logger.info(`making mods: build ${now.number} of ${f.modId} was taken`);
      if (get().restartFor === f.modId) {
        set({ restartFor: null });
        void get().launch(true);
      } else get().toast("success", `Build ${now.number} of "${name}" is in your library`);
    }
  },

  restartWith: async (modId) => {
    const name = get().library.mods.find((m) => m.id === modId)?.name ?? "the mod";
    const confirmed = await get().ask({
      title: "Restart Deadlock with the new build?",
      message: `The game is closed at once, and a match in progress is left. DCMM then puts the new build of "${name}" in and starts Deadlock with your mods.`,
      confirmLabel: "Restart Deadlock",
      danger: true,
    });
    if (!confirmed) return;
    set({ restartFor: modId });
    const ended = await get().run("stop-game", () => api.stopGame());
    if (ended === undefined) set({ restartFor: null });
    else logger.info(`making mods: ${ended} process(es) ended for a new build of ${modId}`);
    await get().refreshGameRunning();
  },

  stopGame: async () => {
    const confirmed = await get().ask({
      title: "Close Deadlock?",
      message: "The game is closed at once, like ending it in the Task Manager. A match in progress is left.",
      confirmLabel: "Stop game",
      danger: true,
    });
    if (!confirmed) return;
    const ended = await get().run("stop-game", () => api.stopGame());
    if (ended !== undefined) {
      logger.info(`stop game: ${ended} process(es) ended`);
      get().toast("success", "Deadlock was closed.");
    }
    await get().refreshGameRunning();
  },

  cancelLaunch: async () => {
    const launching = get().launching;
    if (!launching || launching.outcome !== "working" || launching.cancelling) return;
    const waiting = launching.steps.find((s) => (s.id === "wait" || s.id === "map") && s.state === "active");
    if (waiting) {
      // Steam has the request already: all that can stop is the waiting.
      logger.info(`launch: stopped waiting for ${waiting.id === "map" ? "the map's address" : "Deadlock"} (cancelled)`);
      launchNo += 1;
      const message = waiting.id === "map" ? "Deadlock is running. DCMM stopped looking for the map's address." : "Stopped waiting. Steam already has the request, so Deadlock may still open.";
      if (launching.open) {
        set({
          launching: {
            ...launching,
            outcome: waiting.id === "map" ? "running" : "cancelled",
            message,
            steps: launching.steps.map((s) => (s === waiting ? { ...s, state: "failed", detail: "cancelled" } : s)),
          },
        });
      } else {
        get().toast("warning", message);
        set({ launching: null });
      }
      return;
    }
    logger.info("launch: cancel requested");
    set({ launching: { ...launching, cancelling: true } });
    try {
      await api.cancelLaunch();
    } catch (error) {
      logger.error("launch: the cancel request failed", error);
      const now = get().launching;
      if (now) set({ launching: { ...now, cancelling: false } });
      get().toast("error", "The launch could not be cancelled, so it is still going.");
    }
  },

  removeMod: async (mod) => {
    const confirmed = await get().ask({
      title: `Remove "${mod.name}"?`,
      message: "Its files are deleted from DCMM's storage and from the game's addons folder.",
      confirmLabel: "Remove",
      danger: true,
    });
    if (!confirmed) return;
    const library = await get().run(`mod:${mod.id}`, () => api.removeMod(mod.id), `Removed "${mod.name}"`);
    if (library) {
      get().setLibrary(library);
      if (get().openInstalled === mod.id) set({ openInstalled: null });
    }
  },

  reorder: async (order) => {
    // Show the new order immediately; the backend answer replaces it.
    const { library } = get();
    const active = activeProfile(library);
    const byId = new Map(active.entries.map((e) => [e.modId, e]));
    const entries = [
      ...order.flatMap((id) => (byId.has(id) ? [byId.get(id)!] : [])),
      ...active.entries.filter((e) => !order.includes(e.modId)),
    ];
    set({
      library: {
        ...library,
        profiles: {
          ...library.profiles,
          profiles: library.profiles.profiles.map((p) => (p.id === active.id ? { ...p, entries } : p)),
        },
      },
    });
    const updated = await get().run("reorder", () => api.reorderMods(order));
    get().setLibrary(updated ?? (await api.getLibrary().catch(() => library)));
  },

  applyNow: async () => {
    // While the game runs the change waits for it to close; going ahead
    // anyway is the user's call.
    const waits = get().settings.waitWhileGameRuns && (get().gameRunning || get().library.waitingForGame);
    if (waits) {
      const anyway = await get().ask({
        title: "Deadlock is running",
        message:
          "Deadlock keeps its mod files open while it runs, so changing them now can fail halfway and leave your mods half applied. Your changes go into the game by themselves when you close it.",
        confirmLabel: "Apply anyway",
        danger: true,
      });
      if (!anyway) return;
      logger.warn("apply: going ahead although Deadlock is running (Apply anyway)");
    }
    const library = await get().run("apply", () => api.applyMods(waits), "Mods applied to the game folder");
    if (library) get().setLibrary(library);
    else {
      const fresh = await api.getLibrary().catch(() => null);
      if (fresh) set({ library: fresh });
    }
  },

  launch: async (modded, map) => {
    const current = get().launching;
    if (current?.outcome === "working") {
      // One launch at a time: show the one that is going.
      set({ launching: { ...current, open: true } });
      return;
    }
    // The questions take a moment: a second click must not ask them again.
    if (askingToLaunch) return;
    askingToLaunch = true;
    try {
      if (modded && !(await askAboutSteamUpdate(get))) return;
      // Somebody who opens a map wants its mod on.
      if (!(await askAboutMaps(get, modded && !map))) return;
      if (modded && !(await askAboutOutdatedMods(get))) return;
    } finally {
      askingToLaunch = false;
    }
    const mine = ++launchNo;
    const kind = modded ? "with mods" : "without mods";
    logger.info(`launch ${kind}: started${map ? `, map ${map.name}` : ""}`);
    set({ launching: { modded, steps: launchSteps(modded, map?.name ?? null), outcome: "working", message: null, open: true, map: map ? { ...map, connect: null } : null } });

    /** Changes this launch's state, unless a newer launch has replaced it. */
    const update = (change: (launching: Launching) => Launching): Launching | null => {
      const now = get().launching;
      if (mine !== launchNo || !now) return null;
      const next = change(now);
      set({ launching: next });
      return next;
    };
    const setStep = (id: LaunchStepId, state: LaunchStep["state"], detail: string | null = null) =>
      update((l) => ({ ...l, steps: l.steps.map((s) => (s.id === id ? { ...s, state, detail: detail ?? s.detail } : s)) }));
    /** Ends the launch. With the dialog hidden, the outcome is said as a message. */
    const finish = (outcome: Launching["outcome"], message: string) => {
      const ended = update((l) => ({ ...l, outcome, message }));
      if (ended && !ended.open) {
        get().toast(outcome === "running" ? "success" : outcome === "failed" ? "error" : outcome === "cancelled" ? "info" : "warning", message);
        set({ launching: null });
      }
    };

    try {
      const launched = await api.launchGame(modded, map?.name ?? null);
      set({ game: launched.game });
      get().setLibrary(launched.library);
    } catch (raw) {
      const error = raw instanceof AppError ? raw : new AppError("unknown", raw instanceof Error ? raw.message : String(raw));
      const already = error.code === "already_running";
      const cancelled = error.code === "cancelled";
      if (already || cancelled) logger.info(`launch ${kind}: ${error.message}`);
      else logger.error(`launch ${kind}: ${error.message}`);
      // The step that was running is the one that failed. A refusal because
      // the game is open always comes from the first step.
      update((l) => ({
        ...l,
        steps: l.steps.map((s) => {
          if (already && s.id === "check") return { ...s, state: "failed", detail: "Deadlock is already running" };
          return s.state === "active" ? { ...s, state: "failed" } : s;
        }),
        cancelling: false,
      }));
      finish(already ? "already" : cancelled ? "cancelled" : "failed", error.message);
      const game = await api.gameStatus().catch(() => null);
      if (game) set({ game });
      return;
    }

    // Steam has been asked, so every step before the wait is done, whether or
    // not its progress event has arrived yet. Now the game's process has to
    // show up.
    const asked = update((l) => ({ ...l, steps: l.steps.map((s) => (s.id === "wait" ? { ...s, state: "active" } : s.id === "map" ? s : { ...s, state: "done" })) }));
    if (asked?.cancelling) {
      // Cancel arrived after the last point where the launch could stop.
      logger.info(`launch ${kind}: the cancel came after Steam was asked`);
      update((l) => ({ ...l, cancelling: false, steps: l.steps.map((s) => (s.id === "wait" ? { ...s, state: "failed", detail: "cancelled" } : s)) }));
      finish("cancelled", "Too late to stop the launch: Steam already had the request, so Deadlock may still open. DCMM has stopped waiting.");
      return;
    }
    /** The game is open: its console log says when the map can be joined. */
    const waitForMap = async () => {
      setStep("map", "active");
      const since = Date.now();
      const giveUp = (why: string) => {
        logger.warn(`launch ${kind}: no address of ${map?.name}: ${why}`);
        setStep("map", "failed", why);
        finish("running", `Deadlock is running, but DCMM found no address to invite friends with (${why}).`);
      };
      while (mine === launchNo) {
        await sleep(launchTiming.pollMs);
        if (mine !== launchNo) return;
        try {
          const connect = await api.mapServer();
          if (connect) {
            logger.info(`launch ${kind}: ${map?.name} can be joined after ${Math.round((Date.now() - since) / 1000)} s`);
            setStep("map", "done");
            // There is something to copy: the dialog comes back when it was hidden.
            update((l) => ({ ...l, open: true, outcome: "running", message: "Deadlock is running and the map can be joined.", map: l.map && { ...l.map, connect } }));
            return;
          }
          if (!(await api.gameRunning())) return giveUp("the game was closed");
        } catch (error) {
          logger.warn("launch: could not ask for the map's address", error);
        }
        if (Date.now() - since > launchTiming.mapMs) return giveUp("nothing in the game's console log");
      }
    };
    /** Steam updated the game while it was started. That can take DCMM's lines
     *  out of gameinfo.gi, and repaired mods are made from the older files. */
    const afterSteamsUpdate = async () => {
      logger.info(`launch ${kind}: Steam updated the game; putting the mods in place again before it opens`);
      try {
        set({ game: await api.setModsEnabled(true) });
        get().setLibrary(await api.applyAfterUpdate());
      } catch (error) {
        logger.warn("launch: the mods could not be put in place again after Steam's update", error);
      }
    };
    /** Says it in the window, or as a message when that is hidden. */
    const tell = (change: Pick<Launching, "late" | "asks">) => {
      const now = update((l) => ({ ...l, ...change }));
      const text = change.asks ?? change.late;
      if (now && !now.open && text) get().toast("warning", text);
    };
    const started = Date.now();
    let steam: SteamStep | null = null;
    let steamSince = started;
    let line: string | null = null;
    while (mine === launchNo) {
      await sleep(launchTiming.pollMs);
      if (mine !== launchNo) return;
      let running = false;
      try {
        running = await api.gameRunning();
      } catch (error) {
        logger.warn("launch: could not ask whether Deadlock is running", error);
      }
      if (running) {
        logger.info(`launch ${kind}: Deadlock is running after ${Math.round((Date.now() - started) / 1000)} s`);
        update((l) => ({ ...l, late: null, asks: null, steps: l.steps.map((s) => (s.id === "wait" ? { ...s, state: "done", detail: null } : s)) }));
        set({ gameRunning: true });
        if (map) {
          await waitForMap();
          return;
        }
        finish("running", "Deadlock is running.");
        // Nothing left to read: the dialog closes by itself.
        await sleep(2500);
        if (mine === launchNo && get().launching?.outcome === "running") set({ launching: null });
        return;
      }
      const step = await api.launchStep().catch((error) => {
        logger.debug("launch: could not ask what Steam is doing", error);
        return null;
      });
      if (mine !== launchNo) return;
      if (step !== steam) {
        logger.info(`launch ${kind}: Steam ${step ? `is at "${step}"` : "says nothing"}`);
        if (steam === "updating" && modded) await afterSteamsUpdate();
        steam = step;
        steamSince = Date.now();
      }
      if (step === "failed") {
        const message = "Steam could not start Deadlock. The Steam window says why.";
        logger.error(`launch ${kind}: ${message}`);
        setStep("wait", "failed", message);
        finish("failed", message);
        return;
      }
      const percent = step === "updating" ? get().gameUpdate.percent : null;
      const says = step ? `${STEAM_SAYS[step]}${percent ? ` (${percent} %)` : ""}` : null;
      if (says !== line) {
        line = says;
        setStep("wait", "active", says);
      }
      const asks =
        step === "asking"
          ? "Steam has a question: have a look at its window. Deadlock opens once you have answered."
          : step === "installing" && Date.now() - steamSince >= launchTiming.askMs
            ? "Windows may be asking whether Steam may make changes to this PC. Deadlock opens once that is answered, or after two minutes without an answer."
            : null;
      if (asks !== (get().launching?.asks ?? null)) tell({ asks });
      const waited = (ms: number) => (ms >= 60_000 ? plural(Math.round(ms / 60_000), "minute") : plural(Math.round(ms / 1000), "second"));
      if (Date.now() - started > launchTiming.giveUpMs) {
        logger.warn(`launch ${kind}: Deadlock has not appeared after ${waited(launchTiming.giveUpMs)}; no longer waiting`);
        setStep("wait", "failed", "not seen");
        finish("slow", `Deadlock has not opened after ${waited(launchTiming.giveUpMs)}. DCMM has stopped watching, but the game can still open.`);
        return;
      }
      if (Date.now() - started > launchTiming.waitMs && !get().launching?.late) {
        logger.warn(`launch ${kind}: Deadlock has not appeared after ${waited(launchTiming.waitMs)}; still waiting`);
        tell({
          late: `Deadlock has not opened after ${waited(launchTiming.waitMs)}. Steam may be updating the game or waiting for an answer: have a look at the Steam window. DCMM goes on waiting.`,
        });
      }
    }
  },

  hideLaunch: () => {
    const launching = get().launching;
    if (!launching) return;
    if (launching.outcome === "working") {
      logger.info("launch dialog hidden; the launch keeps going");
      set({ launching: { ...launching, open: false } });
    } else {
      set({ launching: null });
    }
  },

  setModsEnabled: async (enabled) => {
    const game = await get().run(
      "gameinfo",
      () => api.setModsEnabled(enabled),
      enabled ? "Deadlock will now load your mods" : "Mods switched off (vanilla search paths restored)",
    );
    if (game) set({ game });
  },

  importPaths: async (paths) => {
    if (paths.length === 0) return;
    // Results arrive as toasts and a library event from the backend.
    await get().run("import", () => api.importFiles(paths));
  },

  queueDownload: async (request) => {
    const downloads = await get().run(`download:${request.fileId}`, () => api.downloadMod(request));
    if (downloads) {
      set({ downloads });
      get().toast("info", `Downloading "${request.name}"`);
    }
  },

  queueDownloads: async (requests, modName) => {
    let downloads: DownloadItem[] | null = null;
    for (const request of requests) {
      const answer = await get().run(`download:${request.fileId}`, () => api.downloadMod(request));
      if (answer) downloads = answer;
    }
    if (downloads) {
      set({ downloads });
      logger.info(`queued ${requests.length} file(s) of "${modName}"`);
      get().toast("info", `Downloading ${requests.length} files of "${modName}"`);
    }
  },

  queueAllFiles: async (requests, modName) => {
    const batch: Batch = { modName, left: new Set(requests.map((r) => r.fileId)), size: requests.length, arrived: 0, off: 0, modId: null };
    for (const request of requests) batches.set(request.fileId, batch);
    let downloads: DownloadItem[] | null = null;
    for (const request of requests) {
      const answer = await get().run(`download:${request.fileId}`, () => api.downloadMod(request));
      if (answer) downloads = answer;
      else {
        // Not taken: said by the error message, and nothing to wait for.
        batches.delete(request.fileId);
        batch.left.delete(request.fileId);
      }
    }
    if (!downloads) return;
    set({ downloads });
    logger.info(`queued all ${requests.length} missing files of "${modName}"`);
    get().toast("info", `Downloading ${requests.length} files of "${modName}"`);
  },

  donePicking: (modId, fileId) => set((s) => ({ filePicks: s.filePicks.filter((p) => !(p.modId === modId && p.fileId === fileId)) })),

  pauseDownload: async (id) => {
    const downloads = await get().run(`dl:${id}`, () => api.pauseDownload(id));
    if (downloads) set({ downloads });
  },

  resumeDownload: async (id) => {
    const downloads = await get().run(`dl:${id}`, () => api.resumeDownload(id));
    if (downloads) set({ downloads });
  },

  quickInstall: async (mod) => {
    const key = `${mod.model}:${mod.id}`;
    const open = () => get().showMod({ model: mod.model, id: mod.id });
    // Mature mods are confirmed in the details dialog, as before.
    if (isMature(mod, get().settings.nsfwLikely) && veilOf(get().settings.nsfwMode, get().nsfwChoices[key]) !== "shown") return open();
    const details = await get().run(`quick:${key}`, () => api.gbDetails(mod.model, mod.id));
    if (!details) return;
    const files = details.files.filter((f) => !f.archived);
    const only = files.length === 1 ? files[0] : null;
    const rarSupported = get().boot?.rarSupported ?? true;
    if (!only || details.removed || (/\.rar$/i.test(only.name) && !rarSupported)) {
      logger.info(`quick install of "${mod.name}": ${files.length} file(s) to choose from, opening the details`);
      return open();
    }
    logger.info(`quick install of "${mod.name}": queueing its only file ${only.name}`);
    set((s) => ({ quickQueued: { ...s.quickQueued, [key]: only.id } }));
    await get().queueDownload(buildDownloadRequest(details, only));
  },

  checkUpdates: async (quiet = false) => {
    if (get().busy.updates) return;
    set((s) => ({ busy: { ...s.busy, updates: true } }));
    try {
      const result = await api.checkUpdates();
      get().setLibrary(result.library);
      if (result.updates > 0) {
        get().toast("info", `${result.updates} mod update${result.updates === 1 ? "" : "s"} available`);
      } else if (!quiet) {
        get().toast(
          result.failed > 0 && result.failed === result.checked ? "warning" : "success",
          result.checked === 0
            ? "No GameBanana mods to check"
            : result.failed === result.checked
              ? "Could not reach GameBanana to check for updates"
              : "All mods are up to date",
        );
      }
    } catch (error) {
      logger.warn("update check failed", error);
      if (!quiet) get().toast("error", describeError(error));
    } finally {
      set((s) => {
        const { updates: _done, ...busy } = s.busy;
        return { busy };
      });
    }
  },

  updateMods: async (id, file = null) => {
    const downloads = await get().run(id ? `mod:${id}` : "update-all", () => api.updateMods(id, file));
    if (downloads) set({ downloads });
  },

  switchProfile: async (id) => {
    const library = await get().run("profile", () => api.setActiveProfile(id));
    if (library) get().setLibrary(library);
  },
}));

// -- selectors ---------------------------------------------------------------

export function activeProfile(library: LibraryState): Profile {
  return (
    library.profiles.profiles.find((p) => p.id === library.profiles.active) ??
    library.profiles.profiles[0]
  );
}

/** Mods in load order (highest priority first) with their enabled flag. */
export function orderedMods(library: LibraryState): { mod: InstalledMod; enabled: boolean }[] {
  const byId = new Map(library.mods.map((m) => [m.id, m]));
  const seen = new Set<string>();
  const out: { mod: InstalledMod; enabled: boolean }[] = [];
  for (const entry of activeProfile(library).entries) {
    const mod = byId.get(entry.modId);
    if (mod && !seen.has(mod.id)) {
      seen.add(mod.id);
      out.push({ mod, enabled: entry.enabled });
    }
  }
  for (const mod of library.mods) {
    if (!seen.has(mod.id)) out.push({ mod, enabled: false });
  }
  return out;
}

export function isSkin(mod: InstalledMod): boolean {
  return mod.kind === "skin" || /skin/i.test(mod.category ?? "");
}

export function activeDownloads(downloads: DownloadItem[]): number {
  return downloads.filter((d) => ["queued", "downloading", "waiting", "installing"].includes(d.status)).length;
}

export function updateCount(library: LibraryState): number {
  return library.mods.filter((m) => m.update).length;
}
