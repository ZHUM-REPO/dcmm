// The public list of community servers, to look through and join.

import { BookmarkCheck, BookmarkPlus, ExternalLink, RefreshCw, Search } from "lucide-react";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../../lib/api";
import { plural } from "../../lib/format";
import { useAsync } from "../../lib/hooks";
import { logger } from "../../lib/log";
import type { CommunityServer, ServerStatus } from "../../lib/types";
import { useApp } from "../../store/app";
import { Button, Empty, Notice, Spinner } from "../ui";
import { countryName } from "./countries";
import { type JoinTarget, type MapState, mapName, useVersions } from "./joining";
import { ServerRow } from "./ServerRow";

const HOSTING = "https://docs.deadworks.net/guides/server-hosting/";
/** So many are asked at once. */
const AT_ONCE = 40;

type Order = "players" | "ping" | "name";

interface View {
  search: string;
  country: string;
  /** Somebody is playing. */
  playing: boolean;
  /** Not full. */
  room: boolean;
  /** No password. */
  open: boolean;
  /** Its map is here. */
  map: boolean;
  order: Order;
  /** Ask each server, for its ping. */
  ping: boolean;
  /** Games people host at home are shown as well. */
  homes: boolean;
}

/** As it was left, for as long as the window is there. */
let last: View = { search: "", country: "", playing: false, room: false, open: false, map: false, order: "players", ping: true, homes: false };

const QUICK: { key: "playing" | "room" | "open" | "map"; label: string; title: string }[] = [
  { key: "playing", label: "With players", title: "Only servers somebody is playing on" },
  { key: "room", label: "Room for me", title: "Without the full ones" },
  { key: "open", label: "No password", title: "Without those that ask for a password. A server says so when it is asked for its ping." },
  { key: "map", label: "I have the map", title: "The game's own maps, and those of mods in your library" },
];

interface Props {
  mapState: (map: string | undefined) => MapState;
  join: (server: JoinTarget, map: string | undefined, password: boolean) => Promise<void>;
  /** Addresses in the user's own list. */
  kept: string[];
  onKeep: (server: CommunityServer) => void;
  /** Where the page's buttons go. */
  head: (actions: ReactNode) => ReactNode;
}

