// What comes from GameBanana.

/** GameBanana's sections: mods, sounds, works in progress. */
export type GbModel = "Mod" | "Sound" | "Wip";

export type GbSort =
  | "default"
  | "newest"
  | "updated"
  | "likes"
  | "views"
  | "downloads"
  | "oldest"
  | "name"
  | "nameReverse"
  | "comments"
  | "latestComment";

export interface GbQuery {
  model: GbModel;
  page: number;
  perPage: number;
  sort: GbSort;
  categoryId: number | null;
  /** Matched against names, so sort order and category keep working. */
  search: string | null;
  /** Ask GameBanana's full-text search instead (relevance; no category, coarser orders). */
  fullText?: boolean;
  /** Only submissions of this GameBanana member (an author's page). */
  authorId?: number | null;
  /** Only submissions GameBanana's staff featured. */
  featured?: boolean;
}

/** One entry of GameBanana's own top lists. */
export interface GbTopSub {
  period: "today" | "week" | "month" | "3month" | "6month" | "year" | "alltime";
  /** The first words of the description, as plain text. */
  description: string | null;
  mod: GbSummary;
}

/** A collection: a list of submissions a GameBanana member put together. */
export interface GbCollection {
  id: number;
  name: string;
  profileUrl: string;
  thumbnail: string | null;
  author: string | null;
  authorId: number | null;
  /** How many items it holds, of any kind. */
  items: number;
  likes: number;
  dateAdded: number;
  dateUpdated: number;
  nsfw: boolean;
  /** Only on the collection's own page. */
  descriptionHtml: string;
}

export interface GbCollectionPage {
  records: GbCollection[];
  total: number;
  page: number;
  isComplete: boolean;
}

export interface GbCollectionItems {
  records: GbSummary[];
  /** Items on this page that DCMM cannot install (requests, tutorials, ...). */
  other: number;
  total: number;
  page: number;
  isComplete: boolean;
}

/** A GameBanana member, as shown on an author's page. */
export interface GbAuthor {
  id: number;
  name: string;
  profileUrl: string;
  avatar: string | null;
  picture: string | null;
  title: string | null;
  /** Unix seconds; 0 when unknown. */
  joined: number;
  subscribers: number;
  /** Submissions on all of GameBanana, not only for Deadlock. */
  submissions: number;
  featured: number;
  support: { url: string; description: string }[];
  /** Where the author can be found; `url`: null for a name only. */
  contacts: { name: string; value: string; url: string | null }[];
  banned: boolean;
}

export interface GbSummary {
  id: number;
  model: string;
  name: string;
  profileUrl: string;
  thumbnail: string | null;
  images: string[];
  audioUrl: string | null;
  author: string | null;
  /** The author's member id on GameBanana. Absent in favorites saved before 0.13.0. */
  authorId?: number | null;
  authorAvatar: string | null;
  likes: number;
  views: number;
  dateAdded: number;
  dateModified: number;
  dateUpdated: number;
  nsfw: boolean;
  /** Not marked on GameBanana, but its name says so. */
  nsfwLikely?: boolean;
  /** The author marked it as obsolete. Absent in favorites saved before 0.12.0. */
  obsolete?: boolean;
  hasFiles: boolean;
  rootCategory: string | null;
  category: string | null;
  hero: string | null;
  /** Number of comments on the GameBanana page. */
  comments?: number;
  /** Works in progress: "In Development", "On Hold" or "Completed". */
  devState?: string | null;
  /** Works in progress: how far along the author says it is, 0 to 100. */
  progress?: number | null;
}

export interface GbPage {
  records: GbSummary[];
  total: number;
  page: number;
  perPage: number;
  isComplete: boolean;
  /** Full-text results: no name contained the text, or full text was asked for. */
  fullText: boolean;
}

/** What GameBanana's own scan says about a file. */
export interface Scan {
  /** "waiting": not finished yet; "unscanned": it could not be, or nobody says. */
  state: "clean" | "waiting" | "unscanned" | "found";
  /** Why it was not scanned, or what was found. */
  note: string | null;
}

/** What GameBanana's lists do not say about a mod. */
export interface GbFacts {
  downloads: number;
  /** The worst result among its files; null when it has none. */
  scan: Scan | null;
}

export interface RemoteFile {
  id: number;
  name: string;
  size: number;
  dateAdded: number;
  downloadUrl: string;
  downloads: number;
  description: string | null;
  md5: string | null;
  archived: boolean;
  scan: Scan;
}

export interface GbDetails extends GbSummary {
  descriptionHtml: string;
  shortDescription: string | null;
  version: string | null;
  license: string | null;
  downloads: number;
  files: RemoteFile[];
  externalLinks: { url: string; description: string }[];
  credits: string[];
  removed: boolean;
  /** GameBanana's staff are withholding it until the author fixes something. */
  withheld: boolean;
  /** The game it is for, if that is not Deadlock. */
  otherGame: string | null;
  /** Videos the author attached: links. */
  videos: string[];
  /** The ones DCMM plays in the gallery (YouTube, Vimeo), once each. */
  embeds: GbVideo[];
  /** The author turned comments off: GameBanana refuses to list them. */
  commentsHidden: boolean;
  requirements: GbRequirement[];
  /** Ways to support the author that are links. */
  support: { url: string; description: string }[];
  licenseTerms: { allowed: string[]; ask: string[]; forbidden: string[] };
  /** How many update notes the author has posted. */
  updateCount: number;
}

/** A video DCMM can play in a mod's gallery. */
export interface GbVideo {
  provider: "youtube" | "vimeo";
  id: string;
  /** Vimeo's key for an unlisted video. */
  hash: string | null;
  /** The link as the author gave it. */
  url: string;
}

/** Something a mod needs, as its author listed it. */
export interface GbRequirement {
  name: string;
  url: string | null;
  /** Set when the link is a GameBanana mod, sound or work in progress. */
  model: string | null;
  itemId: number | null;
}

export interface GbUpdateNote {
  id: number;
  name: string;
  version: string | null;
  date: number;
  textHtml: string;
  changes: { kind: string | null; text: string }[];
}

export interface GbUpdateNotes {
  total: number;
  records: GbUpdateNote[];
}

export interface GbPost {
  id: number;
  author: string | null;
  date: number;
  textHtml: string;
  replies: number;
  pinned: boolean;
  /** The comment's own page on GameBanana, where it can be answered. */
  profileUrl: string;
}

export interface GbPostPage {
  total: number;
  page: number;
  isComplete: boolean;
  records: GbPost[];
}

export interface GbCategory {
  id: number;
  name: string;
  count: number;
  icon: string | null;
  children: GbCategory[];
}

/** A link of a website leads to a mod on GameBanana, … */
export interface OneClick {
  model: string;
  itemId: number;
  fileId: number | null;
}
