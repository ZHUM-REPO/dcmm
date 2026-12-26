// What DCMM can do beside looking after mods. Each can be put away: its page
// leaves the menu, and what it put into the game stays there.

import type { Settings } from "./types";
import type { PageId } from "../store/state";

export interface Extra {
  id: string;
  /** The page that leaves the menu. */
  page: PageId;
  name: string;
  what: string;
}

export const EXTRAS: Extra[] = [
  { id: "servers", page: "servers", name: "Server Browser", what: "Community servers: who is on them, and joining with the right map." },
  { id: "server-picker", page: "serverPicker", name: "Server Picker", what: "Closes the regions you do not want to play in." },
  { id: "crosshairs", page: "crosshair", name: "Crosshairs", what: "Make, keep and share crosshairs." },
  { id: "hero-skins", page: "skins", name: "Hero Skins", what: "Every hero with the skins you have, and a shuffle at each launch." },
  { id: "performance", page: "performance", name: "Performance", what: "Settings for more frames that other players share." },
  { id: "stats", page: "stats", name: "Stats", what: "Win rates of heroes, line-ups for your party, and your match live." },
  { id: "profile", page: "player", name: "Your profile", what: "Your matches, statistics and Deadlock Wrapped. It is behind the picture at the top right." },
  { id: "making", page: "making", name: "Making Mods", what: "Tools for people who make mods themselves." },
];

/** The settings that say which extras are away. */
type Away = Pick<Settings, "onlyMods" | "extrasOff">;

/** Is this extra put away, by itself or with all of them? */
export function isAway(settings: Away, id: string): boolean {
  return settings.onlyMods || settings.extrasOff.includes(id);
}

/** Does this page have a place in the menu? One that has none can still be
 *  opened from where something leads to it. */
export function inMenu(settings: Away, page: PageId): boolean {
  const extra = EXTRAS.find((e) => e.page === page);
  return !extra || !isAway(settings, extra.id);
}
