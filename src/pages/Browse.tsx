import { Bookmark, ChevronLeft, ChevronRight, Eye, EyeOff, Hammer, Map as MapIcon, Music, Package, RefreshCw, RotateCcw, Search, X } from "lucide-react";
import { useEffect, useMemo } from "react";
import { ModCard } from "../components/ModCard";
import { Button, Empty, Notice, PageHead, Spinner } from "../components/ui";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { useAsync, useDebounced } from "../lib/hooks";
import type { GbCategory, GbPage, GbSort, NsfwMode } from "../lib/types";
import { DEFAULT_STORE_FILTERS, useApp, type Favorite } from "../store/app";

const PER_PAGE = 24;

const SORTS: { value: GbSort; label: string }[] = [
  { value: "default", label: "Recently active" },
  { value: "newest", label: "Newest" },
  { value: "updated", label: "Last Updated" },
  { value: "likes", label: "Most liked" },
  { value: "views", label: "Most viewed" },
  { value: "downloads", label: "Most downloaded" },
];

/** The saved favorites as a page of the store: same search, category and
 *  order as the live list, worked out here because nothing has to be fetched. */
function favoritesPage(
  favorites: Favorite[],
  q: { model: string; search: string; root: GbCategory | null; subName: string | null; sort: GbSort; page: number },
): GbPage {
  const needle = q.search.toLowerCase();
  const list = favorites.filter((f) => {
    if (f.model !== q.model) return false;
    if (needle && !f.name.toLowerCase().includes(needle)) return false;
    if (q.root && f.rootCategory !== q.root.name) return false;
    if (q.subName && f.category !== q.subName && f.hero !== q.subName) return false;
    return true;
  });
  const by = (value: (f: Favorite) => number) => list.sort((a, b) => value(b) - value(a));
  if (q.sort === "newest") by((f) => f.dateAdded);
  else if (q.sort === "updated") by((f) => f.dateUpdated || f.dateModified);
  else if (q.sort === "likes") by((f) => f.likes);
  // A saved favorite carries no download count; views are the closest.
  else if (q.sort === "views" || q.sort === "downloads") by((f) => f.views);
  else by((f) => f.savedAt);
  const start = (q.page - 1) * PER_PAGE;
  return { records: list.slice(start, start + PER_PAGE), total: list.length, page: q.page, perPage: PER_PAGE, isComplete: start + PER_PAGE >= list.length, fullText: false };
}

