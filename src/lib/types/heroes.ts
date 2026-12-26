// Heroes and what is made for them: skins, colors, pictures, sounds, effects.

import type { Recolor } from "../recolor";

/** A model there is something to see of in a mod. */
export interface PreviewModel {
  /** `models/heroes_staging/haze/haze.vmdl` */
  path: string;
  name: string;
  /** The mod's VPKs that change it, by number. */
  units: number[];
  /** The mod brings the model; otherwise it only repaints the game's. */
  own: boolean;
  /** The game has a model of this name to compare with. */
  inGame: boolean;
  hero: boolean;
  size: number;
  /** A hero's model as the game has it: the mod only changes effects of the hero. */
  effectsOnly: boolean;
}

/** Effects of a hero to choose from: those of one ability, or of the weapon. */
export interface EffectChoices {
  name: string;
  /** `own`: a mod changes it, or something it is made of. */
  effects: { path: string; name: string; own?: boolean }[];
}

/** Which effects of a model: those that go with an animation, or a chosen one. Without either, those it shows by itself. */
export interface EffectsOf {
  clip?: string;
  effect?: string;
}

/** What a model is shown with: this mod, every mod that is on, or none. */
export type PreviewWith = "mod" | "all" | "game";

/** The skin that is looked at or changed: a mod (and one of its
 *  VPKs), or the game's own look of a hero. */
export type PaintFrom = { type: "mod"; id: string; unit: number } | { type: "hero"; hero: string };

export interface PaintRequest {
  from: PaintFrom;
  /** The model's path. */
  model: string;
  recolor: Recolor;
  /** The parts of the model that are not to be seen, by the materials they wear. */
  hidden: string[];
  name: string;
  /** A picture of it, as a data URL. */
  cover: string | null;
  /** A skin made this way before that is changed again. */
  replace: string | null;
  /** Switch the skin it is made from off, and this one on in its place. */
  instead: boolean;
  /** Give the hero's pictures (card, icons) these colors, too. */
  pictures: boolean;
}

/** What a picture of a hero in the game's interface is for. */
export type PictureKind = "card" | "hurt" | "gloat" | "small" | "minimap" | "topBar" | "weapon";

export interface HeroPicture {
  kind: PictureKind;
  path: string;
  width: number;
  height: number;
  /** It comes from the mod, not from the game. */
  own: boolean;
  /** Red, green, blue and opacity of every pixel. */
  pixels: Uint8ClampedArray<ArrayBuffer>;
}

export interface PicturesRequest {
  hero: string;
  name: string;
  /** The new ones, every pixel as base64, in the size the game's has. */
  pictures: { kind: PictureKind; pixels: string }[];
  cover: string | null;
  /** A mod made this way before that gets them; what is not named stays. */
  replace: string | null;
  /** What goes back to the game's own picture in it. */
  drop: PictureKind[];
}

/** Something of a hero that is heard in the game. */
export interface SoundEvent {
  name: string;
  /** What a voice says. */
  text?: string;
  /** The longest of its sounds. */
  seconds: number;
  /** Its sounds; the game plays one of them each time. */
  files: string[];
  /** Where else these are heard: other heroes, items, the game itself. */
  also?: string[];
}

export interface SoundGroup {
  id: string;
  name: string;
  events: SoundEvent[];
}

export interface HeroSoundList {
  groups: SoundGroup[];
  /** The sounds a mod replaces. */
  own: { path: string; seconds: number; muted: boolean }[];
}

/** A color in an effect; `stays`: it only says where something is dark. */
export interface EffectShade {
  color: string;
  stays?: boolean;
}

export interface HeroEffect {
  path: string;
  name: string;
  kind: "effect" | "material" | "picture";
  /** Colors that belong together: what one becomes with time, or two between which chance decides. */
  colors: EffectShade[][];
}

export interface EffectGroup {
  /** An ability (`ability1` to `ability4`), `weapon`, `melee` or `other`. */
  id: string;
  name: string;
  effects: HeroEffect[];
}

export interface EffectsRequest {
  hero: string;
  name: string;
  /** By group; `all` counts for those that are not named. */
  colors: Record<string, Recolor>;
  cover: string | null;
  /** A mod made this way before that gets these colors instead of its own. */
  replace: string | null;
}

/** What a player chose for one of the game's sounds. */
export type SoundChoice =
  | {
      kind: "own";
      clip: import("../heroSounds").Clip;
      /** Louder or quieter, in decibels. */
      volume: number;
      /** As loud as the game's own. */
      match: boolean;
      /** How loud that is; null when it is not known. */
      reference: number | null;
      /** How many channels the game's has. */
      places: number;
    }
  | { kind: "silent" }
  /** Back to the game's, in a mod that had another one. */
  | { kind: "stock" };

export interface SoundsRequest {
  hero: string;
  name: string;
  cover: string | null;
  /** A mod made this way before that gets them; what is not named stays. */
  replace: string | null;
  /** What goes back to the game's own sound in it. */
  drop: string[];
}

/** A mod that was made here (a skin, pictures, sounds, effects), or changed again. */
export interface MadeMod {
  id: string;
  name: string;
  /** Deadlock is running: it is switched on when the game closes. */
  held: boolean;
  on: boolean;
}

export interface Hero {
  id: number;
  name: string;
  className: string;
  icon: string | null;
  card: string | null;
  /** The hero looking pleased, the art behind them, and their color. */
  pose?: string | null;
  background?: string | null;
  color?: string | null;
  role: string | null;
}

/** What the queue can make of the heroes a party offers. */
export interface PartyRating {
  /** Best first: a hero for each player, the share of matches won, and how
   *  often two were seen together (null: an estimate). */
  lineups: { heroes: number[]; share: number; matches: number | null }[];
  /** The mean of them. */
  usual: number | null;
  /** The one change for each player that helps most. */
  advice: { player: number; insteadOf: number | null; hero: number; adds: number }[];
}

export interface HeroStat {
  heroId: number;
  matches: number;
  wins: number;
  losses: number;
  winRate: number;
  pickRate: number;
  avgKills: number;
  avgDeaths: number;
  avgAssists: number;
  avgNetWorth: number;
}

/** What is followed while a mod is made: a VPK, or a folder of compiled files. */
export type FollowKind = "vpk" | "folder";

/** A state that was taken into the library, or could not be. */
export interface FollowBuild {
  number: number;
  at: number;
  files: number;
  bytes: number;
  problem: string | null;
}

/** paused: not looked at. taken: the library has its last state. changing: it
 *  may still be written to. waiting: a new state waits for Deadlock to close.
 *  missing: there is nothing to take (see `why`). */
export type FollowStands = "paused" | "taken" | "changing" | "waiting" | "missing";

/** A mod that is being made, and what DCMM follows for it. */
export interface Follow {
  modId: string;
  path: string;
  kind: FollowKind;
  on: boolean;
  /** The state looked at last. */
  taken: { files: number; bytes: number; leftOut: number } | null;
  /** Newest first. */
  builds: FollowBuild[];
  stands: FollowStands;
  why: string | null;
}
