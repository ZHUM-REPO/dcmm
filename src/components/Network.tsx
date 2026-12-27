// Settings > Network: the connection check, the file server downloads are
// tried from first, and a proxy of the player's own.

import { Activity, Check, CircleAlert, CircleX, Copy, Gauge, Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api, copyText, EVENTS, on } from "../lib/api";
import { listed } from "../lib/format";
import { useAsync, useDraft } from "../lib/hooks";
import { logger } from "../lib/log";
import type { Finding, ProxySettings, ServerTime } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Field, Notice, Segmented } from "./ui";

const CHECKS: { id: string; label: string }[] = [
  { id: "names", label: "Looking up names (DNS)" },
  { id: "gamebanana", label: "GameBanana" },
  { id: "pictures", label: "Pictures from GameBanana" },
  { id: "files", label: "Files from GameBanana" },
  { id: "stats", label: "Deadlock statistics" },
  { id: "servers", label: "List of community servers" },
  { id: "updates", label: "DCMM updates" },
  { id: "windows", label: "Windows network settings" },
];

const seconds = (ms: number | null) => (ms === null ? "" : ms >= 1000 ? ` in ${(ms / 1000).toFixed(1)} s` : ` in ${ms} ms`);

/** What a finding says, and what can be done about it. */
function explain(f: Finding, proxy: boolean): { tone: "ok" | "warning" | "error"; text: string; help?: string } {
  const vpn = "A firewall, antivirus or VPN can be in the way: allow DCMM there, or switch it off for a moment to see whether it is.";
  switch (f.result) {
    case "ok":
      return { tone: "ok", text: f.id === "names" ? "Names are found" : f.id === "windows" ? "Downloads can use the full speed" : `Answers${seconds(f.ms)}` };
    case "slow":
      return { tone: "warning", text: `Answers, but only${seconds(f.ms)}`, help: "Slow answers usually pass by themselves. If they stay, look for something else that uses the connection." };
    case "timeout":
      return { tone: "error", text: `${f.about} did not answer in time`, help: proxy ? "The proxy may be slow or not running." : vpn };
    case "names":
      return {
        tone: "error",
        text: `${f.about} was not found`,
        help: proxy ? "The proxy's host name was not found. Check how it is written." : "Is the PC online? If other pages open, your DNS server does not know this name: try another one, such as 1.1.1.1, in Windows' network settings or your router.",
      };
    case "tls":
      return { tone: "error", text: `The secure connection to ${f.about} failed`, help: "Something reads along on this connection (an antivirus that checks web traffic, or a company network), or the date and time of this PC are wrong." };
    case "login":
      return { tone: "error", text: "The proxy wants a user name and password, or refused the ones entered", help: "Enter them below, and use Test before saving." };
    case "blocked":
      return { tone: "error", text: `Access was refused (HTTP ${f.status})`, help: "The service, or something on the way to it, does not let you in. If you use a VPN, try without it or with another country." };
    case "limited":
      return { tone: "warning", text: "Too many requests for now (HTTP 429)", help: "Wait a few minutes. DCMM goes on by itself." };
    case "server":
      return { tone: "warning", text: `The service has a problem (HTTP ${f.status})`, help: "This is not on your side. Try again later." };
    case "http":
      return { tone: "warning", text: `An unexpected answer (HTTP ${f.status})`, help: "Try again later." };
    case "restricted":
      return {
        tone: "warning",
        text: `Receive window auto-tuning is "${f.about}"`,
        help: 'Windows lets only little of a download be on its way at once, which makes distant servers slow. To put it back to normal, open the Terminal as administrator and run: netsh interface tcp set global autotuninglevel=normal',
      };
    default:
      return { tone: "error", text: `${f.about} cannot be reached`, help: proxy ? "Is the proxy running, and are its host and port right?" : vpn };
  }
}

/** What the services are called inside a sentence. */
const SERVICES: Record<string, string> = {
  gamebanana: "GameBanana",
  pictures: "GameBanana's pictures",
  files: "GameBanana's files",
  stats: "the Deadlock statistics",
  servers: "the list of community servers",
  updates: "DCMM's updates",
};

