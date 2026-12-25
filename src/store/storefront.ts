// The Mods Store: filters, favorites, download counts.

import { api, describeError } from "../lib/api";
import { logger } from "../lib/log";
import { writePref } from "../lib/prefs";
import { COUNT_ENTRIES, COUNT_MAX_AGE, MAX_FAVORITES, asFavorite, sameItem, saveNsfwChoices } from "./remembered";
import { type AppStore, DEFAULT_STORE_FILTERS, type DownloadCount, type GetApp, type SetApp, type StoreFilters } from "./state";

/** Cards ask one by one; the asks of a moment go out as one request per section. */
const countQueue = new Map<string, { model: string; id: number }>();

/** Counts asked for and not answered yet: a card shown again meanwhile waits for that answer. */
const countAsked = new Set<string>();

let countTimer: number | null = null;

let countSaveTimer: number | null = null;

export const storefrontActions = (set: SetApp, get: GetApp) =>
  ({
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
    // An author's page is the store narrowed to one member, with that member's
    // details on top. It starts without search and category; the way back brings
    // the store as it was, also when one author led to another.
    showAuthor: (author) => {
      logger.debug(`author page: ${author.name} (#${author.id})`);
      if (!get().storeFilters.author) set({ storeBeforeAuthor: get().storeFilters });
      get().setStoreFilters({ author, page: 1, searchText: "", rootId: null, subId: null, favorites: false, maps: false, collections: false });
      set({ openMod: null, page: "browse" });
    },
    leaveAuthor: () => {
      const before = get().storeBeforeAuthor;
      logger.debug("author page: back to the store");
      set({ storeBeforeAuthor: null });
      get().setStoreFilters(before ? { ...before, nsfw: get().storeFilters.nsfw } : { author: null, page: 1 });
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
  }) satisfies Partial<AppStore>;
