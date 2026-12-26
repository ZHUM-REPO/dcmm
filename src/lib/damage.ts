import type { Damage } from "./types";

/** What a damaged file is to the player, and what one line of it is. */
export const DAMAGED_NAMES: Partial<Record<Damage["what"], { title: string; entry: string }>> = {
  mods: { title: "The list of your mods", entry: "mod" },
  profiles: { title: "The list of your profiles", entry: "profile" },
  settings: { title: "The file with your settings", entry: "setting" },
  favorites: { title: "The list of your favorites", entry: "favorite" },
  servers: { title: "The list of your servers", entry: "server" },
  crosshairs: { title: "The list of your crosshairs", entry: "crosshair" },
  themes: { title: "The list of your own themes", entry: "theme" },
  shortcuts: { title: "The list of your shortcuts", entry: "shortcut" },
  "player-pages": { title: "The pages you made on your profile", entry: "page" },
};

/** Numbers and remembered places are made again: nobody has to know. */
export const canTell = (damage: Damage) => DAMAGED_NAMES[damage.what] !== undefined;
