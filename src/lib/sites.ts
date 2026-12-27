// Small helpers for mod sources.

import { markdownToHtml, plainToHtml } from "./markdown";
import type { InstalledMod, Site, SiteHosts, SiteMod } from "./types";

/** All addresses a site uses, each once, in the order the shell has them. */
export const hostsOf = ({ hosts }: { hosts: SiteHosts }): string[] => [...new Set([...hosts.data, ...hosts.files, ...hosts.pictures])];

/** "mods.example.org" of `https://mods.example.org`. */
export const hostName = (host: string): string => host.replace(/^https?:\/\//, "");

/** "a.example.org or b.example.org" */
export function hostNames(hosts: string[]): string {
  const names = hosts.map(hostName);
  return names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} or ${names.at(-1)}`;
}

/** The host the site is looked at. */
export const siteHost = (site: Site): string => {
  try {
    return new URL(site.url).host;
  } catch {
    // quiet: the address is shown as it is.
    return site.url;
  }
};

/** A text of a site as HTML for `Rich`. Pictures in it come from the hosts the
 *  site named, like all others, or become links. */
export function siteHtml(site: Site, text: string, markdown: boolean): string {
  const known = (url: string) => site.hosts.pictures.some((host) => url === host || url.startsWith(`${host}/`));
  return markdown ? markdownToHtml(text, known) : plainToHtml(text);
}

/** The library's entry for a mod of a site. */
export const entryOfSite = (mods: InstalledMod[], key: string, mod: SiteMod): InstalledMod | undefined =>
  mods.find((m) => m.source.type === "site" && m.source.site === key && m.source.listing === mod.id);

/** The page of a mod on the web. */
export function webPage(mod: InstalledMod): string | null {
  return mod.source.type === "gameBanana" ? mod.source.profileUrl : mod.source.type === "site" ? mod.source.page : null;
}
