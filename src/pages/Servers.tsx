import { Lock, LogIn, Plus, RefreshCw, Server, Trash2, Wifi, WifiOff } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Badge, Button, Empty, Modal, Notice, PageHead } from "../components/ui";
import { api } from "../lib/api";
import { logger } from "../lib/log";
import type { ServerStatus } from "../lib/types";
import { useApp } from "../store/app";

interface SavedServer {
  id: string;
  name: string;
  address: string;
}

export function Servers() {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const toast = useApp((s) => s.toast);
  const ask = useApp((s) => s.ask);

  const [servers, setServers] = useState<SavedServer[]>([]);
  const [status, setStatus] = useState<Record<string, ServerStatus>>({});
  const [loaded, setLoaded] = useState(false);
  const [querying, setQuerying] = useState(false);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [joining, setJoining] = useState<SavedServer | null>(null);
  const [password, setPassword] = useState("");

  const refresh = useCallback(async (list: SavedServer[]) => {
    if (list.length === 0) return;
    setQuerying(true);
    try {
      const results = await api.queryServers(list.map((s) => s.address));
      setStatus(Object.fromEntries(results.map((r) => [r.address, r])));
    } catch (e) {
      logger.warn("server query failed", e);
    } finally {
      setQuerying(false);
    }
  }, []);

  useEffect(() => {
    api
      .storeGet<SavedServer[]>("servers")
      .then((stored) => {
        const list = Array.isArray(stored) ? stored.filter((s) => s && typeof s.address === "string") : [];
        setServers(list);
        void refresh(list);
      })
      .catch((e: unknown) => logger.warn("could not load saved servers", e))
      .finally(() => setLoaded(true));
  }, [refresh]);

  const persist = (next: SavedServer[]) => {
    setServers(next);
    void run("servers", () => api.storeSet("servers", next));
  };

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
    persist([...servers.filter((s) => s.address !== trimmed), entry]);
    setStatus((s) => ({ ...s, [trimmed]: result }));
    setAdding(false);
    setName("");
    setAddress("");
  };

  const connect = async (server: SavedServer, pass: string | null) => {
    await run(`join:${server.id}`, () => api.connectServer(server.address, pass), `Joining ${server.name} through Steam`);
    setJoining(null);
    setPassword("");
  };

  const remove = async (server: SavedServer) => {
    const ok = await ask({ title: `Forget "${server.name}"?`, message: "The server is removed from this list only.", confirmLabel: "Forget", danger: true });
    if (ok) persist(servers.filter((s) => s.id !== server.id));
  };

  return (
    <div className="page-inner">
      <PageHead
        title="Server Browser"
        sub="Keep a list of community and custom servers, see who is online and join through Steam."
        actions={
          <>
            <Button icon={<RefreshCw size={15} aria-hidden />} busy={querying} disabled={servers.length === 0} onClick={() => void refresh(servers)}>
              Refresh
            </Button>
            <Button variant="primary" icon={<Plus size={15} aria-hidden />} onClick={() => setAdding(true)}>
              Add server
            </Button>
          </>
        }
      />

      <Notice tone="info">
        Valve's matchmaking does not use this list. It is for dedicated servers that publish an address (for example
        community servers running server mods). Some of them require their own client files; follow the host's instructions.
      </Notice>

      {loaded && servers.length === 0 ? (
        <Empty
          icon={<Server size={34} aria-hidden />}
          title="No servers saved"
          actions={
            <Button variant="primary" onClick={() => setAdding(true)}>
              Add a server
            </Button>
          }
        >
          Add a server by its address, such as <span className="mono">203.0.113.10:27015</span> or{" "}
          <span className="mono">play.example.com</span>.
        </Empty>
      ) : (
        <ul className="server-list">
          {servers.map((server) => {
            const s = status[server.address];
            return (
              <li key={server.id} className={`server-row${s?.online ? " online" : ""}`}>
                <span className="server-state" title={s?.online ? "Online" : (s?.error ?? "Not queried yet")}>
                  {s?.online ? <Wifi size={18} aria-hidden /> : <WifiOff size={18} aria-hidden />}
                </span>
                <div className="grow">
                  <div className="row">
                    <strong className="truncate">{server.name}</strong>
                    {s?.info?.password && (
                      <Badge tone="warning">
                        <Lock size={11} aria-hidden /> Password
                      </Badge>
                    )}
                  </div>
                  <div className="faint small truncate">
                    <span className="mono">{server.address}</span>
                    {/* The name the server reports, when you saved it under your own. */}
                    {s?.info?.name && s.info.name !== server.name && ` · ${s.info.name}`}
                    {s?.info && ` · ${s.info.map || "unknown map"}`}
                    {!s?.online && s?.error && ` · ${s.error}`}
                  </div>
                </div>
                {s?.info && (
                  <span className="server-players" title="Players">
                    {s.info.players}/{s.info.maxPlayers}
                    {s.info.bots > 0 && <span className="faint"> (+{s.info.bots} bots)</span>}
                  </span>
                )}
                {s?.pingMs != null && <span className="server-ping">{s.pingMs < 1 ? "<1" : s.pingMs} ms</span>}
                <Button
                  size="sm"
                  variant="primary"
                  icon={<LogIn size={14} aria-hidden />}
                  busy={busy[`join:${server.id}`]}
                  onClick={() => (s?.info?.password ? setJoining(server) : void connect(server, null))}
                >
                  Join
                </Button>
                <button type="button" className="mini danger" aria-label={`Forget ${server.name}`} title="Forget" onClick={() => void remove(server)}>
                  <Trash2 size={14} aria-hidden />
                </button>
              </li>
            );
          })}
        </ul>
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

      {joining && (
        <Modal
          size="sm"
          sticky
          title={`Join ${joining.name}`}
          onClose={() => setJoining(null)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setJoining(null)}>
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
              void connect(joining, password || null);
            }}
          >
            <label className="field">
              <span className="field-label">Server password</span>
              <input className="input" type="password" autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />
            </label>
          </form>
        </Modal>
      )}
    </div>
  );
}
