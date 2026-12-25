// What a player can change about the status in Discord: for which part of the
// game or which hero, with which placeholders, and what an address needs.

import type { DiscordButton, DiscordOwn, DiscordPhase, DiscordPicture, DiscordSetup } from "./types";

export const PHASES: { id: DiscordPhase; label: string }[] = [
  { id: "match", label: "In a match" },
  { id: "after", label: "After a match" },
  { id: "queue", label: "Looking for a match" },
  { id: "hideout", label: "In the hideout" },
  { id: "practice", label: "Practicing" },
  { id: "ownMap", label: "On a map of your own" },
  { id: "watching", label: "Watching a match" },
  { id: "menu", label: "In the main menu" },
  { id: "playing", label: "In the game, without a console log" },
  { id: "manager", label: "Only DCMM is open" },
];

/** The scope that holds in every part of the game. */
export const EVERYWHERE = "all";
const AS_HERO = "hero:";

export const scopeOfHero = (hero: string) => AS_HERO + hero;
export const heroOfScope = (scope: string) => (scope.startsWith(AS_HERO) ? scope.slice(AS_HERO.length) : null);

/** The part of the game a scope is looked at in. */
export const phaseOfScope = (scope: string): DiscordPhase => PHASES.find((p) => p.id === scope)?.id ?? "match";

export function scopeName(scope: string): string {
  const hero = heroOfScope(scope);
  return hero ? `As ${hero}` : (PHASES.find((p) => p.id === scope)?.label ?? "Everywhere");
}

/** What can stand in a text, and in which parts of the game it has a value. */
const PLACEHOLDERS: { mark: string; about: string; phases: DiscordPhase[] | null }[] = [
  { mark: "{hero}", about: "The hero you play", phases: ["match", "after", "practice", "ownMap"] },
  { mark: "{map}", about: "The map", phases: ["match", "after", "ownMap"] },
  { mark: "{party}", about: 'Your party: "a party of 3"', phases: ["match", "after", "queue", "hideout"] },
  { mark: "{mods}", about: 'How many mods are on: "With 12 mods"', phases: null },
  { mark: "{profile}", about: "The name of the profile in use", phases: null },
  { mark: "{this|that}", about: "One of several, chosen anew for each match", phases: null },
];

export const placeholdersOf = (scope: string) => PLACEHOLDERS.filter((p) => !p.phases || !PHASES.some((known) => known.id === scope) || p.phases.includes(phaseOfScope(scope)));

export const MAX_TEXT = 512;
export const MAX_LABEL = 32;
const MAX_PICTURE = 300;
const MAX_PAGE = 512;

const NOTHING: DiscordOwn = { top: "", bottom: "", large: { kind: "usual" }, largeText: "", small: { kind: "usual" }, smallText: "" };

export const ownOf = (setup: DiscordSetup, scope: string): DiscordOwn => setup.texts[scope] ?? NOTHING;

/** The setup with a change in one scope; a scope without anything goes. */
export function withOwn(setup: DiscordSetup, scope: string, change: Partial<DiscordOwn>): DiscordSetup {
  const next = { ...ownOf(setup, scope), ...change };
  const { [scope]: _before, ...rest } = setup.texts;
  return { ...setup, texts: JSON.stringify(next) === JSON.stringify(NOTHING) ? rest : { ...rest, [scope]: next } };
}

export function withButton(setup: DiscordSetup, index: number, change: Partial<DiscordButton>): DiscordSetup {
  const buttons = [0, 1].map((i) => ({ ...(setup.buttons[i] ?? { label: "", link: "" }), ...(i === index ? change : {}) }));
  while (buttons.length > 0 && !buttons[buttons.length - 1].label && !buttons[buttons.length - 1].link) buttons.pop();
  return { ...setup, buttons };
}

/** Only the setup of something that holds more, always in the same order. */
export const setupOf = ({ texts, buttons, inList }: DiscordSetup): DiscordSetup => ({ texts: Object.fromEntries(Object.entries(texts).sort(([a], [b]) => (a < b ? -1 : 1))), buttons, inList });

export const sameSetup = (a: DiscordSetup, b: DiscordSetup) => JSON.stringify(setupOf(a)) === JSON.stringify(setupOf(b));

export const isUsual = (setup: DiscordSetup) => Object.keys(setup.texts).length === 0 && setup.buttons.length === 0 && setup.inList === "name";

/** The same rule as in the core: https, a host with a dot, no spaces. */
const isLink = (link: string, most: number) => link.length <= most && /^https:\/\/[^\s/?#@.][^\s/?#@]*\.[^\s/?#@]+([/?#]\S*)?$/.test(link);

/** What keeps a setup from being shown as it was typed. */
export function problemOf(setup: DiscordSetup): string | null {
  for (const [scope, own] of Object.entries(setup.texts)) {
    for (const picture of [own.large, own.small]) {
      if (picture.kind === "link" && !isLink(picture.link.trim(), MAX_PICTURE)) return `${scopeName(scope)}: a picture needs an address that begins with https:// and has at most ${MAX_PICTURE} characters.`;
    }
  }
  if (setup.buttons.some((b) => (b.label.trim() || b.link.trim()) && !(b.label.trim() && isLink(b.link.trim(), MAX_PAGE)))) return "A button needs a text and an address that begins with https://.";
  return null;
}

/** Every address in a setup: those of pictures, and those a click opens. */
export function linksOf(setup: DiscordSetup): { what: string; link: string }[] {
  const pictures = Object.entries(setup.texts).flatMap(([scope, own]) =>
    [own.large, own.small].flatMap((picture: DiscordPicture) => (picture.kind === "link" ? [{ what: `Picture (${scopeName(scope).toLowerCase()})`, link: picture.link }] : [])),
  );
  return [...pictures, ...setup.buttons.map((b) => ({ what: `Button "${b.label}"`, link: b.link }))];
}
