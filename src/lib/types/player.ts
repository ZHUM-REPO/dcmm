// A player's profile and matches.

import type { ShopItem } from "./matches";

/** How the Steam account was connected. */
export type ConnectedBy = "signIn" | "thisPc" | "search";

/** The connected Steam account. */
export interface Player {
  accountId: number;
  name: string;
  avatar: string | null;
  connectedBy: ConnectedBy;
  connectedAt: number;
}

/** A Steam account that has been signed in on this PC. */
export interface LocalAccount {
  accountId: number;
  name: string;
  mostRecent: boolean;
  lastLogin: number;
}

export interface FoundPlayer {
  accountId: number;
  name: string;
  avatar: string | null;
  recentMatches: number;
}

export interface RankBadge {
  badge: number;
  /** "Oracle 4" */
  name: string;
  color: string;
  image: string | null;
}

export type MatchKind = "standard" | "ranked" | "streetBrawl";

export interface PlayerMatch {
  id: number;
  start: number;
  durationS: number;
  heroId: number;
  kind: MatchKind;
  won: boolean;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  lastHits: number;
  denies: number;
  heroLevel: number;
  badge: number | null;
}

export interface HeroRecord {
  heroId: number;
  matches: number;
  wins: number;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  lastHits: number;
  denies: number;
  timeS: number;
}

/** What a set of matches adds up to. */
export interface PlayerRecord {
  matches: number;
  wins: number;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  timeS: number;
  /** Won (positive) or lost (negative) in a row up to the newest match. */
  streak: number;
  longestWins: number;
  longestLosses: number;
  heroes: HeroRecord[];
}

/** Which matches count: a kind or all (null), from the first second to the
 *  first one that does not count any more; null: no limit. */
export interface Which {
  kind: MatchKind | null;
  since: number | null;
  until: number | null;
}

/** A ranked season that has begun. */
export interface RankedSeason {
  id: string;
  name: string;
  since: number;
  until: number;
}

export interface PlayerOverview {
  player: Player;
  rank: RankBadge | null;
  records: { all: PlayerRecord; standard: PlayerRecord; ranked: PlayerRecord; streetBrawl: PlayerRecord };
  /** The newest matches (at most 100), newest first. */
  matches: PlayerMatch[];
  /** Start of the oldest match that is known, whatever time was asked for. */
  since: number | null;
  /** Matches per day of the last 13 weeks, oldest first; the last one is today. */
  activity: number[];
  notes: string[];
}

/** What the match history does not say about the matches on a hero. */
export interface HeroNumbers {
  heroId: number;
  matches: number;
  damagePerMin: number;
  objectiveDamagePerMin: number;
  accuracy: number;
  headshots: number;
  /** Matches as the most valuable player, out of `rated`. */
  mvp: number;
  rated: number;
}

/** The matches in which the player bought an item. */
export interface ItemRecord {
  item: number;
  matches: number;
  wins: number;
  /** Seconds into the match, on average. */
  boughtAt: number;
}

export interface PlayerItems {
  items: ItemRecord[];
  shop: ShopItem[];
}

/** Somebody the player met more than once; `wins` are the player's own. */
export interface MetPerson {
  accountId: number;
  matches: number;
  wins: number;
  name: string | null;
  avatar: string | null;
}

export interface PlayerPeople {
  mates: MetPerson[];
  opponents: MetPerson[];
}
