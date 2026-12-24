// What the Server Picker shows. Kept outside the page, so leaving it and
// coming back finds a choice that is not applied yet as it was.

import { create } from "zustand";
import { api, EVENTS, on } from "../lib/api";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import type { RelayPing, RelayPlace, RelayPlaces, RelayRegion } from "../lib/types";
import { useApp } from "./app";

export type PlaceSort = "name" | "ping";

interface RelayStore {
  data: RelayPlaces | null;
  error: string | null;
  loading: boolean;
  /** Milliseconds by code; null: no answer. Missing: not measured yet. */
  pings: Record<string, number | null>;
  measuring: boolean;
  /** Matches of the last three months by code. */
  played: Record<string, number>;
  /** The codes to block, while that differs from what is blocked. */
  draft: Set<string> | null;
  applying: boolean;
  text: string;
  region: RelayRegion | "all";
  sort: PlaceSort;
  set: (change: Partial<Pick<RelayStore, "text" | "region" | "sort">>) => void;
  choose: (blocked: Set<string> | null) => void;
  load: (refresh: boolean) => Promise<void>;
  measure: () => Promise<void>;
  loadPlayed: () => Promise<void>;
  /** Asks Windows for permission. True when it is done. */
  apply: (blocked: Set<string>, takeOver: boolean) => Promise<boolean>;
}

export const isBlocked = (place: RelayPlace) => place.block !== "open";

export const blockedNow = (data: RelayPlaces): Set<string> => new Set(data.places.filter(isBlocked).map((p) => p.code));

const sameSet = (a: Set<string>, b: Set<string>) => a.size === b.size && [...a].every((code) => b.has(code));

const reason = (e: unknown) => (e as { message?: string })?.message ?? String(e);

export const useRelays = create<RelayStore>((set, get) => ({
  data: null,
  error: null,
  loading: false,
  pings: {},
  measuring: false,
  played: {},
  draft: null,
  applying: false,
  text: "",
  region: "all",
  sort: "name",
  set: (change) => set(change),
  choose: (blocked) => {
    const { data } = get();
    set({ draft: !blocked || !data || sameSet(blocked, blockedNow(data)) ? null : blocked });
  },
  load: async (refresh) => {
    if (get().loading) return;
    set({ loading: true, error: null });
    try {
      const data = await api.relayPlaces(refresh);
      set({ data });
      get().choose(get().draft);
      logger.info(`server picker: ${plural(data.places.length, "place")}, ${blockedNow(data).size} blocked${data.oldBecause ? ` (the kept list: ${data.oldBecause})` : ""}`);
    } catch (e) {
      logger.warn("server picker: the places could not be loaded", e);
      set({ error: reason(e) });
    } finally {
      set({ loading: false });
    }
  },
  measure: async () => {
    if (get().measuring) return;
    set({ measuring: true });
    const off = await on<RelayPing>(EVENTS.relayPing, ({ code, ms }) => set((s) => ({ pings: { ...s.pings, [code]: ms } })));
    try {
      await api.relayPing();
    } catch (e) {
      logger.warn("server picker: the pings failed", e);
    } finally {
      off();
      set({ measuring: false });
    }
  },
  loadPlayed: async () => {
    try {
      set({ played: await api.relayPlayed() });
    } catch (e) {
      // Only a help for choosing; the page works without it.
      logger.warn("server picker: where the matches were is not known", e);
    }
  },
  apply: async (blocked, takeOver) => {
    const app = useApp.getState();
    set({ applying: true });
    logger.info(`server picker: ${blocked.size} to block${takeOver ? ", taking over from the Server Blocker" : ""}: ${[...blocked].join(" ")}`);
    try {
      const data = await api.relayApply([...blocked], takeOver);
      set({ data, draft: null });
      app.toast("success", blocked.size === 0 ? "Every place is open to Deadlock again." : `Deadlock is kept away from ${plural(blocked.size, "place")} now.`);
      return true;
    } catch (e) {
      const no = (e as { code?: string })?.code === "said_no";
      logger[no ? "info" : "error"]("server picker: not applied", e);
      app.toast(no ? "info" : "error", reason(e));
      return false;
    } finally {
      set({ applying: false });
    }
  },
}));
