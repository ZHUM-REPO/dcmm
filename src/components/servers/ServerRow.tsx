// One server of a list: what it said about itself, and the way in.

import { ChevronDown, ChevronUp, Copy, History, Lock, LogIn, Map as MapIcon, Package, Server, Waypoints, Wifi, WifiOff } from "lucide-react";
import type { ReactNode } from "react";
import { api, copyText } from "../../lib/api";
import { dayAndTime, matchLength, plural } from "../../lib/format";
import { useAsync } from "../../lib/hooks";
import { isCard, isRelay, shownCard } from "../../lib/serverAddress";
import type { CommunityServer, ServerStatus } from "../../lib/types";
import { useApp } from "../../store/app";
import { Badge, Button, Spinner } from "../ui";
import { countryName } from "./countries";
import type { JoinTarget, MapState } from "./joining";

const BEHIND_RELAYS = "Valve's relays bring you to this server. It answers no questions from outside the game, so whether it is on shows when you join.";

const HAS_A_CARD = "The host keeps a small file with where this server is now, its card. DCMM reads it again when you join. Whether the server is on shows then.";

/** Who is on a server, asked for when the row is opened. */
function Players({ address }: { address: string }) {
  const players = useAsync(() => api.serverPlayers(address), [address], "players of a server");
  if (players.loading && !players.data) return <Spinner label="Asking who is playing…" />;
  if (players.error) {
    return (
      <p className="muted small">
        {players.error}{" "}
        <Button size="sm" variant="ghost" onClick={players.reload}>
          Try again
        </Button>
      </p>
    );
  }
  if (!players.data?.length) return <p className="muted small">Nobody is playing right now.</p>;
  return (
    <table className="table" aria-label="Players">
      <thead>
        <tr>
          <th>Player</th>
          <th className="num">Score</th>
          <th className="num">Here for</th>
        </tr>
      </thead>
      <tbody>
        {players.data.map((p, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: names can be the same
          <tr key={i}>
            <td>{p.name || <span className="faint">joining</span>}</td>
            <td className="num">{p.score}</td>
            <td className="num">{p.seconds >= 3600 ? `${Math.floor(p.seconds / 3600)} h ${Math.floor((p.seconds % 3600) / 60)} min` : matchLength(p.seconds)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

interface Props {
  server: JoinTarget;
  /** Where it is asked, if not where it is joined. */
  askedAt?: string;
  /** Its own answer; missing while it was not asked. */
  status?: ServerStatus;
  /** What the public list says, until the server answers. */
  listed?: CommunityServer;
  map: MapState;
  /** It runs another version of the game than the one here. */
  otherVersion?: boolean;
  open: boolean;
  onOpen: () => void;
  onJoin: () => void;
  /** Buttons at the end. */
  children?: ReactNode;
}

export function ServerRow({ server, askedAt = server.address, status: s, listed, map, otherVersion = false, open, onOpen, onJoin, children }: Props) {
  const busy = useApp((state) => state.busy[`join:${server.id}`]);
  const toast = useApp((state) => state.toast);
  const showInstalled = useApp((state) => state.showInstalled);
  // The list only has servers that are up, whether or not they answer here.
  const up = s?.online ?? listed !== undefined;
  const now = s?.info ?? listed;
  const relay = isRelay(server.address);
  const hasCard = isCard(askedAt);
  const card = s?.card;
  const closed = card?.address === null;
  const known = hasCard ? HAS_A_CARD : relay ? BEHIND_RELAYS : null;
  return (
    <li className="server-entry">
      <div className={`server-row${up ? " online" : ""}`}>
        <span className="server-state" title={known ? known : s?.online ? "Online" : (s?.error ?? (listed ? "On the public list" : "Not queried yet"))}>
          {relay ? <Waypoints size={18} aria-hidden /> : hasCard ? <Server size={18} aria-hidden /> : up ? <Wifi size={18} aria-hidden /> : <WifiOff size={18} aria-hidden />}
        </span>
        <div className="grow">
          <div className="row">
            <strong className="truncate">{server.name}</strong>
            {listed?.country && <Badge title={countryName(listed.country)}>{listed.country}</Badge>}
            {closed && <Badge title="Its host has put into the card that the server is closed.">Closed</Badge>}
            {(s?.info?.password ?? server.password) && (
              <Badge tone="warning">
                <Lock size={11} aria-hidden /> Password
              </Badge>
            )}
            {otherVersion && (
              <Badge tone="warning" title="One of Deadlock's own maps is another one there than here, so the server runs another version of the game. Joining most likely ends in the hideout until both have the same.">
                <History size={11} aria-hidden /> Other version
              </Badge>
            )}
            {listed?.addons && (
              <Badge title="Players need files of this server's own besides the map. DCMM shows them when you join, and fetches them if you want.">
                <Package size={11} aria-hidden /> Own files
              </Badge>
            )}
          </div>
          <div className="faint small truncate">
            <span className="mono">{server.address || shownCard(askedAt)}</span>
            {/* The name the server reports, when you saved it under your own. */}
            {s?.info?.name && s.info.name !== server.name && !listed && ` · ${s.info.name}`}
            {now && ` · ${now.map || "unknown map"}`}
            {card?.map && ` · ${card.map}`}
            {/* Not that it is on: nobody tells when a server stops. */}
            {card?.address && card.started !== null && ` · Started ${dayAndTime(card.started)}`}
            {s && !s.online && s.error && ` · ${s.error}`}
          </div>
          {map.state === "missing" && (
            <div className="server-map warn small">
              <MapIcon size={13} aria-hidden /> You do not have this map
            </div>
          )}
          {(map.state === "on" || map.state === "off") && (
            <div className={`server-map small${map.state === "off" ? " warn" : ""}`}>
              <MapIcon size={13} aria-hidden /> Map from{" "}
              <button type="button" className="link" onClick={() => showInstalled(map.mod.id)}>
                {map.mod.name}
              </button>
              {map.state === "off" && ", which is switched off"}
            </div>
          )}
        </div>
        {now && (
          <Button
            size="sm"
            variant="ghost"
            aria-expanded={open}
            aria-label={`Players on ${server.name}: ${now.players} of ${now.maxPlayers}${now.bots > 0 ? ` and ${plural(now.bots, "bot")}` : ""}`}
            title="Who is playing"
            icon={open ? <ChevronUp size={14} aria-hidden /> : <ChevronDown size={14} aria-hidden />}
            onClick={onOpen}
          >
            <span className="server-players">
              {now.players}/{now.maxPlayers}
              {now.bots > 0 && <span className="faint"> (+{plural(now.bots, "bot")})</span>}
            </span>
          </Button>
        )}
        {relay && (
          <span className="server-ping faint" title={BEHIND_RELAYS}>
            Steam relay
          </span>
        )}
        {s?.pingMs != null && <span className="server-ping">{s.pingMs < 1 ? "<1" : s.pingMs} ms</span>}
        {s?.pingMs == null && listed && <span className="server-ping faint">{s ? "no reply" : "…"}</span>}
        <Button size="sm" variant="primary" icon={<LogIn size={14} aria-hidden />} busy={busy} onClick={onJoin}>
          Join
        </Button>
        <button
          type="button"
          className="mini"
          aria-label={`Copy the command to join ${server.name}`}
          title="Copy the console command for friends"
          disabled={!server.address}
          onClick={() =>
            void copyText(`connect ${server.address}`).then((ok) => toast(ok ? "success" : "error", ok ? `Copied "connect ${server.address}" for Deadlock's console (F7).` : "Could not copy to the clipboard"))
          }
        >
          <Copy size={14} aria-hidden />
        </button>
        {children}
      </div>
      {open && now && (
        <div className="server-more">
          <Players address={askedAt} />
        </div>
      )}
    </li>
  );
}
