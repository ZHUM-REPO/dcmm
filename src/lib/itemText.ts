// A submission of GameBanana named in a search field, by its address or by its
// number there.

import type { InstalledMod } from "./types";

const SECTIONS = { mods: "Mod", sounds: "Sound", wips: "Wip" } as const;

export interface NamedItem {
  model: string;
  id: number;
}

/** `gamebanana.com/mods/123456`, or a number alone, which is meant for `section`. */
export function itemOf(text: string, section: string): NamedItem | null {
  const address = /(?:^|\/\/|\.)gamebanana\.com\/(mods|sounds|wips)\/(\d{1,9})(?:[/?#]|$)/i.exec(text.trim());
  if (address) return { model: SECTIONS[address[1].toLowerCase() as keyof typeof SECTIONS], id: Number(address[2]) };
  const number = /^#?(\d{3,9})$/.exec(text.trim());
  return number ? { model: section, id: Number(number[1]) } : null;
}

/** Whether a mod of the library is the one that is named. A number alone fits any section. */
export function isNamed(mod: InstalledMod, text: string): boolean {
  const { source } = mod;
  if (source.type !== "gameBanana") return false;
  const item = itemOf(text, source.model);
  return item !== null && item.id === source.itemId && item.model === source.model;
}
