import { Pencil, Plus, RefreshCw, Server, Trash2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { AddServer, type Typed } from "../components/servers/AddServer";
import { Community } from "../components/servers/Community";
import { type JoinTarget, useJoin, useMaps, useVersions } from "../components/servers/joining";
import { ServerRow } from "../components/servers/ServerRow";
import { Button, Empty, Notice, PageHead } from "../components/ui";
import { api } from "../lib/api";
import { logger } from "../lib/log";
import { isCard, isRelay } from "../lib/serverAddress";
import { useStoredList } from "../lib/stored";
import type { CommunityServer, ServerCard, ServerStatus } from "../lib/types";
import { useApp } from "../store/app";

interface SavedServer extends JoinTarget {
  /** The name is the player's own: what its card says does not replace it. */
  ownName?: boolean;
}

const TABS = [
  { id: "community", label: "Community servers" },
  { id: "own", label: "Your list" },
] as const;

/** Which one was open last, for as long as the window is. */
let lastTab: (typeof TABS)[number]["id"] = "community";

const askedAt = (s: SavedServer) => s.askedAt ?? s.address;

/** Whether an entry is for the server at an address. One with a card is not:
 *  it is there now, and somewhere else tomorrow. */
const isAt = (s: SavedServer, address: string) => s.address === address && !isCard(s.askedAt);

/** The same server with what its card says now. */
const withCard = (server: SavedServer, card: ServerCard): SavedServer => ({
  ...server,
  name: server.ownName ? server.name : card.name,
  // Where a closed server was last is of no use to anybody.
  address: card.address ?? "",
  seenAt: card.started ?? Math.floor(Date.now() / 1000),
  password: card.password,
});

export function Servers() {
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const ask = useApp((s) => s.ask);

  const [tab, setTab] = useState(lastTab);
  const { list, error, reload, save } = useStoredList<SavedServer>("servers", (server) => (typeof server.address === "string" ? server : null));
  const servers = list ?? [];
  // As it is when a card comes, which can take seconds: it may have changed since it was asked for.
  const latest = useRef({ servers, save });
  latest.current = { servers, save };
  const [status, setStatus] = useState<Record<string, ServerStatus>>({});
  const [querying, setQuerying] = useState(false);
  const [editing, setEditing] = useState<SavedServer | "new" | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const mapState = useMaps();
  const { other, askVersions } = useVersions();

  /** Keeps what cards say, for a time when they cannot be read. */
  const remember = useCallback(async (cards: Map<string, ServerCard>) => {
    const { servers: list, save } = latest.current;
    const next = list.map((s) => {
      const card = s.askedAt === undefined ? undefined : cards.get(s.askedAt);
      const now = card && withCard(s, card);
      return now && (now.name !== s.name || now.address !== s.address || (card.started !== null && now.seenAt !== s.seenAt) || now.password !== (s.password ?? false)) ? now : s;
    });
    if (next.some((s, i) => s !== list[i])) await save(next);
  }, []);
  const { join, dialog } = useJoin(mapState, (server, card) => {
    const at = server.askedAt ?? "";
    setStatus((s) => ({ ...s, [at]: { address: at, online: false, pingMs: null, info: null, card, error: null } }));
    void remember(new Map([[at, card]]));
  });

  /** `fresh`: cards are read again even if that was a moment ago. */
  const refresh = useCallback(async (list: SavedServer[], fresh = false) => {
    // One behind relays answers no question.
    const ask = list.map(askedAt).filter((a) => !isRelay(a));
    if (ask.length === 0) return;
    setQuerying(true);
    try {
      const results = await api.queryServers(ask, fresh);
      setStatus(Object.fromEntries(results.map((r) => [r.address, r])));
      askVersions(results);
      await remember(new Map(results.flatMap((r) => (r.card ? [[r.address, r.card] as const] : []))));
    } catch (e) {
      logger.warn("server query failed", e);
    } finally {
      setQuerying(false);
    }
  }, [askVersions, remember]);

  // Once, when the list is there and looked at; afterwards on request.
  const asked = useRef(false);
  useEffect(() => {
    if (!list || asked.current || tab !== "own") return;
    asked.current = true;
    void refresh(list);
  }, [list, refresh, tab]);

  /** The same for one with a card, which has to be there. */
  const putCard = async (at: string, typed: Typed, old?: SavedServer): Promise<boolean> => {
    const card = await run("server-add", () => api.serverCard(at));
    if (!card) return false;
    const name = typed.name.trim();
    const own = name !== "" && name !== card.name;
    const entry = withCard({ id: old?.id ?? `srv-${Date.now().toString(36)}`, name, address: "", askedAt: at, ...(own ? { ownName: true } : {}) }, card);
    setStatus((s) => ({ ...s, [at]: { address: at, online: false, pingMs: null, info: null, card, error: null } }));
    const others = servers.filter((s) => s.id === entry.id || s.askedAt !== at);
    logger.info(`servers: ${old ? "changed" : "added"} "${entry.name}", which has a card`);
    if (old) letGo(old, at);
    return await save(old ? others.map((s) => (s.id === old.id ? entry : s)) : [...others, entry]);
  };

  /** What the card of a server brought is not used any more when that leaves the list. */
  const letGo = (server: SavedServer, now?: string) => {
    if (!server.askedAt || !isCard(server.askedAt) || server.askedAt === now) return;
    api.forgetServer(server.askedAt).catch((e: unknown) => logger.warn(`servers: what the card of "${server.name}" brought could not be forgotten`, e));
  };

  /** Adds a server, or changes `old`. Whether that worked. */
  const put = async (typed: Typed, old?: SavedServer): Promise<boolean> => {
    // The backend says what is wrong with an address.
    const address = await run("server-add", () => api.serverAddress(typed.address));
    if (!address) return false;
    if (isCard(address)) return await putCard(address, typed, old);
    let itsName = "";
    if (!isRelay(address)) {
      const [result] = (await run("server-add", () => api.queryServers([address]))) ?? [];
      if (!result) return false;
      setStatus((s) => ({ ...s, [address]: result }));
      itsName = result.info?.name ?? "";
    }
    const entry: SavedServer = {
      id: old?.id ?? `srv-${Date.now().toString(36)}`,
      name: typed.name.trim() || itsName || address,
      address,
      ...(old?.askedAt && old.address === address ? { askedAt: old.askedAt } : {}),
      ...(typed.password ? { password: true } : {}),
    };
    const others = servers.filter((s) => s.id === entry.id || !isAt(s, address));
    logger.info(`servers: ${old ? "changed" : "added"} ${address}${entry.password ? ", with a password" : ""}`);
    if (old) letGo(old);
    return await save(old ? others.map((s) => (s.id === old.id ? entry : s)) : [...others, entry]);
  };

  /** From the public list into one's own. */
  const keep = async (s: CommunityServer) => {
    const entry: SavedServer = { id: `srv-${Date.now().toString(36)}`, name: s.name, address: s.address, ...(s.askedAt === s.address ? {} : { askedAt: s.askedAt }) };
    if (await save([...servers.filter((o) => !isAt(o, s.address)), entry])) {
      asked.current = false;
      toast("success", `"${s.name}" is in your list now`);
    }
  };

  const remove = async (server: SavedServer) => {
    const ok = await ask({ title: `Forget "${server.name}"?`, message: "The server is removed from this list only.", confirmLabel: "Forget", danger: true });
    if (ok && (await save(servers.filter((s) => s.id !== server.id)))) letGo(server);
  };

  const tabs = (
    <div className="tabs" role="tablist" aria-label="Which servers">
      {TABS.map((t) => (
        <button
          key={t.id}
          type="button"
          role="tab"
          aria-selected={tab === t.id}
          className={`tab${tab === t.id ? " active" : ""}`}
          onClick={() => {
            lastTab = t.id;
            setTab(t.id);
          }}
        >
          {t.label}
          {t.id === "own" && servers.length > 0 && ` (${servers.length})`}
        </button>
      ))}
    </div>
  );

  return (
    <div className="page-inner">
      {tab === "community" ? (
        <Community
          mapState={mapState}
          join={join}
          kept={servers.map((s) => s.address)}
          onKeep={(s) => void keep(s)}
          head={(actions) => (
            <>
              <PageHead title="Server Browser" sub="Look through the community's servers, see who is on them and join through Steam." actions={actions} />
              {tabs}
            </>
          )}
        />
      ) : (
        <>
          <PageHead
            title="Server Browser"
            sub="Your own list of servers: see who is online and join through Steam."
            actions={
              <>
                <Button icon={<RefreshCw size={15} aria-hidden />} busy={querying} disabled={servers.length === 0} onClick={() => void refresh(servers, true)}>
                  Refresh
                </Button>
                <Button variant="primary" icon={<Plus size={15} aria-hidden />} disabled={!list} onClick={() => setEditing("new")}>
                  Add server
                </Button>
              </>
            }
          />
          {tabs}
          <Notice tone="info">
            Valve's matchmaking does not use this list. It is for servers that people run themselves, such as a friend's: add one by
            its address, by its Steam address when players reach it through Steam's relays, or by its card, a small file on the web
            that says where the server is now.
          </Notice>

          {error ? (
            <Empty title="Your list of servers could not be read" actions={<Button onClick={reload}>Try again</Button>}>
              {error}
            </Empty>
          ) : list?.length === 0 ? (
            <Empty
              icon={<Server size={34} aria-hidden />}
              title="No servers saved"
              actions={
                <Button variant="primary" onClick={() => setEditing("new")}>
                  Add a server
                </Button>
              }
            >
              Keep one from the community's list, or add a server by its address, such as <span className="mono">203.0.113.10:27015</span>,{" "}
              <span className="mono">play.example.com</span> or <span className="mono">[A:1:3481551874:53236]</span>, or the https address of its card.
            </Empty>
          ) : (
            <ul className="server-list" aria-label="Your servers">
              {servers.map((server) => {
                const s = status[askedAt(server)];
                return (
                  <ServerRow
                    key={server.id}
                    server={server}
                    askedAt={askedAt(server)}
                    status={s}
                    map={mapState(s?.info?.map ?? s?.card?.map ?? undefined)}
                    otherVersion={other.has(askedAt(server))}
                    open={open === server.id}
                    onOpen={() => setOpen(open === server.id ? null : server.id)}
                    onJoin={() => void join(server, s?.info?.map, s?.info?.password ?? server.password ?? false)}
                  >
                    <button type="button" className="mini" aria-label={`Change ${server.name}`} title="Change its address or name" onClick={() => setEditing(server)}>
                      <Pencil size={14} aria-hidden />
                    </button>
                    <button type="button" className="mini danger" aria-label={`Forget ${server.name}`} title="Forget" onClick={() => void remove(server)}>
                      <Trash2 size={14} aria-hidden />
                    </button>
                  </ServerRow>
                );
              })}
            </ul>
          )}
        </>
      )}

      {editing && (
        <AddServer
          before={editing === "new" ? undefined : { address: isCard(editing.askedAt) ? askedAt(editing) : editing.address, name: editing.name, password: editing.password ?? false }}
          onSave={(typed) => put(typed, editing === "new" ? undefined : editing)}
          onClose={() => setEditing(null)}
        />
      )}

      {dialog}
    </div>
  );
}
