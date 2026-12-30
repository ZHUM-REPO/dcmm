// The mods of the library: on and off, their order, profiles.

import { api } from "../lib/api";
import { formatBytes, heroKey, plural } from "../lib/format";
import { groupsOf } from "../lib/groups";
import { buildDownloadRequest } from "../lib/install";
import { logger } from "../lib/log";
import { lackingOf, named } from "../lib/requirements";
import { activeProfile, isSkin } from "./selectors";
import type { AppStore, GetApp, SetApp, SkinChoice } from "./state";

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

/** Before mods are switched on: says what they need that is not on, by what
 *  their authors list. Returns the mods to switch on, with those that were
 *  only off if that is wanted, or null when nothing is to happen. */
async function askAboutNeeds(get: () => AppStore, ids: string[]): Promise<string[] | null> {
  const { library, settings } = get();
  const mods = library.mods.filter((m) => ids.includes(m.id));
  const lacking = settings.needsWarning ? lackingOf(library, mods) : [];
  if (lacking.length === 0) return ids;
  const one = mods.length === 1;
  const off = lacking.flatMap((l) => l.mod ?? []);
  const missing = lacking.flatMap((l) => (l.mod ? [] : [l.need]));
  const says = `${one ? `The author of "${mods[0].name}" says` : "Their authors say"} on GameBanana that ${one ? "it does" : "these mods do"} not work without.`;
  const list = (names: string[], tail: string) => `${named(names)} ${names.length === 1 ? "is" : "are"} ${tail}`;
  const isOff = list(
    off.map((m) => m.name),
    "in your library, but switched off.",
  );
  const common = {
    title: one ? `"${mods[0].name}" needs ${lacking.length === 1 ? "another mod" : "other mods"}` : "Some of these mods need others",
    tickLabel: "Don't ask again",
    onTick: () => void get().saveSettings({ needsWarning: false }),
  };
  const log = (answer: string) => logger.info(`${mods.map((m) => `"${m.name}"`).join(", ")}: needs ${lacking.map((l) => `"${l.need.name}" (${l.mod ? "off" : "missing"})`).join(", ")}: ${answer}`);
  if (missing.length === 0) {
    const answer = await get().choose({ ...common, message: `${isOff} ${says}`, confirmLabel: off.length === 1 && one ? "Enable both" : "Enable all", altLabel: one ? "Only this one" : "Only these" });
    log(answer);
    return answer === "cancel" ? null : answer === "confirm" ? [...ids, ...off.map((m) => m.id)] : ids;
  }
  const answer = await get().choose({
    ...common,
    message: `${list(
      missing.map((n) => n.name),
      "not in your library.",
    )} ${off.length > 0 ? `${isOff} ` : ""}${says}`,
    confirmLabel: "Look at it",
    altLabel: "Enable anyway",
  });
  log(answer);
  if (answer === "confirm") {
    get().showMod({ model: missing[0].model, id: missing[0].itemId });
    return null;
  }
  return answer === "alt" ? ids : null;
}

/** Switches mods on or off together, without a word about what they need. */
async function switchMany(get: () => AppStore, ids: string[], enabled: boolean): Promise<boolean> {
  if (enabled && get().settings.heroConflictWarning && !(await askAboutHeroDoubles(get, ids))) return false;
  const library = await get().run("selection", () => api.setModsEnabledMany(ids, enabled), `${plural(ids.length, "mod")} ${enabled ? "enabled" : "disabled"}`);
  if (library) get().setLibrary(library);
  return !!library;
}

let lastApplyError: string | null = null;

/** Saved changes waited for the game in the last snapshot (said once). */
let lastWaiting = false;

