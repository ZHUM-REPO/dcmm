import { ChevronLeft, ChevronRight, Music, Package, RefreshCw, Search, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { ModCard } from "../components/ModCard";
import { Button, Empty, PageHead, Spinner } from "../components/ui";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { useAsync, useDebounced } from "../lib/hooks";
import type { GbCategory, GbModel, GbSort } from "../lib/types";
import { useApp } from "../store/app";

const PER_PAGE = 24;

const SORTS: { value: GbSort; label: string }[] = [
  { value: "default", label: "Recently active" },
  { value: "newest", label: "Newest" },
  { value: "updated", label: "Last Updated" },
  { value: "likes", label: "Most liked" },
  { value: "views", label: "Most viewed" },
];

export function Browse() {
  const intent = useApp((s) => s.browseIntent);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);

  const [model, setModel] = useState<GbModel>(intent?.model ?? "Mod");
  const [searchText, setSearchText] = useState(intent?.search ?? "");
  const [sort, setSort] = useState<GbSort>("default");
  const [rootId, setRootId] = useState<number | null>(null);
  const [subId, setSubId] = useState<number | null>(null);
  const [page, setPage] = useState(1);
  const typed = useDebounced(searchText.trim(), 450);
  // A single letter matches nearly everything; wait for a second one.
  const search = typed.length >= 2 ? typed : "";

  // Another page asked to search for something (e.g. "find skins for Haze").
  useEffect(() => {
    if (!intent) return;
    setModel(intent.model);
    setSearchText(intent.search);
    setRootId(null);
    setSubId(null);
    setPage(1);
    useApp.setState({ browseIntent: null });
  }, [intent]);

  const categories = useAsync<GbCategory[]>(() => api.gbCategories(model), [model], "categories");
  const root = useMemo(() => categories.data?.find((c) => c.id === rootId) ?? null, [categories.data, rootId]);
  const categoryId = subId ?? rootId;

  const results = useAsync(
    () => api.gbList({ model, page, perPage: PER_PAGE, sort, categoryId, search: search || null }),
    [model, page, sort, categoryId, search],
    "browse",
  );

  const reset = (change: () => void) => {
    change();
    setPage(1);
  };

  const records = (results.data?.records ?? []).filter((m) => !(m.nsfw && nsfwMode === "hide"));
  const total = results.data?.total ?? 0;
  const pages = Math.max(1, Math.ceil(total / (results.data?.perPage || PER_PAGE)));
  const hiddenCount = (results.data?.records.length ?? 0) - records.length;

  return (
    <div className="page-inner">
      <PageHead
        title="Mods Store"
        sub="Browse everything the Deadlock community has published on GameBanana."
        actions={
          <div className="tabs" role="tablist" aria-label="Section">
            {(
              [
                { value: "Mod", label: "Mods", icon: <Package size={15} aria-hidden /> },
                { value: "Sound", label: "Sounds", icon: <Music size={15} aria-hidden /> },
              ] as const
            ).map((tab) => (
              <button
                key={tab.value}
                type="button"
                role="tab"
                aria-selected={model === tab.value}
                className={`tab${model === tab.value ? " active" : ""}`}
                onClick={() =>
                  reset(() => {
                    setModel(tab.value);
                    setRootId(null);
                    setSubId(null);
                  })
                }
              >
                {tab.icon}
                {tab.label}
              </button>
            ))}
          </div>
        }
      />

      <div className="toolbar">
        <div className="search-box grow">
          <Search size={15} aria-hidden />
          <input
            className="input"
            type="search"
            placeholder={`Search ${model === "Mod" ? "mods" : "sounds"} or authors`}
            aria-label="Search GameBanana"
            value={searchText}
            onChange={(e) => reset(() => setSearchText(e.target.value))}
          />
          {searchText && (
            <button type="button" className="search-clear" aria-label="Clear search" onClick={() => reset(() => setSearchText(""))}>
              <X size={14} aria-hidden />
            </button>
          )}
        </div>
        <select
          className="input"
          aria-label="Category"
          value={rootId ?? ""}
          disabled={categories.loading || !categories.data?.length}
          onChange={(e) =>
            reset(() => {
              setRootId(e.target.value ? Number(e.target.value) : null);
              setSubId(null);
            })
          }
        >
          <option value="">All Categories</option>
          {(categories.data ?? []).map((c) => (
            <option key={c.id} value={c.id}>
              {c.name} ({c.count})
            </option>
          ))}
        </select>
        {root && root.children.length > 0 && (
          <select
            className="input"
            aria-label={`${root.name} sub-category`}
            value={subId ?? ""}
            onChange={(e) => reset(() => setSubId(e.target.value ? Number(e.target.value) : null))}
          >
            <option value="">All of {root.name}</option>
            {root.children.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name} ({c.count})
              </option>
            ))}
          </select>
        )}
        <div className="toolbar-end">
          <select className="input" aria-label="Sort order" value={sort} onChange={(e) => reset(() => setSort(e.target.value as GbSort))}>
            {SORTS.map((s) => (
              <option key={s.value} value={s.value}>
                {s.label}
              </option>
            ))}
          </select>
          <Button icon={<RefreshCw size={15} aria-hidden className={results.loading ? "spin" : undefined} />} title="Load this list again" aria-label="Refresh" disabled={results.loading} onClick={results.reload} />
        </div>
      </div>

      {results.loading && !results.data ? (
        <Spinner label="Loading from GameBanana…" />
      ) : results.error ? (
        <Empty title="GameBanana could not be reached" actions={<Button onClick={results.reload}>Try again</Button>}>
          {results.error}
        </Empty>
      ) : records.length === 0 ? (
        <Empty title="Nothing found">
          {search ? `No ${model === "Mod" ? "mods" : "sounds"} match "${search}".` : "This category is empty."}
          {hiddenCount > 0 && ` ${plural(hiddenCount, "mature result")} hidden by your settings.`}
        </Empty>
      ) : (
        <>
          <div className={`mod-grid${results.loading ? " loading" : ""}`}>
            {records.map((mod) => (
              <ModCard key={`${mod.model}-${mod.id}`} mod={mod} />
            ))}
          </div>
          <div className="pager">
            <Button size="sm" icon={<ChevronLeft size={15} aria-hidden />} disabled={page <= 1 || results.loading} onClick={() => setPage(page - 1)}>
              Previous
            </Button>
            <span className="muted">
              Page {page} of {pages} · {plural(total, "result")}
              {hiddenCount > 0 && ` · ${hiddenCount} hidden (NSFW)`}
            </span>
            <Button size="sm" disabled={page >= pages || results.loading} onClick={() => setPage(page + 1)}>
              Next <ChevronRight size={15} aria-hidden />
            </Button>
          </div>
        </>
      )}
    </div>
  );
}
