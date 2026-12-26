// Servers to join, and the places Valve's servers stand in.

export interface ServerTime {
  name: string;
  ms: number | null;
}

export interface ServerInfo {
  name: string;
  map: string;
  folder: string;
  game: string;
  players: number;
  maxPlayers: number;
  bots: number;
  password: boolean;
  vac: boolean;
  version: string;
  keywords: string | null;
}

/** One of the public list of community servers. */
export interface CommunityServer {
  /** Where it is joined. */
  address: string;
  /** Where it is asked; nearly always the same. */
  askedAt: string;
  name: string;
  map: string;
  players: number;
  maxPlayers: number;
  /** Besides the players. */
  bots: number;
  /** Two letters, when it registered itself. */
  country: string | null;
  /** Players need files of the server's own, besides the map. */
  addons: boolean;
}

/** Somebody playing on a server; the name is empty while they are joining. */
export interface ServerPlayer {
  name: string;
  score: number;
  seconds: number;
}

export interface ServerStatus {
  address: string;
  online: boolean;
  pingMs: number | null;
  info: ServerInfo | null;
  error: string | null;
}

export type RelayRegion = "europe" | "middleEast" | "africa" | "asia" | "china" | "oceania" | "northAmerica" | "southAmerica" | "other";

/** `dcmm`: blocked for Deadlock. `blocker`: by the Deadlock Server Blocker,
 *  for every program. `outdated`: by DCMM, but Valve has added relays since
 *  or the game has moved. */
export type RelayBlock = "open" | "dcmm" | "blocker" | "outdated";

export interface RelayPlace {
  code: string;
  name: string;
  region: RelayRegion;
  relays: number;
  block: RelayBlock;
}

export interface RelayPlaces {
  /** This PC has Windows' firewall. */
  supported: boolean;
  places: RelayPlace[];
  /** When Valve's list was fetched (seconds since 1970). */
  fetched: number;
  /** Why this is the kept list although a new one was asked for. */
  oldBecause: string | null;
  /** Networks Windows' firewall is off for. */
  firewallOff: ("private" | "public" | "domain" | "all")[];
  /** Deadlock's program; null when it was not found. */
  program: string | null;
  running: boolean;
  /** Blocks of DCMM's for places Valve does not list any more. */
  leftOver: number;
}

export interface RelayPing {
  code: string;
  ms: number | null;
}

export interface ServerPreset {
  name: string;
  blocked: string[];
}
