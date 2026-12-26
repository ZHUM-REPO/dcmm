// Bringing in a performance config: pasted text, a file or an archive, or a
// page of GameBanana. When there are several, one is chosen; then every
// setting is looked at before anything is kept.

import { Archive, Check, FilePlus2, FileUp, Gauge, Globe } from "lucide-react";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { api, pickConfigFile } from "../lib/api";
import { dayInWords, formatBytes, formatDate, plural } from "../lib/format";
import { logger } from "../lib/log";
import { allValues, countOn, draftOf, lower, NOTHING, offNames, type PerfDraft, writable } from "../lib/perfDraft";
import { groupOf } from "../lib/perfGroups";
import type { PerfChoice, PerfConfig, PerfReview, RemoteFile } from "../lib/types";
import { isOpen } from "../lib/scans";
import { useApp } from "../store/app";
import type { ConfigSource } from "../store/state";
import { PerfSettings } from "./PerfSettings";
import { Button, Modal, Notice, Spinner } from "./ui";

interface ImportConfigProps {
  /** A download whose config is looked at right away. */
  source: ConfigSource | null;
  onClose: () => void;
  onKept: (config: PerfConfig, use: boolean) => Promise<void>;
  /** Starts an empty config instead. */
  onOwn: () => void;
}

/** Where the configs that are looked at come from. */
interface From {
  /** Suggested as the config's name. */
  name: string;
  author: string;
  page: string | null;
}

/** A page of GameBanana with several files to choose from. */
interface Page extends From {
  files: RemoteFile[];
}

const NOWHERE: From = { name: "", author: "", page: null };

