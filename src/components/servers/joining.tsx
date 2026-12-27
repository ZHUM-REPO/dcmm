// Joining a server: does it need files, is its map here, does it ask for a
// password, and do the mods have to be in place?

import { type ReactNode, useCallback, useEffect, useState } from "react";
import { AppError, api, copyText } from "../../lib/api";
import { dayAndTime } from "../../lib/format";
import { logger } from "../../lib/log";
import { isCard, isRelay } from "../../lib/serverAddress";
import type { InstalledMod, PlayableMaps, ServerCard, ServerNeeds, ServerStatus } from "../../lib/types";
import { useApp } from "../../store/app";
import { activeProfile } from "../../store/selectors";
import { Button, Modal } from "../ui";
import { canFetch, FilesDialog } from "./FilesDialog";

export interface JoinTarget {
  id: string;
  name: string;
  /** For one with a card: the last one that is known, "" when none is. */
  address: string;
  /** Where it is asked, if not where it is joined. The address of its card,
   *  for one that has a card. */
  askedAt?: string;
  /** It has a password, which it cannot say itself. */
  password?: boolean;
  /** When a server with a card had `address`, in Unix seconds. */
  seenAt?: number;
}

/** Where a server is asked, which stays the same for one with a card. */
const askedOf = (server: JoinTarget) => server.askedAt ?? server.address;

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
    const addresses = answered.filter((s) => s.online || s.card).map((s) => s.address);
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

/** `join` asks what has to be asked; `dialog` belongs on the page. `onCard`
 *  gets what the card of a server said when it was read for joining. */
export function useJoin(
  mapState: (map: string | undefined) => MapState,
  onCard?: (server: JoinTarget, card: ServerCard) => void,
): { join: (server: JoinTarget, map: string | undefined, password: boolean) => Promise<void>; dialog: ReactNode } {
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const confirm = useApp((s) => s.ask);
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
    if ((await run(`join:${server.id}`, () => api.connectServer(server.address, server.name, pass, withMods, files, askedOf(server)), `Joining ${server.name} through Steam`)) === undefined) return;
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
    isRelay(askedOf(server)) ? null : run(`join:${server.id}`, async () => {
      try {
        return await api.serverNeeds(askedOf(server));
      } catch (e) {
        logger.warn(`server ${server.address}: what it needs could not be found out`, e);
        return null;
      }
    });

  /** A server with a card is wherever that says now, so it is read again.
   *  `null`: there is nowhere to go. */
  const whereNow = async (server: JoinTarget): Promise<{ server: JoinTarget; map: string | undefined; password: boolean } | null> => {
    const card = await run(`join:${server.id}`, async () => {
      try {
        return await api.serverCard(server.askedAt ?? "");
      } catch (e) {
        return e instanceof AppError ? e.message : String(e);
      }
    });
    if (card === undefined) return null;
    if (typeof card === "string") {
      if (!server.address) {
        toast("error", card);
        return null;
      }
      const go = await confirm({
        title: `Nobody can say where "${server.name}" is now`,
        message: `${card} The last address DCMM knows is${server.seenAt ? ` from ${dayAndTime(server.seenAt).replace(/^on /, "")}` : " an older one"}. If the server was started again since then, it has another one now.`,
        confirmLabel: "Try the last address",
      });
      logger.info(`server "${server.name}": its card could not be read, the last address ${go ? "is tried" : "is not tried"}`);
      return go ? { server, map: undefined, password: server.password ?? false } : null;
    }
    onCard?.(server, card);
    if (!card.address) {
      toast("info", `"${server.name}" is closed right now. It can be joined when its host starts it again.`);
      return null;
    }
    if (card.mayBeOld) toast("info", "GitHub could not be asked directly, so the server's address may be five minutes old. If you do not get there, join again in a few minutes.");
    return { server: { ...server, address: card.address }, map: card.map ?? undefined, password: card.password };
  };

  /** Some servers want a game that DCMM starts for them: only then it looks
   *  for the files of a server, and from outside nobody can send an open game
   *  to one behind relays. Whether to go on, and how. */
  const makeReady = async (server: JoinTarget, needs: ServerNeeds | null | undefined, needsPassword: boolean): Promise<"ready" | "as it is" | "stop"> => {
    const relay = isRelay(server.address);
    const files = needs ? !needs.loaded && needs.files.length > 0 : false;
    if (!useApp.getState().gameRunning || (!relay && !files)) return "ready";
    const why = files
      ? `"${server.name}" shows or uses more than Deadlock itself has, and the game looks for that only when it starts.`
      : `Deadlock is open, and from outside nobody can send an open game to "${server.name}".`;
    const instead = relay
      ? `Or copy the command and paste it into the game's console (F7)${files ? "; parts of the server are missing then" : ""}.`
      : "If you join as it is, parts of the server are missing.";
    const answer = await choose({
      title: "Close Deadlock first?",
      message: `${why} DCMM can close it and start it again for the server; a match in progress is left then. ${instead}`,
      confirmLabel: "Close Deadlock and join",
      altLabel: relay ? "Copy the command" : "Join as it is",
    });
    logger.info(`server "${server.name}": Deadlock is open${files ? " without the server's files" : ""}: ${answer}`);
    if (answer === "alt" && relay) {
      const command = `connect ${server.address}`;
      const ok = await copyText(command);
      toast(ok ? "success" : "error", ok ? `Copied "${command}" for Deadlock's console (F7).${needsPassword ? " This server has a password: type password, a space and the password there first." : ""}` : "Could not copy to the clipboard");
      return "stop";
    }
    if (answer !== "confirm") return answer === "alt" ? "as it is" : "stop";
    const closed = await run(`join:${server.id}`, async () => {
      await api.closeForServer();
      return true;
    });
    await useApp.getState().refreshGameRunning();
    return closed ? "ready" : "stop";
  };

  const join = async (chosen: JoinTarget, mapThere: string | undefined, withPassword: boolean) => {
    const now = isCard(chosen.askedAt) ? await whereNow(chosen) : { server: chosen, map: mapThere, password: withPassword };
    if (!now) return;
    const { server, map: mapOf, password: needsPassword } = now;
    const needs = await ask(server);
    const ready = await makeReady(server, needs, needsPassword);
    if (ready === "stop") return;
    if (needs) {
      if (ready === "as it is") {
        await goOn(server, needsPassword, false, false);
        return;
      }
      const missing = needs.files.filter((f) => f.state !== "here");
      if (missing.some(canFetch) || (missing.length > 0 && !told.has(askedOf(server)))) {
        setLacking({ server, needs, password: needsPassword });
        return;
      }
      const odd = `${askedOf(server)} ${needs.leftOut.join()}`;
      if (needs.leftOut.length > 0 && !told.has(odd)) {
        told.add(odd);
        toast("warning", `The card of "${server.name}" brings something that cannot be used, so you play without it: ${needs.leftOut.join("; ")}. Tell whoever runs the server.`);
      }
      await goOn(server, needsPassword, modsOn, true);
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
      askedAt={askedOf(lacking.server)}
      needs={lacking.needs}
      modsOn={modsOn}
      onClose={() => setLacking(null)}
      onJoin={(withMods) => {
        setLacking(null);
        told.add(askedOf(lacking.server));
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
