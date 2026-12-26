// The game's tables of heroes, abilities and the like, in words, for mods that
// ship an old copy of one.

import { formatDate, listed, plural } from "./format";
import type { Conflict, OutdatedTable } from "./types";

/** What a table is a list of, and what one row and several rows are. */
const WORDS: Record<string, [list: string, one: string, many: string]> = {
  heroes: ["list of heroes", "hero", "heroes"],
  abilities: ["list of abilities and items", "ability or item", "abilities or items"],
  npc_units: ["list of troopers and other units", "unit", "units"],
  modifiers: ["list of effects on heroes", "effect", "effects"],
  misc: ["list of boxes, pickups and the like", "entry", "entries"],
  generic_data: ["list of general values", "entry", "entries"],
  music_data: ["list of music", "entry", "entries"],
};

const nameOf = (path: string) => path.replace(/^scripts\//, "").replace(/\.vdata_c$/, "");

/** "list of heroes" */
export const listWords = (path: string) => WORDS[nameOf(path)]?.[0] ?? `"${nameOf(path)}" list`;

/** Two mods with nothing in common but lists DCMM puts together do not get
 *  in each other's way. */
export const isResolved = (conflict: Conflict) => conflict.combined && conflict.files === conflict.tables.length;

/** "list of heroes and list of abilities and items" */
export const listsWords = (paths: string[]) => listed(paths.map(listWords));

/** "8 heroes missing, 312 old values" */
export function tableProblem(table: OutdatedTable): string {
  const [, one, many] = WORDS[nameOf(table.path)] ?? ["", "entry", "entries"];
  return [table.missing > 0 && `${plural(table.missing, one, many)} missing`, table.old > 0 && plural(table.old, "old value")].filter(Boolean).join(", ");
}

/** The day of the game version a copy is from, as the user writes days. */
export const fromDay = (table: OutdatedTable) => (table.from ? formatDate(Date.parse(`${table.from}T12:00:00Z`) / 1000) : null);

/** "its list of heroes is from Oct 14, 2026 (8 heroes missing, 312 old values)" */
export function tableSentence(table: OutdatedTable): string {
  const day = fromDay(table);
  return `its ${listWords(table.path)} is ${day ? `from ${day}` : "old"} (${tableProblem(table)})`;
}