export function ImportConfig({ source, onClose, onKept, onOwn }: ImportConfigProps) {
  const [text, setText] = useState("");
  const [address, setAddress] = useState("");
  const [page, setPage] = useState<Page | null>(null);
  const [choices, setChoices] = useState<PerfChoice[] | null>(null);
  const [review, setReview] = useState<PerfReview | null>(null);
  const [from, setFrom] = useState<From>(NOWHERE);
  const [error, setError] = useState<string | null>(null);
  /** What is being waited for, in words. */
  const [waiting, setWaiting] = useState<string | null>(source ? "Reading the config…" : null);

  const { passScan } = useApp.getState();

  const attempt = async (words: string, action: () => Promise<void>) => {
    setWaiting(words);
    setError(null);
    try {
      await action();
    } catch (e) {
      logger.info("a performance config could not be read", e);
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setWaiting(null);
    }
  };
  const show = (found: PerfChoice[], where: From) => {
    // Copies in other languages are the same settings once more.
    const different = found.filter((c) => c.sameAs === null);
    setFrom(where);
    setChoices(different);
    setReview(different.length === 1 ? different[0] : null);
  };
  const file = async () => {
    const path = await pickConfigFile();
    if (path) await attempt("Reading the file…", async () => show(await api.perfReadFile(path), { ...NOWHERE, name: nameOfFile(path) }));
  };
  /** Reads the configs in a file of a page. One that was just installed has passed its scan. */
  const remote = async (file: Pick<RemoteFile, "id" | "name"> & Partial<RemoteFile>, where: From) => {
    const { scan, size } = file;
    const [passed] = scan ? await passScan([{ fileName: file.name, scan }]) : [{ scan: null }];
    if (!passed) return;
    const read = () => api.perfReadGb(where.page ?? "", file.id, file.name, !!passed.scan && isOpen(passed.scan));
    await attempt(size ? `Downloading ${file.name} (${formatBytes(size)}) to look into it…` : "Reading the config…", async () => show(await read(), where));
  };
  const look = async (e: FormEvent) => {
    e.preventDefault();
    await attempt("Looking at the page…", async () => {
      const item = await api.gbParseUrl(address.trim());
      if (!item) throw new Error("That is no address of a GameBanana page. It looks like gamebanana.com/mods/123456.");
      const details = await api.gbDetails(item.model, item.id);
      const files = details.files.filter((f) => !f.archived);
      const where: From = { name: details.name, author: details.author ?? "", page: details.profileUrl };
      if (files.length === 0) throw new Error("This page has no files to look into.");
      if (files.length > 1) setPage({ ...where, files });
      else await remote(files[0], where);
    });
  };
  // Opened from a download: its files were just seen.
  const started = useRef(false);
  // Once, when it opens.
  useEffect(() => {
    if (!source || started.current) return;
    started.current = true;
    void remote({ id: source.fileId, name: source.fileName }, { name: source.name, author: source.author ?? "", page: source.page });
  }, [source]);

  const back = () => {
    setReview(null);
    // With several configs in it, back to the choice; with one, to the start.
    if (!choices || choices.length <= 1) setChoices(null);
  };
  if (review) return <Review review={review} from={from} onBack={back} onClose={onClose} onKept={onKept} />;
  if (choices) {
    return (
      <Modal size="md" title={`${plural(choices.length, "config")} in it`} onClose={onClose} footer={<Button variant="ghost" onClick={() => setChoices(null)}>Back</Button>}>
        <p className="muted small">Choose the one to look at. You see its settings before anything is kept.</p>
        <ul className="perf-choices" aria-label="Configs">
          {choices.map((c) => (
            <li key={c.file}>
              <button type="button" onClick={() => setReview(c)}>
                <Gauge size={17} aria-hidden className="faint" />
                <span className="grow">
                  <strong className="truncate">{titleOf(c)}</strong>
                  <span className="faint small">
                    {sizeOf(c)}
                    {c.videoFile && " · with its video.txt"}
                  </span>
                </span>
              </button>
            </li>
          ))}
        </ul>
      </Modal>
    );
  }
  if (page) {
    return (
      <Modal size="md" title={page.name} onClose={onClose} footer={<Button variant="ghost" disabled={waiting !== null} onClick={() => setPage(null)}>Back</Button>}>
        <p className="muted small">This page has {plural(page.files.length, "file")}. Which one has the config? It is downloaded to look into it, and deleted again.</p>
        <ul className="perf-choices" aria-label="Files of the page">
          {page.files.map((f) => (
            <li key={f.id}>
              <button type="button" disabled={waiting !== null} onClick={() => void remote(f, page)}>
                <Archive size={17} aria-hidden className="faint" />
                <span className="grow">
                  <strong className="truncate">{f.name}</strong>
                  <span className="faint small">
                    {formatBytes(f.size)} · {formatDate(f.dateAdded)}
                    {f.description && ` · ${f.description}`}
                  </span>
                </span>
              </button>
            </li>
          ))}
        </ul>
        {waiting && <Spinner label={waiting} />}
        {error && <Notice tone="warning">{error}</Notice>}
      </Modal>
    );
  }
  return (
    <Modal
      size="md"
      sticky={text.trim() !== ""}
      title="Import a performance config"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" icon={<FileUp size={15} aria-hidden />} disabled={waiting !== null} title="A gameinfo.gi, video.txt or .cfg, or an archive with them" onClick={() => void file()}>
            Open a file…
          </Button>
          <Button variant="ghost" icon={<FilePlus2 size={15} aria-hidden />} title="An empty config, to put your own settings in" onClick={onOwn}>
            Start an empty one
          </Button>
          <span className="grow" />
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!text.trim() || waiting !== null} onClick={() => void attempt("Reading the text…", async () => { setFrom(NOWHERE); setReview(await api.perfRead(text)); })}>
            Review
          </Button>
        </>
      }
    >
      <p className="muted small">
        Paste a whole <span className="mono">gameinfo.gi</span>, its <span className="mono">ConVars</span> block, a <span className="mono">video.txt</span>, or lines from a <span className="mono">.cfg</span>. Of a whole gameinfo.gi only what
        differs from your game's is taken. Nothing is written yet: you see the settings first.
      </p>
      <textarea className="input mono perf-paste" aria-label="Config text" rows={10} spellCheck={false} placeholder={'"r_shadows"  "0"\nfps_max 240'} value={text} onChange={(e) => setText(e.target.value)} />
      <form className="row perf-page-line" onSubmit={(e) => void look(e)}>
        <Globe size={15} aria-hidden className="faint" />
        <input className="input grow" aria-label="Address of a GameBanana page" placeholder="Or the address of its GameBanana page (gamebanana.com/mods/…)" value={address} onChange={(e) => setAddress(e.target.value)} />
        <Button type="submit" disabled={!address.trim() || waiting !== null}>
          Look
        </Button>
      </form>
      {waiting && <Spinner label={waiting} />}
      {error && <Notice tone="warning">{error}</Notice>}
    </Modal>
  );
}

interface ReviewProps {
  review: PerfReview;
  from: From;
  onBack: () => void;
  onClose: () => void;
  onKept: (config: PerfConfig, use: boolean) => Promise<void>;
}

