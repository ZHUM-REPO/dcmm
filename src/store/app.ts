// Application state. Pages read from here and call the actions below; every
// action that can fail reports through a toast and the log file.
import { create } from "zustand";
import { AppError, EVENTS, api, describeError, on } from "../lib/api";
import { upToDateLine } from "../lib/appUpdate";
import { readBackdropOptions, saveBackdropOptions } from "../lib/backdrop";
import { newerOf, planWhatsNew, releasesUpTo } from "../lib/changelog";
import { inMenu } from "../lib/extras";
import { plural } from "../lib/format";
import { canTell, DAMAGED_NAMES } from "../lib/damage";
import { gameWatch } from "../lib/launchTiming";
import { logger, setLogLevel } from "../lib/log";
import { applyNsfwBlur } from "../lib/mature";
import { readPref, writePref } from "../lib/prefs";
import { single } from "../lib/telling";
import { parseChanges } from "../lib/shortcuts";
import { wear } from "../lib/seasons";
import { type Theme, findTheme, parseTheme } from "../lib/themes";
import type {
  AppUpdateStatus,
  Damage,
  DownloadItem,
  Follow,
  GameStatus,
  LaunchProgress,
  LibraryState,
  Link,
  SiteProgress,
  TakingStep,
  ToastMessage,
} from "../lib/types";
import { batchDone, batches, downloadingActions, isUnderWay } from "./downloading";
import { launchingActions } from "./launching";
import { libraryActions } from "./library";
import { WHATS_NEW_SEEN, notesSeen, parseFacts, parseFavorites, parseNsfwChoices, rememberedStoreFilters, saveNsfwChoices, sortRemembered } from "./remembered";
import { keepForLater, notify, whenLookedAt } from "./notifying";
import { pluggingActions } from "./plugging";
import { commonsActions } from "./commons";
import { reportingActions } from "./reporting";
import { searchingActions } from "./searching";
import { sitingActions } from "./siting";
import { ALL_MODS, type AppStore, type Choice, DEFAULT_SETTINGS, DEFAULT_SITE_VIEW, EMPTY_GAME, EMPTY_LIBRARY, configOf } from "./state";
import { storefrontActions } from "./storefront";

/** Tail of the chain of settings saves (see saveSettings). */
let settingsQueue: Promise<unknown> = Promise.resolve();

let toastId = 0;
/** React's StrictMode runs effects twice in development; start only once. */
let started = false;
/** Downloads whose completion we have already announced. */
const announced = new Set<string>();
/** Updates we have already said are waiting for the game to close. */
const announcedWaiting = new Set<string>();

