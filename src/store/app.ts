// Application state. Pages read from here and call the actions below; every
// action that can fail reports through a toast and the log file.

import { create } from "zustand";
import { api, AppError, EVENTS, on, setCommandTracing } from "../lib/api";
import { buildDownloadRequest } from "../lib/install";
import { logger } from "../lib/log";
import { readPref, writePref } from "../lib/prefs";
import { applyTheme, DEFAULT_THEME, findTheme, parseTheme, type Theme } from "../lib/themes";
import type {
  AppUpdateStatus,
  DownloadItem,
  DownloadRequest,
  GameStatus,
  GbModel,
  GbSummary,
  InstalledMod,
  LibraryState,
  OneClick,
  Profile,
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
  | "stats"
  | "themes"
  | "settings";

export type SettingsSection = "game" | "mods" | "application" | "backups" | "logging" | "information";
export type LibraryView = "grid" | "list";

export interface Toast extends ToastMessage {
  id: number;
}

export interface ConfirmOptions {
  title: string;
  message: string;
  confirmLabel?: string;
  danger?: boolean;
}

interface ConfirmRequest extends ConfirmOptions {
  resolve: (confirmed: boolean) => void;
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
  applyError: null,
};

const DEFAULT_SETTINGS: Settings = {
  gamePath: null,
  launchOptions: "",
  autoApply: true,
  checkUpdatesOnStart: true,
  backupBeforeUpdate: true,
  maxSnapshots: 5,
  deployMethod: "auto",
  nsfwMode: "blur",
  theme: DEFAULT_THEME.id,
  logLevel: "info",
  concurrentDownloads: 2,
  onboarded: false,
  autoUpdateApp: true,
};

const EMPTY_GAME: GameStatus = {
  found: false,
  path: null,
  manual: false,
  addonsPath: null,
  gameinfo: null,
  problem: null,
};

interface AppStore {
  phase: "loading" | "ready" | "error";
  fatal: string | null;
  boot: BootInfo | null;
  settings: Settings;
  game: GameStatus;
  library: LibraryState;
  /** DCMM's own updates; null until the backend has answered. */
  appUpdate: AppUpdateStatus | null;
  downloads: DownloadItem[];
  customThemes: Theme[];

  page: PageId;
  /** The sidebar shows icons only. */
  sidebarCollapsed: boolean;
  /** How the library lists mods: cards, or rows in load order. */
  libraryView: LibraryView;
  /** Which part of the Settings page is open. */
  settingsSection: SettingsSection;
  /** Lets other pages open Browse with a search already filled in. */
  browseIntent: { search: string; model: GbModel } | null;
  /** GameBanana mod shown in the details dialog. */
  openMod: { model: string; id: number; fileId?: number | null } | null;
  /** Installed mod shown in the details dialog. */
  openInstalled: string | null;
  welcomeOpen: boolean;
  /** Store item ("Mod:123") -> file id queued through its card. */
  quickQueued: Record<string, number>;
  toasts: Toast[];
  confirm: ConfirmRequest | null;
  busy: Record<string, boolean>;

  init: () => Promise<void>;
  navigate: (page: PageId) => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  setLibraryView: (view: LibraryView) => void;
  openSettings: (section: SettingsSection) => void;
  browseFor: (search: string, model?: GbModel) => void;
  showMod: (target: { model: string; id: number; fileId?: number | null } | null) => void;
  showInstalled: (id: string | null) => void;
  setWelcome: (open: boolean) => void;

  setAppUpdate: (status: AppUpdateStatus) => void;
  /** Looks for a newer DCMM now. */
  checkAppUpdate: () => Promise<void>;
  /** Closes DCMM and installs the downloaded update. */
  installAppUpdate: () => Promise<void>;
  toast: (level: ToastMessage["level"], message: string) => void;
  dismissToast: (id: number) => void;
  ask: (options: ConfirmOptions) => Promise<boolean>;
  answer: (confirmed: boolean) => void;

  /** Runs an async action with a busy flag and uniform error reporting. */
  run: <T>(key: string, action: () => Promise<T>, success?: string) => Promise<T | undefined>;
  setLibrary: (library: LibraryState) => void;
  saveSettings: (patch: Partial<Settings>) => Promise<boolean>;
  setCustomThemes: (themes: Theme[]) => Promise<void>;

  toggleMod: (id: string, enabled: boolean) => Promise<void>;
  removeMod: (mod: InstalledMod) => Promise<void>;
  reorder: (order: string[]) => Promise<void>;
  applyNow: () => Promise<void>;
  launch: (modded: boolean) => Promise<void>;
  setModsEnabled: (enabled: boolean) => Promise<void>;
  importPaths: (paths: string[]) => Promise<void>;
  queueDownload: (request: DownloadRequest) => Promise<void>;
  /** The install button on a store card: installs right away when the mod has
   *  exactly one file to choose from, otherwise opens its details. */
  quickInstall: (mod: GbSummary) => Promise<void>;
  checkUpdates: (quiet?: boolean) => Promise<void>;
  updateMods: (id: string | null) => Promise<void>;
  switchProfile: (id: string) => Promise<void>;
}

let toastId = 0;
/** React's StrictMode runs effects twice in development; start only once. */
let started = false;
/** Downloads whose completion we have already announced. */
const announced = new Set<string>();
let lastApplyError: string | null = null;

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
  downloads: [],
  customThemes: [],
  page: "dashboard",
  quickQueued: {},
  sidebarCollapsed: readPref("sidebar") === "collapsed",
  libraryView: readPref("library-view") === "list" ? "list" : "grid",
  settingsSection: "game",
  browseIntent: null,
  openMod: null,
  openInstalled: null,
  welcomeOpen: false,
  toasts: [],
  confirm: null,
  busy: {},

  init: async () => {
    if (started) return;
    started = true;
    try {
      // Subscribe first so nothing emitted during start-up is missed.
      await Promise.all([
        on<DownloadItem[]>(EVENTS.downloads, (downloads) => {
          for (const item of downloads) {
            if (announced.has(item.id)) continue;
            if (item.status === "done") {
              announced.add(item.id);
              get().toast("success", `${item.isUpdate ? "Updated" : "Installed"} "${item.name}"`);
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
        on<AppUpdateStatus>(EVENTS.appUpdate, (status) => get().setAppUpdate(status)),
      ]);

      const boot = await api.bootstrap();
      const stored = (await api.storeGet<unknown[]>("themes").catch(() => null)) ?? [];
      const customThemes = (Array.isArray(stored) ? stored : [])
        .map(parseTheme)
        .filter((t): t is Theme => t !== null);
      applyTheme(findTheme(boot.settings.theme, customThemes));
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
        game: boot.game,
        library: boot.library,
        customThemes,
        welcomeOpen: !boot.settings.onboarded,
      });
      // Downloads that finished before this window opened are old news.
      const downloads = await api.listDownloads().catch(() => [] as DownloadItem[]);
      for (const item of downloads) {
        if (item.status === "done" || item.status === "failed") announced.add(item.id);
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
      if (appUpdate) {
        // An event may already have delivered something newer.
        if (!get().appUpdate) set({ appUpdate });
        if (appUpdate.updatedFrom) {
          logger.info(`DCMM was updated from ${appUpdate.updatedFrom} to ${appUpdate.current}`);
          get().toast("success", `DCMM was updated from ${appUpdate.updatedFrom} to ${appUpdate.current}`);
        }
        if (appUpdate.startProblem) get().toast("error", appUpdate.startProblem);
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
  browseFor: (search, model = "Mod") => set({ page: "browse", browseIntent: { search, model } }),
  showMod: (openMod) => set({ openMod }),
  showInstalled: (openInstalled) => set({ openInstalled }),
  setWelcome: (welcomeOpen) => set({ welcomeOpen }),

  setAppUpdate: (status) => {
    const before = get().appUpdate;
    set({ appUpdate: status });
    // Say it once, when the state is reached.
    if (status.phase === before?.phase && status.version === before?.version) return;
    if (status.phase === "ready") {
      logger.info(`DCMM ${status.version} is downloaded and waits for the next start`);
      get().toast("info", `DCMM ${status.version} was downloaded and will be installed the next time you start DCMM`);
    } else if (status.phase === "available") {
      get().toast("info", `DCMM ${status.version} is available`);
    }
  },
  checkAppUpdate: async () => {
    const status = await get().run("app-update", () => api.appUpdateCheck());
    if (!status) return;
    get().setAppUpdate(status);
    if (status.phase === "upToDate") get().toast("success", `DCMM ${status.current} is the newest version`);
    else if (status.phase === "failed") get().toast("error", `Could not check for a new DCMM version: ${status.error ?? "unknown error"}`);
  },
  installAppUpdate: async () => {
    await get().run("app-update-install", () => api.appUpdateInstallNow());
  },

  toast: (level, message) => {
    const id = ++toastId;
    // At most three at a time, so a burst of messages cannot cover the page.
    set((s) => ({ toasts: [...s.toasts.slice(-2), { id, level, message }] }));
    const lifetime = level === "error" ? 9000 : level === "warning" ? 7000 : 4000;
    window.setTimeout(() => get().dismissToast(id), lifetime);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  ask: (options) =>
    new Promise<boolean>((resolve) => {
      get().confirm?.resolve(false);
      set({ confirm: { ...options, resolve } });
    }),
  answer: (confirmed) => {
    get().confirm?.resolve(confirmed);
    set({ confirm: null });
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
  },

  saveSettings: (patch) => {
    // Saves run one after another. Each sends the complete settings object,
    // so it has to start from what the previous save returned; two quick
    // changes would otherwise overwrite each other.
    const job = settingsQueue.then(async () => {
      const next = { ...get().settings, ...patch };
      const saved = await get().run("settings", () => api.saveSettings(next));
      if (!saved) return false;
      setCommandTracing(saved.settings.logLevel === "debug" || saved.settings.logLevel === "trace");
      set({ settings: saved.settings, game: saved.game });
      get().setLibrary(saved.library);
      if (patch.theme !== undefined) {
        applyTheme(findTheme(saved.settings.theme, get().customThemes));
      }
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
    const library = await get().run(`mod:${id}`, () => api.setModEnabled(id, enabled));
    if (library) get().setLibrary(library);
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
    const library = await get().run("apply", () => api.applyMods(), "Mods applied to the game folder");
    if (library) get().setLibrary(library);
    else {
      const fresh = await api.getLibrary().catch(() => null);
      if (fresh) set({ library: fresh });
    }
  },

  launch: async (modded) => {
    const launched = await get().run(
      modded ? "launch-modded" : "launch-vanilla",
      () => api.launchGame(modded),
      modded ? "Starting Deadlock with mods" : "Starting Deadlock without mods",
    );
    if (launched) {
      set({ game: launched.game });
      get().setLibrary(launched.library);
    } else {
      const game = await api.gameStatus().catch(() => null);
      if (game) set({ game });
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

  quickInstall: async (mod) => {
    const key = `${mod.model}:${mod.id}`;
    const open = () => get().showMod({ model: mod.model, id: mod.id });
    // Mature mods are confirmed in the details dialog, as before.
    if (mod.nsfw && get().settings.nsfwMode !== "show") return open();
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
    await get().queueDownload(buildDownloadRequest(details, only, null));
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

  updateMods: async (id) => {
    const downloads = await get().run(id ? `mod:${id}` : "update-all", () => api.updateMods(id));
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
  return downloads.filter((d) => ["queued", "downloading", "installing"].includes(d.status)).length;
}

export function updateCount(library: LibraryState): number {
  return library.mods.filter((m) => m.update).length;
}
