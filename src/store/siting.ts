// Mod sources: other sites somebody added, what the store shows of them, and
// installing from them.

import { api } from "../lib/api";
import { formatBytes, plural } from "../lib/format";
import { logger } from "../lib/log";
import { entryOfSite, hostNames, hostsOf } from "../lib/sites";
import type { Site } from "../lib/types";
import { type AppStore, DEFAULT_SITE_VIEW, type GetApp, type SetApp } from "./state";

/** "a", "a and b", "a, b and c" */
const listed = (names: string[]) => (names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);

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
    followLink: (link) => {
      if (link.kind === "item") return set({ openMod: { model: link.model, id: link.itemId, fileId: link.fileId } });
      const { url, wanted } = link;
      const site = get().sites.find((s) => (wanted ? s.key === wanted.site : s.url === url));
      logger.info(`mod sources: a link leads to ${url}${wanted ? `, mod ${wanted.listing}` : ""}; the source is ${site ? (site.enabled ? "there" : "switched off") : "not added"}`);
      if (site?.enabled) {
        set({ siteLink: link });
        return get().followedSite(site);
      }
      // Somebody has to see its addresses first, or switch it on.
      set({ siteLink: site ? null : link });
      get().openSettings("sources");
      if (site) get().toast("warning", `"${site.name}" is switched off. Switch it on, then use the link again.`);
    },
    followedSite: (site) => {
      const { siteLink } = get();
      if (!siteLink) return;
      set({ siteLink: null });
      const { wanted } = siteLink;
      if (wanted && wanted.site !== site.key) return get().toast("error", `The link is for another source than "${site.name}".`);
      get().openSite(site.key);
      if (!wanted) return;
      void (async () => {
        // One that was published a moment ago is not in the list yet.
        const there = await api.siteMod(site.key, wanted.listing).catch(() => null);
        if (!there) await get().readSite(site.key);
        set({ openSiteMod: { key: site.key, id: wanted.listing, file: wanted.file } });
      })();
    },
    installFromSite: async (site: Site, mod, files, parts) => {
      if (!mod.release) return;
      if (files.length === 0) {
        // Other parts of what is there already: nothing is fetched.
        if (parts) await get().run(`site-install:${mod.number}`, () => api.siteInstall(site.key, mod.id, [], parts), `"${mod.title}" uses other parts now`);
        return;
      }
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
      const downloads = await get().run(`site-install:${mod.number}`, () => api.siteInstall(site.key, mod.id, files.map((f) => f.id), parts ?? null));
      if (!downloads) return;
      set({ downloads });
      const { release, fileNumbers } = mod;
      const numbers = files.map((f) => fileNumbers[release.files.findIndex((x) => x.id === f.id)]);
      logger.info(`mod sources: ${files.length} file(s) of "${mod.title}" from "${site.name}" queued`);
      get().downloadToast(files.length === 1 ? `Downloading "${mod.title}"` : `Downloading ${files.length} files of "${mod.title}"`, numbers);
    },
    mayUpdate: async (mods) => {
      const asked = mods.flatMap((mod) => {
        const { source } = mod;
        const site = source.type === "site" ? get().sites.find((s) => s.key === source.site) : undefined;
        return site && !site.trusted ? [{ mod, site }] : [];
      });
      if (asked.length === 0) return mods;
      const sites = [...new Set(asked.map((a) => a.site))];
      const others = mods.filter((mod) => !asked.some((a) => a.mod === mod));
      const names = asked.slice(0, 6).map((a) => `"${a.mod.name}"`);
      const list = asked.length > 6 ? `${names.join(", ")} and ${asked.length - 6} more` : listed(names);
      const answer = await get().choose({
        title: `Update ${asked.length === 1 ? names[0] : plural(asked.length, "mod")} from ${sites.length === 1 ? `"${sites[0].name}"` : "other sites"}?`,
        message: `Nobody checks what ${sites.length === 1 ? "this site offers" : "these sites offer"}, neither GameBanana nor DCMM. ${list} ${asked.length === 1 ? "gets its new file" : "get their new files"} from ${listed(sites.map((s) => s.name))}. Update only if you trust whoever runs ${sites.length === 1 ? "it" : "them"}.`,
        confirmLabel: "Update",
        altLabel: others.length > 0 ? `Only the other ${others.length === 1 ? "one" : others.length}` : undefined,
        ...(sites.length === 1 ? { tickLabel: `Do not ask again for mods from "${sites[0].name}"`, onTick: () => void get().setSite(sites[0].key, { trusted: true }) } : {}),
      });
      return answer === "confirm" ? mods : answer === "alt" ? others : null;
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
