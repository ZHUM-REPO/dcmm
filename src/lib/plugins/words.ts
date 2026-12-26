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

/** A line for each thing it may do. `fresh`: `before` could not do it. */
export function mayWords(plugin: PluginManifest, before: PluginManifest | null = null): { text: string; fresh: boolean }[] {
  const lines = plugin.may.map((may) => ({ text: WORDS[may], fresh: !!before && !before.may.includes(may) }));
  if (plugin.hosts.length > 0) {
    // Whatever it sees can go there.
    const tells = plugin.may.includes("library.read") ? ", also what it sees of your mods" : "";
    lines.push({ text: `Exchange data with ${hostNames(plugin.hosts).replace(" or ", " and ")}${tells}`, fresh: !!before && plugin.hosts.some((h) => !before.hosts.includes(h)) });
  }
  return lines;
}
