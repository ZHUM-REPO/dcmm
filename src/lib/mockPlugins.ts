// The made-up plugins of the browser preview. ?plugins: plugins are on, and
// one of them is there from the start.

import api from "../../src-tauri/src/services/plugin/api.js?raw";
import look from "../../src-tauri/src/services/plugin/stage.css?raw";
import stage from "../../src-tauri/src/services/plugin/stage.js?raw";
import { previewPages } from "./plugins/frames";
import diary from "./plugins/preview/diary.js?raw";
import nosy from "./plugins/preview/nosy.js?raw";
import type { ImportOutcome, Plugin, PluginAsked, PluginManifest, PluginPackage } from "./types";

interface Around {
  params: URLSearchParams;
  now: () => number;
  /** Adds a mod with this name to the library, as after an import. */
  add: (name: string) => Promise<ImportOutcome>;
}

const data = (script: string) => `data:text/javascript;charset=utf-8,${encodeURIComponent(script)}`;

/** The page as the shell builds it, with everything in it. */
const page = (script: string) =>
  `<!doctype html><html lang="en" data-script="${data(script)}" data-api="${data(api)}"><head><meta charset="utf-8"><style>${look}</style></head><body><main id="plugin"></main><script>${stage}</script></body></html>`;

const DIARY: PluginManifest = {
  id: "souls-diary",
  name: "Souls Diary",
  version: "1.0.0",
  author: "ivy",
  description: "Notes for each evening, with the mods that were on.",
  homepage: "https://ivy.example/diary",
  icon: null,
  script: "plugin.js",
  style: null,
  may: ["library.read", "library.change", "mods.add", "downloads", "game", "background"],
  hosts: ["https://api.ivy.example"],
  gameFiles: ["vdata_c"],
};
const NOSY: PluginManifest = { ...DIARY, id: "nosy", name: "Nosy", author: null, description: null, homepage: null, may: [], hosts: [], gameFiles: [] };

export function pluginMock({ params, now, add }: Around) {
  previewPages.set(DIARY.id, page(diary)).set(NOSY.id, page(nosy));
  let plugins: Plugin[] = params.has("plugins") ? [{ ...DIARY, enabled: true, addedAt: now() - 86_400, size: 24_000 }] : [];
  const kept = new Map<string, unknown>();
  const get = (id: string): Plugin => {
    const plugin = plugins.find((p) => p.id === id);
    if (!plugin) throw { code: "invalid", message: "This plugin is not there any more." };
    return plugin;
  };
  const look = (path: string): PluginPackage => {
    const has = (manifest: PluginManifest) => ({ ...manifest, size: 24_000, before: plugins.find((p) => p.id === manifest.id) ?? null });
    if (/nosy/.test(path)) return has(NOSY);
    if (/diary-2/.test(path)) return has({ ...DIARY, version: "2.0.0", hosts: [...DIARY.hosts, "https://ads.example"] });
    if (/diary/.test(path)) return has(DIARY);
    throw { code: "plugin", message: "there is no manifest.json in it, so this is not a plugin" };
  };
  return {
    plugins_list: () => plugins,
    plugin_look: ({ path }: { path: string }) => look(path),
    plugin_add: ({ path, seen }: { path: string; seen: PluginManifest }) => {
      const { before, size, ...manifest } = look(path);
      if (JSON.stringify(seen) !== JSON.stringify(manifest)) throw { code: "plugin", message: "The file has changed since you looked at it. Look at it again before you add it." };
      const plugin: Plugin = { ...manifest, size, enabled: true, addedAt: before?.addedAt ?? now() };
      plugins = before ? plugins.map((p) => (p.id === plugin.id ? plugin : p)) : [...plugins, plugin];
      return plugins;
    },
    plugin_enable: ({ id, on }: { id: string; on: boolean }) => {
      get(id);
      plugins = plugins.map((p) => (p.id === id ? { ...p, enabled: on } : p));
      return plugins;
    },
    plugin_remove: ({ id }: { id: string }) => {
      get(id);
      plugins = plugins.filter((p) => p.id !== id);
      kept.delete(id);
      return plugins;
    },
    plugin_kept: ({ id }: { id: string }) => kept.get(get(id).id) ?? {},
    plugin_keep: ({ id, value }: { id: string; value: unknown }) => void kept.set(get(id).id, value),
    plugin_fetch: ({ id, asked }: { id: string; asked: PluginAsked }) => {
      const { origin } = new URL(asked.url);
      if (!get(id).hosts.includes(origin)) throw { code: "plugin", message: `${origin} is not one of the hosts the plugin named` };
      const about = new TextEncoder().encode(JSON.stringify({ status: 200, type: "application/json" }));
      const body = new TextEncoder().encode('{"souls":41200}');
      const packed = new Uint8Array(4 + about.length + body.length);
      new DataView(packed.buffer).setUint32(0, about.length, true);
      packed.set(about, 4);
      packed.set(body, 4 + about.length);
      return packed.buffer;
    },
    plugin_game_files: ({ id, kind, folder }: { id: string; kind: string; folder: string }) => {
      if (!get(id).gameFiles.includes(kind)) throw { code: "plugin", message: `.${kind} is not one of the kinds of game files the plugin named` };
      return [{ path: "scripts/heroes.vdata_c", size: 1_200 }, { path: "scripts/abilities.vdata_c", size: 9_400 }].filter((f) => f.path.startsWith(folder));
    },
    plugin_game_file: ({ id, path }: { id: string; path: string }) => {
      if (!get(id).gameFiles.includes(path.split(".").at(-1) ?? "")) throw { code: "plugin", message: "this is not one of the kinds of game files the plugin named" };
      return new TextEncoder().encode(`the bytes of ${path}`).buffer;
    },
    plugin_add_mod: (packed: Uint8Array) => {
      const length = new DataView(packed.buffer).getUint32(0, true);
      const { name } = JSON.parse(new TextDecoder().decode(packed.slice(4, 4 + length))) as { name: string };
      return add(name);
    },
  };
}
