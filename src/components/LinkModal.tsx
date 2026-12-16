import { ExternalLink, Link2, Scale, Search, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, AppError, EVENTS, on } from "../lib/api";
import { formatBytes, formatDate, plural, timeAgo } from "../lib/format";
import { logger } from "../lib/log";
import type { CompareProgress, CompareReport, FileComparison, GbModel, GbSummary, InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Modal, Notice, Progress, Segmented, Spinner, Thumb } from "./ui";

/** Where a mod's files came from before it had a GameBanana page. */
export function localOrigin(mod: InstalledMod): string | null {
  return mod.localOrigin ?? (mod.source.type === "local" ? mod.source.originalPath : null);
}

const fileNameOf = (path: string) => path.split(/[\\/]/).pop() ?? path;
const keyOf = (item: { model: string; id: number }) => `${item.model}:${item.id}`;

/** Finds the GameBanana page of a mod that was added from a file. */
export function LinkModal() {
  const id = useApp((s) => s.openLink);
  const mod = useApp((s) => s.library.mods.find((m) => m.id === id) ?? null);
  if (!id || !mod) return null;
  // A new dialog (and fresh state) for every mod.
  return <LinkDialog key={mod.id} mod={mod} />;
}

interface SearchState {
  status: "idle" | "busy" | "done" | "failed";
  /** What the list below shows. */
  label: string;
  records: GbSummary[];
  error?: string;
}

