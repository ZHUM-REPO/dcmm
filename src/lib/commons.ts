// What people say about the files of mods, in words. The numbers come from
// DCMM's own server (see `server/README.md`).

import { fileInUse } from "./modFiles";
import type { AboutFile, HowItWorks, InstalledMod, ModFile, Votes } from "./types";

/** The answers somebody can give, in the order of the window. */
export const ANSWERS: { kind: HowItWorks; label: string; hint: string; says: string }[] = [
  { kind: "crash", label: "Deadlock crashes with it", hint: "At the start, or when the hero or the map comes up.", says: "it crashes the game" },
  { kind: "looks", label: "It looks wrong", hint: "Pink squares, a part that is not there, a menu that is broken.", says: "it looks wrong" },
  { kind: "sound", label: "It sounds wrong", hint: "Or nothing is heard any more.", says: "it sounds wrong" },
  { kind: "nothing", label: "Nothing changes", hint: "It is switched on, and the game looks and sounds as always.", says: "it does nothing" },
  { kind: "works", label: "It works", hint: "Good to know after an update of Deadlock.", says: "it works" },
];

/** As in `crates/dcmm-core/src/commons.rs`. */
const ENOUGH = 2;

export const saysBroken = (votes: Votes): number => votes.crash + votes.looks + votes.sound + votes.nothing;

/** Enough people say that it is broken, and more than say that it works. */
export const warns = (votes: Votes | undefined): boolean => !!votes && saysBroken(votes) >= ENOUGH && saysBroken(votes) > votes.works;

/** "3 people say it crashes the game, 1 says it works"; null: nobody said
 *  anything. */
export function inWords(votes: Votes | undefined): string | null {
  if (!votes) return null;
  const said = ANSWERS.map(({ kind, says }) => ({ says, n: votes[kind] })).filter((a) => a.n > 0);
  // The most common answer first.
  said.sort((a, b) => b.n - a.n);
  if (said.length === 0) return null;
  return said.map(({ says, n }, i) => `${n}${i === 0 ? (n === 1 ? " person" : " people") : ""} ${n === 1 ? "says" : "say"} ${says}`).join(", ");
}

/** The file `file` of an installed mod, if others can know which one it is. */
export function aboutInstalled(mod: InstalledMod, file: ModFile): AboutFile | null {
  if (mod.source.type !== "gameBanana" || file.fileId <= 0) return null;
  return { file: file.fileId, model: mod.source.model, itemId: mod.source.itemId, modName: mod.name, fileName: file.fileName };
}

/** The files of a mod that are in use, or all of a mod with one file. */
export function filesInUse(mod: InstalledMod): AboutFile[] {
  const files = mod.files.length > 1 ? mod.files.filter((f) => fileInUse(mod, f.key)) : mod.files;
  return files.flatMap((f) => aboutInstalled(mod, f) ?? []);
}

/** The numbers of the files the library has, and of their updates. */
export function filesOfLibrary(mods: InstalledMod[]): number[] {
  const files = mods.flatMap((mod) => (mod.source.type === "gameBanana" ? mod.files.flatMap((f) => [f.fileId, f.update?.fileId ?? 0]) : []));
  return [...new Set(files)].filter((f) => f > 0);
}