export function Browse() {
  // Everything the store shows lives in the app's state, so leaving the page
  // and coming back finds the same section, search, category, order and page.
  const filters = useApp((s) => s.storeFilters);
  const setFilters = useApp((s) => s.setStoreFilters);
  const resetFilters = useApp((s) => s.resetStoreFilters);
  const defaultNsfw = useApp((s) => s.settings.nsfwMode);
  const favorites = useApp((s) => s.favorites);
  const refreshFavorites = useApp((s) => s.refreshFavorites);
  const mapsTab = useApp((s) => s.settings.storeMapsTab);
  const { model, searchText, sort, page } = filters;
  // The Maps tab exists only while its setting is on.
  const maps = filters.maps && mapsTab && model === "Mod";

  // Typing waits for a pause. An emptied field (Reset, the clear button, a
  // hero's category) counts at once, or the old text would be searched once
  // more together with the new category and order.
  const typed = useDebounced(searchText.trim(), 450);
  // A single letter matches nearly everything; wait for a second one.
  const search = searchText.trim() === "" ? "" : typed.length >= 2 ? typed : "";

  const categories = useAsync<GbCategory[]>(() => api.gbCategories(model), [model], "categories");
  // Maps are GameBanana's "Maps" category of the Mods section.
  const mapsCategory = useMemo(() => categories.data?.find((c) => c.name.trim().toLowerCase() === "maps") ?? null, [categories.data]);
  const rootId = maps ? (mapsCategory?.id ?? null) : filters.rootId;
  const subId = maps ? null : filters.subId;
  const root = useMemo(() => categories.data?.find((c) => c.id === rootId) ?? null, [categories.data, rootId]);
  const categoryId = subId ?? rootId;

  // A remembered category that GameBanana no longer has would filter
  // everything away without showing why.
  useEffect(() => {
    if (!categories.data || rootId === null || maps) return;
    const found = categories.data.find((c) => c.id === rootId);
    if (!found) setFilters({ rootId: null, subId: null, page: 1 });
    else if (subId !== null && !found.children.some((c) => c.id === subId)) setFilters({ subId: null, page: 1 });
  }, [categories.data, rootId, subId, setFilters]);

  const onlyFavorites = filters.favorites;
  const live = useAsync(
    // Favorites are already here: nothing is asked from GameBanana for them.
    // The Maps tab waits until the Maps category is known.
    () =>
      onlyFavorites || (maps && categoryId === null)
        ? Promise.resolve(null)
        : api.gbList({ model, page, perPage: PER_PAGE, sort, categoryId, search: search || null }),
    [model, page, sort, categoryId, search, onlyFavorites, maps],
    "browse",
  );
  const subName = root?.children.find((c) => c.id === subId)?.name ?? null;
  const saved = useMemo(
    () => (onlyFavorites ? favoritesPage(favorites, { model, search, root, subName, sort, page }) : null),
    [onlyFavorites, favorites, model, search, root, subName, sort, page],
  );
  const results = onlyFavorites ? { ...live, data: saved, loading: false, error: null } : live;
  // In the Maps tab only saved maps count; elsewhere everything of the section.
  const favoriteCount = favorites.filter((f) => f.model === model && (!maps || f.rootCategory === mapsCategory?.name)).length;

  // What GameBanana just listed is newer than the copy saved with a favorite.
  useEffect(() => {
    if (live.data) refreshFavorites(live.data.records);
  }, [live.data, refreshFavorites]);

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
  const changed =
    searchText !== "" ||
    sort !== DEFAULT_STORE_FILTERS.sort ||
    (!maps && (rootId !== null || subId !== null)) ||
    filters.nsfw !== null ||
    onlyFavorites;
  const nsfwLabel = nsfwMode === "hide" ? "NSFW hidden" : nsfwMode === "blur" ? "NSFW blurred" : "NSFW shown";
  const noun = maps ? "map" : model === "Mod" ? "mod" : model === "Sound" ? "sound" : "work in progress";
  const tabs = [
    { key: "mods", model: "Mod", maps: false, label: "Mods", icon: <Package size={15} aria-hidden /> },
    { key: "sounds", model: "Sound", maps: false, label: "Sounds", icon: <Music size={15} aria-hidden /> },
    { key: "wips", model: "Wip", maps: false, label: "Works in progress", icon: <Hammer size={15} aria-hidden /> },
    ...(mapsTab ? [{ key: "maps", model: "Mod", maps: true, label: "Maps", icon: <MapIcon size={15} aria-hidden /> } as const] : []),
  ] as const;

  return (
    <div className="page-inner">
      <PageHead
        title="Mods Store"
        sub="Browse everything the Deadlock community has published on GameBanana."
        actions={
          <div className="tabs" role="tablist" aria-label="Section">
            {tabs.map((tab) => {
              const selected = model === tab.model && maps === tab.maps;
              return (
                <button
                  key={tab.key}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  className={`tab${selected ? " active" : ""}`}
                  onClick={() => change({ model: tab.model, maps: tab.maps, rootId: null, subId: null })}
                >
                  {tab.icon}
                  {tab.label}
                </button>
              );
            })}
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
        {!maps && (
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
        )}
        {!maps && root && root.children.length > 0 && (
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
            className="favorites-filter"
            icon={<Bookmark size={15} aria-hidden fill={onlyFavorites ? "currentColor" : "none"} />}
            aria-pressed={onlyFavorites}
            title={
              onlyFavorites
                ? "Only your favorites are shown. Click to show everything again."
                : "Show only the mods you saved with the bookmark on their card"
            }
            onClick={() => change({ favorites: !onlyFavorites })}
          >
            Favorites{favoriteCount > 0 ? ` (${favoriteCount})` : ""}
          </Button>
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

      {model === "Wip" && (
        <p className="faint small">
          Works in progress are unfinished mods their authors show early. Only some have a file to download; the card says how far
          along each one is.
        </p>
      )}
      {maps && categories.data && !mapsCategory ? (
        <Empty title="No Maps category">GameBanana lists no "Maps" category for Deadlock right now, so there is nothing to show here.</Empty>
      ) : results.loading && !results.data ? (
        <Spinner label="Loading from GameBanana…" />
      ) : results.error ? (
        <Empty title="GameBanana could not be reached" actions={<Button onClick={results.reload}>Try again</Button>}>
          {results.error}
        </Empty>
      ) : records.length === 0 ? (
        <Empty
          title={onlyFavorites && favoriteCount === 0 ? "No favorites yet" : "Nothing found"}
          actions={
            onlyFavorites ? (
              <Button onClick={() => change({ favorites: false })}>Show the whole store</Button>
            ) : search && categoryId !== null ? (
              <Button onClick={() => change({ rootId: null, subId: null })}>Search all categories</Button>
            ) : hiddenCount > 0 && page < pages ? (
              <Button onClick={() => setFilters({ page: page + 1 })}>Next page</Button>
            ) : page > 1 ? (
              <Button onClick={() => setFilters({ page: 1 })}>Back to the first page</Button>
            ) : undefined
          }
        >
          {onlyFavorites && total === 0 && hiddenCount === 0
            ? favoriteCount === 0
              ? `No favorites yet. The bookmark on a ${noun}'s card, or "Add to favorites" on its page, saves it here.`
              : "None of your favorites match this search, category or section."
            : search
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