function LinkDialog({ mod }: { mod: InstalledMod }) {
  const ask = useApp((s) => s.ask);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const setLibrary = useApp((s) => s.setLibrary);

  const [model, setModel] = useState<GbModel>("Mod");
  const [terms, setTerms] = useState<string[]>([]);
  const [text, setText] = useState("");
  const [search, setSearch] = useState<SearchState>({ status: "busy", label: "", records: [] });
  const [reports, setReports] = useState<Record<string, CompareReport>>({});
  const [failures, setFailures] = useState<Record<string, string>>({});
  const [running, setRunning] = useState<{ key: string; progress: CompareProgress | null } | null>(null);
  const [linking, setLinking] = useState<string | null>(null);
  /** Answers can overtake each other; only the newest search may show. */
  const searchNo = useRef(0);
  const runningRef = useRef(false);
  runningRef.current = running !== null;

  const origin = localOrigin(mod);
  const packed = mod.units.reduce((n, unit) => n + unit.entryCount, 0);

  /** Returns how many pages were found, or -1 when the search failed or was overtaken. */
  const runSearch = useCallback(
    async (raw: string, section: GbModel): Promise<number> => {
      const wanted = raw.trim();
      if (!wanted) return -1;
      const mine = ++searchNo.current;
      setSearch({ status: "busy", label: wanted, records: [] });
      try {
        // A pasted address names its page directly.
        const page = await api.gbParseUrl(wanted);
        let records: GbSummary[];
        let label: string;
        if (page) {
          records = [await api.gbDetails(page.model, page.id)];
          label = "The page at that address";
        } else {
          // The same page size the store uses; the best matches come first.
          const found = await api.gbList({ model: section, page: 1, perPage: 24, sort: "default", categoryId: null, search: wanted, fullText: true });
          records = found.records.slice(0, 12);
          label = `GameBanana results for "${wanted}"`;
        }
        if (mine !== searchNo.current) return -1;
        if (page) setModel(page.model);
        logger.debug(`link: "${wanted}" found ${records.length} page(s) for "${mod.name}"`);
        setSearch({ status: "done", label, records });
        return records.length;
      } catch (error) {
        if (mine !== searchNo.current) return -1;
        logger.warn(`link: searching GameBanana for "${wanted}" failed`, error);
        setSearch({ status: "failed", label: wanted, records: [], error: error instanceof Error ? error.message : String(error) });
        return -1;
      }
    },
    [mod.name],
  );

  // On opening: search with words taken from the file's name, most specific
  // first, until one of them finds something.
  useEffect(() => {
    let stale = false;
    void (async () => {
      try {
        const suggestion = await api.linkSuggest(mod.id);
        if (stale) return;
        setTerms(suggestion.terms);
        setModel(suggestion.model);
        logger.info(`link: looking for "${mod.name}" on GameBanana with ${JSON.stringify(suggestion.terms)}`);
        if (suggestion.terms.length === 0) {
          setSearch({ status: "idle", label: "", records: [] });
          return;
        }
        for (const term of suggestion.terms.slice(0, 3)) {
          setText(term);
          const found = await runSearch(term, suggestion.model);
          if (stale || found !== 0) return;
        }
      } catch (error) {
        if (stale) return;
        logger.warn(`link: no search words for "${mod.name}"`, error);
        setSearch({ status: "idle", label: "", records: [] });
      }
    })();
    return () => {
      stale = true;
    };
  }, [mod.id, mod.name, runSearch]);

  // Progress of the comparison that is running.
  useEffect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    on<CompareProgress>(EVENTS.linkProgress, (progress) => {
      if (progress.modId === mod.id) setRunning((r) => (r ? { ...r, progress } : r));
    })
      .then((unlisten) => {
        if (gone) unlisten();
        else stop = unlisten;
      })
      .catch((error: unknown) => logger.warn("link: comparison progress is unavailable", error));
    return () => {
      gone = true;
      stop?.();
      // Closing the dialog stops a comparison that is still downloading.
      if (runningRef.current) void api.linkCompareCancel().catch(() => {});
    };
  }, [mod.id]);

  const close = () => useApp.setState({ openLink: null, openInstalled: mod.id });

  const compare = async (item: GbSummary) => {
    const key = keyOf(item);
    setRunning({ key, progress: null });
    setFailures(({ [key]: _gone, ...rest }) => rest);
    setReports(({ [key]: _old, ...rest }) => rest);
    try {
      const report = await api.linkCompare(mod.id, item.model, item.id);
      logger.info(`link: "${mod.name}" compared with "${item.name}": ${report.verdict ?? "nothing could be compared"}`);
      setReports((r) => ({ ...r, [key]: report }));
    } catch (error) {
      if (error instanceof AppError && error.code === "cancelled") {
        logger.info(`link: comparison with "${item.name}" cancelled`);
      } else {
        logger.warn(`link: comparison with "${item.name}" failed`, error);
        setFailures((f) => ({ ...f, [key]: error instanceof Error ? error.message : String(error) }));
      }
    } finally {
      setRunning((r) => (r?.key === key ? null : r));
    }
  };

  const link = async (item: GbSummary) => {
    const key = keyOf(item);
    const verdict = reports[key]?.verdict ?? null;
    if (verdict !== "identical" && verdict !== "mostlySame") {
      const consequence = "If you link it, DCMM shows this page's name and picture for your mod and offers the page's newest file as an update. Installing that update replaces your files.";
      const confirmed = await ask({
        title: verdict ? "Link although the files do not match?" : "Link without comparing?",
        message: verdict
          ? `DCMM compared your files with "${item.name}" and they do not match. ${consequence}`
          : `DCMM has not checked that "${item.name}" is where your files came from. ${consequence}`,
        confirmLabel: "Link anyway",
      });
      if (!confirmed) return;
    }
    setLinking(key);
    const updated = await run(`link:${mod.id}`, () => api.linkMod(mod.id, item.model, item.id));
    setLinking(null);
    if (!updated) return;
    setLibrary(updated);
    logger.info(`link: "${mod.name}" linked to GameBanana ${item.model} #${item.id} "${item.name}"`);
    toast("success", `Linked to "${item.name}" on GameBanana`);
    close();
  };

  const busy = running !== null || linking !== null;

  return (
    <Modal size="lg" title={`Find "${mod.name}" on GameBanana`} onClose={close} footer={<Button onClick={close}>Close</Button>}>
      <p className="muted small link-intro">
        GameBanana cannot look a file up, so this takes two steps. Pick the page that looks right, then press Compare: DCMM downloads that
        page's files and checks whether they hold the same packed files as yours.
      </p>
      <div className="link-local small">
        <span className="faint">Your mod:</span>{" "}
        <span className="mono">{origin ? fileNameOf(origin) : mod.units[0]?.label}</span> · {plural(mod.units.length, "VPK")} ·{" "}
        {plural(packed, "packed file")} · {formatBytes(mod.size)}
      </div>

      <form
        className="link-search"
        onSubmit={(event) => {
          event.preventDefault();
          void runSearch(text, model);
        }}
      >
        <div className="search-box grow">
          <Search size={14} aria-hidden />
          <input
            className="input"
            aria-label="Search words or a GameBanana address"
            placeholder="Search words, or paste the page's address (gamebanana.com/mods/…)"
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </div>
        <Segmented
          label="GameBanana section"
          value={model}
          options={[
            { value: "Mod", label: "Mods" },
            { value: "Sound", label: "Sounds" },
          ]}
          onChange={(section) => {
            setModel(section);
            void runSearch(text, section);
          }}
        />
        <Button type="submit" variant="primary" disabled={!text.trim()} busy={search.status === "busy"}>
          Search
        </Button>
      </form>
      {terms.length > 1 && (
        <div className="link-terms small">
          <span className="faint">From the file's name:</span>
          {terms.map((term) => (
            <button
              key={term}
              type="button"
              className={`pill${term === text.trim() ? " active" : ""}`}
              onClick={() => {
                setText(term);
                void runSearch(term, model);
              }}
            >
              {term}
            </button>
          ))}
        </div>
      )}

      {search.status === "busy" && <Spinner label="Searching GameBanana…" />}
      {search.status === "failed" && <Notice tone="danger">GameBanana could not be searched: {search.error}</Notice>}
      {search.status === "idle" && (
        <Notice tone="info">The file's name gives nothing to search for. Type what the mod is called, or paste its GameBanana address.</Notice>
      )}
      {search.status === "done" && search.records.length === 0 && (
        <Notice tone="info">
          Nothing found. Try other words (the hero's name, what the mod changes), switch between Mods and Sounds, or paste the page's
          address.
        </Notice>
      )}
      {search.status === "done" && search.records.length > 0 && (
        <>
          <h3 className="link-results-head">{search.label}</h3>
          <ul className="link-list">
            {search.records.map((item) => {
              const key = keyOf(item);
              const report = reports[key];
              const isRunning = running?.key === key;
              // Once the files are known to match, linking is the next step.
              const matched = report?.verdict === "identical" || report?.verdict === "mostlySame";
              return (
                <li key={key} className="link-row" data-item={key}>
                  <div className="link-row-main">
                    <Thumb src={item.thumbnail} alt="" blur={item.nsfw} className="row-thumb" />
                    <div className="grow row-main">
                      <span className="row-name truncate" title={item.name}>
                        {item.name}
                      </span>
                      <span className="faint small truncate">
                        {item.author ? `by ${item.author} · ` : ""}
                        {[item.rootCategory, item.category].filter(Boolean).join(" › ") || (item.model === "Sound" ? "Sound" : "Mod")}
                        {item.dateUpdated > 0 && ` · updated ${timeAgo(item.dateUpdated)}`}
                      </span>
                    </div>
                    <div className="row">
                      <Button size="sm" variant={matched ? "default" : "primary"} icon={<Scale size={14} aria-hidden />} disabled={busy} busy={isRunning} onClick={() => void compare(item)}>
                        {report ? "Compare again" : "Compare"}
                      </Button>
                      <Button size="sm" variant={matched ? "primary" : "default"} icon={<Link2 size={14} aria-hidden />} disabled={busy} busy={linking === key} onClick={() => void link(item)}>
                        Link
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        aria-label={`Open the GameBanana page of ${item.name}`}
                        title="Open the page in your browser"
                        icon={<ExternalLink size={14} aria-hidden />}
                        onClick={() => void api.openExternal(item.profileUrl).catch((e: unknown) => logger.warn("could not open the page", e))}
                      />
                    </div>
                  </div>
                  {isRunning && <Running progress={running.progress} onCancel={() => void api.linkCompareCancel().catch(() => {})} />}
                  {failures[key] && <Notice tone="danger">The comparison did not finish: {failures[key]}</Notice>}
                  {report && !isRunning && <Verdict report={report} />}
                </li>
              );
            })}
          </ul>
        </>
      )}
    </Modal>
  );
}

