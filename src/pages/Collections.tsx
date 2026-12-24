import { ArrowLeft, Download, ExternalLink, Heart, Layers, Search } from "lucide-react";
import { useEffect, useMemo, useState, type MouseEvent } from "react";
import { ModCard } from "../components/ModCard";
import { Badge, Button, Empty, Notice, Spinner } from "../components/ui";
import { api } from "../lib/api";
import { formatCount, formatDate, plural } from "../lib/format";
import { useAsync, useDebounced } from "../lib/hooks";
import { logger } from "../lib/log";
import { sanitizeHtml } from "../lib/sanitize";
import { dayStart, updatedAt } from "../lib/storeFilter";
import type { GbCollection, GbCollectionPage, GbSort, GbSummary, NsfwMode } from "../lib/types";
import { useVeil } from "../lib/useMature";
import { useApp } from "../store/app";
import type { CollectionDownload } from "../store/state";

const PER_PAGE = 24;
/** With a size filter the list is read 50 at a time and what is too small is dropped. */
const SCAN_PER_PAGE = 50;
const SCAN_PAGES_PER_STEP = 6;
/** A collection is read to its end, up to this many pages of 15 items. */
const MAX_ITEM_PAGES = 40;

/** The orders GameBanana knows for collections. */
const SORTS: { value: GbSort; label: string }[] = [
  { value: "default", label: "Recently active" },
  { value: "newest", label: "Newest" },
  { value: "updated", label: "Last Updated" },
  { value: "likes", label: "Most liked" },
  { value: "comments", label: "Most commented" },
  { value: "name", label: "Name, A to Z" },
];

const SIZES: { value: number; label: string }[] = [
  { value: 0, label: "Any size" },
  { value: 10, label: "10 or more mods" },
  { value: 25, label: "25 or more mods" },
  { value: 50, label: "50 or more mods" },
  { value: 100, label: "100 or more mods" },
];

type ListPage = GbCollectionPage & { scan?: { looked: number; done: boolean } };

/** The Collections tab of the Mods Store: GameBanana's collections for
 *  Deadlock, and the mods of one of them. */
export function Collections({ nsfwMode }: { nsfwMode: NsfwMode }) {
  const view = useApp((s) => s.collectionsView);
  if (view.open !== null) return <CollectionPage id={view.open} nsfwMode={nsfwMode} />;
  return <CollectionList nsfwMode={nsfwMode} />;
}

