import { Plus, RefreshCw, Server, Trash2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { Community } from "../components/servers/Community";
import { useJoin, useMaps, useVersions } from "../components/servers/joining";
import { ServerRow } from "../components/servers/ServerRow";
import { Button, Empty, Modal, Notice, PageHead } from "../components/ui";
import { api } from "../lib/api";
import { logger } from "../lib/log";
import { useStoredList } from "../lib/stored";
import type { CommunityServer, ServerStatus } from "../lib/types";
import { useApp } from "../store/app";

interface SavedServer {
  id: string;
  name: string;
  address: string;
  /** Where it is asked, if not where it is joined. */
  askedAt?: string;
}

const TABS = [
  { id: "community", label: "Community servers" },
  { id: "own", label: "Your list" },
] as const;

/** Which one was open last, for as long as the window is. */
let lastTab: (typeof TABS)[number]["id"] = "community";

const askedAt = (s: SavedServer) => s.askedAt ?? s.address;

export function Servers() {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const toast = useApp((s) => s.toast);
  const ask = useApp((s) => s.ask);

  const [tab, setTab] = useState(lastTab);
  const { list, error, reload, save } = useStoredList<SavedServer>("servers", (server) => (typeof server.address === "string" ? server : null));
  const servers = list ?? [];
  const [status, setStatus] = useState<Record<string, ServerStatus>>({});
  const [querying, setQuerying] = useState(false);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const mapState = useMaps();
  const { join, dialog } = useJoin(mapState);
  const { other, askVersions } = useVersions();

  const refresh = useCallback(async (list: SavedServer[]) => {
    if (list.length === 0) return;
    setQuerying(true);
    try {
      const results = await api.queryServers(list.map(askedAt));
      setStatus(Object.fromEntries(results.map((r) => [r.address, r])));
      askVersions(results);
    } catch (e) {
      logger.warn("server query failed", e);
    } finally {
      setQuerying(false);
    }
  }, [askVersions]);

  // Once, when the list is there and looked at; afterwards on request.
  const asked = useRef(false);
  useEffect(() => {
    if (!list || asked.current || tab !== "own") return;
    asked.current = true;
    void refresh(list);
  }, [list, refresh, tab]);

  const add = async () => {
    const trimmed = address.trim();
    if (!trimmed) return;
    // Ask the backend to validate by querying it once.
    const [result] = (await run("server-add", () => api.queryServers([trimmed]))) ?? [];
    if (!result) return;
    if (!result.online && result.error?.startsWith("invalid server address")) {
      toast("error", result.error);
      return;
    }
    const entry = { id: `srv-${Date.now().toString(36)}`, name: name.trim() || result.info?.name || trimmed, address: trimmed };
    setStatus((s) => ({ ...s, [trimmed]: result }));
    if (!(await save([...servers.filter((s) => s.address !== trimmed), entry]))) return;
    setAdding(false);
    setName("");
    setAddress("");
  };

  /** From the public list into one's own. */
  const keep = async (s: CommunityServer) => {
    const entry: SavedServer = { id: `srv-${Date.now().toString(36)}`, name: s.name, address: s.address, ...(s.askedAt === s.address ? {} : { askedAt: s.askedAt }) };
    if (await save([...servers.filter((o) => o.address !== s.address), entry])) {
      asked.current = false;
      toast("success", `"${s.name}" is in your list now`);
    }
  };

  const remove = async (server: SavedServer) => {
    const ok = await ask({ title: `Forget "${server.name}"?`, message: "The server is removed from this list only.", confirmLabel: "Forget", danger: true });
    if (ok) await save(servers.filter((s) => s.id !== server.id));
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
                <Button icon={<RefreshCw size={15} aria-hidden />} busy={querying} disabled={servers.length === 0} onClick={() => void refresh(servers)}>
                  Refresh
                </Button>
                <Button variant="primary" icon={<Plus size={15} aria-hidden />} disabled={!list} onClick={() => setAdding(true)}>
                  Add server
                </Button>
              </>
            }
          />
          {tabs}
          <Notice tone="info">
            Valve's matchmaking does not use this list. It is for dedicated servers that publish an address (for example
            community servers running server mods). Some of them require their own client files; follow the host's instructions.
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
                <Button variant="primary" onClick={() => setAdding(true)}>
                  Add a server
                </Button>
              }
            >
              Keep one from the community's list, or add a server by its address, such as <span className="mono">203.0.113.10:27015</span> or{" "}
              <span className="mono">play.example.com</span>.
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
                    map={mapState(s?.info?.map)}
                    otherVersion={other.has(askedAt(server))}
                    open={open === server.id}
                    onOpen={() => setOpen(open === server.id ? null : server.id)}
                    onJoin={() => void join(server, s?.info?.map, s?.info?.password ?? false)}
                  >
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

      {adding && (
        <Modal
          size="sm"
          sticky
          title="Add a server"
          onClose={() => setAdding(false)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setAdding(false)}>
                Cancel
              </Button>
              {/* A submit button for the form below, so Enter in either field adds the server. */}
              <Button variant="primary" type="submit" form="server-add-form" busy={busy["server-add"]} disabled={!address.trim()}>
                Add
              </Button>
            </>
          }
        >
          <form
            id="server-add-form"
            className="col"
            onSubmit={(e) => {
              e.preventDefault();
              if (address.trim()) void add();
            }}
          >
            <label className="field">
              <span className="field-label">Address</span>
              <input className="input mono" autoFocus placeholder="host or ip[:port]" value={address} onChange={(e) => setAddress(e.target.value)} />
              <span className="field-hint">Port 27015 is used when none is given.</span>
            </label>
            <label className="field">
              <span className="field-label">Name (optional)</span>
              <input className="input" maxLength={60} placeholder="Shown in the list" value={name} onChange={(e) => setName(e.target.value)} />
            </label>
          </form>
        </Modal>
      )}

      {dialog}
    </div>
  );
}