function Running({ progress, onCancel }: { progress: CompareProgress | null; onCancel: () => void }) {
  let line = "Getting the page's file list…";
  let fraction: number | null = null;
  if (progress?.step === "download") {
    const of = progress.count > 1 ? ` (file ${progress.index} of ${progress.count})` : "";
    line = `Downloading ${progress.fileName ?? "the file"}${of}: ${formatBytes(progress.received)}${progress.total > 0 ? ` of ${formatBytes(progress.total)}` : ""}`;
    fraction = progress.total > 0 ? progress.received / progress.total : null;
  } else if (progress?.step === "read") {
    line = `Reading what is packed in ${progress.fileName ?? "the file"}…`;
  }
  return (
    <div className="link-running" role="status">
      <div className="grow">
        <div className="small">{line}</div>
        <Progress value={fraction} />
      </div>
      <Button size="sm" variant="ghost" icon={<X size={14} aria-hidden />} onClick={onCancel}>
        Cancel
      </Button>
    </div>
  );
}

function notCompared(entry: FileComparison): string {
  if (entry.skipped === "tooLarge") return `${entry.file.name} (too large to compare, ${formatBytes(entry.file.size)})`;
  if (entry.skipped === "limit") return `${entry.file.name} (left out: enough files compared)`;
  return `${entry.file.name} (${entry.error ?? "could not be read"})`;
}

