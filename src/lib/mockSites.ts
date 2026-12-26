// The made-up mod sources of the browser preview. ?sites: two are there from
// the start; ?sitefail: their lists cannot be read; ?siteslow: reading takes
// long; ?sitemoved: the first uses another address than when it was added.

import type { DownloadItem, DownloadRequest, InstalledMod, ModFile, ModSource, Site, SiteChoices, SiteFile, SiteFound, SiteMod, SiteSearch, SiteVersion, SiteVersions, UpdateInfo } from "./types";

type SiteSource = Extract<ModSource, { type: "site" }>;
/** What the preview's queue remembers of a download from a site. */
export type SiteRequest = DownloadRequest & { from?: SiteSource & { parts?: Chosen } };
/** The VPKs in a file, and the ones of the whole mod that were chosen. */
interface Chosen {
  inFile: string[];
  vpks: [string, string][];
}

interface Around {
  params: URLSearchParams;
  now: () => number;
  delay: (ms: number) => Promise<unknown>;
  emit: (event: string, payload: unknown) => void;
  art: (seed: number, label?: string) => string;
  /** Queues a download, or with null only gives the list. */
  queue: (request: SiteRequest | null) => DownloadItem[];
  /** The library's entry for a mod of a site: its id, and its files by the site's names. */
  held: (key: string, listing: string) => { id: string; files: { remote: string; revision: string; key: string }[] } | null;
  /** Uses exactly these VPKs of a mod, by the site's file and the path in it. */
  useVpks: (id: string, vpks: [string, string][]) => void;
}

/** The parts one author offers. */
const CHOICES: SiteChoices = {
  parts: [
    { id: "coat", label: "The coat", vpks: [["main", "base/coat.vpk"]] },
    { id: "warm", label: "Warm light", vpks: [["main", "warm/light.vpk"]] },
    { id: "cold", label: "Cold light", vpks: [["main", "cold/light.vpk"]] },
    { id: "cane", label: "Cane", vpks: [["main", "cane.vpk"]] },
    { id: "hat", label: "Hat", vpks: [["hat", "hat.vpk"]] },
    { id: "scarf", label: "Scarf", vpks: [["hat", "scarf.vpk"]] },
  ],
  always: ["coat"],
  groups: [
    { id: "light", label: "Light", least: 1, most: 1, parts: ["warm", "cold"], usual: ["warm"] },
    { id: "extras", label: "Extras", least: 0, most: 2, parts: ["cane", "hat", "scarf"], usual: [] },
  ],
};

const DAY = 86_400;
const hosts = (name: string) => ({ data: [`https://mods.${name}.example`], files: [`https://files.${name}.example`, `https://mods.${name}.example`], pictures: [`https://pictures.${name}.example`] });
const blank = { homepage: null, icon: null, enabled: true, trusted: false, addedAt: 0, readAt: null, problem: null, mods: 0 };

const MARKET: Site = {
  ...blank,
  key: "a1b2c3d4e5f60718",
  url: "https://mods.nightmarket.example/source.json",
  id: "night-market",
  name: "Night Market",
  description: "Skins and sounds by a small group of friends, tried on every patch day.",
  homepage: "https://nightmarket.example/",
  hosts: hosts("nightmarket"),
};
const STAGE: Site = { ...blank, key: "0f1e2d3c4b5a6978", url: "https://mods.emptystage.example/source.json", id: "stage", name: "Empty Stage", description: null, hosts: hosts("emptystage") };

const TEXT = `# About this skin

A coat for **rainy nights**, with _brass_ buttons and a \`glow\` that follows the souls you carry.

- three colors of rain
- the hat stays on
  - even upside down

1. Install it
2. Pick a color under *Manage files*

> "The best coat I never bought." (a friend)

| Part | Changed |
|---|---|
| Coat | yes |
| Boots | no |

More on [my page](https://nightmarket.example/coat) or at https://nightmarket.example/news. <script>alert("no")</script>
`;