export const useApp = create<AppStore>((set, get) => ({
  phase: "loading",
  fatal: null,
  boot: null,
  settings: DEFAULT_SETTINGS,
  game: EMPTY_GAME,
  library: EMPTY_LIBRARY,
  taking: null,
  appUpdate: null,
  appUpdateLater: null,
  downloads: [],
  customThemes: [],
  page: "dashboard",
  quickQueued: {},
  sidebarCollapsed: readPref("sidebar") === "collapsed",
  libraryView: readPref("library-view") === "list" ? "list" : "grid",
  libraryFilters: ALL_MODS,
  storeView: readPref("store-view") === "list" ? "list" : "grid",
  collectionsView: { open: null, search: "", sort: "default", minItems: 0, page: 1 },
  settingsSection: "game",
  storeFilters: rememberedStoreFilters(),
  storeBeforeAuthor: null,
  plugins: [],
  openPlugin: null,
  sites: [],
  siteReading: {},
  siteView: DEFAULT_SITE_VIEW,
  openSiteMod: null,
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
      get().fail(error, "The shortcuts could not be saved; they last until DCMM closes.");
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
  facts: {},
  shownAnyway: {},
  openMod: null,
  openInstalled: null,
  previewing: null,
  picturing: null,
  sounding: null,
  shining: null,
  configSource: null,
  openLink: null,
  siteLink: null,
  welcomeOpen: false,
  damaged: [],
  whatsNew: null,
  crash: null,
  ending: null,
  lastFault: null,
  reporting: null,
  commonsServer: null,
  votes: {},
  said: {},
  telling: null,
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
        on<SiteProgress>(EVENTS.sites, (progress) => set((s) => ({ siteReading: { ...s.siteReading, [progress.key]: progress } }))),
        on<DownloadItem[]>(EVENTS.downloads, (downloads) => {
          for (const item of downloads) {
            if (item.status === "waiting" && !announcedWaiting.has(item.id)) {
              // Deadlock is running: the update is installed once it is closed.
              announcedWaiting.add(item.id);
              logger.info(`update for "${item.name}" waits until Deadlock is closed`);
              get().toast("info", `The update for "${item.name}" will be installed when you close Deadlock`, undefined, true);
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
                const message = `${item.fileName} of "${batch.modName}" failed: ${item.error ?? "unknown error"}`;
                get().fail({ code: item.fault ? "io" : "download" }, message);
              }
              if (batch.left.size === 0) get().toast(...batchDone(batch, (id) => get().showInstalled(id)));
              continue;
            }
            if (item.status === "done") {
              announced.add(item.id);
              // A new mod may hold several VPKs: the picker asks which to use
              // (it lets go of mods that turn out to have one).
              const modId = item.modId;
              if (!item.isUpdate && !item.chosen && modId && !get().filePicks.some((p) => p.modId === modId && p.fileId === item.fileId)) {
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
                get().toast("info", `"${item.name}": ${item.note}`, config?.only ? look : undefined, true);
              } else {
                get().toast("success", `${item.isUpdate ? "Updated" : "Installed"} "${item.name}"`);
              }
              if (modId) get().tellNeeds(modId);
            } else if (item.status === "failed") {
              announced.add(item.id);
              get().fail({ code: item.fault ? "io" : "download" }, `"${item.name}" failed: ${item.error ?? "unknown error"}`);
            }
          }
          // What was said about files that are there now has done its part.
          const left = new Set(downloads.filter(isUnderWay).map((d) => d.fileId));
          set((s) => ({ downloads, toasts: s.toasts.filter((t) => !t.files || t.files.some((f) => left.has(f))) }));
        }),
        on<LibraryState>(EVENTS.library, (library) => get().setLibrary(library)),
        // One that comes late says nothing any more.
        on<TakingStep>(EVENTS.taking, (taking) => (get().busy.unmanaged || get().busy.import) && set({ taking })),
        on<null>(EVENTS.link, () => {
          const follow = (links: Link[]) => links.length > 0 && get().followLink(links.at(-1)!);
          api.takeLinks().then(follow, (error: unknown) => logger.error("a link could not be followed", error));
        }),
        on<Damage>(EVENTS.damaged, (damage) => {
          if (canTell(damage)) set((s) => ({ damaged: [...s.damaged, damage] }));
        }),
        on<ToastMessage & { whilePlaying?: boolean; code?: string }>(EVENTS.toast, (t) => {
          if (t.code) get().fail({ code: t.code }, t.message);
          else get().toast(t.level, t.message, undefined, t.whilePlaying);
        }),
        // The shell reports each step of a launch as it happens.
        on<LaunchProgress>(EVENTS.launch, ({ step, state, detail }) => {
          const launching = get().launching;
          if (launching?.outcome !== "working") return;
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
        on<null>(EVENTS.commonsServer, () => void get().loadCommons()),
        on<null>(EVENTS.crash, () => void get().loadCrash()),
        on<null>(EVENTS.broke, () => void get().loadEnding()),
        on<boolean>(EVENTS.gameRunning, (running) => get().setGameRunning(running)),
        on<GameStatus>(EVENTS.gameStatus, (game) => set({ game })),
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
      // The window's own lists. What cannot be read is told once the window is there.
      const unread: string[] = [];
      const kept = (name: Damage["what"]) =>
        api.storeGet<unknown>(name).catch((error: unknown) => {
          logger.warn(`the list "${name}" could not be read`, error);
          const title = DAMAGED_NAMES[name]?.title;
          if (title) unread.push(title);
          return null;
        });
      const stored = await kept("themes");
      const customThemes = (Array.isArray(stored) ? stored : [])
        .map(parseTheme)
        .filter((t): t is Theme => t !== null);
      const favorites = parseFavorites(await kept("favorites"));
      if (favorites.length > 0) logger.info(`${favorites.length} favorite(s) loaded`);
      const player = await api.player().catch((error) => {
        logger.warn("the connected Steam account could not be read", error);
        return null;
      });
      if (player) logger.info(`a Steam account is connected (${player.connectedBy})`);
      set({ player, favorites, facts: parseFacts(await kept("counts")) });
      if (boot.settings.nsfwRemember) set({ nsfwChoices: parseNsfwChoices(await kept("nsfw-choices")) });
      set({ shortcutChanges: parseChanges(await kept("shortcuts")) });
      applyNsfwBlur(boot.settings.nsfwBlur);
      wear(findTheme(boot.settings.theme, customThemes));
      // The picture behind the app is not needed to start: it follows.
      void api
        .backgroundGet()
        .then((backdrop) => {
          if (backdrop) logger.info(`background picture loaded (${Math.round((backdrop.length * 3) / 4 / 1024)} KB)`);
          set({ backdrop });
        })
        .catch((error) => logger.warn("the background picture could not be read", error));
      setLogLevel(boot.settings.logLevel);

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
        // The window's own lists were read before this.
        damaged: [...boot.damaged, ...get().damaged],
      });
      if (boot.library.looking > 0) void get().lookAtMods();
      for (const title of unread) get().fail({ code: "bad_data" }, `${title} could not be read. Nothing is saved over it: close DCMM and open it again.`);
      // A search for a broken mod goes on where it was.
      set({ search: await api.searchState().catch(() => null) });
      // A crash while DCMM was closed, or one that was not answered.
      void get().loadCrash();
      void get().loadEnding();
      void get().loadCommons();
      void get().loadSites();
      void get().loadPlugins();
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

      // Said once: some want it that way.
      if (boot.elevated && readPref("told-elevated") === null) {
        writePref("told-elevated", "yes");
        const told = "DCMM was started as administrator. It works without that, and Windows lets no file be dropped on its window now. What DCMM starts, such as Steam, gets the same rights.";
        get().toast("warning", told, { label: "OK", run: () => {} });
      }

      // The window is open: from here on nothing that fails takes it away again.
      const links = await api.uiReady().catch((error: unknown) => {
        logger.error("install links could not be asked for", error);
        return [] as Link[];
      });
      const last = links.at(-1);
      if (last) get().followLink(last);

      if (boot.settings.checkUpdatesOnStart && boot.library.mods.length > 0) {
        void get().checkUpdates(true);
      }

      // Somebody changed gameinfo.gi by hand since the last time.
      if (boot.game.found && inMenu(boot.settings, "performance")) {
        void api
          .perfState()
          .then(({ outside }) => {
            if (!outside) return;
            get().toast("info", `gameinfo.gi was changed outside DCMM (${plural(outside.settings.length + outside.engine.length, "setting")}). It can be kept as a performance config.`, {
              label: "Look at it",
              run: () => get().navigate("performance"),
            });
          })
          .catch((error: unknown) => logger.debug("whether gameinfo.gi was changed could not be seen", error));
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
        if (appUpdate.startProblem) get().fail({ code: "io" }, appUpdate.startProblem);
      }

      // What changed since the version this person had, once per version.
      const seen = notesSeen();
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

  navigate: (page) => {
    if (page !== get().page) logger.debug(`page: ${page}`);
    set({ page });
  },
  setSidebarCollapsed: (sidebarCollapsed) => {
    writePref("sidebar", sidebarCollapsed ? "collapsed" : "open");
    set({ sidebarCollapsed });
  },
  openSettings: (settingsSection) => {
    set({ settingsSection });
    get().navigate("settings");
  },
  setLibraryFilters: (patch) => set((s) => ({ libraryFilters: { ...s.libraryFilters, ...patch } })),
  openLibrary: (status) => {
    logger.debug(`mods library: opened on "${status}"`);
    set({ libraryFilters: { ...ALL_MODS, status } });
    get().navigate("library");
  },
  setLibraryView: (libraryView) => {
    writePref("library-view", libraryView);
    set({ libraryView });
  },
  showMod: (openMod) => set({ openMod }),
  showInstalled: (openInstalled) => set({ openInstalled }),
  // A mod's page would lie on top of the window that shows it.
  showConfigIn: (configSource) => set(configSource ? { configSource, page: "performance", openMod: null, openInstalled: null } : { configSource }),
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
  closeDamaged: () => set({ damaged: [] }),
  openWhatsNew: () => {
    const version = get().boot?.version;
    if (!version) return;
    logger.info("what's new: opened with every version");
    set({ whatsNew: { reason: "all", releases: releasesUpTo(version), from: null, updatedFrom: null } });
  },
  closeWhatsNew: () => {
    const version = get().boot?.version;
    if (version) writePref(WHATS_NEW_SEEN, newerOf(notesSeen(), version));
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

  downloadToast: (message, files) => {
    set((s) => ({ toasts: [...s.toasts.slice(-2), { id: ++toastId, level: "info", message, files }] }));
  },
  toast: (level, message, action, whilePlaying, fault) => {
    const id = ++toastId;
    logger.debug(`message shown (${level}): ${message}`);
    // At most three at a time, so a burst of messages cannot cover the page,
    // and the same one is not there twice.
    set((s) => ({ toasts: [...s.toasts.filter((t) => t.message !== message).slice(-2), { id, level, message, action, fault }], ...(fault ? { lastFault: fault } : {}) }));
    const lifetime = action || fault ? 15_000 : level === "error" ? 9000 : level === "warning" ? 7000 : 4000;
    // Behind another window nobody has seen it yet.
    whenLookedAt(() => window.setTimeout(() => get().dismissToast(id), lifetime));
    if (!(whilePlaying && get().gameRunning)) get().tell(level, message);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  tell: (level, text) => {
    if (!get().settings.notifications || document.hasFocus()) return;
    if (get().gameRunning) keepForLater({ level, text });
    else notify(single(text));
  },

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
        logger.failed("steam sign-in failed", error);
        get().fail(error);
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
      logger.info(`action "${key}" done`);
      if (success) get().toast("success", success);
      return result;
    } catch (error) {
      logger.failed(`action "${key}" failed`, error);
      get().fail(error);
      // It may have got half way, as when one mod of ten could not be removed.
      if (get().phase === "ready") {
        api
          .getLibrary()
          .then((library) => get().setLibrary({ ...library, applyError: library.deploy?.inSync === false ? get().library.applyError : null }))
          .catch((e: unknown) => logger.debug("the library could not be asked for again", e));
      }
      return undefined;
    } finally {
      set((s) => {
        const { [key]: _done, ...busy } = s.busy;
        return { busy };
      });
    }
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
      setLogLevel(saved.settings.logLevel);
      set({ settings: saved.settings, game: saved.game });
      // A new default order shows in the store at once.
      if (patch.storeDefaultSort !== undefined) get().setStoreFilters({ sort: saved.settings.storeDefaultSort, page: 1 });
      // Pages and continuous scrolling count the page differently: start at the top.
      if (patch.storeScrolling !== undefined) get().setStoreFilters({ page: 1 });
      get().setLibrary(saved.library);
      if (patch.theme !== undefined) {
        wear(findTheme(saved.settings.theme, get().customThemes));
      }
      if (patch.nsfwBlur !== undefined) applyNsfwBlur(saved.settings.nsfwBlur);
      // Not remembered: nothing stays on disk. Remembered: what was chosen
      // since the start is kept from now on.
      if (patch.nsfwRemember !== undefined) saveNsfwChoices(saved.settings.nsfwRemember ? get().nsfwChoices : {});
      return true;
    });
    settingsQueue = job.catch(() => false); // quiet: who asked for the change hears of it
    return job;
  },

  alterSettings: (change) => {
    const job = settingsQueue.then(async () => {
      const done = await change();
      if (!done) return false;
      set({ settings: done.settings, ...(done.game ? { game: done.game } : {}) });
      if (done.library) get().setLibrary(done.library);
      return true;
    });
    settingsQueue = job.catch(() => false); // quiet: who asked for the change hears of it
    return job;
  },

  setCustomThemes: async (customThemes) => {
    set({ customThemes });
    await get().run("themes", () => api.storeSet("themes", customThemes));
    wear(findTheme(get().settings.theme, customThemes));
  },

  loadFollows: async () => {
    try {
      get().setFollows(await api.follows());
    } catch (error) {
      logger.warn("the mods that are being made could not be read", error);
      get().fail(error, `What you follow could not be read: ${describeError(error)}`);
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

  ...launchingActions(set, get),
  ...reportingActions(set, get),
  ...commonsActions(set, get),
  ...storefrontActions(set, get),
  ...downloadingActions(set, get),
  ...libraryActions(set, get),
  ...searchingActions(set, get),
  ...sitingActions(set, get),
  ...pluggingActions(set, get),
}));

// -- selectors ---------------------------------------------------------------
