// The search for the mod that breaks the game.

import { api } from "../lib/api";
import { logger } from "../lib/log";
import type { SearchChanged } from "../lib/types";
import type { AppStore, GetApp, SetApp } from "./state";

/** One step of the search for a broken mod: runs it and shows the outcome. */
async function searchStep(get: () => AppStore, set: (state: Partial<AppStore>) => void, step: () => Promise<SearchChanged>): Promise<SearchChanged | null> {
  const changed = await get().run("search", step);
  if (!changed) return null;
  set({ search: changed.search });
  get().setLibrary(changed.library);
  const { search } = changed;
  if (search) logger.info(`search: ${search.answers} answer(s), ${search.culprits ? `over, ${search.culprits.length} found` : `${search.on.length} of ${search.mods.length} on`}`);
  return changed;
}

export const searchingActions = (set: SetApp, get: GetApp) =>
  ({
    openSearchSetup: (searchSetup) => set({ searchSetup }),
    startSearch: async (ids) => {
      if (await searchStep(get, set, () => api.searchStart(ids))) set({ searchSetup: false });
    },
    answerSearch: async (broken) => {
      const changed = await searchStep(get, set, () => api.searchAnswer(broken));
      if (changed?.again) get().toast("warning", "Some of the mods were switched by hand, so the round is set up again: launch once more, then answer.");
    },
    undoSearch: async () => {
      await searchStep(get, set, () => api.searchUndo());
    },
    endSearch: async (keepOff) => {
      if (await searchStep(get, set, () => api.searchEnd(keepOff))) {
        get().toast("success", keepOff ? "The mod that was found is off, the others are back on" : "Your mods are back as they were");
      }
    },
  }) satisfies Partial<AppStore>;
