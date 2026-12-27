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
  /** A game somebody started on their own PC, without a name of its own. */
  atHome: boolean;
}

/** `older`: another version of it is here. `yours`: a map of that name that
 *  DCMM did not put there, so it is left alone. */
export type ServerFileState = "here" | "missing" | "older" | "yours" | "otherGame";

/** A file that a community server needs its players to have. */
export interface ServerFile {
  /** `interface`: Deadworks' own additions to the game's interface. `mod`: a
   *  small mod that came with the server's card. */
  kind: "map" | "addon" | "interface" | "mod";
  name: string;
  /** Unpacked, if the server said it. */
  size: number | null;
  state: ServerFileState;
  /** Somebody said where to get it. */
  offered: boolean;
}

export interface ServerNeeds {
  files: ServerFile[];
  /** Whose computer the files are on. */
  host: string | null;
  /** The server uses more than it could name. */
  incomplete: boolean;
  /** Deadlock is open, and looked for such files when it started. */
  loaded: boolean;
  /** Files in the server's card that are not as they should be, and why. */
  leftOut: string[];
}

/** The card of a server: a small file on the web that its host keeps, with
 *  where the server is now. It does not say whether it still is there. */
export interface ServerCard {
  name: string;
  /** `null`: the server is closed. */
  address: string | null;
  /** When it started, in Unix seconds. */
  started: number | null;
  map: string | null;
  password: boolean;
  /** GitHub could not be asked directly, so this can be from five minutes ago. */
  mayBeOld: boolean;
}

/** How far the files of a server are. */
export interface ServerFileProgress {
  address: string;
  name: string;
  index: number;
  count: number;
  received: number;
  total: number | null;
  step: "download" | "unpack";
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
  /** For a server with a card, instead of an answer of its own. */
  card: ServerCard | null;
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
