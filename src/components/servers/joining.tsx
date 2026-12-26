// Joining a server: is its map here, does it ask for a password, and do the
// mods have to be in place?

import { type ReactNode, useEffect, useState } from "react";
import { api } from "../../lib/api";
import { logger } from "../../lib/log";
import type { InstalledMod, PlayableMaps } from "../../lib/types";
import { useApp } from "../../store/app";
import { activeProfile } from "../../store/selectors";
import { Button, Modal } from "../ui";

export interface JoinTarget {
  id: string;
  name: string;
  address: string;
}

/** What a server's map means for joining it. */
export type MapState = { state: "stock" | "unknown" } | { state: "on" | "off"; mod: InstalledMod } | { state: "missing" };

/** Servers name their map with or without its folder and ending. */
export const mapName = (map: string) => map.trim().replace(/^maps\//, "").replace(/\.(vpk|vmap)$/, "");

/** Whether a map is here, by what the game and the mods bring. */
export function useMaps(): (map: string | undefined) => MapState {
  const library = useApp((s) => s.library);
  const [maps, setMaps] = useState<PlayableMaps | null>(null);
  // Mods that were added, removed or changed can bring other maps: the list of mods is what matters.
  useEffect(() => {
    api
      .playableMaps()
      .then(setMaps)
      .catch((e: unknown) => logger.warn("the maps on this PC could not be listed", e));
  }, [library.mods]);

  return (name) => {
    const map = name ? mapName(name) : "";
    // Without the game's folder nothing can be said about its maps.
    if (!map || !maps || maps.stock.length === 0) return { state: "unknown" };
    const bring = maps.mods.filter((m) => m.map === map).flatMap((m) => library.mods.filter((mod) => mod.id === m.modId));
    const isOn = (mod: InstalledMod) => activeProfile(library).entries.some((e) => e.modId === mod.id && e.enabled);
    const mod = bring.find(isOn) ?? bring[0];
    if (mod) return { state: isOn(mod) ? "on" : "off", mod };
    return { state: maps.stock.includes(map) ? "stock" : "missing" };
  };
}

/** `join` asks what has to be asked; `dialog` belongs on the page. */
export function useJoin(mapState: (map: string | undefined) => MapState): { join: (server: JoinTarget, map: string | undefined, password: boolean) => Promise<void>; dialog: ReactNode } {
  const run = useApp((s) => s.run);
  const choose = useApp((s) => s.choose);
  const toggleMod = useApp((s) => s.toggleMod);
  const browseFor = useApp((s) => s.browseFor);
  const running = useApp((s) => s.gameRunning);
  // A server that asks for a password, and whether its map comes from a mod.
  const [asking, setAsking] = useState<{ server: JoinTarget; withMods: boolean } | null>(null);
  const [password, setPassword] = useState("");

  /** `withMods`: a map that comes from a mod is only there when the mods are. */
  const connect = async (server: JoinTarget, pass: string | null, withMods: boolean) => {
    await run(`join:${server.id}`, () => api.connectServer(server.address, pass, withMods), `Joining ${server.name} through Steam`);
    setAsking(null);
    setPassword("");
  };

  const join = async (server: JoinTarget, mapOf: string | undefined, needsPassword: boolean) => {
    const map = mapOf ? mapName(mapOf) : "";
    const state = mapState(mapOf);
    let withMods = state.state === "on";
    if (state.state === "off") {
      const answer = await choose({
        title: `This server plays ${map}`,
        message: `Your mod "${state.mod.name}" has this map but is switched off, so Deadlock cannot open it.${running ? " Deadlock is running and loads mods when it starts: close it before you join." : ""}`,
        confirmLabel: "Enable and join",
        altLabel: "Join anyway",
      });
      logger.info(`server ${server.address}: map ${map} is in a mod that is off: ${answer}`);
      if (answer === "cancel") return;
      if (answer === "confirm") {
        await toggleMod(state.mod.id, true);
        if (!activeProfile(useApp.getState().library).entries.some((e) => e.modId === state.mod.id && e.enabled)) return;
        withMods = true;
      }
    } else if (state.state === "missing") {
      const answer = await choose({
        title: `You do not have the map ${map}`,
        message: "It is not one of Deadlock's own maps, and no mod in your library brings it. Many are on GameBanana; otherwise the server's host says where to get it.",
        confirmLabel: "Look in the store",
        altLabel: "Join anyway",
      });
      logger.info(`server ${server.address}: map ${map} is not here: ${answer}`);
      if (answer === "cancel") return;
      if (answer === "confirm") {
        browseFor(map.replace(/^(dl|dlm|map)_/, "").replace(/[_-]+/g, " ").trim());
        return;
      }
    }
    if (needsPassword) setAsking({ server, withMods });
    else await connect(server, null, withMods);
  };

  const dialog = asking && (
    <Modal
      size="sm"
      sticky
      title={`Join ${asking.server.name}`}
      onClose={() => setAsking(null)}
      footer={
        <>
          <Button variant="ghost" onClick={() => setAsking(null)}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" form="server-join-form">
            Join
          </Button>
        </>
      }
    >
      <form
        id="server-join-form"
        onSubmit={(e) => {
          e.preventDefault();
          void connect(asking.server, password || null, asking.withMods);
        }}
      >
        <label className="field">
          <span className="field-label">Server password</span>
          <input className="input" type="password" autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />
        </label>
      </form>
    </Modal>
  );
  return { join, dialog };
}