/** Every setting next to the game's own value, before the config is kept. */
function Review({ review, from, onBack, onClose, onKept }: ReviewProps) {
  const run = useApp((s) => s.run);
  const { found } = review;
  const variant = "file" in review ? variantOf(review as PerfChoice) : "";
  const [name, setName] = useState(from.name && variant && !from.name.toLowerCase().includes(variant.toLowerCase()) ? `${from.name}: ${variant}`.slice(0, 80) : from.name);
  const [author, setAuthor] = useState(from.author);
  // What changes the view of a match is off until it is wanted, and so is what
  // only an update of the game changed.
  const [draft, setDraft] = useState<PerfDraft>(() => draftOf({ ...NOTHING, settings: found.settings, engine: found.engine, video: found.video, videoOn: found.video.length > 0, off: [...found.settings.filter((s) => groupOf(s.name).care).map((s) => s.name), ...found.former] }));
  const [keeping, setKeeping] = useState(false);
  const keep = async (use: boolean) => {
    setKeeping(true);
    // A value that was changed right here is remembered with the shared one.
    const shared = new Map(allValues(found).map(([n, value]) => [lower(n), value]));
    const came = Object.fromEntries(
      allValues(draft).flatMap(([n, value]) => {
        const first = shared.get(lower(n));
        return first !== undefined && first !== value ? [[n, first]] : [];
      }),
    );
    const config = await run("perf:add", () => api.perfAdd({ ...draft, name: name.trim() || "My config", author: author.trim() || null, page: from.page, off: offNames(draft), came }));
    setKeeping(false);
    if (config) await onKept(config, use);
  };
  return (
    <Modal
      size="lg"
      sticky
      title="What this config changes"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onBack}>
            Back
          </Button>
          <span className="grow" />
          <Button busy={keeping} disabled={!writable(draft)} onClick={() => void keep(false)}>
            Keep for later
          </Button>
          <Button variant="primary" icon={<Check size={15} aria-hidden />} busy={keeping} disabled={countOn(draft) === 0 || !writable(draft)} onClick={() => void keep(true)}>
            Keep and use
          </Button>
        </>
      }
    >
      <p>
        {sizeOf(review)}
        {found.wholeFile && ", which is what differs from your game's gameinfo.gi"}. Untick what you do not want, and change values as you like.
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
      {found.leftOut.length > 0 && (
        <details className="perf-left-out">
          <summary>{plural(found.leftOut.length, "line is", "lines are")} left out: no setting, or about the author's own screen</summary>
          <ul>
            {found.leftOut.slice(0, 100).map((l, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: lines can repeat
              <li key={i} className="mono small">
                {l}
              </li>
            ))}
          </ul>
        </details>
      )}
      {found.former.length > 0 && found.madeFrom && (
        <Notice tone="info">
          This config was made from the game's file of {dayInWords(found.madeFrom)}. {plural(found.former.length, "setting is", "settings are")} the game's own from then, which an update changed since, so {found.former.length === 1 ? "it is" : "they are"} not ticked.
        </Notice>
      )}
      <PerfSettings draft={draft} onDraft={setDraft} rows={review.rows} came={Object.fromEntries(allValues(found))} former={found.former} />
    </Modal>
  );
}

/** "12 settings and 4 video settings" */
function sizeOf({ found }: PerfReview): string {
  return [found.settings.length > 0 && plural(found.settings.length, "setting"), found.engine.length > 0 && plural(found.engine.length, "engine setting"), found.video.length > 0 && plural(found.video.length, "video setting")].filter(Boolean).join(" and ");
}

/** What tells a config from the others of its archive: its folder. */
function variantOf(choice: PerfChoice): string {
  const parts = choice.file.split("/");
  parts.pop();
  return parts.pop() ?? "";
}

const titleOf = (choice: PerfChoice) => {
  const name = choice.file.split("/").pop() ?? choice.file;
  const variant = variantOf(choice);
  return variant ? `${variant} (${name})` : name;
};

/** "C:\\Downloads\\Potato.cfg" suggests "Potato"; "gameinfo.gi" suggests nothing. */
function nameOfFile(path: string): string {
  const name = (path.split(/[\\/]/).pop() ?? "").replace(/\.\w+$/, "");
  return /^(gameinfo|autoexec|config|video)$/i.test(name) ? "" : name;
}