export function Community({ mapState, join, kept, onKeep, head }: Props) {
  const [view, setView] = useState(last);
  const change = (patch: Partial<View>) => {
    last = { ...view, ...patch };
    setView(last);
  };
  const list = useAsync(() => api.communityServers(), [], "community servers");
  const [status, setStatus] = useState<Record<string, ServerStatus>>({});
  const { other, askVersions } = useVersions();
  const [asking, setAsking] = useState(false);
  const [open, setOpen] = useState<string | null>(null);

  // A new list, or the switch, ends what was being asked.
  const round = useRef(0);
  const ask = useCallback(async (servers: CommunityServer[]) => {
    const mine = ++round.current;
    setAsking(true);
    try {
      for (let i = 0; i < servers.length && round.current === mine; i += AT_ONCE) {
        const some = await api.queryServers(servers.slice(i, i + AT_ONCE).map((s) => s.askedAt));
        if (round.current !== mine) return;
        setStatus((known) => ({ ...known, ...Object.fromEntries(some.map((s) => [s.address, s])) }));
        askVersions(some);
      }
    } catch (e) {
      logger.warn("community servers: they could not be asked", e);
    } finally {
      if (round.current === mine) setAsking(false);
    }
  }, [askVersions]);
  useEffect(() => {
    // Nobody has to answer who is not shown.
    if (view.ping && list.data) void ask(list.data.filter((s) => view.homes || !s.atHome));
    else {
      round.current += 1;
      setAsking(false);
      if (!view.ping) setStatus({});
    }
  }, [list.data, view.ping, view.homes, ask]);
  useEffect(
    () => () => {
      round.current += 1;
    },
    [],
  );

  const all = list.data ?? [];
  const servers = all.filter((s) => !s.atHome);
  const countries = useMemo(() => {
    const count = new Map<string, number>();
    for (const s of all) if (s.country) count.set(s.country, (count.get(s.country) ?? 0) + 1);
    return [...count].map(([code, n]) => ({ code, n, name: countryName(code) })).sort((a, b) => a.name.localeCompare(b.name));
  }, [all]);

  const wanted = view.search.trim().toLowerCase();
  const fits = (s: CommunityServer) => {
    const now = status[s.askedAt]?.info ?? s;
    const map = mapName(now.map);
    return (
      (!wanted || s.name.toLowerCase().includes(wanted) || map.toLowerCase().includes(wanted) || s.address.includes(wanted)) &&
      (!view.country || s.country === view.country) &&
      (!view.playing || now.players > 0) &&
      (!view.room || now.players < now.maxPlayers) &&
      (!view.open || !status[s.askedAt]?.info?.password) &&
      (!view.map || mapState(now.map).state !== "missing")
    );
  };
  const pingOf = (s: CommunityServer) => status[s.askedAt]?.pingMs ?? Number.POSITIVE_INFINITY;
  const inOrder = (some: CommunityServer[]) => {
    if (view.order === "ping") return some.sort((a, b) => (pingOf(a) === pingOf(b) ? 0 : pingOf(a) - pingOf(b)));
    if (view.order === "name") return some.sort((a, b) => a.name.localeCompare(b.name));
    return some;
  };
  const shown = inOrder(servers.filter(fits));
  const homes = inOrder(all.filter((s) => s.atHome && fits(s)));
  const playing = servers.reduce((n, s) => n + (status[s.askedAt]?.info ?? s).players, 0);
  const narrowed = wanted !== "" || view.country !== "" || QUICK.some((q) => view[q.key]);
  const row = (s: CommunityServer) => {
    const answer = status[s.askedAt];
    const target = { id: s.address, name: s.name, address: s.address, askedAt: s.askedAt };
    const map = (answer?.info ?? s).map;
    const isKept = kept.includes(s.address);
    return (
      <ServerRow
        key={s.address}
        server={target}
        askedAt={s.askedAt}
        status={answer}
        listed={s}
        map={mapState(map)}
        otherVersion={other.has(s.askedAt)}
        open={open === s.address}
        onOpen={() => setOpen(open === s.address ? null : s.address)}
        onJoin={() => void join(target, map, answer?.info?.password ?? false)}
      >
        <button
          type="button"
          className="mini"
          aria-label={isKept ? `${s.name} is in your list` : `Keep ${s.name} in your list`}
          title={isKept ? "In your list" : "Keep it in your list"}
          disabled={isKept}
          onClick={() => onKeep(s)}
        >
          {isKept ? <BookmarkCheck size={14} aria-hidden /> : <BookmarkPlus size={14} aria-hidden />}
        </button>
      </ServerRow>
    );
  };

  return (
    <>
      {head(
        <Button icon={<RefreshCw size={15} aria-hidden />} busy={list.loading || asking} onClick={list.reload}>
          Refresh
        </Button>,
      )}
      <Notice tone="info">
        Community servers have rules and maps of their own, and Valve's matchmaking does not use them. The list comes from Deadworks, the project most of
        them run on. To show a ping DCMM asks each server, so whoever runs it can see your IP address, as when you join.
      </Notice>
      <div className="row wrap server-filters">
        <div className="search-box">
          <Search size={15} aria-hidden />
          <input className="input" aria-label="Search servers" placeholder="Name or map" value={view.search} onChange={(e) => change({ search: e.target.value })} />
        </div>
        {countries.length > 0 && (
          <select className="input" aria-label="Country" title="Only servers that registered themselves say where they are" value={view.country} onChange={(e) => change({ country: e.target.value })}>
            <option value="">Every country</option>
            {countries.map((c) => (
              <option key={c.code} value={c.code}>
                {c.name} ({c.n})
              </option>
            ))}
          </select>
        )}
        {QUICK.map((q) => (
          <Button key={q.key} size="sm" aria-pressed={view[q.key]} title={q.title} disabled={q.key === "open" && !view.ping} onClick={() => change({ [q.key]: !view[q.key] })}>
            {q.label}
          </Button>
        ))}
        <span className="grow" />
        <Button size="sm" variant="ghost" aria-pressed={view.ping} title="Off: only the list is loaded, and no server is asked" onClick={() => change({ ping: !view.ping, ...(view.ping && view.order === "ping" ? { order: "players" as const } : {}) })}>
          Ping: {view.ping ? "on" : "off"}
        </Button>
        <select className="input" aria-label="Order" value={view.order} onChange={(e) => change({ order: e.target.value as Order })}>
          <option value="players">Most players</option>
          <option value="ping" disabled={!view.ping}>
            Lowest ping
          </option>
          <option value="name">Name</option>
        </select>
      </div>

      {list.error ? (
        <Empty title="The list could not be loaded" actions={<Button onClick={list.reload}>Try again</Button>}>
          {list.error}
        </Empty>
      ) : !list.data ? (
        <Spinner label="Loading the list…" />
      ) : (
        <>
          <p className="muted small" role="status">
            {narrowed ? `${shown.length} of ${plural(servers.length, "server")}` : plural(servers.length, "server")}, {plural(playing, "player")} on them
          </p>
          {shown.length === 0 ? (
            <Empty
              title={servers.length === 0 ? "No server is up right now" : "No server fits"}
              actions={narrowed ? <Button onClick={() => change({ search: "", country: "", playing: false, room: false, open: false, map: false })}>Show all</Button> : undefined}
            >
              {servers.length === 0 ? "Nobody runs one at the moment. Try again later." : "Take away a filter, or search for something else."}
            </Empty>
          ) : (
            <ul className="server-list" aria-label="Community servers">
              {shown.map(row)}
            </ul>
          )}
          {homes.length > 0 && (
            <section className="server-homes">
              <div className="row">
                <p className="muted small grow">
                  {plural(homes.length, "more game")} on players' own PCs, without a name. Such games can rarely be joined from outside.
                </p>
                <Button size="sm" variant="ghost" aria-expanded={view.homes} onClick={() => change({ homes: !view.homes })}>
                  {view.homes ? "Hide them" : "Show them"}
                </Button>
              </div>
              {view.homes && (
                <ul className="server-list" aria-label="Games on players' own PCs">
                  {homes.map(row)}
                </ul>
              )}
            </section>
          )}
          <p className="muted small">
            You can run one yourself:{" "}
            <button type="button" className="link" onClick={() => void useApp.getState().run("link", () => api.openExternal(HOSTING))}>
              how Deadworks describes it <ExternalLink size={12} aria-hidden />
            </button>
          </p>
        </>
      )}
    </>
  );
}