/**
 * What is in the way, in as few sentences as it takes: services with the same
 * trouble share one, and where names cannot be looked up, that is the cause of
 * the rest. Empty when everything answers.
 */
export function troubles(found: Finding[], proxy: boolean): string[] {
  const failed = found.filter((f) => f.id in SERVICES && explain(f, proxy).tone === "error");
  if (failed.length === 0) return [];
  const lines: string[] = [];
  const names = found.find((f) => f.id === "names" && f.result !== "ok" && explain(f, proxy).tone === "error");
  if (names) {
    const why = explain(names, proxy);
    lines.push(`Names cannot be looked up (DNS): ${why.text}. ${why.help ?? ""}`.trim());
  }
  const rest = failed.filter((f) => !(names && f.result === "names"));
  for (const result of new Set(rest.map((f) => f.result))) {
    const same = rest.filter((f) => f.result === result);
    if (result === "login") {
      lines.push(`${explain(same[0], proxy).text}. ${explain(same[0], proxy).help ?? ""}`);
      continue;
    }
    const who = listed(same.map((f) => SERVICES[f.id]), same.length);
    const what =
      result === "timeout" ? `${who} did not answer in time`
      : result === "tls" ? `the secure connection to ${who} failed`
      : result === "blocked" ? `${who} refused access`
      : result === "names" ? `${who} could not be found`
      : `${who} cannot be reached`;
    lines.push(`${what.charAt(0).toUpperCase()}${what.slice(1)}. ${explain(same[0], proxy).help ?? ""}`.trim());
  }
  return lines;
}

function ConnectionCheck({ proxy }: { proxy: boolean }) {
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const [found, setFound] = useState<Finding[] | null>(null);
  const [running, setRunning] = useState(false);

  useEffect(() => {
    let gone = false;
    let stop: (() => void) | undefined;
    void on<Finding>(EVENTS.networkCheck, (finding) => setFound((now) => (now && !now.some((f) => f.id === finding.id) ? [...now, finding] : now))).then((off) => {
      if (gone) off();
      else stop = off;
    });
    return () => {
      gone = true;
      stop?.();
    };
  }, []);

  const start = async () => {
    setFound([]);
    setRunning(true);
    const all = await run("network-check", () => api.networkCheck());
    setRunning(false);
    if (all) setFound(all);
  };
  const problems = (found ?? []).filter((f) => explain(f, proxy).tone !== "ok").length;
  // With a proxy the names are looked up by the proxy; only Windows has the
  // last check.
  const rows = CHECKS.filter((c) => found?.some((f) => f.id === c.id) || (running && !(c.id === "names" && proxy) && c.id !== "windows"));
  const report = () =>
    [
      `DCMM connection check, ${new Date().toISOString()}${proxy ? ", through a proxy" : ""}`,
      ...(found ?? []).map((f) => `${f.id}: ${f.result}${f.status ? ` (HTTP ${f.status})` : ""}${f.ms !== null ? ` ${f.ms} ms` : ""} · ${f.about}${f.detail ? ` · ${f.detail}` : ""}`),
    ].join("\n");

  return (
    <>
      <h3>Connection check</h3>
      <p className="muted small">Asks every service DCMM uses whether it answers, and says what may be in the way if one does not.</p>
      <div className="row wrap">
        <Button icon={<Activity size={15} aria-hidden />} busy={running} onClick={() => void start()}>
          {found && !running ? "Check again" : "Check the connection"}
        </Button>
        {found && !running && (
          <Button
            variant="ghost"
            icon={<Copy size={15} aria-hidden />}
            onClick={async () => {
              const ok = await copyText(report());
              toast(ok ? "success" : "error", ok ? "Results copied" : "Could not copy to the clipboard");
            }}
          >
            Copy the results
          </Button>
        )}
      </div>
      {found && (
        <ul className="backup-list net-list" aria-live="polite">
          {rows.map((c) => {
            const finding = found.find((f) => f.id === c.id);
            const said = finding && explain(finding, proxy);
            return (
              <li key={c.id} className={said ? `net-${said.tone}` : "net-wait"}>
                {!said ? <Loader2 size={16} className="spin" aria-hidden /> : said.tone === "ok" ? <Check size={16} aria-hidden /> : said.tone === "warning" ? <CircleAlert size={16} aria-hidden /> : <CircleX size={16} aria-hidden />}
                <div className="grow">
                  <strong>{c.label}</strong>
                  <div className="faint small">{said ? said.text : "Checking..."}</div>
                  {said?.help && <div className="small">{said.help}</div>}
                </div>
              </li>
            );
          })}
        </ul>
      )}
      {found && !running && (
        <p className="small" role="status">
          {problems === 0 ? "Everything DCMM needs can be reached. If something failed a moment ago, try it again." : `${problems === 1 ? "One check needs" : `${problems} checks need`} attention: see the hints above.`}
        </p>
      )}
    </>
  );
}