function CollectionList({ nsfwMode }: { nsfwMode: NsfwMode }) {
  const view = useApp((s) => s.collectionsView);
  const setView = useApp((s) => s.setCollectionsView);
  const search = useDebounced(view.search.trim(), 350);
  const { sort, minItems, page } = view;

  const results = useAsync<ListPage>(
    async () => {
      const query = { page, sort, search: search || null };
      if (minItems === 0) return api.gbCollections(query);
      // GameBanana cannot filter by size: read on until enough are found.
      const want = page * PER_PAGE;
      const pageLimit = page * SCAN_PAGES_PER_STEP;
      const records: GbCollection[] = [];
      const seen = new Set<number>();
      let looked = 0;
      let done = false;
      let total = 0;
      for (let apiPage = 1; records.length < want && apiPage <= pageLimit; apiPage++) {
        const result = await api.gbCollections({ ...query, page: apiPage, perPage: SCAN_PER_PAGE });
        total = result.total;
        looked += result.records.length;
        for (const c of result.records) {
          if (c.items >= minItems && !seen.has(c.id)) {
            seen.add(c.id);
            records.push(c);
          }
        }
        if (result.isComplete || result.records.length === 0) {
          done = true;
          break;
        }
      }
      return { records, total, page, isComplete: done, scan: { looked, done } };
    },
    [page, sort, search, minItems],
    "collections",
  );

  const all = results.data?.records ?? [];
  const records = nsfwMode === "hide" ? all.filter((c) => !c.nsfw) : all;
  const scan = results.data?.scan ?? null;
  const total = results.data?.total ?? 0;
  const pageCount = Math.max(1, Math.ceil(total / PER_PAGE));

  return (
    <>
      <div className="toolbar">
        <div className="search-box grow">
          <Search size={15} aria-hidden />
          <input className="input" type="search" aria-label="Search collections" placeholder="Search collection names" value={view.search} onChange={(e) => setView({ search: e.target.value, page: 1 })} />
        </div>
        <select className="input" aria-label="Collection size" value={minItems} onChange={(e) => setView({ minItems: Number(e.target.value), page: 1 })}>
          {SIZES.map((s) => (
            <option key={s.value} value={s.value}>
              {s.label}
            </option>
          ))}
        </select>
        <select className="input" aria-label="Order of collections" value={sort} onChange={(e) => setView({ sort: e.target.value as GbSort, page: 1 })}>
          {SORTS.map((s) => (
            <option key={s.value} value={s.value}>
              {s.label}
            </option>
          ))}
        </select>
      </div>

      {results.loading && !results.data ? (
        <div className="row" style={{ justifyContent: "center", padding: 40 }}>
          <Spinner label="Loading collections from GameBanana…" />
        </div>
      ) : results.error ? (
        <Empty icon={<Layers size={30} aria-hidden />} title="Could not reach GameBanana" actions={<Button onClick={results.reload}>Try again</Button>}>
          {results.error}
        </Empty>
      ) : records.length === 0 ? (
        <Empty
          icon={<Layers size={30} aria-hidden />}
          title="No collections found"
          actions={scan && !scan.done ? <Button busy={results.loading} onClick={() => setView({ page: page + 1 })}>Look further</Button> : undefined}
        >
          {scan && !scan.done
            ? `None of the first ${formatCount(scan.looked)} collections is that large.`
            : search
              ? `No collection name contains "${search}"${minItems > 0 ? " at that size" : ""}.`
              : "GameBanana returned no collections for Deadlock."}
        </Empty>
      ) : (
        <>
          <div className={`collection-grid${results.loading ? " loading" : ""}`}>
            {records.map((c) => (
              <button key={c.id} type="button" className="collection-card" onClick={() => setView({ open: c.id })} aria-label={`Open the collection ${c.name}`}>
                <div className="thumb">
                  {c.thumbnail && !(c.nsfw && nsfwMode !== "show") ? <img src={c.thumbnail} alt="" loading="lazy" /> : <Layers size={28} aria-hidden />}
                  {c.nsfw && <span className="flag flag-danger">NSFW</span>}
                </div>
                <div className="collection-card-body">
                  <div className="mod-name truncate" title={c.name}>
                    {c.name}
                  </div>
                  <div className="mod-meta truncate">{c.author ? `By ${c.author}` : "Unknown author"}</div>
                  <div className="mod-stats">
                    <span className="collection-size">
                      <Layers size={13} aria-hidden /> {plural(c.items, "item")}
                    </span>
                    <span title="Likes">
                      <Heart size={13} aria-hidden /> {formatCount(c.likes)}
                    </span>
                  </div>
                </div>
              </button>
            ))}
          </div>
          {scan ? (
            <div className="pager">
              <span className="muted">
                {plural(records.length, "collection")} shown · looked at {formatCount(scan.looked)} of {formatCount(total)}
                {scan.done && " · that is all of them"}
              </span>
              {!scan.done && (
                <Button size="sm" busy={results.loading} onClick={() => setView({ page: page + 1 })}>
                  Load more
                </Button>
              )}
            </div>
          ) : (
            <div className="pager">
              <Button size="sm" disabled={page <= 1} onClick={() => setView({ page: page - 1 })}>
                Previous
              </Button>
              <span className="muted">
                Page {page} of {formatCount(pageCount)} · {plural(total, "collection")}
              </span>
              <Button size="sm" disabled={page >= pageCount || !!results.data?.isComplete} onClick={() => setView({ page: page + 1 })}>
                Next
              </Button>
            </div>
          )}
        </>
      )}
    </>
  );
}

/** Links inside a description must never navigate the app window. */
function openLinksOutside(event: MouseEvent<HTMLDivElement>) {
  const anchor = (event.target as HTMLElement).closest("a");
  if (!anchor) return;
  event.preventDefault();
  const href = anchor.getAttribute("href");
  if (href) void api.openExternal(href).catch((e: Error) => logger.warn("could not open link", e));
}

