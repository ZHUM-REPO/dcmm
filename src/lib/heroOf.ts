// Which heroes a mod belongs to, for the hero filter of the Mods Library:
//
// 1. the hero it is filed under: its category on GameBanana, what its files
//    say, or what the player chose;
// 2. every hero whose name is in the mod's name. Particles for one hero lie
//    in "VFX/Particles", a category that names no hero.

import { heroKey } from "./format";
import type { InstalledMod } from "./types";

/** Words that connect names and say nothing. */
const JOINING = new Set(["the", "and"]);
/** Parts of hero names that are ordinary words: never enough by themselves. */
const ORDINARY = new Set(["lady", "grey", "gray", "king"]);

/** "GothIvy_v2 (Lady Geist's)" → goth, ivy, v2, lady, geist, s */
function wordsOf(text: string): string[] {
  return text
    .replace(/(\p{Ll})(\p{Lu})/gu, "$1 $2")
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => word && !JOINING.has(word));
}

interface HeroName {
  name: string;
  key: string;
  words: string[];
}

export function heroNamesOf(names: string[]): HeroName[] {
  return names.map((name) => ({ name, key: heroKey(name), words: wordsOf(name) }));
}

/** The names of the heroes a mod belongs to; empty when nothing names one. */
export function heroesOf(mod: Pick<InstalledMod, "name" | "hero">, heroes: HeroName[]): string[] {
  const found = new Map<string, string>();
  const add = (hero: HeroName) => found.set(hero.key, hero.name);
  if (mod.hero) {
    const key = heroKey(mod.hero);
    found.set(key, heroes.find((h) => h.key === key)?.name ?? mod.hero);
  }
  const words = wordsOf(mod.name);
  const holds = (part: string[]) => words.some((_, at) => part.every((word, i) => words[at + i] === word));
  for (const hero of heroes) {
    // The whole name, also written as one word ("ladygeist").
    if (hero.words.length > 0 && (holds(hero.words) || words.includes(hero.key))) add(hero);
  }
  if (found.size > 0) return [...found.values()];
  // A part of a longer name ("Harrow", "Geist") counts where nothing else does.
  for (const hero of heroes) {
    if (hero.words.length > 1 && hero.words.some((word) => word.length >= 4 && !ORDINARY.has(word) && words.includes(word))) add(hero);
  }
  return [...found.values()];
}
