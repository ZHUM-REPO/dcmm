// Joining a server: does it need files, is its map here, does it ask for a
// password, and do the mods have to be in place?

import { type ReactNode, useCallback, useEffect, useState } from "react";
import { api, copyText } from "../../lib/api";
import { logger } from "../../lib/log";
import { isRelay } from "../../lib/serverAddress";
import type { InstalledMod, PlayableMaps, ServerNeeds, ServerStatus } from "../../lib/types";
import { useApp } from "../../store/app";
import { activeProfile } from "../../store/selectors";
import { Button, Modal } from "../ui";
import { canFetch, FilesDialog } from "./FilesDialog";

export interface JoinTarget {
  id: string;
  name: string;
  address: string;
  /** Where it is asked, if not where it is joined. */
  askedAt?: string;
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

/** Which servers run another version of the game: they are asked after they
 *  answered, because it can take a moment. */
export function useVersions(): { other: ReadonlySet<string>; askVersions: (answered: ServerStatus[]) => void } {
  const [other, setOther] = useState<ReadonlySet<string>>(new Set());
  const askVersions = useCallback((answered: ServerStatus[]) => {
    const addresses = answered.filter((s) => s.online).map((s) => s.address);
    if (addresses.length === 0) return;
    api
      .serversOfOtherVersions(addresses)
      .then((found) => setOther((known) => new Set([...[...known].filter((a) => !addresses.includes(a)), ...found])))
      .catch((e: unknown) => logger.warn("which servers run another version of the game is not known", e));
  }, []);
  return { other, askVersions };
}

/** Servers of which the player knows that something is missing that cannot be
 *  fetched: said once is enough, for as long as the window is there. */
const told = new Set<string>();

/** `join` asks what has to be asked; `dialog` belongs on the page. */
export function useJoin(mapState: (map: string | undefined) => MapState): { join: (server: JoinTarget, map: string | undefined, password: boolean) => Promise<void>; dialog: ReactNode } {
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const choose = useApp((s) => s.choose);
  const toggleMod = useApp((s) => s.toggleMod);
  const browseFor = useApp((s) => s.browseFor);
  const running = useApp((s) => s.gameRunning);
  const modsOn = useApp((s) => s.game.gameinfo?.patched ?? false);
  // A server with files of its own of which some are not here.
  const [lacking, setLacking] = useState<{ server: JoinTarget; needs: ServerNeeds; password: boolean } | null>(null);
  // A server that asks for a password, and what has to be in place for it.
  const [asking, setAsking] = useState<{ server: JoinTarget; withMods: boolean; files: boolean } | null>(null);
  const [password, setPassword] = useState("");

  /** `withMods`: a map that comes from a mod is only there when the mods are.
   *  `files`: the game looks into the folders with the files of servers. */
  const connect = async (server: JoinTarget, pass: string | null, withMods: boolean, files: boolean) => {
    // A password that cannot be used can be typed again.
    if ((await run(`join:${server.id}`, () => api.connectServer(server.address, server.name, pass, withMods, files), `Joining ${server.name} through Steam`)) === undefined) return;
    setAsking(null);
    setPassword("");
  };
  const goOn = async (server: JoinTarget, needsPassword: boolean, withMods: boolean, files: boolean) => {
    if (needsPassword) setAsking({ server, withMods, files });
    else await connect(server, null, withMods, files);
  };

  /** What the server says it needs; null when it does not say, as one behind
   *  relays never does. */
  const ask = async (server: JoinTarget) =>
    isRelay(server.askedAt ?? server.address) ? null : run(`join:${server.id}`, async () => {
      try {
        return await api.serverNeeds(server.askedAt ?? server.address);
      } catch (e) {
        logger.warn(`server ${server.address}: what it needs could not be found out`, e);
        return null;
      }
    });

  /** Steam brings an open game to no server behind relays, so the game has to
   *  be closed for one, or the player does it in the game. Whether to go on. */
  const makeReady = async (server: JoinTarget, needsPassword: boolean): Promise<boolean> => {
    if (!useApp.getState().gameRunning || !isRelay(server.address)) return true;
    const answer = await choose({
      title: "Close Deadlock first?",
      message: `Deadlock is open, and from outside nobody can send an open game to "${server.name}". DCMM can close it and start it again for the server; a match in progress is left then. Or copy the command and paste it into the game's console (F7).`,
      confirmLabel: "Close Deadlock and join",
      altLabel: "Copy the command",
    });
    logger.info(`server "${server.name}": Deadlock is open: ${answer}`);
    if (answer === "alt") {
      const command = `connect ${server.address}`;
      const ok = await copyText(command);
      toast(ok ? "success" : "error", ok ? `Copied "${command}" for Deadlock's console (F7).${needsPassword ? " This server has a password: type password, a space and the password there first." : ""}` : "Could not copy to the clipboard");
    }
    if (answer !== "confirm") return false;
    const closed = await run(`join:${server.id}`, async () => {
      await api.closeForServer();
      return true;
    });
    await useApp.getState().refreshGameRunning();
    return closed === true;
  };

  const join = async (server: JoinTarget, mapOf: string | undefined, needsPassword: boolean) => {
    const needs = await ask(server);
    if (!(await makeReady(server, needsPassword))) return;
    if (needs) {
      const missing = needs.files.filter((f) => f.state !== "here");
      if (missing.some(canFetch) || (missing.length > 0 && !told.has(server.address))) setLacking({ server, needs, password: needsPassword });
      else await goOn(server, needsPassword, modsOn, true);
      return;
    }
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
    await goOn(server, needsPassword, withMods, false);
  };

  const dialog = lacking ? (
    <FilesDialog
      server={lacking.server}
      askedAt={lacking.server.askedAt ?? lacking.server.address}
      needs={lacking.needs}
      modsOn={modsOn}
      onClose={() => setLacking(null)}
      onJoin={(withMods) => {
        setLacking(null);
        told.add(lacking.server.address);
        void goOn(lacking.server, lacking.password, withMods, true);
      }}
    />
  ) : asking ? (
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
          void connect(asking.server, password || null, asking.withMods, asking.files);
        }}
      >
        <label className="field">
          <span className="field-label">Server password</span>
          <input className="input" type="password" autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />
        </label>
      </form>
    </Modal>
  ) : null;
  return { join, dialog };
}
