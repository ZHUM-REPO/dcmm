// A performance config while it is looked at: which settings are ticked,
// which got another value, which were added or taken out. Nothing of it is
// kept before the player saves.

import { COMMANDS, type CommandChoice, fits } from "./commandLibrary";
import type { PerfConfig, PerfEngineSetting, PerfSetting } from "./types";

export interface PerfDraft {
  settings: PerfSetting[];
  engine: PerfEngineSetting[];
  engineOn: boolean;
  /** Lower-case names of what is left out. */
  off: Set<string>;
}

/** What the draft starts from. */
export type PerfSource = Pick<PerfConfig, "settings" | "engine" | "engineOn" | "off">;

export const engineName = (setting: PerfEngineSetting) => setting.path.join("/");
export const lower = (name: string) => name.toLowerCase();

export const draftOf = (source: PerfSource): PerfDraft => ({ settings: source.settings, engine: source.engine, engineOn: source.engineOn, off: new Set(source.off.map(lower)) });

/** The draft with another value for a setting (or an engine setting). */
export function withValue(draft: PerfDraft, name: string, value: string): PerfDraft {
  return {
    ...draft,
    settings: draft.settings.map((s) => (lower(s.name) === lower(name) ? { ...s, value } : s)),
    engine: draft.engine.map((s) => (lower(engineName(s)) === lower(name) ? { ...s, value } : s)),
  };
}

export function without(draft: PerfDraft, name: string): PerfDraft {
  const off = new Set(draft.off);
  off.delete(lower(name));
  return { ...draft, off, settings: draft.settings.filter((s) => lower(s.name) !== lower(name)), engine: draft.engine.filter((s) => lower(engineName(s)) !== lower(name)) };
}

/** Whether saving the draft would change the config. */
export function isChanged(draft: PerfDraft, source: PerfSource): boolean {
  const values = (d: { settings: PerfSetting[]; engine: PerfEngineSetting[] }) => JSON.stringify([d.settings.map((s) => [s.name, s.value]), d.engine.map((s) => [s.path, s.value])]);
  return draft.engineOn !== source.engineOn || draft.off.size !== source.off.length || source.off.some((o) => !draft.off.has(lower(o))) || values(draft) !== values(source);
}

/** The names that are left out, for the program (names of settings that are gone are dropped). */
export function offNames(draft: PerfDraft): string[] {
  return [...draft.settings.map((s) => s.name), ...draft.engine.map(engineName)].filter((n) => draft.off.has(lower(n)));
}

/** A console variable's name as the engine allows it (perf.rs checks the same). */
export const isSettingName = (name: string) => /^(?!-)[A-Za-z0-9_.@-]{2,128}$/.test(name) && /[A-Za-z]/.test(name);

/** A value that can stand between quotes on one line. */
// biome-ignore lint/suspicious/noControlCharactersInRegex: they are what must not be in it
export const isSettingValue = (value: string) => value.length <= 256 && !/["\\\u0000-\u001f\u007f]/.test(value);

const LIBRARY = new Map(COMMANDS.map((c) => [lower(c.name), c]));

/** What the setting does, if DCMM knows it. */
export const aboutSetting = (name: string): string | undefined => LIBRARY.get(lower(name))?.what;

export type ValueKind = { kind: "switch"; on: boolean; values: [off: string, on: string] } | { kind: "choice"; choices: CommandChoice[] } | { kind: "text"; number: boolean };

/** The control a value gets: a switch, the game's own choices, or a field. */
export function valueKind(name: string, value: string): ValueKind {
  const known = LIBRARY.get(lower(name));
  const word = lower(value.trim());
  if (word === "true" || word === "false") return { kind: "switch", on: word === "true", values: ["false", "true"] };
  if (known?.kind === "toggle" && fits(known, value) !== null) return { kind: "switch", on: word === "1", values: ["0", "1"] };
  if (known?.kind === "choice" && known.choices) {
    const own = known.choices.some((c) => c.value === value) ? [] : [{ value, label: `${value === "" ? "(empty)" : value} (its own value)` }];
    return { kind: "choice", choices: [...known.choices, ...own] };
  }
  return { kind: "text", number: value.trim() !== "" && Number.isFinite(Number(value)) };
}
