// Performance configs: tunings of gameinfo.gi that players share. One of them
// at a time is in the game; DCMM puts it in, keeps it in, and takes it out.

import { Check, ClipboardCopy, Copy, FilePlus2, FileUp, Gauge, Import, Power, RefreshCw, SlidersHorizontal, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { PerfHistory } from "../components/PerfHistory";
import { PerfSettings } from "../components/PerfSettings";
import { Badge, Button, Empty, Modal, Notice, PageHead, Spinner } from "../components/ui";
import { api, copyText, pickConfigFile } from "../lib/api";
import { formatDate, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import { draftOf, engineName, isChanged, isSettingValue, lower, offNames, type PerfDraft } from "../lib/perfDraft";
import { groupOf } from "../lib/perfGroups";
import type { PerfChange, PerfConfig, PerfReview, PerfView } from "../lib/types";
import { useApp } from "../store/app";

export function PerformancePage() {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const ask = useApp((s) => s.ask);
  const toast = useApp((s) => s.toast);
  const running = useApp((s) => s.gameRunning);
  const [view, setView] = useState<PerfView | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);
  const [open, setOpen] = useState<string | null>(null);

  const load = useCallback(() => {
    setProblem(null);
    api
      .perfState()
      .then(setView)
      .catch((e: unknown) => {
        logger.warn("the performance configs could not be loaded", e);
        setProblem(e instanceof Error ? e.message : String(e));
      });
  }, []);
  // The game's file is written when Deadlock closes: look again then.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `running` is what changes the answer
  useEffect(load, [load, running]);

  const change = async (key: string, action: () => Promise<PerfView>, done?: (next: PerfView) => string | undefined) => {
    const next = await run(key, action);
    if (!next) {
      load();
      return false;
    }
    setView(next);
    const said = done?.(next);
    if (said) toast("success", said);
    return true;
  };
  const use = (config: PerfConfig | null) =>
    change(`perf:${config?.id ?? "none"}`, () => api.perfUse(config?.id ?? null), (next) => {
      if (running) return config ? `"${config.name}" goes into the game when Deadlock is closed.` : "It is taken out when Deadlock is closed.";
      return config ? `"${config.name}" is in the game: ${plural(next.written, "setting")} changed.` : "Deadlock has its own settings back.";
    });
  const remove = async (config: PerfConfig) => {
    const sure = await ask({
      title: `Delete "${config.name}"?`,
      message: view?.active === config.id ? "It is taken out of the game, and DCMM forgets it." : "DCMM forgets it. The game is not changed.",
      confirmLabel: "Delete",
      danger: true,
    });
    if (sure) await change(`perf:${config.id}`, () => api.perfRemove(config.id));
  };
  const share = async (config: PerfConfig) => {
    const text = await run(`perf:${config.id}`, () => api.perfText(config.id));
    if (text === undefined) return;
    const ok = await copyText(text);
    toast(ok ? "success" : "error", ok ? "Copied as text. Whoever pastes it into DCMM gets the same config." : "Could not copy to the clipboard");
  };

  /** A new config of the player's own: opened at once, to be filled. */
  const start = async (config: Partial<PerfConfig>) => {
    const kept = await run("perf:add", () => api.perfAdd(config));
    if (!kept) return;
    load();
    setImporting(false);
    setOpen(kept.id);
  };

  const active = view?.configs.find((c) => c.id === view.active) ?? null;
  const opened = view?.configs.find((c) => c.id === open) ?? null;

  return (
    <div className="page-inner">
      <PageHead
        title="Performance"
        sub="Configs from other players that trade looks for frame rate. DCMM writes one into the game's gameinfo.gi next to your mods and takes it out again without a trace."
        actions={
          <Button variant="primary" icon={<Import size={15} aria-hidden />} onClick={() => setImporting(true)}>
            Import config
          </Button>
        }
      />
      {problem && (
        <Empty title="The performance configs could not be loaded" actions={<Button onClick={load}>Try again</Button>}>
          {problem}
        </Empty>
      )}
      {!view && !problem && <Spinner label="Looking at gameinfo.gi…" />}
      {view && (
        <>
          <Status view={view} active={active} running={running} busy={!!busy["perf:none"] || !!busy["perf:again"]} onOff={() => void use(null)} onAgain={() => void change("perf:again", api.perfAgain, () => "Written into gameinfo.gi again.")} />
          {view.configs.length === 0 ? (
            <Empty
              tall
              icon={<Gauge size={34} aria-hidden />}
              title="No configs yet"
              actions={
                <Button variant="primary" onClick={() => setImporting(true)}>
                  Import config
                </Button>
              }
            >
              Paste what somebody shared: a gameinfo.gi, its ConVars block, or lines like <span className="mono">fps_max 240</span>. You see every change before anything is written.
            </Empty>
          ) : (
            <ul className="perf-list" aria-label="Performance configs">
              {view.configs.map((c) => (
                <li key={c.id} className={c.id === view.active ? "active" : ""}>
                  <Gauge size={18} aria-hidden className="faint" />
                  <div className="grow">
                    <div className="row">
                      <strong className="truncate">{c.name}</strong>
                      {c.id === view.active && <Badge tone={view.inGame === "yes" ? "success" : "warning"}>{view.inGame === "yes" ? "In the game" : "Not in the game yet"}</Badge>}
                    </div>
                    <div className="faint small">
                      {c.author && `by ${c.author} · `}
                      {plural(c.settings.filter((s) => !isOff(c, s.name)).length, "setting")}
                      {c.off.length > 0 && ` (${c.off.length} left out)`}
                      {c.engine.length > 0 && c.engineOn && ` · ${plural(c.engine.length, "engine setting")}`} · added {formatDate(c.addedAt)}
                    </div>
                  </div>
                  <Button size="sm" variant="ghost" icon={<SlidersHorizontal size={14} aria-hidden />} onClick={() => setOpen(c.id)}>
                    Details
                  </Button>
                  {c.id === view.active ? (
                    <Button size="sm" busy={busy["perf:none"]} onClick={() => void use(null)}>
                      Turn off
                    </Button>
                  ) : (
                    <Button size="sm" variant="primary" busy={busy[`perf:${c.id}`]} onClick={() => void use(c)}>
                      Use
                    </Button>
                  )}
                  <button type="button" className="mini" aria-label={`Copy ${c.name} as text`} title="Copy as text to share" onClick={() => void share(c)}>
                    <ClipboardCopy size={14} aria-hidden />
                  </button>
                  <button type="button" className="mini danger" aria-label={`Delete ${c.name}`} title="Delete" onClick={() => void remove(c)}>
                    <Trash2 size={14} aria-hidden />
                  </button>
                </li>
              ))}
            </ul>
          )}
          <PerfHistory
            mark={view}
            busy={!!busy["perf:history"]}
            onUndo={() => void change("perf:history", api.perfUndo, () => "Undone.")}
            onBack={(step) => void change("perf:history", () => api.perfBack(step.id), () => (step.kept ? `"${step.name}" is as it was then.` : `"${step.name}" is back.`))}
          />
          <p className="faint small">
            Deadlock reads these settings when it starts. If it does not let you join a match, turn the config's engine sections off, or the whole config: some changes to them are refused by Valve's matchmaking. If the game crashes, turn it
            off as well.
          </p>
        </>
      )}
      {importing && (
        <ImportConfig
          onClose={() => setImporting(false)}
          onOwn={() => void start({ name: "My config" })}
          onKept={async (config, useIt) => {
            setImporting(false);
            if (useIt) await use(config);
            else load();
          }}
        />
      )}
      {opened && (
        <ConfigDetails
          key={opened.id}
          config={opened}
          onClose={() => setOpen(null)}
          onCopy={(copy) => void start(copy)}
          onSave={async (next) => {
            if (await change(`perf:${opened.id}`, () => api.perfChange(opened.id, next), () => (opened.id === view?.active && !running ? "Saved, and written into the game." : "Saved."))) setOpen(null);
          }}
        />
      )}
    </div>
  );
}

const isOff = (config: { off: string[] }, name: string) => config.off.some((o) => o.toLowerCase() === name.toLowerCase());

interface StatusProps {
  view: PerfView;
  active: PerfConfig | null;
  running: boolean;
  busy: boolean;
  onOff: () => void;
  onAgain: () => void;
}

function Status({ view, active, running, busy, onOff, onAgain }: StatusProps) {
  if (view.problem) return <Notice tone="warning">The game's gameinfo.gi could not be looked at: {view.problem}</Notice>;
  if (view.inGame === "no") {
    const what = active ? `"${active.name}" is not in the game's gameinfo.gi` : "gameinfo.gi still has a config that is no longer chosen";
    return (
      <Notice
        tone="warning"
        actions={
          <Button size="sm" variant="primary" icon={<RefreshCw size={14} aria-hidden />} busy={busy} disabled={running} onClick={onAgain}>
            {active ? "Write it again" : "Take it out"}
          </Button>
        }
      >
        {what}. {running ? "It is written when Deadlock is closed, and before every launch from DCMM." : active ? "A game update puts Valve's own file back." : ""}
      </Notice>
    );
  }
  if (!active) return <Notice tone="info">No performance config is in use: Deadlock has its own settings.</Notice>;
  return (
    <Notice
      tone="success"
      actions={
        <Button size="sm" icon={<Power size={14} aria-hidden />} busy={busy} onClick={onOff}>
          Turn off
        </Button>
      }
    >
      <strong>{active.name}</strong> is in the game: {plural(view.written, "setting")} changed.
      {view.skipped.length > 0 && ` ${plural(view.skipped.length, "setting has", "settings have")} no place in this version of the game: ${view.skipped.slice(0, 6).join(", ")}${view.skipped.length > 6 ? " and more" : ""}.`}
    </Notice>
  );
}

// -- the settings of a config -----------------------------------------------------

/** Every value of the draft can be written into the game's file. */
const writable = (draft: PerfDraft) => [...draft.settings, ...draft.engine].every((s) => isSettingValue(s.value));

interface ConfigDetailsProps {
  config: PerfConfig;
  onClose: () => void;
  onSave: (change: PerfChange) => Promise<void>;
  /** Keeps what is shown as a config of its own. */
  onCopy: (config: Partial<PerfConfig>) => void;
}

function ConfigDetails({ config, onClose, onSave, onCopy }: ConfigDetailsProps) {
  const rows = useAsync(() => api.perfRows(config.id), [config.id], "settings of a performance config");
  const [name, setName] = useState(config.name);
  const [author, setAuthor] = useState(config.author ?? "");
  const [draft, setDraft] = useState(() => draftOf(config));
  // What a changed value came with: known from before, or its value until now.
  const [came] = useState(() => ({ ...Object.fromEntries([...config.settings.map((s) => [s.name, s.value]), ...config.engine.map((s) => [engineName(s), s.value])]), ...config.came }));
  const [saving, setSaving] = useState(false);
  const changed = name.trim() !== config.name || author.trim() !== (config.author ?? "") || isChanged(draft, config);
  const edits = { settings: draft.settings, engine: draft.engine, engineOn: draft.engineOn, off: offNames(draft) };
  return (
    <Modal
      size="lg"
      sticky={changed}
      title={config.name}
      onClose={onClose}
      footer={
        <>
          <Button
            variant="ghost"
            icon={<Copy size={15} aria-hidden />}
            disabled={!writable(draft)}
            title="Keeps what you see here as a config of its own and leaves this one as it is"
            onClick={() => onCopy({ ...edits, name: `${name.trim() === config.name || !name.trim() ? `${config.name} (copy)` : name.trim()}`, author: author.trim() || null, page: config.page })}
          >
            Save as a copy
          </Button>
          <span className="grow" />
          <Button variant="ghost" onClick={onClose}>
            {changed ? "Discard" : "Close"}
          </Button>
          <Button
            variant="primary"
            busy={saving}
            disabled={!changed || !name.trim() || !writable(draft)}
            onClick={() => {
              setSaving(true);
              void onSave({ name, author, ...edits }).finally(() => setSaving(false));
            }}
          >
            Save
          </Button>
        </>
      }
    >
      <div className="form-grid">
        <label className="field">
          <span className="field-label">Name</span>
          <input className="input" value={name} maxLength={80} onChange={(e) => setName(e.target.value)} />
        </label>
        <label className="field">
          <span className="field-label">Author</span>
          <input className="input" value={author} maxLength={80} placeholder="Who made it" onChange={(e) => setAuthor(e.target.value)} />
        </label>
      </div>
      {rows.data ? <PerfSettings draft={draft} onDraft={setDraft} rows={rows.data} came={came} /> : rows.error ? <Notice tone="warning">{rows.error}</Notice> : <Spinner />}
    </Modal>
  );
}

// -- importing ----------------------------------------------------------------------

interface ImportConfigProps {
  onClose: () => void;
  onKept: (config: PerfConfig, use: boolean) => Promise<void>;
  /** Starts an empty config instead. */
  onOwn: () => void;
}

function ImportConfig({ onClose, onKept, onOwn }: ImportConfigProps) {
  const run = useApp((s) => s.run);
  const [text, setText] = useState("");
  const [review, setReview] = useState<PerfReview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [reading, setReading] = useState(false);
  const [name, setName] = useState("");
  const [author, setAuthor] = useState("");
  const [draft, setDraft] = useState<PerfDraft>(() => draftOf({ settings: [], engine: [], engineOn: false, off: [] }));
  const [keeping, setKeeping] = useState(false);

  const read = async (from: () => Promise<PerfReview>, called: string) => {
    setReading(true);
    setError(null);
    try {
      const answer = await from();
      setReview(answer);
      setName(called);
      // What changes the view of a match is off until it is wanted.
      setDraft(draftOf({ settings: answer.found.settings, engine: answer.found.engine, engineOn: false, off: answer.found.settings.filter((s) => groupOf(s.name).care).map((s) => s.name) }));
    } catch (e) {
      logger.info("a performance config could not be read", e);
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setReading(false);
    }
  };
  const file = async () => {
    const path = await pickConfigFile();
    if (path) await read(() => api.perfReadFile(path), nameOfFile(path));
  };
  const keep = async (use: boolean) => {
    if (!review) return;
    setKeeping(true);
    // A value that was changed right here is remembered with the shared one.
    const shared = new Map([...review.found.settings.map((s) => [lower(s.name), s.value] as const), ...review.found.engine.map((s) => [lower(engineName(s)), s.value] as const)]);
    const now = [...draft.settings.map((s) => [s.name, s.value] as const), ...draft.engine.map((s) => [engineName(s), s.value] as const)];
    const came = Object.fromEntries(now.flatMap(([n, value]) => (shared.has(lower(n)) && shared.get(lower(n)) !== value ? [[n, shared.get(lower(n)) ?? ""]] : [])));
    const config = await run("perf:add", () => api.perfAdd({ name: name.trim() || "My config", author: author.trim() || null, settings: draft.settings, engine: draft.engine, engineOn: draft.engineOn, off: offNames(draft), came }));
    setKeeping(false);
    if (config) await onKept(config, use);
  };

  if (!review) {
    return (
      <Modal
        size="md"
        sticky={text.trim() !== ""}
        title="Import a performance config"
        onClose={onClose}
        footer={
          <>
            <Button variant="ghost" icon={<FileUp size={15} aria-hidden />} onClick={() => void file()}>
              Open a file…
            </Button>
            <Button variant="ghost" icon={<FilePlus2 size={15} aria-hidden />} title="An empty config, to put your own settings in" onClick={onOwn}>
              Start an empty one
            </Button>
            <span className="grow" />
            <Button variant="ghost" onClick={onClose}>
              Cancel
            </Button>
            <Button variant="primary" busy={reading} disabled={!text.trim()} onClick={() => void read(() => api.perfRead(text), "")}>
              Review
            </Button>
          </>
        }
      >
        <p className="muted small">
          Paste a whole <span className="mono">gameinfo.gi</span>, its <span className="mono">ConVars</span> block, or lines from a <span className="mono">.cfg</span>. Of a whole file only what differs from your game's is taken. Nothing is written
          yet: you see the settings first.
        </p>
        <textarea className="input mono perf-paste" aria-label="Config text" rows={12} spellCheck={false} placeholder={'"r_shadows"  "0"\nfps_max 240'} value={text} onChange={(e) => setText(e.target.value)} />
        {error && <Notice tone="warning">{error}</Notice>}
      </Modal>
    );
  }
  const on = draft.settings.filter((s) => !draft.off.has(lower(s.name))).length + (draft.engineOn ? draft.engine.filter((s) => !draft.off.has(lower(engineName(s)))).length : 0);
  return (
    <Modal
      size="lg"
      sticky
      title="What this config changes"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={() => setReview(null)}>
            Back
          </Button>
          <span className="grow" />
          <Button busy={keeping} disabled={!writable(draft)} onClick={() => void keep(false)}>
            Keep for later
          </Button>
          <Button variant="primary" icon={<Check size={15} aria-hidden />} busy={keeping} disabled={on === 0 || !writable(draft)} onClick={() => void keep(true)}>
            Keep and use
          </Button>
        </>
      }
    >
      <p>
        {plural(review.found.settings.length, "setting")}
        {review.found.engine.length > 0 && ` and ${plural(review.found.engine.length, "engine setting")}`}
        {review.found.wholeFile && ", which is what differs from your game's gameinfo.gi"}. Untick what you do not want, and change values as you like.
      </p>
      <div className="form-grid">
        <label className="field">
          <span className="field-label">Name</span>
          <input className="input" autoFocus value={name} maxLength={80} placeholder="My config" onChange={(e) => setName(e.target.value)} />
        </label>
        <label className="field">
          <span className="field-label">Author</span>
          <input className="input" value={author} maxLength={80} placeholder="Who made it" onChange={(e) => setAuthor(e.target.value)} />
        </label>
      </div>
      {review.found.leftOut.length > 0 && (
        <details className="perf-left-out">
          <summary>{plural(review.found.leftOut.length, "line is", "lines are")} no setting and left out</summary>
          <ul>
            {review.found.leftOut.slice(0, 100).map((l, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: lines can repeat
              <li key={i} className="mono small">
                {l}
              </li>
            ))}
          </ul>
        </details>
      )}
      <PerfSettings
        draft={draft}
        onDraft={setDraft}
        rows={review.rows}
        came={Object.fromEntries([...review.found.settings.map((s) => [s.name, s.value]), ...review.found.engine.map((s) => [engineName(s), s.value])])}
      />
    </Modal>
  );
}

/** "C:\\Downloads\\Potato.cfg" suggests "Potato"; "gameinfo.gi" suggests nothing. */
function nameOfFile(path: string): string {
  const name = (path.split(/[\\/]/).pop() ?? "").replace(/\.\w+$/, "");
  return /^(gameinfo|autoexec|config)$/i.test(name) ? "" : name;
}
