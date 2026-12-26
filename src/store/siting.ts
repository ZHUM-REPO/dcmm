// Mod sources: other sites somebody added, what the store shows of them, and
// installing from them.

import { api } from "../lib/api";
import { formatBytes, plural } from "../lib/format";
import { logger } from "../lib/log";
import { entryOfSite, hostNames, hostsOf } from "../lib/sites";
import type { Site } from "../lib/types";
import { type AppStore, DEFAULT_SITE_VIEW, type GetApp, type SetApp } from "./state";

/** A list older than this is read again when the site is opened in the store. */
const FRESH_FOR = 30 * 60;

export const sitingActions = (set: SetApp, get: GetApp) =>
  ({
    loadSites: async () => {
      const sites = await get().run("sites", () => api.sites());
      if (sites) set({ sites });
    },
    addSite: async (site) => {
      const sites = await get().run("site-add", () => api.siteAdd(site.url, hostsOf(site)));
      if (!sites) return false;
      set({ sites });
      logger.info(`mod sources: added "${site.name}" (${site.url})`);
      const read = await get().readSite(site.key);
      if (read) get().toast("success", `"${site.name}" was added: ${plural(read.mods, "mod")}.`, { label: "Open in the store", run: () => get().openSite(site.key) });
      return true;
    },
    readSite: async (key) => {
      if (get().busy[`site:${key}`]) return null;
      const site = await get().run(`site:${key}`, () => api.siteRefresh(key));
      set((s) => {
        const { [key]: _done, ...siteReading } = s.siteReading;
        return { siteReading, sites: site ? s.sites.map((x) => (x.key === key ? site : x)) : s.sites };
      });
      if (site) return site;
      // Why it failed is kept with the site and shown there.
      await get().loadSites();
      return null;
    },
    setSite: async (key, change) => {
      const sites = await get().run(`site-set:${key}`, () => api.siteSet(key, change));
      if (sites) set({ sites });
    },
    removeSite: async (site) => {
      const own = get().library.mods.filter((m) => m.source.type === "site" && m.source.site === site.key).length;
      const sure = await get().ask({
        title: `Remove "${site.name}"?`,
        message: `DCMM forgets the site and does not ask it for anything any more.${own > 0 ? ` ${plural(own, "mod")} from it ${own === 1 ? "stays" : "stay"} in your library.` : ""}`,
        confirmLabel: "Remove",
        danger: true,
      });
      if (!sure) return;
      const sites = await get().run(`site-set:${site.key}`, () => api.siteRemove(site.key), `"${site.name}" was removed`);
      if (!sites) return;
      set((s) => ({ sites, siteView: s.siteView.key === site.key ? DEFAULT_SITE_VIEW : s.siteView }));
    },
    openSite: (key) => {
      logger.debug(`mods store: showing ${key ? `the mod source ${key}` : "GameBanana"}`);
      set((s) => ({ siteView: s.siteView.key === key ? s.siteView : { ...DEFAULT_SITE_VIEW, key }, page: "browse" }));
      const site = get().sites.find((s) => s.key === key);
      if (site && (site.readAt === null || site.readAt < Date.now() / 1000 - FRESH_FOR)) void get().readSite(site.key);
    },
    // Whatever is changed but the page starts the list again at its first page.
    setSiteView: (patch) => set((s) => ({ siteView: { ...s.siteView, page: 1, ...patch } })),
    showSiteMod: (openSiteMod) => set({ openSiteMod }),
    installFromSite: async (site: Site, mod, files) => {
      if (!mod.release || files.length === 0) return;
      const { revision } = mod.release;
      const held = entryOfSite(get().library.mods, site.key, mod)?.files.filter((h) => files.some((f) => f.id === h.remote?.id)) ?? [];
      const again = held.length > 0;
      const newer = held.some((h) => h.remote?.revision !== revision);
      // A trusted site's mods come without a question, but what is there
      // already is not fetched once more by a slip.
      if (!site.trusted || (again && !newer)) {
        const size = files.every((f) => f.size !== null) ? files.reduce((n, f) => n + (f.size ?? 0), 0) : null;
        const warning = `Nobody checks what this site offers, neither GameBanana nor DCMM. "${mod.title}" ${size === null ? "" : `(${formatBytes(size)}) `}comes from ${hostNames(site.hosts.files)}. Install it only if you trust whoever runs the site.`;
        const place = `${newer ? "The site has another version now. It" : "It is downloaded once more and"} takes the place of the ${held.length === 1 ? "file" : "files"} you have; the mod's place in the load order and its on/off state stay.`;
        const sure = await get().ask({
          title: again ? `${newer ? "Update" : "Reinstall"} "${mod.title}"?` : `Install from "${site.name}"?`,
          message: [!site.trusted && warning, again && place].filter(Boolean).join(" "),
          confirmLabel: again ? (newer ? "Update" : "Reinstall") : "Install",
          ...(site.trusted ? {} : { tickLabel: `Do not ask again for mods from "${site.name}"`, onTick: () => void get().setSite(site.key, { trusted: true }) }),
        });
        if (!sure) return;
      }
      const downloads = await get().run(`site-install:${mod.number}`, () => api.siteInstall(site.key, mod.id, files.map((f) => f.id)));
      if (!downloads) return;
      set({ downloads });
      const { release, fileNumbers } = mod;
      const numbers = files.map((f) => fileNumbers[release.files.findIndex((x) => x.id === f.id)]);
      logger.info(`mod sources: ${files.length} file(s) of "${mod.title}" from "${site.name}" queued`);
      get().downloadToast(files.length === 1 ? `Downloading "${mod.title}"` : `Downloading ${files.length} files of "${mod.title}"`, numbers);
    },
    reinstallFromSite: async (mod) => {
      const { source } = mod;
      if (source.type !== "site") return;
      const site = get().sites.find((s) => s.key === source.site);
      if (!site?.enabled) {
        get().toast("error", `"${source.siteName}" is ${site ? "switched off" : "not"} among your mod sources${site ? "" : " any more"}, so nothing can be downloaded from it.`);
        return;
      }
      const now = await get().run(`mod:${mod.id}`, () => api.siteMod(site.key, source.listing));
      if (!now) return;
      const files = now.release?.files.filter((f) => mod.files.some((h) => h.remote?.id === f.id)) ?? [];
      if (files.length === 0) {
        get().toast("error", `"${site.name}" does not offer the file of "${mod.name}" any more. The mod's page there shows what it has.`);
        return;
      }
      await get().installFromSite(site, now, files);
    },
  }) satisfies Partial<AppStore>;
