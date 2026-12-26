// Mods from other sites than GameBanana, in the open "dmm-source" format.

import type { OneClick } from "./gamebanana";
import type { ModKind } from "./library";

/** The web addresses a site named for each use, as `https://mods.example.org`. */
export interface SiteHosts {
  data: string[];
  files: string[];
  pictures: string[];
}

/** A site somebody added, or looks at before adding it. */
export interface Site {
  key: string;
  /** The address of the document that describes it. */
  url: string;
  id: string;
  name: string;
  description: string | null;
  homepage: string | null;
  icon: string | null;
  hosts: SiteHosts;
  enabled: boolean;
  /** No question before each of its mods any more. */
  trusted: boolean;
  addedAt: number;
  /** When its list was last read in whole. */
  readAt: number | null;
  /** Why the last look at it failed. */
  problem: string | null;
  /** How many mods its list has. */
  mods: number;
}

export interface SiteFile {
  id: string;
  name: string;
  size: number | null;
  sha256: string | null;
  md5: string | null;
}

export interface SiteRelease {
  id: string;
  /** Another one when the files changed. */
  revision: string;
  version: string | null;
  publishedAt: number | null;
  changelog: string | null;
  files: SiteFile[];
  /** What the author lets people choose from; null: nothing. */
  choices: SiteChoices | null;
}

export interface SiteChoices {
  /** `vpks`: the site's file and the path in it. */
  parts: { id: string; label: string; vpks: [string, string][] }[];
  /** Parts that always belong to it. */
  always: string[];
  groups: SiteGroup[];
}

export interface SiteGroup {
  id: string;
  label: string;
  least: number;
  most: number;
  parts: string[];
  /** What is chosen before somebody chooses. */
  usual: string[];
}

/** A mod in a site's list. */
export interface SiteMod {
  id: string;
  title: string;
  /** It can be had. Others are listed and cannot be installed. */
  available: boolean;
  /** Only on the mod's own page, not in a list. */
  description: string | null;
  markdown: boolean;
  author: string | null;
  hero: string | null;
  category: string | null;
  kind: ModKind;
  /** `null`: the site does not say. */
  nsfw: boolean | null;
  tags: string[];
  images: string[];
  homepage: string | null;
  updatedAt: number | null;
  release: SiteRelease | null;
  /** Where its earlier versions are; `null`: the site does not say. */
  history: string | null;
  /** The numbers DCMM has for it and for its files, in their order. */
  number: number;
  fileNumbers: number[];
}

/** An earlier version of a mod, to read about. */
export interface SiteVersion {
  id: string;
  revision: string | null;
  version: string | null;
  publishedAt: number | null;
  changelog: string | null;
  size: number | null;
}

/** A page of them, newest first, and the mark of the next one. */
export interface SiteVersions {
  items: SiteVersion[];
  next: string | null;
}

export interface SiteSearch {
  text: string;
  hero: string | null;
  category: string | null;
  nsfw: "shown" | "hidden" | "only";
  order: "newest" | "name";
}

export interface SiteFound {
  total: number;
  mods: SiteMod[];
  /** With NSFW mods hidden: how many more fit of which the site does not say
   *  whether they are NSFW. */
  unsaid: number;
  categories: string[];
  heroes: string[];
}

/** How far the reading of a site's list is. */
export interface SiteProgress {
  key: string;
  read: number;
  of: number;
}

/** A file of a mod on a site, for the library. */
export interface Remote {
  id: string;
  revision: string;
}

/** … or to a mod source, or a mod of one. */
export interface SiteLink {
  /** The document that describes the site. */
  url: string;
  wanted: { site: string; listing: string; file: string | null } | null;
}

export type Link = ({ kind: "item" } & OneClick) | ({ kind: "source" } & SiteLink);
