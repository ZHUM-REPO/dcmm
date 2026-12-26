// Plugins: small programs by other people that run in a closed-off frame.

/** What a plugin may do besides showing its page. */
export type May = "library.read" | "library.change" | "mods.add" | "downloads" | "game" | "background";

/** What a plugin says about itself. */
export interface PluginManifest {
  id: string;
  name: string;
  version: string;
  author: string | null;
  description: string | null;
  homepage: string | null;
  /** A picture in its package. */
  icon: string | null;
  /** The script in its package that runs. */
  script: string;
  /** A stylesheet for what it shows. */
  style: string | null;
  may: May[];
  /** The hosts it may ask. */
  hosts: string[];
  /** Kinds of the game's own files it may read, as `vdata_c`. */
  gameFiles: string[];
}

/** A plugin somebody added. */
export interface Plugin extends PluginManifest {
  enabled: boolean;
  addedAt: number;
  size: number;
}

/** A package somebody looks at before adding it. */
export interface PluginPackage extends PluginManifest {
  size: number;
  /** The version that is there already. */
  before: Plugin | null;
}

/** Something a plugin asks one of its hosts. */
export interface PluginAsked {
  url: string;
  method?: string;
  headers?: Record<string, string>;
  body?: string;
}
