// Reports of a problem: the last thing that went wrong, the window that makes
// a report of it, and what is known about a crash of DCMM itself.

import { api, describeError } from "../lib/api";
import { logger } from "../lib/log";
import { canReport, faultOf } from "../lib/trouble";
import type { AppStore, GetApp, SetApp } from "./state";

/** An error older than this is not what somebody opens the window for. */
const FRESH_S = 15 * 60;

let opened = 0;

export const reportingActions = (set: SetApp, get: GetApp) =>
  ({
    fail: (error, message = describeError(error)) => {
      get().toast("error", message, undefined, undefined, canReport(error) ? faultOf(error, message) : undefined);
    },
    openReport: (about) => {
      const last = get().lastFault;
      const fresh = last && Date.now() / 1000 - last.at < FRESH_S ? last : null;
      logger.info(about ? `report: about "${about.message}"` : `report: opened${fresh ? `, the last error was "${fresh.message}"` : ""}`);
      // The messages lie over windows and would cover its buttons.
      set({ reporting: { id: ++opened, about: about ?? fresh, asked: !!about }, toasts: [] });
    },
    closeReport: () => set({ reporting: null }),
    loadEnding: async () => {
      try {
        const ending = await api.ownEnding();
        if (ending) logger.warn(`DCMM itself: ${ending.wentOn ? "something broke" : "no proper end"}${ending.message ? ` (${ending.message})` : ""}`);
        set({ ending });
      } catch (error) {
        logger.warn("how DCMM ended the last time is not known", error);
      }
    },
    answerEnding: async () => {
      if (!get().ending) return;
      set({ ending: null });
      try {
        await api.ownEndingAnswered();
      } catch (error) {
        logger.warn("the answer about DCMM's end could not be saved", error);
      }
    },
  }) satisfies Partial<AppStore>;