function CollectionPage({ id, nsfwMode }: { id: number; nsfwMode: NsfwMode }) {
  const veil = useVeil(nsfwMode);
  const setView = useApp((s) => s.setCollectionsView);
  const library = useApp((s) => s.library);
  const ask = useApp((s) => s.ask);
  const showMod = useApp((s) => s.showMod);
  const showAuthor = useApp((s) => s.showAuthor);
  const downloadCollection = useApp((s) => s.downloadCollection);
  const outdatedBefore = dayStart(useApp((s) => s.settings.outdatedBefore));

  const details = useAsync<GbCollection>(() => api.gbCollection(id), [id], "collection");
  const [items, setItems] = useState<GbSummary[]>([]);
  const [other, setOther] = useState(0);
  const [reading, setReading] = useState(true);
  const [itemsError, setItemsError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [text, setText] = useState("");
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [outcome, setOutcome] = useState<CollectionDownload | null>(null);

  // The items come 15 to a page: read to the end, showing them as they arrive.
  // biome-ignore lint/correctness/useExhaustiveDependencies: attempt restarts the read
  useEffect(() => {
    let cancelled = false;
    setItems([]);
    setOther(0);
    setReading(true);
    setItemsError(null);
    setPicked(new Set());
    setOutcome(null);
    (async () => {
      const seen = new Set<string>();
      try {
        for (let page = 1; page <= MAX_ITEM_PAGES; page++) {
          const result = await api.gbCollectionItems(id, page);
          if (cancelled) return;
          const fresh = result.records.filter((m) => {
            const key = `${m.model}:${m.id}`;
            if (seen.has(key)) return false;
            seen.add(key);
            return true;
          });
          setItems((before) => [...before, ...fresh]);
          setOther((before) => before + result.other);
          if (result.isComplete || result.records.length + result.other === 0) break;
        }
      } catch (e) {
        logger.warn(`could not read collection ${id}`, e);
        if (!cancelled) setItemsError((e as Error).message ?? String(e));
      } finally {
        if (!cancelled) setReading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [id, attempt]);

  const keyOf = (m: GbSummary) => `${m.model}:${m.id}`;
  const inLibrary = (m: GbSummary) => library.mods.some((x) => x.source.type === "gameBanana" && x.source.itemId === m.id);
  const usable = items.filter((m) => veil(m) !== "leftOut");
  const needle = text.trim().toLowerCase();
  const shown = needle ? usable.filter((m) => `${m.name} ${m.author ?? ""} ${m.hero ?? ""}`.toLowerCase().includes(needle)) : usable;
  const chosen = usable.filter((m) => picked.has(keyOf(m)));
  // With nothing ticked, the button stands for everything that is not installed yet.
  const targets = (chosen.length > 0 ? chosen : usable).filter((m) => !inLibrary(m));
  const have = usable.filter(inLibrary).length;
  const description = useMemo(() => sanitizeHtml(details.data?.descriptionHtml ?? ""), [details.data]);

  const download = async () => {
    if (targets.length === 0) return;
    const skipped = (chosen.length > 0 ? chosen : usable).length - targets.length;
    const outdated = outdatedBefore === null ? 0 : targets.filter((m) => updatedAt(m) > 0 && updatedAt(m) < outdatedBefore).length;
    const name = details.data?.name ?? "this collection";
    const ok = await ask({
      title: `Download ${chosen.length > 0 ? "the selected mods of " : ""}"${name}"?`,
      message:
        `${plural(targets.length, "mod")} will be downloaded into your active profile.` +
        (skipped > 0 ? ` ${plural(skipped, "mod")} already in your library ${skipped === 1 ? "is" : "are"} skipped.` : "") +
        (outdated > 0 ? ` ${outdated} of them ${outdated === 1 ? "has" : "have"} not been updated since the game's last big update and may not work.` : "") +
        " A mod with several files is not downloaded: you pick its file on its own page afterwards.",
      confirmLabel: `Download ${plural(targets.length, "mod")}`,
    });
    if (!ok) return;
    setOutcome(null);
    setProgress({ done: 0, total: targets.length });
    try {
      setOutcome(await downloadCollection(targets, (done) => setProgress({ done, total: targets.length })));
      setPicked(new Set());
    } finally {
      setProgress(null);
    }
  };

  const toggle = (m: GbSummary) =>
    setPicked((before) => {
      const next = new Set(before);
      if (!next.delete(keyOf(m))) next.add(keyOf(m));
      return next;
    });

  if (details.error) {
    return (
      <Empty icon={<Layers size={30} aria-hidden />} title="Collection not available" actions={<Button onClick={() => setView({ open: null })}>Back to Collections</Button>}>
        {details.error}
      </Empty>
    );
  }

  const c = details.data && details.data.id === id ? details.data : null;
  return (
    <div className="collection-page">
      <section className="collection-header">
        <div className="grow">
          <button type="button" className="link" onClick={() => setView({ open: null })}>
            <ArrowLeft size={13} aria-hidden /> Back to Collections
          </button>
          <h2 className="collection-title">{c?.name ?? "Loading…"}</h2>
          {c && (
            <div className="muted small author-facts">
              {c.author && c.authorId ? (
                <button type="button" className="author-link" onClick={() => showAuthor({ id: c.authorId as number, name: c.author as string })}>
                  By {c.author}
                </button>
              ) : (
                <span>{c.author ? `By ${c.author}` : "Unknown author"}</span>
              )}
              <span>{plural(c.items, "item")}</span>
              <span>{plural(c.likes, "like")}</span>
              <span>updated {formatDate(c.dateUpdated)}</span>
              {c.nsfw && <Badge tone="danger">NSFW</Badge>}
            </div>
          )}
          {description.trim() && <div className="rich collection-description" onClick={openLinksOutside} dangerouslySetInnerHTML={{ __html: description }} />}
        </div>
        {c && (
          <Button size="sm" variant="ghost" icon={<ExternalLink size={14} aria-hidden />} onClick={() => void api.openExternal(c.profileUrl)}>
            View on GameBanana
          </Button>
        )}
      </section>

      <div className="toolbar">
        <div className="search-box grow">
          <Search size={15} aria-hidden />
          <input className="input" type="search" aria-label="Search this collection" placeholder="Search this collection" value={text} onChange={(e) => setText(e.target.value)} />
        </div>
        <span className="muted small collection-count">
          {plural(usable.length, "mod")}
          {reading ? ", still reading…" : ""} · {have} in your library
          {chosen.length > 0 ? ` · ${chosen.length} selected` : ""}
        </span>
        <Button size="sm" disabled={shown.length === 0} onClick={() => setPicked(new Set(shown.map(keyOf)))}>
          Select all
        </Button>
        <Button size="sm" variant="ghost" disabled={chosen.length === 0} onClick={() => setPicked(new Set())}>
          Clear
        </Button>
        <Button
          variant="primary"
          size="sm"
          icon={<Download size={14} aria-hidden />}
          disabled={reading || targets.length === 0}
          busy={progress !== null}
          onClick={() => void download()}
        >
          {progress
            ? `Preparing ${progress.done}/${progress.total}…`
            : targets.length === 0 && !reading
              ? "All in your library"
              : chosen.length > 0
                ? `Download ${plural(targets.length, "selected mod")}`
                : `Download ${plural(targets.length, "mod")}`}
        </Button>
      </div>

      {outcome && (
        <div className="collection-outcome">
          <Notice tone={outcome.failed.length > 0 ? "warning" : "success"}>
            {plural(outcome.queued, "mod")} queued for download.
            {outcome.needChoice.length > 0 && ` ${plural(outcome.needChoice.length, "mod")} left for you to decide on ${outcome.needChoice.length === 1 ? "its" : "their"} own page (several files, a mature mod, or a file DCMM cannot unpack):`}
            {outcome.failed.length > 0 && ` The files of ${plural(outcome.failed.length, "mod")} could not be loaded: ${outcome.failed.map((m) => m.name).join(", ")}.`}
          </Notice>
          {outcome.needChoice.length > 0 && (
            <div className="row wrap">
              {outcome.needChoice.map((m) => (
                <Button key={keyOf(m)} size="sm" onClick={() => showMod({ model: m.model, id: m.id })}>
                  {m.name}
                </Button>
              ))}
            </div>
          )}
        </div>
      )}

      {other > 0 && !reading && (
        <p className="faint small">
          {plural(other, "item")} of this collection {other === 1 ? "is" : "are"} not listed: DCMM installs mods, sounds and works in progress for Deadlock only.
        </p>
      )}
      {itemsError && (
        <Notice tone="warning" actions={<Button size="sm" onClick={() => setAttempt((n) => n + 1)}>Try again</Button>}>
          The collection could not be read to its end: {itemsError}
        </Notice>
      )}

      {shown.length === 0 ? (
        reading ? (
          <div className="row" style={{ justifyContent: "center", padding: 40 }}>
            <Spinner label="Reading the collection…" />
          </div>
        ) : (
          <Empty icon={<Layers size={30} aria-hidden />} title="No mods found">
            {needle ? "No mod in this collection matches your search." : "This collection holds nothing DCMM can install."}
          </Empty>
        )
      ) : (
        <div className="mod-grid">
          {shown.map((mod) => (
            <div key={keyOf(mod)} className={`collection-item${picked.has(keyOf(mod)) ? " picked" : ""}`}>
              <label className="collection-pick" title={inLibrary(mod) ? "Already in your library" : "Select for download"}>
                <input type="checkbox" checked={picked.has(keyOf(mod))} onChange={() => toggle(mod)} aria-label={`Select ${mod.name}`} />
              </label>
              <ModCard mod={mod} nsfwMode={nsfwMode} />
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
