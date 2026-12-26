// Where the window finds the page of a plugin, and its files.

import { isTauri } from "../api";
import type { Plugin } from "../types";

/** In the browser preview: the whole page, by plugin. */
export const previewPages = new Map<string, string>();

interface Internals {
  convertFileSrc: (path: string, scheme: string) => string;
}

/** The address of a file of a plugin, or of its page without one; the shell
 *  answers there. */
function address(plugin: Plugin, path = ""): string {
  const { convertFileSrc } = (window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__;
  const places = path.split("/").map(encodeURIComponent).join("/");
  return `${convertFileSrc("", "dcmm-plugin")}${plugin.id}/${places}?v=${encodeURIComponent(plugin.version)}`;
}

export const pluginIcon = (plugin: Plugin): string => (isTauri && plugin.icon ? address(plugin, plugin.icon) : "");

export const pluginPage = (plugin: Plugin): { src: string } | { srcDoc: string } => (isTauri ? { src: address(plugin) } : { srcDoc: previewPages.get(plugin.id) ?? "" });