function DownloadServer({ servers }: { servers: string[] }) {
  const chosen = useApp((s) => s.settings.fileServer);
  const saveSettings = useApp((s) => s.saveSettings);
  const busy = useApp((s) => s.busy["network-servers"]);
  const run = useApp((s) => s.run);
  const [times, setTimes] = useState<ServerTime[] | null>(null);
  const names = times ? times.map((t) => t.name) : servers;
  const all = chosen && !names.includes(chosen) ? [chosen, ...names] : names;
  const time = (name: string) => {
    const known = times?.find((t) => t.name === name);
    return !known ? "" : known.ms === null ? " · no answer" : ` · ${known.ms} ms`;
  };
  const best = times?.find((t) => t.ms !== null);
  return (
    <>
      <h3>Download server</h3>
      <Field inline label="Download from" hint="GameBanana keeps every file on several servers. If the chosen one fails or lacks a file, DCMM goes on with another one by itself.">
        <select className="input" aria-label="Download server" value={chosen} onChange={(e) => void saveSettings({ fileServer: e.target.value })}>
          <option value="">Automatic (GameBanana's choice)</option>
          {all.map((name) => (
            <option key={name} value={name}>
              {name}
              {time(name)}
            </option>
          ))}
        </select>
      </Field>
      <div className="row wrap">
        <Button
          icon={<Gauge size={15} aria-hidden />}
          busy={busy}
          onClick={async () => {
            const result = await run("network-servers", () => api.networkServers());
            if (result) setTimes(result);
          }}
        >
          Compare the servers
        </Button>
        {times && (
          <span className="small muted" role="status">
            {best ? (
              <>
                {best.name} answers first ({best.ms} ms).{" "}
                {chosen !== best.name && (
                  <button type="button" className="link" onClick={() => void saveSettings({ fileServer: best.name })}>
                    Use it
                  </button>
                )}
              </>
            ) : (
              "None of the servers answered."
            )}
          </span>
        )}
      </div>
    </>
  );
}

const KINDS: { value: ProxySettings["kind"]; label: string }[] = [
  { value: "http", label: "HTTP" },
  { value: "https", label: "HTTPS" },
  { value: "socks5", label: "SOCKS5" },
];

function ProxyForm({ hasPassword, onSaved }: { hasPassword: boolean; onSaved: () => void }) {
  const saved = useApp((s) => s.settings.proxy);
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const alterSettings = useApp((s) => s.alterSettings);
  const [draft, setDraft, send] = useDraft<ProxySettings>(saved);
  /** null: the saved password stays. */
  const [password, setPassword] = useState<string | null>(null);
  const [tested, setTested] = useState<{ ok: boolean; text: string } | null>(null);

  const set = (change: Partial<ProxySettings>) => {
    setDraft((now) => ({ ...now, ...change }));
    setTested(null);
  };
  const changed = JSON.stringify(draft) !== JSON.stringify(saved) || password !== null;
  const test = async () => {
    setTested(null);
    try {
      const ms = await api.networkTest(draft, password);
      setTested({ ok: true, text: `It works: GameBanana answered${seconds(ms)}.` });
    } catch (e) {
      const text = (e as { message?: string })?.message ?? String(e);
      logger.info(`proxy test failed: ${text}`);
      setTested({ ok: false, text });
    }
  };
  const save = (proxy: ProxySettings) =>
    send(proxy, async () => {
      const saved = await alterSettings(async () => {
        const settings = await run("network-save", () => api.networkSave(proxy, password), "Network settings saved");
        return settings && { settings };
      });
      if (!saved) return false;
      setPassword(null);
      onSaved();
      return true;
    });
  const own = draft.mode === "own";
  return (
    <>
      <h3>Proxy</h3>
      <p className="muted small">Only needed when you reach the internet through one, or a service is blocked where you are.</p>
      <div className="row">
        <Segmented
          label="Proxy"
          value={draft.mode}
          options={[
            { value: "system", label: "As set in Windows" },
            { value: "direct", label: "None" },
            { value: "own", label: "My own" },
          ]}
          onChange={(mode) => set({ mode })}
        />
      </div>
      {own && (
        <div className="net-proxy">
          <label className="field">
            <span className="field-label">Kind</span>
            <select className="input" aria-label="Proxy kind" value={draft.kind} onChange={(e) => set({ kind: e.target.value as ProxySettings["kind"] })}>
              {KINDS.map((k) => (
                <option key={k.value} value={k.value}>
                  {k.label}
                </option>
              ))}
            </select>
          </label>
          <label className="field net-host">
            <span className="field-label">Host</span>
            <input className="input" aria-label="Proxy host" placeholder="127.0.0.1" value={draft.host} onChange={(e) => set({ host: e.target.value })} />
          </label>
          <label className="field">
            <span className="field-label">Port</span>
            <input className="input" aria-label="Proxy port" type="number" min={1} max={65535} placeholder="8080" value={draft.port || ""} onChange={(e) => set({ port: Math.min(65535, Math.max(0, Math.round(Number(e.target.value) || 0))) })} />
          </label>
          <label className="field">
            <span className="field-label">User name (if it wants one)</span>
            <input className="input" aria-label="Proxy user name" autoComplete="off" value={draft.user} onChange={(e) => set({ user: e.target.value })} />
          </label>
          <label className="field">
            <span className="field-label">Password</span>
            <input
              className="input"
              aria-label="Proxy password"
              type="password"
              autoComplete="new-password"
              disabled={!draft.user}
              placeholder={hasPassword && password === null ? "saved" : ""}
              value={password ?? ""}
              onChange={(e) => {
                setPassword(e.target.value);
                setTested(null);
              }}
            />
          </label>
          <label className="field net-bypass">
            <span className="field-label">Reach these without the proxy</span>
            <input className="input" aria-label="Hosts without the proxy" placeholder="localhost, .local" value={draft.bypass} onChange={(e) => set({ bypass: e.target.value })} />
          </label>
        </div>
      )}
      {own && draft.user && <p className="faint small">The password is kept in a file of DCMM's on this PC, not encrypted. It is never shown, logged or exported.</p>}
      <div className="row wrap">
        <Button variant="primary" disabled={!changed} busy={busy["network-save"]} onClick={() => void save(draft)}>
          Save
        </Button>
        <Button busy={busy["network-test"]} disabled={own && (!draft.host || !draft.port)} onClick={() => void run("network-test", test)}>
          Test
        </Button>
        {changed && (
          <Button
            variant="ghost"
            onClick={() => {
              setDraft(saved);
              setPassword(null);
              setTested(null);
            }}
          >
            Undo
          </Button>
        )}
      </div>
      {tested && <Notice tone={tested.ok ? "success" : "danger"}>{tested.text}</Notice>}
      <p className="faint small">Used for the next request on. Pictures follow when DCMM is started again{own && draft.kind === "https" ? " (they cannot use an HTTPS proxy and are loaded as set in Windows)" : ""}.</p>
    </>
  );
}

export function NetworkPart() {
  const proxy = useApp((s) => s.settings.proxy.mode === "own");
  const state = useAsync(() => api.networkState(), [], "network");
  return (
    <>
      <ConnectionCheck proxy={proxy} />
      <DownloadServer servers={state.data?.servers ?? []} />
      <ProxyForm hasPassword={state.data?.hasPassword ?? false} onSaved={() => state.reload()} />
    </>
  );
}
