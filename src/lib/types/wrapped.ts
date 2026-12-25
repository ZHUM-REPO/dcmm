// Deadlock Wrapped.

import type { HeroRecord, Player, PlayerMatch, RankBadge } from "./player";

export interface WrappedMonth {
  matches: number;
  wins: number;
  timeS: number;
}

/** Matches won or lost in a row. */
export interface WrappedRun {
  length: number;
  from: number;
  to: number;
  days: number;
  heroes: number[];
}

export interface RankJourney {
  matches: number;
  wins: number;
  first: number;
  peak: number;
  peakAt: number;
  last: number;
  points: { at: number; badge: number }[];
}

/** A year of Standard and Ranked matches; Street Brawl is counted apart. */
export interface WrappedYear {
  year: number;
  matches: number;
  wins: number;
  ranked: number;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  timeS: number;
  daysPlayed: number;
  months: WrappedMonth[];
  hours: number[];
  /** Monday first. */
  weekdays: number[];
  busiestDay: { at: number; matches: number };
  heroes: HeroRecord[];
  best: PlayerMatch | null;
  winRun: WrappedRun | null;
  lossRun: WrappedRun | null;
  rank: RankJourney | null;
  brawl: WrappedMonth;
}

export type PlayTrait =
  | "accuracy"
  | "headshots"
  | "damage"
  | "toughness"
  | "objectives"
  | "souls"
  | "jungle"
  | "denies"
  | "kills"
  | "assists"
  | "survival"
  | "support"
  | "sustain";

export interface Strength {
  of: PlayTrait;
  /** The player's median match. */
  value: number;
  /** The share of everybody's matches it beats, 0 to 99. */
  beats: number;
}

export interface WrappedStory {
  player: Player;
  years: number[];
  year: WrappedYear | null;
  /** The year is over; until then it is "so far". */
  complete: boolean;
  ranks: { first: RankBadge | null; peak: RankBadge | null; last: RankBadge | null } | null;
  strengths: Strength[];
  mainTrait: PlayTrait | null;
  medals: { first: number; second: number; third: number; matches: number };
  teammates: { accountId: number; name: string; avatar: string | null; matches: number; wins: number }[];
}
