import { ChevronLeft, ChevronRight, Eye, EyeOff, Music, Package, RefreshCw, RotateCcw, Search, X } from "lucide-react";
import { useEffect, useMemo } from "react";
import { ModCard } from "../components/ModCard";
import { Button, Empty, Notice, PageHead, Spinner } from "../components/ui";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { useAsync, useDebounced } from "../lib/hooks";
import type { GbCategory, GbSort, NsfwMode } from "../lib/types";
import { DEFAULT_STORE_FILTERS, useApp } from "../store/app";

const PER_PAGE = 24;

const SORTS: { value: GbSort; label: string }[] = [
  { value: "default", label: "Recently active" },
  { value: "newest", label: "Newest" },
  { value: "updated", label: "Last Updated" },
  { value: "likes", label: "Most liked" },
  { value: "views", label: "Most viewed" },
  { value: "downloads", label: "Most downloaded" },
];

export function Browse() {
  // Everything the store shows lives in the app's state, so leaving the page
  // and coming back finds the same section, search, category, order and page.
  const filters = useApp((s) => s.storeFilters);
  const setFilters = useApp((s) => s.setStoreFilters);
  const resetFilters = useApp((s) => s.resetStoreFilters);
  const defaultNsfw = useApp((s) => s.settings.nsfwMode);
  const { model, searchText, sort, rootId, subId, page } = filters;

  // Typing waits for a pause. An emptied field (Reset, the clear button, a
  // hero's category) counts at once, or the old text would be searched once
  // more together with the new category and order.
  const typed = useDebounced(searchText.trim(), 450);
  // A single letter matches nearly everything; wait for a second one.
  const search = searchText.trim() === "" ? "" : typed.length >= 2 ? typed : "";

  const categories = useAsync<GbCategory[]>(() => api.gbCategories(model), [model], "categories");
  const root = useMemo(() => categories.data?.find((c) => c.id === rootId) ?? null, [categories.data, rootId]);
  const categoryId = subId ?? rootId;

  // A remembered category that GameBanana no longer has would filter
  // everything away without showing why.
  useEffect(() => {
    if (!categories.data || rootId === null) return;
    const found = categories.data.find((c) => c.id === rootId);
    if (!found) setFilters({ rootId: null, subId: null, page: 1 });
    else if (subId !== null && !found.children.some((c) => c.id === subId)) setFilters({ subId: null, page: 1 });
  }, [categories.data, rootId, subId, setFilters]);

  const results = useAsync(
    () => api.gbList({ model, page, perPage: PER_PAGE, sort, categoryId, search: search || null }),
    [model, page, sort, categoryId, search],
    "browse",
  );

  /** A change of what is listed starts again at the first page. */
  const change = (patch: Parameters<typeof setFilters>[0]) => setFilters({ ...patch, page: 1 });

  // NSFW mods: the setting decides, the button in the toolbar overrides it
  // for the store until DCMM is closed.
  const visibleMode: NsfwMode = defaultNsfw === "hide" ? "blur" : defaultNsfw;
  const nsfwMode: NsfwMode = filters.nsfw === "hide" ? "hide" : filters.nsfw === "show" ? visibleMode : defaultNsfw;
  const toggleNsfw = () => {
    const next = nsfwMode === "hide" ? "show" : "hide";
    // Back at what the setting says: no override left to remember.
    const sameAsSetting = (next === "hide") === (defaultNsfw === "hide");
    setFilters({ nsfw: sameAsSetting ? null : next });
  };

  const records = (results.data?.records ?? []).filter((m) => !(m.nsfw && nsfwMode === "hide"));
  const total = results.data?.total ?? 0;
  const pages = Math.max(1, Math.ceil(total / (results.data?.perPage || PER_PAGE)));
  const hiddenCount = (results.data?.records.length ?? 0) - records.length;
  // No name contained the text, so GameBanana's full-text results stand in.
  const fullText = !!results.data?.fullText && search !== "";
  // The page number is not a filter: turning pages offers no "Reset".
  const changed = searchText !== "" || sort !== DEFAULT_STORE_FILTERS.sort || rootId !== null || subId !== null || filters.nsfw !== null;
  const nsfwLabel = nsfwMode === "hide" ? "NSFW hidden" : nsfwMode === "blur" ? "NSFW blurred" : "NSFW shown";
  const noun = model === "Mod" ? "mod" : "sound";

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
                onClick={() => change({ model: tab.value, rootId: null, subId: null })}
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
            placeholder={`Search ${noun} names`}
            aria-label="Search GameBanana"
            value={searchText}
            onChange={(e) => change({ searchText: e.target.value })}
          />
          {searchText && (
            <button type="button" className="search-clear" aria-label="Clear search" onClick={() => change({ searchText: "" })}>
              <X size={14} aria-hidden />
            </button>
          )}
        </div>
        <select
          className="input"
          aria-label="Category"
          value={rootId ?? ""}
          disabled={categories.loading || !categories.data?.length}
          onChange={(e) => change({ rootId: e.target.value ? Number(e.target.value) : null, subId: null })}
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
            onChange={(e) => change({ subId: e.target.value ? Number(e.target.value) : null })}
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
          <select className="input" aria-label="Sort order" value={sort} onChange={(e) => change({ sort: e.target.value as GbSort })}>
            {SORTS.map((s) => (
              <option key={s.value} value={s.value}>
                {s.label}
              </option>
            ))}
          </select>
          <Button
            icon={nsfwMode === "hide" ? <EyeOff size={15} aria-hidden /> : <Eye size={15} aria-hidden />}
            aria-pressed={nsfwMode !== "hide"}
            title={
              nsfwMode === "hide"
                ? "NSFW mods are left out of the store. Click to list them (blurred) until you close DCMM. The default is in Settings > Privacy & Content."
                : "NSFW mods are listed in the store. Click to leave them out until you close DCMM. The default is in Settings > Privacy & Content."
            }
            onClick={toggleNsfw}
          >
            {nsfwLabel}
          </Button>
          {changed && (
            <Button icon={<RotateCcw size={15} aria-hidden />} title="Back to all categories, the usual order and no search" onClick={resetFilters}>
              Reset
            </Button>
          )}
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
        <Empty
          title="Nothing found"
          actions={
            search && categoryId !== null ? (
              <Button onClick={() => change({ rootId: null, subId: null })}>Search all categories</Button>
            ) : hiddenCount > 0 && page < pages ? (
              <Button onClick={() => setFilters({ page: page + 1 })}>Next page</Button>
            ) : page > 1 ? (
              <Button onClick={() => setFilters({ page: 1 })}>Back to the first page</Button>
            ) : undefined
          }
        >
          {search
            ? categoryId !== null
              ? `No ${noun} name in this category contains "${search}".`
              : `No ${noun} matches "${search}".`
            : hiddenCount > 0
              ? "Everything on this page is hidden."
              : "This category is empty."}
          {hiddenCount > 0 && ` ${plural(hiddenCount, "NSFW result")} left out: the "NSFW hidden" button lists them.`}
        </Empty>
      ) : (
        <>
          {fullText && (
            <Notice tone="info">
              No {noun} name contains "{search}", so these are GameBanana's full-text results (descriptions and authors count too). They
              cannot be narrowed to a category, and "Most liked", "Most viewed" and "Most downloaded" all order them by GameBanana's
              popularity score.
            </Notice>
          )}
          <div className={`mod-grid${results.loading ? " loading" : ""}`}>
            {records.map((mod) => (
              <ModCard key={`${mod.model}-${mod.id}`} mod={mod} nsfwMode={nsfwMode} />
            ))}
          </div>
          <div className="pager">
            <Button size="sm" icon={<ChevronLeft size={15} aria-hidden />} disabled={page <= 1 || results.loading} onClick={() => setFilters({ page: page - 1 })}>
              Previous
            </Button>
            <span className="muted">
              Page {page} of {pages} · {plural(total, "result")}
              {hiddenCount > 0 && ` · ${hiddenCount} hidden (NSFW)`}
            </span>
            <Button size="sm" disabled={page >= pages || results.loading} onClick={() => setFilters({ page: page + 1 })}>
              Next <ChevronRight size={15} aria-hidden />
            </Button>
          </div>
        </>
      )}
    </div>
  );
}
