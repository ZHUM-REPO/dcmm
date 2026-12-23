// The names DCMM gives to ways of playing, from the measure a player's
// typical match stands out in. The numbers come from the core (wrapped.rs).

import { formatCount, percent } from "../lib/format";
import type { PlayTrait } from "../lib/types";

export interface PlayerType {
  name: string;
  /** One line about it. */
  line: string;
}

export const TYPES: Record<PlayTrait, PlayerType> = {
  accuracy: { name: "The Steady Hand", line: "Others spray. You place your shots, and they land." },
  headshots: { name: "The Headhunter", line: "You aim a little higher than everyone else does." },
  damage: { name: "The Storm", line: "Wherever you go, health bars go down." },
  toughness: { name: "The Lightning Rod", line: "You stand where it hits hardest, so your team does not have to." },
  objectives: { name: "The Gatecrasher", line: "Guardians, Walkers, Shrines: you came for the buildings." },
  souls: { name: "The Soul Banker", line: "Every minute pays you more than it pays the others." },
  jungle: { name: "The Night Forager", line: "No camp in the city stays full while you are around." },
  denies: { name: "The Pickpocket", line: "Their souls, your bullets. They never see them again." },
  kills: { name: "The Reaper", line: "You finish what the fight started." },
  assists: { name: "The Accomplice", line: "There is hardly a kill you had no hand in." },
  survival: { name: "The Ninth Life", line: "You know when to leave, and you are gone in time." },
  support: { name: "The Lifeline", line: "People live longer when you are on their team." },
  sustain: { name: "The Undying", line: "They wear you down, and you heal it right back." },
};

export const ALL_ROUNDER: PlayerType = { name: "The Wild Card", line: "No single trick: you do a bit of everything, and they never know what comes next." };

const NAMES: Record<PlayTrait, string> = {
  accuracy: "Shots that hit",
  headshots: "Headshots",
  damage: "Damage to heroes a minute",
  toughness: "Damage taken a minute",
  objectives: "Damage to objectives a minute",
  souls: "Souls a minute",
  jungle: "Damage to camps a minute",
  denies: "Denies",
  kills: "Kills",
  assists: "Assists",
  survival: "Few deaths",
  support: "Healing for teammates",
  sustain: "Healing for yourself a minute",
};

export const traitName = (trait: PlayTrait) => NAMES[trait];

/** The measure in a sentence: "for souls a minute". */
export const traitPhrase = (trait: PlayTrait) => (trait === "survival" ? "for staying alive" : `for ${NAMES[trait].charAt(0).toLowerCase()}${NAMES[trait].slice(1)}`);

export function traitValue(trait: PlayTrait, value: number): string {
  if (trait === "accuracy" || trait === "headshots") return percent(value, 0);
  if (trait === "survival") return `${Math.round(value)} deaths`;
  return formatCount(Math.round(value));
}
