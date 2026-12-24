import { ChevronDown, ChevronUp, Copy, Lock, LogIn, Map as MapIcon, Plus, RefreshCw, Server, Trash2, Wifi, WifiOff } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Badge, Button, Empty, Modal, Notice, PageHead, Spinner } from "../components/ui";
import { api, copyText } from "../lib/api";
import { matchLength, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import type { InstalledMod, PlayableMaps, ServerStatus } from "../lib/types";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";

interface SavedServer {
  id: string;
  name: string;
  address: string;
}

/** What a server's map means for joining it. */
type MapState = { state: "stock" | "unknown" } | { state: "on" | "off"; mod: InstalledMod } | { state: "missing" };

/** Servers name their map with or without its folder and ending. */
const mapName = (map: string) => map.trim().replace(/^maps\//, "").replace(/\.(vpk|vmap)$/, "");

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

export function Servers() {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const toast = useApp((s) => s.toast);
  const ask = useApp((s) => s.ask);
  const choose = useApp((s) => s.choose);
  const library = useApp((s) => s.library);
  const toggleMod = useApp((s) => s.toggleMod);
  const showInstalled = useApp((s) => s.showInstalled);
  const browseFor = useApp((s) => s.browseFor);
  const running = useApp((s) => s.gameRunning);

  const [servers, setServers] = useState<SavedServer[]>([]);
  const [status, setStatus] = useState<Record<string, ServerStatus>>({});
  const [loaded, setLoaded] = useState(false);
  const [querying, setQuerying] = useState(false);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  // A server that asks for a password, and whether its map comes from a mod.
  const [joining, setJoining] = useState<{ server: SavedServer; withMods: boolean } | null>(null);
  const [password, setPassword] = useState("");
  const [maps, setMaps] = useState<PlayableMaps | null>(null);
  const [open, setOpen] = useState<string | null>(null);

  // Mods that were added, removed or changed can bring other maps.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the list of mods is what matters
  useEffect(() => {
    api
      .playableMaps()
      .then(setMaps)
      .catch((e: unknown) => logger.warn("the maps on this PC could not be listed", e));
  }, [library.mods]);

  const mapState = (status: ServerStatus | undefined): MapState => {
    const map = status?.info ? mapName(status.info.map) : "";
    // Without the game's folder nothing can be said about its maps.
    if (!map || !maps || maps.stock.length === 0) return { state: "unknown" };
    const bring = maps.mods.filter((m) => m.map === map).flatMap((m) => library.mods.filter((mod) => mod.id === m.modId));
    const isOn = (mod: InstalledMod) => activeProfile(library).entries.some((e) => e.modId === mod.id && e.enabled);
    const mod = bring.find(isOn) ?? bring[0];
    if (mod) return { state: isOn(mod) ? "on" : "off", mod };
    return { state: maps.stock.includes(map) ? "stock" : "missing" };
  };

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

  /** `withMods`: a map that comes from a mod is only there when the mods are. */
  const connect = async (server: SavedServer, pass: string | null, withMods: boolean) => {
    await run(`join:${server.id}`, () => api.connectServer(server.address, pass, withMods), `Joining ${server.name} through Steam`);
    setJoining(null);
    setPassword("");
  };

  /** Before joining: is the server's map here? */
  const join = async (server: SavedServer) => {
    const s = status[server.address];
    const map = s?.info ? mapName(s.info.map) : "";
    const state = mapState(s);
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
    if (s?.info?.password) setJoining({ server, withMods });
    else await connect(server, null, withMods);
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
            const map = mapState(s);
            return (
              <li key={server.id} className="server-entry">
                <div className={`server-row${s?.online ? " online" : ""}`}>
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
                  {s?.info && (
                    <Button
                      size="sm"
                      variant="ghost"
                      aria-expanded={open === server.id}
                      aria-label={`Players on ${server.name}: ${s.info.players} of ${s.info.maxPlayers}${s.info.bots > 0 ? ` and ${plural(s.info.bots, "bot")}` : ""}`}
                      title="Who is playing"
                      icon={open === server.id ? <ChevronUp size={14} aria-hidden /> : <ChevronDown size={14} aria-hidden />}
                      onClick={() => setOpen(open === server.id ? null : server.id)}
                    >
                      <span className="server-players">
                        {s.info.players}/{s.info.maxPlayers}
                        {s.info.bots > 0 && <span className="faint"> (+{s.info.bots} bots)</span>}
                      </span>
                    </Button>
                  )}
                  {s?.pingMs != null && <span className="server-ping">{s.pingMs < 1 ? "<1" : s.pingMs} ms</span>}
                  <Button
                    size="sm"
                    variant="primary"
                    icon={<LogIn size={14} aria-hidden />}
                    busy={busy[`join:${server.id}`]}
                    onClick={() => void join(server)}
                  >
                    Join
                  </Button>
                  <button
                    type="button"
                    className="mini"
                    aria-label={`Copy the command to join ${server.name}`}
                    title="Copy the console command for friends"
                    onClick={() =>
                      void copyText(`connect ${server.address}`).then((ok) => toast(ok ? "success" : "error", ok ? `Copied "connect ${server.address}" for Deadlock's console (F7).` : "Could not copy to the clipboard"))
                    }
                  >
                    <Copy size={14} aria-hidden />
                  </button>
                  <button type="button" className="mini danger" aria-label={`Forget ${server.name}`} title="Forget" onClick={() => void remove(server)}>
                    <Trash2 size={14} aria-hidden />
                  </button>
                </div>
                {open === server.id && s?.info && (
                  <div className="server-more">
                    <Players address={server.address} />
                  </div>
                )}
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
          title={`Join ${joining.server.name}`}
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
              void connect(joining.server, password || null, joining.withMods);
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
