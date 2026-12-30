// Starting and stopping Deadlock, and what is asked before.

import { AppError, api } from "../lib/api";
import { plural } from "../lib/format";
import { effectsOf } from "../lib/health";
import { launchTiming } from "../lib/launchTiming";
import { logger } from "../lib/log";
import type { SteamStep } from "../lib/types";
import { tellWhatWaited } from "./notifying";
import { activeProfile } from "./selectors";
import type { AppStore, GetApp, LaunchStep, LaunchStepId, Launching, SetApp } from "./state";

/** After an update of the game DCMM holds all mods against its new files.
 *  Which of them need a fix is only known after that. */
async function untilLookedAt(get: () => AppStore): Promise<void> {
  const waiting = get().library.looking;
  if (waiting === 0) return;
  logger.info(`launch with mods: waits for the look at ${plural(waiting, "mod")}`);
  get().toast("info", "DCMM compares your mods with the new files of the game first. The launch goes on right after.");
  const until = Date.now() + launchTiming.lookMs;
  while (get().library.looking > 0 && Date.now() < until) await sleep(150);
}

/** Before a launch with mods: switched-on mods that DCMM could fix are
 *  offered a fix. False when the user cancels. */
async function askAboutOutdatedMods(get: () => AppStore): Promise<boolean> {
  await untilLookedAt(get);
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

/** Counts launches, so an older one stops waiting when a newer one starts. */
let launchNo = 0;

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

export const launchingActions = (set: SetApp, get: GetApp) =>
  ({
    refreshGameRunning: async () => {
      try {
        get().setGameRunning(await api.gameRunning());
      } catch (error) {
        logger.debug("could not ask whether Deadlock is running", error);
      }
    },
    setGameRunning: (running) => {
      if (running === get().gameRunning) return;
      logger.info(`Deadlock is ${running ? "running" : "closed"}`);
      set({ gameRunning: running });
      // What waited for the end of the game is done a moment later, and told with the rest.
      if (!running) window.setTimeout(tellWhatWaited, 8000);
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
          await get().lookAtMods();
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
        if (crash) {
          logger.info(`crash check: shown (${crash.changes.length} change(s), ${crash.suspects.length} mod(s) named)`);
          get().tell("warning", "Deadlock closed unexpectedly. DCMM shows what is different from the last time it ran well.");
        }
        set({ crash });
      } catch (error) {
        logger.warn("the crash check's report could not be read", error);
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
      if (launching?.outcome !== "working" || launching.cancelling) return;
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
  }) satisfies Partial<AppStore>;
