// Plugins: which there are, and which one's page is open.

import { api } from "../lib/api";
import { logger } from "../lib/log";
import { type AppStore, type GetApp, type SetApp } from "./state";

export const pluggingActions = (set: SetApp, get: GetApp) =>
  ({
    loadPlugins: async () => {
      const plugins = await get().run("plugins", () => api.plugins());
      if (plugins) set({ plugins });
    },
    addPlugin: async (path, { before, size: _size, ...seen }) => {
      const plugins = await get().run("plugin-add", () => api.pluginAdd(path, seen));
      if (!plugins) return false;
      set({ plugins });
      logger.info(`plugins: "${seen.name}" ${seen.version} ${before ? `takes the place of ${before.version}` : "added"}`);
      get().toast("success", before ? `"${seen.name}" is now version ${seen.version}` : `"${seen.name}" was added`, { label: "Open it", run: () => get().showPlugin(seen.id) });
      return true;
    },
    enablePlugin: async (id, on) => {
      const plugins = await get().run(`plugin:${id}`, () => api.pluginEnable(id, on));
      if (plugins) set({ plugins });
    },
    removePlugin: async (plugin) => {
      const sure = await get().ask({
        title: `Remove "${plugin.name}"?`,
        message: "The plugin goes, with what it remembered for itself. Your mods stay as they are.",
        confirmLabel: "Remove",
        danger: true,
      });
      if (!sure) return;
      const plugins = await get().run(`plugin:${plugin.id}`, () => api.pluginRemove(plugin.id), `"${plugin.name}" was removed`);
      if (plugins) set({ plugins });
    },
    showPlugin: (openPlugin) => {
      logger.info(`plugins: opening the page of ${openPlugin}`);
      set({ page: "plugin", openPlugin });
    },
  }) satisfies Partial<AppStore>;
