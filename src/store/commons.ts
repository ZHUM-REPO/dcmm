// The lists on DCMM's own server: what people say about the files of mods.
// Without a server, or switched off, nothing of it is there.

import { api, describeError } from "../lib/api";
import { filesOfLibrary } from "../lib/commons";
import { logger } from "../lib/log";
import type { AppStore, GetApp, SetApp } from "./state";

/** Files that are being asked about right now. */
const asking = new Set<number>();

export const commonsActions = (set: SetApp, get: GetApp) =>
  ({
    loadCommons: async () => {
      try {
        const { server, said } = await api.commonsState();
        // The files of the library are asked about once this is known (`ReportedFiles`).
        set({ commonsServer: server, said });
      } catch (error) {
        logger.warn("the shared lists could not be opened", error);
      }
    },
    loadVotes: async (files) => {
      const { commonsServer, settings, votes } = get();
      if (!commonsServer || !settings.commons.reports) return;
      const open = files.filter((f) => f > 0 && !(f in votes) && !asking.has(f));
      if (open.length === 0) return;
      for (const file of open) asking.add(file);
      try {
        const found = await api.commonsVotes(open);
        set((s) => ({ votes: { ...s.votes, ...found } }));
      } catch (error) {
        // Nobody asked for it, so nobody is told; what is missing is only a hint.
        logger.warn(`what others say about ${open.length} file(s) is not known: ${describeError(error)}`);
      } finally {
        for (const file of open) asking.delete(file);
      }
    },
    useReports: async (reports) => {
      logger.info(`shared lists: reports about mods ${reports ? "on" : "off"}`);
      if ((await get().saveSettings({ commons: { ...get().settings.commons, asked: true, reports } })) && !reports) set({ votes: {} });
    },
    openTelling: (about, kind) => {
      logger.info(`shared lists: asked how "${about.fileName}" of "${about.modName}" works${kind ? `, "${kind}" suggested` : ""}`);
      set({ telling: { about, kind: kind ?? null } });
    },
    closeTelling: () => set({ telling: null }),
    tellHowItWorks: async (about, kind) => {
      const told = await get().run(`tell:${about.file}`, () => api.commonsSay(about, kind), kind ? "Thanks. Others who look at this mod see it now." : "Taken back");
      if (!told) return false;
      set((s) => ({ said: told.said, votes: { ...s.votes, [about.file]: told.votes } }));
      return true;
    },
    takeAllBack: async () => {
      const said = await get().run("tell:all", () => api.commonsTakeBack(), "Everything you said was taken back");
      if (said) set({ said, votes: {} });
      // Some may be gone before one failed.
      else set({ said: (await api.commonsState().catch(() => null))?.said ?? get().said }); // quiet: the failure was shown and logged above
      await get().loadVotes(filesOfLibrary(get().library.mods));
    },
  }) satisfies Partial<AppStore>;
