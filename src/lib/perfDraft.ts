// A performance config while it is looked at: which settings are ticked,
// which got another value, which were added or taken out. Nothing of it is
// kept before the player saves.

import { COMMANDS, type CommandChoice, fits } from "./commandLibrary";
import type { PerfConfig, PerfEngineSetting, PerfSetting } from "./types";
import { videoSetting } from "./videoSettings";

/** What a config holds. */
export type PerfSource = Pick<PerfConfig, "settings" | "engine" | "engineOn" | "video" | "videoOn" | "off">;

export interface PerfDraft extends Omit<PerfSource, "off"> {
  /** Lower-case names of what is left out. */
  off: Set<string>;
}

export const NOTHING: PerfSource = { settings: [], engine: [], engineOn: false, video: [], videoOn: false, off: [] };

const VIDEO = "video/";
export const engineName = (setting: PerfEngineSetting) => setting.path.join("/");
/** A video setting next to the others, where one for gameinfo.gi can have the same name. */
export const videoName = (setting: { name: string }) => VIDEO + setting.name;
export const lower = (name: string) => name.toLowerCase();

export const draftOf = (source: PerfSource): PerfDraft => ({ settings: source.settings, engine: source.engine, engineOn: source.engineOn, video: source.video, videoOn: source.videoOn, off: new Set(source.off.map(lower)) });

/** Every setting with the name it has among all of them, and its value. */
export const allValues = (d: Pick<PerfSource, "settings" | "engine" | "video">): [name: string, value: string][] => [
  ...d.settings.map((s): [string, string] => [s.name, s.value]),
  ...d.engine.map((s): [string, string] => [engineName(s), s.value]),
  ...d.video.map((s): [string, string] => [videoName(s), s.value]),
];

/** How many settings the draft would write. */
export function countOn(draft: PerfDraft): number {
  const on = (names: string[]) => names.filter((n) => !draft.off.has(lower(n))).length;
  return on(draft.settings.map((s) => s.name)) + (draft.engineOn ? on(draft.engine.map(engineName)) : 0) + (draft.videoOn ? on(draft.video.map(videoName)) : 0);
}

/** The draft with video settings added; one of the same name gets the new value. */
export function withVideo(draft: PerfDraft, video: PerfSetting[]): PerfDraft {
  const named = new Set(video.map((s) => lower(s.name)));
  return { ...draft, video: [...draft.video.filter((s) => !named.has(lower(s.name))), ...video], videoOn: true };
}

/** The draft with another value for a setting (or an engine setting). */
export function withValue(draft: PerfDraft, name: string, value: string): PerfDraft {
  return {
    ...draft,
    settings: draft.settings.map((s) => (lower(s.name) === lower(name) ? { ...s, value } : s)),
    engine: draft.engine.map((s) => (lower(engineName(s)) === lower(name) ? { ...s, value } : s)),
    video: draft.video.map((s) => (lower(videoName(s)) === lower(name) ? { ...s, value } : s)),
  };
}

export function without(draft: PerfDraft, name: string): PerfDraft {
  const off = new Set(draft.off);
  off.delete(lower(name));
  const others = (of: string) => lower(of) !== lower(name);
  return { ...draft, off, settings: draft.settings.filter((s) => others(s.name)), engine: draft.engine.filter((s) => others(engineName(s))), video: draft.video.filter((s) => others(videoName(s))) };
}

/** Whether saving the draft would change the config. */
export function isChanged(draft: PerfDraft, source: PerfSource): boolean {
  return draft.engineOn !== source.engineOn || draft.videoOn !== source.videoOn || draft.off.size !== source.off.length || source.off.some((o) => !draft.off.has(lower(o))) || JSON.stringify(allValues(draft)) !== JSON.stringify(allValues(source));
}

/** The names that are left out, for the program (names of settings that are gone are dropped). */
export function offNames(draft: PerfDraft): string[] {
  return allValues(draft).flatMap(([n]) => (draft.off.has(lower(n)) ? [n] : []));
}

/** A console variable's name as the engine allows it (perf.rs checks the same). */
export const isSettingName = (name: string) => /^(?!-)[A-Za-z0-9_.@-]{2,128}$/.test(name) && /[A-Za-z]/.test(name);

/** A value that can stand between quotes on one line. */
// biome-ignore lint/suspicious/noControlCharactersInRegex: they are what must not be in it
export const isSettingValue = (value: string) => value.length <= 256 && !/["\\\u0000-\u001f\u007f]/.test(value);

/** Every value of the draft can be written into the game's files. */
export const writable = (draft: PerfDraft) => allValues(draft).every(([, value]) => isSettingValue(value));

const LIBRARY = new Map(COMMANDS.map((c) => [lower(c.name), c]));

const inVideo = (name: string) => (lower(name).startsWith(VIDEO) ? videoSetting(name.slice(VIDEO.length)) : undefined);

/** What the setting does, if DCMM knows it. */
export const aboutSetting = (name: string): string | undefined => inVideo(name)?.hint ?? LIBRARY.get(lower(name))?.what;
/** What the game's own menu calls a video setting. */
export const menuLabel = (name: string): string | undefined => inVideo(name)?.label;

export type ValueKind = { kind: "switch"; on: boolean; values: [off: string, on: string] } | { kind: "choice"; choices: CommandChoice[] } | { kind: "text"; number: boolean };

/** A value in the words of the game's menu, where it has some: "Ultra" for 3. */
export function valueWords(name: string, value: string): string {
  const choices = inVideo(name)?.choices ?? LIBRARY.get(lower(name))?.choices;
  return choices?.find((c) => c.value === value.trim())?.label ?? (value === "" ? "(empty)" : value);
}

/** The choices, with one for a value that is not among them. */
function withOwn(choices: CommandChoice[], value: string): CommandChoice[] {
  return choices.some((c) => c.value === value) ? choices : [...choices, { value, label: `${value === "" ? "(empty)" : value} (its own value)` }];
}

/** The control a value gets: a switch, the game's own choices, or a field. */
export function valueKind(name: string, value: string): ValueKind {
  const video = inVideo(name);
  const known = LIBRARY.get(lower(name));
  const word = lower(value.trim());
  if (video?.choices) return { kind: "choice", choices: withOwn(video.choices, value) };
  if (video?.toggle && (word === "0" || word === "1")) return { kind: "switch", on: word === "1", values: ["0", "1"] };
  if (word === "true" || word === "false") return { kind: "switch", on: word === "true", values: ["false", "true"] };
  if (known?.kind === "toggle" && fits(known, value) !== null) return { kind: "switch", on: word === "1", values: ["0", "1"] };
  if (known?.kind === "choice" && known.choices) return { kind: "choice", choices: withOwn(known.choices, value) };
  return { kind: "text", number: value.trim() !== "" && Number.isFinite(Number(value)) };
}
