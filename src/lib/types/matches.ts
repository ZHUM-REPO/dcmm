// One match, over or still going.

import type { MatchKind, RankBadge } from "./player";
import type { DiscordPhase } from "./settings";

export type ShopSlot = "weapon" | "vitality" | "spirit";

export interface ShopItem {
  id: number;
  name: string;
  image: string | null;
  slot: ShopSlot;
  tier: number;
  cost: number;
}

/** Something a player bought; times are seconds of the match. */
export interface Purchase {
  item: number;
  at: number;
  /** When it was gone again; null: kept to the end. */
  until: number | null;
  gone: "sold" | "usedUp" | null;
}

export interface MatchSoulsAt {
  at: number;
  souls: number;
}

export interface MatchPlayer {
  accountId: number;
  heroId: number;
  team: number;
  level: number;
  kills: number;
  deaths: number;
  assists: number;
  souls: number;
  lastHits: number;
  denies: number;
  heroDamage: number;
  objectiveDamage: number;
  healing: number;
  damageTaken: number;
  accuracy: number | null;
  headshots: number | null;
  /** 1 is the MVP. */
  mvp: number | null;
  leftAt: number | null;
  purchases: Purchase[];
  curve: MatchSoulsAt[];
}

export type Building = "guardian" | "walker" | "baseGuardian" | "shrine";

/** DCMM's own login to the player's Steam account. */
export interface SteamAccountState {
  account: string | null;
  /** Until when the login holds, in seconds since 1970. */
  until: number | null;
  /** While signing in: each text a row, "1" for a dark square. */
  code: { rows: string[]; scanned: boolean } | null;
  signingIn: boolean;
  /** Matches are being asked for. */
  asking: boolean;
  /** How many more may be asked for today. */
  left: number;
  /** What became of the last try, when it did not work. */
  problem: string | null;
}

export interface SteamSignedOut {
  state: SteamAccountState;
  /** Steam has ended the login, too. */
  ended: boolean;
}

/** What was given on to deadlock-api.com so far. */
export interface MatchData {
  /** Steam has a download cache on this PC. */
  cache: boolean;
  total: number;
  /** Seconds since 1970. */
  sent: number | null;
  looked: number | null;
}

export interface MatchDetails {
  id: number;
  start: number;
  durationS: number;
  kind: MatchKind | null;
  winner: number | null;
  badges: [number | null, number | null];
  players: MatchPlayer[];
  souls: { at: number; teams: [number, number] }[];
  /** Buildings that fell; `team` lost them. */
  fallen: { team: number; building: Building; at: number }[];
  rejuvenators: [number, number];
}

export interface MatchPerson {
  accountId: number;
  name: string;
  avatar: string | null;
}

export interface MatchView {
  details: MatchDetails;
  items: ShopItem[];
  people: MatchPerson[];
  ranks: [RankBadge | null, RankBadge | null];
}

export interface LivePlayer {
  /** As the game writes it, in its language. */
  hero: string;
  name: string;
  level: number | null;
  souls: number | null;
  kills: number | null;
  deaths: number | null;
  assists: number | null;
  objectiveDamage: number | null;
  me: boolean;
  dead: boolean;
  /** Seconds until a dead player is back. */
  backIn: number | null;
  disconnected: boolean;
}

export interface LiveTeam {
  players: LivePlayer[];
  souls: number;
  kills: number;
}

export interface LiveGame {
  /** Seconds on the game's clock. */
  clock: number | null;
  /** The clock when the game last counted kills, deaths and assists: it does only while its scoreboard is open. */
  counted: number | null;
  friends: LiveTeam;
  enemies: LiveTeam;
  /** The lead of the player's team, and their own souls, every few seconds. */
  moments: { at: number; lead: number; mine: number | null }[];
  /** The player has left it: this is how it was at last. */
  over: boolean;
}

export interface LiveView {
  /** The switch is on. */
  on: boolean;
  /** Deadlock is started with its console log switched on. */
  logging: boolean;
  /** The bar with the script is in the game folder. */
  applied: boolean;
  running: boolean;
  /** Deadlock loads mods. */
  modded: boolean;
  /** null: the game writes no log, or it has not run since DCMM was opened. */
  live: { scene: { phase: DiscordPhase; hero: string | null; map: string | null }; game: LiveGame | null } | null;
}