const NAMES: [string, string | null, string][] = [
  ["Rainy Night Coat", "Lady Geist", "Skins"],
  ["Brass Lungs", "Bebop", "Voice Lines"],
  ["Paper Lanterns", null, "Maps"],
  ["Quiet Hours", null, "Music"],
  ["Velvet Hook", "Wraith", "Skins"],
  ["Copper Kettle", "Mo & Krill", "Models"],
  ["Soft Souls HUD", null, "HUD"],
  ["Lamplighter", "Infernus", "Skins"],
  ["Window Seat", "Vindicta", "Skins"],
  ["Two Files", "Haze", "Skins"],
];

const number = (text: string) => [...text].reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 2 ** 40, 7) + 2 ** 48;

export function siteMock({ params, now, delay, emit, art, queue, held, useVpks }: Around) {
  /** The versions its mods have now: "c2" after `news`. */
  let revision = "c1";
  const file = (id: string, name: string, size: number | null, sums = true): SiteFile => ({ id, name, size, sha256: sums ? "ab".repeat(32) : null, md5: null });
  const make = (site: Site, i: number): SiteMod => {
    const [title, hero, category] = NAMES[i % NAMES.length];
    const id = `${site.id}-${i + 1}`;
    const choices = i === 7 && site.id === MARKET.id ? CHOICES : null;
    const files = choices ? [file("main", "lamplighter.zip", 8_100_000), file("hat", "lamplighter-extras.zip", 1_200_000)] : title === "Two Files" ? [file("body", "two-files-body.zip", 7_300_000), file("hat", "two-files-hat.rar", 900_000)] : [file("main", `${title.toLowerCase().replace(/\W+/g, "-")}.zip`, i % 7 === 5 ? null : 2_400_000 + i * 310_000, i % 4 !== 3)];
    const available = i !== 6;
    return {
      id,
      title: i < NAMES.length ? title : `${title} ${Math.floor(i / NAMES.length) + 1}`,
      available,
      description: i % NAMES.length === 0 ? TEXT : `${title}, in plain words.\nA second line.\n\nAnother paragraph with *stars* that stay.`,
      markdown: i % NAMES.length === 0,
      author: i === 8 ? null : ["ivy", "tomas", "the lamplighters"][i % 3],
      hero,
      category,
      kind: category === "HUD" ? "hud" : category === "Maps" ? "map" : hero && category !== "Voice Lines" ? "skin" : "sound",
      nsfw: site.id === "stage" ? null : i === 4 ? true : i === 8 ? null : false,
      tags: i % NAMES.length === 0 ? ["rain", "coat", "brass"] : ["night"],
      images: [art(300 + i * 3, title), art(301 + i * 3, title), art(302 + i * 3, title)],
      homepage: i % 2 === 0 ? `https://nightmarket.example/mods/${id}` : null,
      updatedAt: now() - (i + 1) * DAY,
      release: available ? { id: "r1", revision, version: revision === "c2" ? "1.3" : "1.2", publishedAt: now() - (revision === "c2" ? 0 : i + 2) * DAY, changelog: i % NAMES.length === 0 ? "- the rain falls **down** now" : null, files, choices } : null,
      history: i % 2 === 0 ? `https://nightmarket.example/history/${id}` : null,
      number: number(`${site.key}\n${id}`),
      fileNumbers: available ? files.map((f) => number(`${site.key}\n${id}\n${f.id}\n${revision}`)) : [],
    };
  };
  const made = (): Record<string, SiteMod[]> => ({
    [MARKET.key]: Array.from({ length: 30 }, (_, i) => make(MARKET, i)),
    [STAGE.key]: Array.from({ length: 4 }, (_, i) => make(STAGE, i)),
  });
  let lists = made();
  let sites: Site[] = params.has("sites") ? [MARKET, STAGE].map((s) => ({ ...s, addedAt: now() - 5 * DAY, readAt: now() - 600, mods: lists[s.key].length })) : [];
  const get = (key: string): Site => {
    const site = sites.find((s) => s.key === key);
    if (!site) throw { code: "invalid", message: "This mod source is not there any more." };
    return site;
  };
  const usable = (key: string, what: string): Site => {
    const site = get(key);
    if (!site.enabled) throw { code: "site", message: `"${site.name}" is switched off under Settings > Mod sources, so ${what}.` };
    return site;
  };
  const listed = (key: string, id: string): SiteMod => {
    const mod = lists[key].find((m) => m.id === id);
    if (!mod) throw { code: "site", message: "The site does not list this mod any more. Read its list again." };
    return mod;
  };
  const change = (key: string, patch: Partial<Site>): Site => {
    const next = { ...get(key), ...patch };
    sites = sites.map((s) => (s.key === key ? next : s));
    return next;
  };
  const look = (url: string): Site => {
    const site = [MARKET, STAGE].find((s) => s.url === url);
    if (site === MARKET && params.has("sitemoved")) return { ...site, hosts: { ...site.hosts, files: ["https://cdn.elsewhere.example"] } };
    if (site) return site;
    if (/\/other-game\.json$/.test(url)) throw { code: "site", message: "the site is for another game" };
    throw { code: "site", message: 'this is not the description of a mod source ("format" has to be "dmm-source")' };
  };
  const find = (all: SiteMod[], { text, hero, category, nsfw, order }: SiteSearch): SiteMod[] => {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    const found = all.filter(
      (m) =>
        (hero === null || m.hero === hero) &&
        (category === null || m.category === category) &&
        (nsfw === "shown" || (nsfw === "hidden" ? m.nsfw === false : m.nsfw === true)) &&
        words.every((w) => `${m.title} ${m.author ?? ""} ${m.tags.join(" ")}`.toLowerCase().includes(w)),
    );
    return order === "name" ? found.sort((a, b) => a.title.localeCompare(b.title)) : found.sort((a, b) => (b.updatedAt ?? 0) - (a.updatedAt ?? 0));
  };
  const names = (all: (string | null)[]) => [...new Set(all.filter((x) => x !== null))].sort();

  const commands = {
    sites_list: () => sites,
    site_look: ({ url }: { url: string }) => look(url),
    site_add: ({ url, hosts: seen }: { url: string; hosts: string[] }) => {
      const site = look(url);
      const all = [...new Set([...site.hosts.data, ...site.hosts.files, ...site.hosts.pictures])];
      if (JSON.stringify(all) !== JSON.stringify(seen)) throw { code: "site", message: "The site has just changed which addresses it uses. Look at it again before you add it." };
      const old = sites.find((s) => s.key === site.key);
      if (old) change(site.key, { ...site, addedAt: old.addedAt, readAt: old.readAt, mods: old.mods, trusted: old.trusted && JSON.stringify(old.hosts) === JSON.stringify(site.hosts) });
      else sites = [...sites, { ...site, addedAt: now() }];
      return sites;
    },
    site_refresh: async ({ key }: { key: string }) => {
      const site = usable(key, "its list is not read");
      if (JSON.stringify(look(site.url).hosts) !== JSON.stringify(site.hosts)) {
        const message = "The site uses other web addresses now. Look at it again under Settings > Mod sources; until you take them over, its list is not read.";
        change(key, { problem: message });
        throw { code: "site", message };
      }
      const of = lists[key].length;
      for (const read of [Math.ceil(of / 3), Math.ceil((2 * of) / 3), of]) {
        await delay(params.has("siteslow") ? 900 : 60);
        emit("sites://progress", { key, read, of });
      }
      if (params.has("sitefail")) {
        const message = `${new URL(get(key).url).host} answered with HTTP 503 for /list.json`;
        change(key, { problem: message });
        throw { code: "network", message };
      }
      return change(key, { readAt: now(), problem: null, mods: of });
    },
    site_set: ({ key, enabled, trusted }: { key: string; enabled?: boolean; trusted?: boolean }) => {
      change(key, { enabled: enabled ?? get(key).enabled, trusted: trusted ?? get(key).trusted });
      return sites;
    },
    site_remove: ({ key }: { key: string }) => {
      get(key);
      sites = sites.filter((s) => s.key !== key);
      return sites;
    },
    site_mods: ({ key, search, from, count }: { key: string; search: SiteSearch; from: number; count: number }): SiteFound => {
      const site = usable(key, "its mods are not shown");
      const all = site.readAt === null ? [] : lists[key];
      const found = find(all, search);
      return {
        total: found.length,
        mods: found.slice(from, from + count).map((m) => ({ ...m, description: null })),
        unsaid: search.nsfw === "hidden" ? find(all, { ...search, nsfw: "shown" }).filter((m) => m.nsfw === null).length : 0,
        categories: names(all.map((m) => m.category)),
        heroes: names(all.map((m) => m.hero)),
      };
    },
    site_mod: ({ key, id }: { key: string; id: string }) => {
      usable(key, "its mods are not shown");
      return listed(key, id);
    },
    site_versions: ({ key, id, mark }: { key: string; id: string; mark: string | null }): SiteVersions => {
      usable(key, "its mods are not shown");
      const { release } = listed(key, id);
      const past = (n: number): SiteVersion => ({ id: `r${n}`, revision: n === 3 ? (release?.revision ?? null) : `old${n}`, version: n === 3 ? (release?.version ?? null) : `0.${n}`, publishedAt: now() - (10 - n) * 10 * DAY, changelog: n === 1 ? "The first one." : `- change ${n}`, size: 1_000_000 * n });
      return mark === null ? { items: [past(3), past(2)], next: "p2" } : { items: [past(1)], next: null };
    },
    site_install: ({ key, id, files, parts }: { key: string; id: string; files: string[]; parts: string[] | null }) => {
      const site = usable(key, "nothing is downloaded from it");
      const mod = listed(key, id);
      if (!mod.release) throw { code: "site", message: "The site does not offer this mod at the moment." };
      const { release } = mod;
      const own = held(key, id);
      const vpks = parts && release.choices ? release.choices.parts.filter((p) => release.choices?.always.includes(p.id) || parts.includes(p.id)).flatMap((p) => p.vpks) : null;
      if (vpks && own) useVpks(own.id, vpks);
      const fetched = vpks ? release.files.map((f) => f.id).filter((f) => vpks.some(([file]) => file === f) && !own?.files.some((h) => h.remote === f && h.revision === release.revision)) : files;
      let downloads: DownloadItem[] = queue(null);
      for (const wanted of fetched) {
        const at = release.files.findIndex((f) => f.id === wanted);
        const f = release.files[at];
        const old = own?.files.find((h) => h.remote === wanted);
        downloads = queue({
          model: key,
          itemId: mod.number,
          fileId: mod.fileNumbers[at],
          fileName: f.name,
          fileSize: f.size ?? 0,
          fileAdded: release.publishedAt ?? 0,
          name: mod.title,
          author: mod.author,
          category: mod.category,
          hero: mod.hero,
          thumbnail: mod.images[0] ?? null,
          images: mod.images,
          description: (mod.description ?? "").replace(/[#*_`>|\n]+/g, " ").slice(0, 200),
          version: release.version,
          nsfw: mod.nsfw === true,
          replaceModId: old ? (own?.id ?? null) : null,
          replacesFile: old?.key ?? null,
          fileLabel: null,
          useAfter: false,
          md5: null,
          from: { type: "site", site: key, siteName: site.name, listing: id, itemId: mod.number, fileId: mod.fileNumbers[at], fileName: f.name, fileAdded: release.publishedAt ?? 0, file: { id: wanted, revision: release.revision }, page: mod.homepage, ...(vpks ? { parts: { vpks, inFile: (release.choices?.parts ?? []).flatMap((p) => p.vpks.filter(([file]) => file === wanted).map(([, path]) => path)) } } : {}) },
        });
      }
      return downloads;
    },
  };
  return {
    commands,
    /** The sites publish another version of every mod. */
    news: () => {
      revision = "c2";
      lists = made();
    },
    /** What the site has now in place of a file of the library. */
    update: ({ source }: InstalledMod, { remote }: ModFile): UpdateInfo | null => {
      const mod = source.type === "site" ? lists[source.site]?.find((m) => m.id === source.listing) : undefined;
      const at = mod?.release?.files.findIndex((f) => f.id === remote?.id) ?? -1;
      if (!mod?.release || at < 0 || remote?.revision === mod.release.revision) return null;
      const { release } = mod;
      const next = release.files[at];
      return { fileId: mod.fileNumbers[at], fileName: next.name, fileAdded: release.publishedAt ?? 0, fileSize: next.size ?? 0, downloadUrl: "", version: release.version, checkedAt: now(), remote: { id: next.id, revision: release.revision } };
    },
  };
}
