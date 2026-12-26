// What a plugin may do, in words.

import { hostNames } from "../sites";
import type { May, PluginManifest } from "../types";

const WORDS: Record<May, string> = {
  "library.read": "See your mods and profiles, and what is on",
  "library.change": "Switch mods on and off, and change the profile",
  "mods.add": "Add mods it makes; DCMM asks you about each one",
  downloads: "See what DCMM downloads, and how far it is",
  game: "Know whether Deadlock is running",
  background: "Keep working while its page is closed",
};

/** What the kinds of the game's files hold that people have heard of. */
const KINDS: Record<string, string> = {
  vdata_c: "tables of heroes and items",
  vtex_c: "pictures",
  vsnd_c: "sounds",
  vsndevts_c: "lists of sounds",
  vmdl_c: "models",
  vmat_c: "materials",
  vpcf_c: "effects",
  vmap_c: "maps",
  vxml_c: "layouts of the interface",
  vcss_c: "styles of the interface",
  vjs_c: "scripts of the interface",
};
const kindOf = (kind: string): string => (KINDS[kind] ? `${KINDS[kind]} (.${kind})` : `.${kind}`);

/** A line for each thing it may do. `fresh`: `before` could not do it. */
export function mayWords(plugin: PluginManifest, before: PluginManifest | null = null): { text: string; fresh: boolean }[] {
  const lines = plugin.may.map((may) => ({ text: WORDS[may], fresh: !!before && !before.may.includes(may) }));
  if (plugin.gameFiles.length > 0) {
    lines.push({ text: `Read Deadlock's own files of ${plugin.gameFiles.length === 1 ? "this kind" : "these kinds"}: ${plugin.gameFiles.map(kindOf).join(", ")}`, fresh: !!before && plugin.gameFiles.some((k) => !before.gameFiles.includes(k)) });
  }
  if (plugin.hosts.length > 0) {
    // Whatever it sees can go there.
    const tells = plugin.may.includes("library.read") ? ", also what it sees of your mods" : "";
    lines.push({ text: `Exchange data with ${hostNames(plugin.hosts).replace(" or ", " and ")}${tells}`, fresh: !!before && plugin.hosts.some((h) => !before.hosts.includes(h)) });
  }
  return lines;
}