export const libraryActions = (set: SetApp, get: GetApp) =>
  ({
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
    lookAtMods: async () => {
      try {
        get().setLibrary(await api.lookAtMods());
      } catch (error) {
        logger.warn("the mods could not be compared with the game's files", error);
      }
    },
    takeFiles: async (files) => {
      const done = await get().run("unmanaged", () => api.importUnmanaged(files));
      set({ taking: null });
      if (!done) return 0;
      get().setLibrary(done.library);
      logger.info(`files of the game's folder: ${done.taken} of ${files.length} are in the library`);
      if (done.failed.length > 0) {
        const one = done.failed.length === 1;
        const why = done.failed.map(([name, reason]) => `${name} (${reason.replace(/\.$/, "")})`).join(", ");
        get().toast("warning", `${one ? "One file was" : `${done.failed.length} files were`} not added and stay${one ? "s" : ""} in the game's folder: ${why}.`);
      }
      return done.taken;
    },
    importBundle: async (path, options) => {
      const done = await get().run("import", () => api.importInterchange(path, options), "Import finished");
      set({ taking: null });
      if (!done) return null;
      get().setLibrary(done.library);
      return done.result;
    },
    toggleMod: async (id, enabled) => {
      if (enabled) {
        const wanted = await askAboutNeeds(get, [id]);
        if (!wanted) return;
        const others = wanted.filter((other) => other !== id);
        if (others.length > 0 && !(await switchMany(get, others, true))) return;
      }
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
    setManyEnabled: async (chosen, enabled) => {
      if (chosen.length === 0) return false;
      const ids = enabled ? await askAboutNeeds(get, chosen) : chosen;
      return ids ? switchMany(get, ids, enabled) : false;
    },
    tellNeeds: (id) => {
      const { library, settings } = get();
      const mod = library.mods.find((m) => m.id === id);
      const on = activeProfile(library).entries.some((e) => e.modId === id && e.enabled);
      // One that came in switched off is asked about when it is switched on.
      if (!mod || !on || !settings.needsWarning) return;
      const lacking = lackingOf(library, [mod]);
      const [first] = lacking;
      if (!first) return;
      logger.info(`"${mod.name}" needs ${lacking.map((l) => `"${l.need.name}" (${l.mod ? "off" : "missing"})`).join(", ")}`);
      const off = lacking.flatMap((l) => l.mod ?? []);
      const missing = lacking.filter((l) => !l.mod);
      const names = named((missing.length > 0 ? missing : lacking).map((l) => l.need.name));
      const need = missing[0]?.need;
      if (need) get().toast("warning", `"${mod.name}" needs ${names}, which you do not have.`, { label: "Look at it", run: () => get().showMod({ model: need.model, id: need.itemId }) }, true);
      else
        get().toast(
          "warning",
          `"${mod.name}" needs ${names}, which ${off.length === 1 ? "is" : "are"} switched off.`,
          {
            label: "Enable",
            run: () =>
              void switchMany(
                get,
                off.map((m) => m.id),
                true,
              ),
          },
          true,
        );
    },
    setGroups: async (groups, said) => {
      const before = groupsOf(get().library);
      const profile = get().library.profiles.active;
      const library = await get().run("groups", () => api.groupsSet(groups));
      if (!library) return false;
      get().setLibrary(library);
      if (said) {
        get().toast("success", said, {
          label: "Undo",
          run: () => {
            // Only where it was done: the message can outlast the profile.
            if (get().library.profiles.active === profile) void get().setGroups(before);
          },
        });
      }
      return true;
    },
    copyGroups: async (to) => {
      const library = await get().run("groups", () => api.groupsCopy(to.id), `"${to.name}" has the same groups now`);
      if (library) get().setLibrary(library);
      return !!library;
    },
    updateSelected: async (picked) => {
      const allowed = await get().mayUpdate(get().library.mods.filter((m) => picked.includes(m.id)));
      if (!allowed?.length) return;
      const ids = allowed.map((m) => m.id);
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
      if (mod.source.type === "site") return get().reinstallFromSite(mod);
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
    setModsEnabled: async (enabled) => {
      const game = await get().run(
        "gameinfo",
        () => api.setModsEnabled(enabled),
        enabled ? "Deadlock will now load your mods" : "Mods switched off (vanilla search paths restored)",
      );
      if (game) set({ game });
    },
    switchProfile: async (id) => {
      const library = await get().run("profile", () => api.setActiveProfile(id));
      if (library) get().setLibrary(library);
    },
  }) satisfies Partial<AppStore>;