/** What a comparison found, in words. */
function Verdict({ report }: { report: CompareReport }) {
  const best = report.best === null ? null : report.files[report.best];
  const found = best?.comparison ?? null;
  const compared = report.files.filter((f) => f.comparison);
  const left = report.files.filter((f) => !f.comparison);
  const details = (
    <div className="faint small link-verdict-details">
      {compared.length > 0 && <>Compared: {compared.map((f) => f.file.name).join(", ")}. </>}
      {left.length > 0 && <>Not compared: {left.map(notCompared).join("; ")}.</>}
    </div>
  );

  if (!best || !found) {
    return (
      <Notice tone="warning">
        <strong>Could not compare.</strong> None of this page's files could be read.
        {details}
      </Notice>
    );
  }
  if (found.verdict === "identical") {
    return (
      <Notice tone="success">
        <strong>Match.</strong> Your files are identical to <span className="mono">{best.file.name}</span>, uploaded {formatDate(best.file.dateAdded)}
        {best.file.archived ? " and since replaced by a newer upload" : ""}.{details}
      </Notice>
    );
  }
  if (found.verdict === "mostlySame") {
    return (
      <Notice tone="info">
        <strong>Probably another version.</strong> {found.sameFiles} of your {plural(found.localFiles, "packed file")} are identical to{" "}
        <span className="mono">{best.file.name}</span>. If you link it, DCMM offers the newest upload as an update.
        {details}
      </Notice>
    );
  }
  if (found.verdict === "samePaths") {
    return (
      <Notice tone="warning">
        <strong>Not a match.</strong> It replaces the same game files as yours ({found.sharedPaths} of {found.localFiles}), but with different
        contents. That is usually another mod for the same thing.
        {details}
      </Notice>
    );
  }
  return (
    <Notice tone="warning">
      <strong>Not a match.</strong> {compared.length === 1 ? "The file compared has" : `The ${compared.length} files compared have`} almost nothing in
      common with yours.
      {details}
    </Notice>
  );
}
