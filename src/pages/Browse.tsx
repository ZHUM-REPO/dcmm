import { Bookmark, ChevronLeft, ChevronRight, Eye, EyeOff, Hammer, Layers, LayoutGrid, List, Map as MapIcon, Music, Package, RefreshCw, RotateCcw, Search, SlidersHorizontal, X } from "lucide-react";
import { useEffect, useMemo, useRef } from "react";
import { AuthorHeader } from "../components/AuthorHeader";
import { Collections } from "./Collections";
import { ModCard } from "../components/ModCard";
import { Button, Empty, Notice, PageHead, Spinner } from "../components/ui";
import { api } from "../lib/api";
import { formatDate, plural } from "../lib/format";
import { useAsync, useDebounced } from "../lib/hooks";
import { SORTS } from "../lib/storeSorts";
import { DATE_PERIODS, NO_NARROWING, dateActive, dateRange, dayStart, effectiveNarrowing, includedCategory, keeps, narrowingCount, type DateFilter, type DatePeriod, type Narrowing } from "../lib/storeFilter";
import type { GbCategory, GbPage, GbQuery, GbSort, GbSummary, NsfwMode } from "../lib/types";
import { useVeil } from "../lib/useMature";
import { useApp, type Favorite } from "../store/app";

const PER_PAGE = 24;

/** GameBanana's list is read in pages of this size while DCMM filters it. */
const SCAN_PER_PAGE = 50;
/** How many of those pages one step ("Load more") may read. */
const SCAN_PAGES_PER_STEP = 6;

/** A page of results, with how far DCMM looked when it filtered the list itself. */
/** Where the store's list was scrolled to, and for which list, so that
 *  coming back to the store puts it there again. */
let leftAt = { key: "", top: 0 };

type StorePage = GbPage & { scan?: { looked: number; done: boolean }; more?: boolean };

/** Continuous scrolling: the list from its start through page `upTo`, as one
 *  page. Pages read before come from the list cache. */
async function readThrough(query: GbQuery, upTo: number): Promise<StorePage> {
  const records: GbSummary[] = [];
  const seen = new Set<string>();
  let last: GbPage | null = null;
  for (let apiPage = 1; apiPage <= upTo; apiPage++) {
    last = await api.gbList({ ...query, page: apiPage });
    for (const mod of last.records) {
      // The list moves while it is read: a mod can turn up on two pages.
      const key = `${mod.model}-${mod.id}`;
      if (seen.has(key)) continue;
      seen.add(key);
      records.push(mod);
    }
    if (last.isComplete || last.records.length === 0) break;
  }
  const more = !!last && !last.isComplete && last.records.length > 0;
  return { records, total: last?.total ?? 0, page: 1, perPage: query.perPage ?? PER_PAGE, isComplete: !more, fullText: !!last?.fullText, more };
}

/** Invisible mark near the end of the list: asks for more when it scrolls into view. */
function EndOfList({ active, onReach }: { active: boolean; onReach: () => void }) {
  const mark = useRef<HTMLDivElement>(null);
  const reach = useRef(onReach);
  reach.current = onReach;
  useEffect(() => {
    const element = mark.current;
    if (!active || !element) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) reach.current();
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [active]);
  return <div ref={mark} className="end-of-list" aria-hidden />;
}

/** Reads GameBanana's list page by page and keeps what the filters let through,
 *  until `wanted` mods are found, `maxPages` pages were read, or the list ends. */
async function scanList(
  query: GbQuery,
  wanted: number,
  maxPages: number,
  keep: (mod: GbSummary) => boolean,
  pastTheEnd: ((mod: GbSummary) => boolean) | null,
): Promise<StorePage> {
  const found: GbSummary[] = [];
  let looked = 0;
  let total = 0;
  let fullText = false;
  let done = false;
  for (let apiPage = 1; apiPage <= maxPages && found.length < wanted; apiPage++) {
    const part = await api.gbList({ ...query, page: apiPage, perPage: SCAN_PER_PAGE });
    total = part.total;
    fullText = part.fullText;
    for (const mod of part.records) {
      // In an order by date, nothing after this mod can match any more.
      if (pastTheEnd?.(mod)) {
        done = true;
        break;
      }
      looked += 1;
      if (keep(mod)) found.push(mod);
    }
    if (done || part.records.length === 0 || apiPage * SCAN_PER_PAGE >= part.total) {
      done = true;
      break;
    }
  }
  // More were found than asked for: the rest shows with the next step.
  if (found.length > wanted) done = false;
  return { records: found.slice(0, wanted), total, page: 1, perPage: wanted, isComplete: done, fullText, scan: { looked, done } };
}

/** The saved favorites as a page of the store: same search, category and
 *  order as the live list, worked out here because nothing has to be fetched. */
function favoritesPage(
  favorites: Favorite[],
  q: { model: string; search: string; root: GbCategory | null; subName: string | null; sort: GbSort; page: number; keep: (mod: GbSummary) => boolean; scrolling: boolean; author: { id: number; name: string } | null },
): StorePage {
  const needle = q.search.toLowerCase();
  const list = favorites.filter((f) => {
    if (f.model !== q.model || !q.keep(f)) return false;
    // A favorite saved before 0.13.0 has no author id: its name decides.
    if (q.author && (f.authorId ? f.authorId !== q.author.id : f.author !== q.author.name)) return false;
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
  else if (q.sort === "comments") by((f) => f.comments ?? 0);
  else if (q.sort === "oldest") list.sort((a, b) => a.dateAdded - b.dateAdded);
  else if (q.sort === "name") list.sort((a, b) => a.name.localeCompare(b.name));
  else if (q.sort === "nameReverse") list.sort((a, b) => b.name.localeCompare(a.name));
  // "Latest comment" is not known for a saved favorite: most recently saved first, like the default.
  else by((f) => f.savedAt);
  if (q.scrolling) {
    const shown = q.page * PER_PAGE;
    return { records: list.slice(0, shown), total: list.length, page: 1, perPage: PER_PAGE, isComplete: shown >= list.length, fullText: false, more: shown < list.length };
  }
  const start = (q.page - 1) * PER_PAGE;
  return { records: list.slice(start, start + PER_PAGE), total: list.length, page: q.page, perPage: PER_PAGE, isComplete: start + PER_PAGE >= list.length, fullText: false };
}

/** One date filter: a period, or two days to pick. */
function DateChoice({ id, label, value, onChange }: { id: string; label: string; value: DateFilter; onChange: (value: DateFilter) => void }) {
  return (
    <div className="date-choice">
      <label htmlFor={`date-${id}`}>{label}</label>
      <select id={`date-${id}`} className="input" value={value.period} onChange={(e) => onChange({ ...value, period: e.target.value as DatePeriod })}>
        {DATE_PERIODS.map((p) => (
          <option key={p.value} value={p.value}>
            {p.label}
          </option>
        ))}
      </select>
      {value.period === "custom" && (
        <>
          <input type="date" className="input" aria-label={`${label} from`} value={value.from} max={value.to || undefined} onChange={(e) => onChange({ ...value, from: e.target.value })} />
          <span className="faint">to</span>
          <input type="date" className="input" aria-label={`${label} to`} value={value.to} min={value.from || undefined} onChange={(e) => onChange({ ...value, to: e.target.value })} />
        </>
      )}
    </div>
  );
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
  const scrolling = useApp((s) => s.settings.storeScrolling);
  const defaultSort = useApp((s) => s.settings.storeDefaultSort);
  const view = useApp((s) => s.storeView);
  const setView = useApp((s) => s.setStoreView);
  const { model, searchText, sort, page, author } = filters;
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
  // Filters GameBanana's list does not have: DCMM applies them itself.
  const narrow = filters.narrow;
  const heroNames = useMemo(
    () => (model === "Mod" ? (categories.data?.find((c) => c.name.trim().toLowerCase() === "skins")?.children.map((c) => c.name) ?? []) : []),
    [model, categories.data],
  );
  // Only the ticks that exist in this section count (see effectiveNarrowing).
  const effective = useMemo(
    () => effectiveNarrowing(narrow, categories.data ? categories.data.map((c) => c.name) : null, heroNames, maps),
    [narrow, categories.data, heroNames, maps],
  );
  const narrowKey = JSON.stringify(effective);
  const narrowing = narrowingCount(effective) > 0;
  const ticks = effective.categories.length + effective.heroes.length;
  // "Show only" needs the section's categories to ask GameBanana for the right one.
  const waitForCategories = narrow.mode === "include" && narrow.categories.length + narrow.heroes.length > 0 && !categories.data && !categories.error;
  // "Show only" ticks inside one category: GameBanana's list does that part.
  const included = useMemo(() => includedCategory(effective, categories.data ?? []), [effective, categories.data]);
  const apiCategoryId = categoryId ?? included?.id ?? null;
  // Nothing left for DCMM to filter: GameBanana's pages can be used as they are.
  const exactInclude = !!included?.exact && categoryId === null && narrowingCount(effective) === ticks;
  const scanning = narrowing && !exactInclude;
  const outdatedDay = useApp((s) => s.settings.outdatedBefore);
  const outdatedBefore = dayStart(outdatedDay);
  const keep = useMemo(() => {
    const now = Math.floor(Date.now() / 1000);
    return (mod: GbSummary) => keeps(mod, effective, outdatedBefore, now);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [narrowKey, outdatedBefore]);
  const live = useAsync<StorePage | null>(
    // Favorites are already here: nothing is asked from GameBanana for them.
    // The Maps tab waits until the Maps category is known.
    () => {
      if (onlyFavorites || (maps && categoryId === null) || waitForCategories) return Promise.resolve(null);
      const query = { model, page, perPage: PER_PAGE, sort, categoryId: apiCategoryId, search: search || null, authorId: author?.id ?? null, featured: filters.featured };
      if (!scanning) return scrolling ? readThrough(query, page) : api.gbList(query);
      // Newest first and "added since": the list can stop at the first older mod.
      const [addedFrom] = dateActive(effective.added) ? dateRange(effective.added, Math.floor(Date.now() / 1000)) : [null];
      const pastTheEnd = sort === "newest" && addedFrom !== null && !search ? (mod: GbSummary) => mod.dateAdded < addedFrom : null;
      return scanList(query, page * PER_PAGE, page * SCAN_PAGES_PER_STEP, keep, pastTheEnd);
    },
    [model, page, sort, apiCategoryId, search, onlyFavorites, maps, narrowKey, scanning, waitForCategories, outdatedBefore, scrolling, author?.id, filters.featured],
    "browse",
  );
  const subName = root?.children.find((c) => c.id === subId)?.name ?? null;
  const saved = useMemo(
    () => (onlyFavorites ? favoritesPage(favorites, { model, search, root, subName, sort, page, keep, scrolling, author }) : null),
    [onlyFavorites, favorites, model, search, root, subName, sort, page, keep, scrolling, author],
  );
  const results: { data: StorePage | null; loading: boolean; error: string | null; reload: () => void } = onlyFavorites
    ? { ...live, data: saved, loading: false, error: null }
    : live;
  const scan = !onlyFavorites ? (results.data?.scan ?? null) : null;
  // Continuous scrolling: whether the list goes on after what is shown.
  const more = scan ? !scan.done : !!results.data?.more;
  // How many were shown when more were last asked for. A step that added
  // nothing (filters that match rarely) is not repeated by itself.
  const askedAt = useRef(-1);

  // Coming back to the store (from a mod's author, the library, Settings ...)
  // puts the list where it was left, as long as it is still the same list.
  const listKey = [model, sort, categoryId ?? "", searchText, scrolling ? "" : page, author?.id ?? "", filters.featured, maps, onlyFavorites, narrowKey, filters.collections, useApp.getState().collectionsView.open ?? ""].join("|");
  const putBack = useRef(leftAt.key === listKey ? leftAt.top : 0);
  useEffect(() => {
    const scroller = document.querySelector<HTMLElement>("main.page");
    if (!scroller) return;
    const remember = () => {
      // Only once the list is in place: an empty page reports 0.
      if (putBack.current === 0) leftAt = { key: listKey, top: scroller.scrollTop };
    };
    scroller.addEventListener("scroll", remember, { passive: true });
    return () => scroller.removeEventListener("scroll", remember);
  }, [listKey]);
  useEffect(() => {
    if (putBack.current === 0 || !results.data) return;
    const top = putBack.current;
    const scroller = document.querySelector<HTMLElement>("main.page");
    // After the cards are laid out, so that the page is tall enough.
    const frame = requestAnimationFrame(() => {
      if (scroller) scroller.scrollTop = top;
      putBack.current = 0;
      leftAt = { key: listKey, top };
    });
    return () => cancelAnimationFrame(frame);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [results.data]);
  const setNarrow = (patch: Partial<Narrowing>) => change({ narrow: { ...narrow, ...patch } });
  const toggleName = (list: string[], name: string) => (list.includes(name) ? list.filter((n) => n !== name) : [...list, name]);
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

  const veil = useVeil(nsfwMode);
  const records = (results.data?.records ?? []).filter((m) => veil(m) !== "leftOut");
  const total = results.data?.total ?? 0;
  const pages = Math.max(1, Math.ceil(total / (results.data?.perPage || PER_PAGE)));
  const hiddenCount = (results.data?.records.length ?? 0) - records.length;
  // No name contained the text, so GameBanana's full-text results stand in.
  const fullText = !!results.data?.fullText && search !== "";
  // The page number is not a filter: turning pages offers no "Reset".
  const changed =
    searchText !== "" ||
    sort !== defaultSort ||
    (!maps && (rootId !== null || subId !== null)) ||
    filters.nsfw !== null ||
    onlyFavorites ||
    filters.featured ||
    narrowing;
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
        sub={author ? `Everything ${author.name} has published for Deadlock on GameBanana.` : "Browse everything the Deadlock community has published on GameBanana."}
        actions={
          <div className="tabs" role="tablist" aria-label="Section">
            {tabs.map((tab) => {
              const selected = !filters.collections && model === tab.model && maps === tab.maps;
              return (
                <button
                  key={tab.key}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  className={`tab${selected ? " active" : ""}`}
                  onClick={() => change({ model: tab.model, maps: tab.maps, rootId: null, subId: null, collections: false })}
                >
                  {tab.icon}
                  {tab.label}
                </button>
              );
            })}
            <button
              type="button"
              role="tab"
              aria-selected={filters.collections}
              className={`tab${filters.collections ? " active" : ""}`}
              onClick={() => {
                // A second click on the tab goes back from a collection to the list.
                if (filters.collections) useApp.getState().setCollectionsView({ open: null });
                change({ collections: true, author: null });
              }}
            >
              <Layers size={15} aria-hidden />
              Collections
            </button>
          </div>
        }
      />

      {filters.collections ? (
        <Collections nsfwMode={nsfwMode} />
      ) : (
        <>
      {author && (
        <AuthorHeader
          author={author}
          found={results.data && !scan && !onlyFavorites ? total : null}
          noun={noun}
          onBack={() => setFilters({ author: null, page: 1 })}
        />
      )}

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
            className="narrow-button"
            icon={<SlidersHorizontal size={15} aria-hidden />}
            aria-expanded={filters.narrowOpen}
            aria-pressed={narrowing || filters.featured}
            title="Leave out categories or heroes, hide outdated mods, or show only what was added or updated in a period"
            onClick={() => setFilters({ narrowOpen: !filters.narrowOpen })}
          >
            Filters{narrowing || filters.featured ? ` (${narrowingCount(effective) + (filters.featured ? 1 : 0)})` : ""}
          </Button>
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
          <div className="view-toggle" role="group" aria-label="View">
            <button type="button" className={view === "grid" ? "active" : ""} aria-pressed={view === "grid"} aria-label="Grid view" title="Grid view" onClick={() => setView("grid")}>
              <LayoutGrid size={15} aria-hidden />
            </button>
            <button type="button" className={view === "list" ? "active" : ""} aria-pressed={view === "list"} aria-label="List view" title="List view" onClick={() => setView("list")}>
              <List size={15} aria-hidden />
            </button>
          </div>
          <Button icon={<RefreshCw size={15} aria-hidden className={results.loading ? "spin" : undefined} />} title="Load this list again" aria-label="Refresh" disabled={results.loading} onClick={results.reload} />
        </div>
      </div>

      {filters.narrowOpen && (
        <section className="narrow-panel" aria-label="More filters">
          <div className="narrow-group">
            <h3>Show only</h3>
            <div className="narrow-picks pick-list">
              <label className={`pick${filters.featured ? " on" : ""}`} title="What GameBanana's staff picked as a featured submission">
                <input type="checkbox" checked={filters.featured} onChange={() => change({ featured: !filters.featured })} />
                Featured by GameBanana
              </label>
              <label className={`pick${narrow.nsfwOnly ? " on" : ""}`} title="What GameBanana marks as mature (it has a content rating)">
                <input
                  type="checkbox"
                  checked={narrow.nsfwOnly}
                  onChange={() =>
                    // Asking for mature mods only while they are hidden would show nothing: they show (blurred, if the setting says so).
                    change({ narrow: { ...narrow, nsfwOnly: !narrow.nsfwOnly }, ...(!narrow.nsfwOnly && nsfwMode === "hide" ? { nsfw: "show" as const } : {}) })
                  }
                />
                NSFW only
              </label>
            </div>
          </div>
          {!maps && ((categories.data?.length ?? 0) > 0 || heroNames.length > 0) && (
            <div className="narrow-group">
              <h3>Ticked categories and heroes</h3>
              <div className="pick-mode" role="radiogroup" aria-label="What the ticked categories and heroes do">
                <button type="button" role="radio" aria-checked={narrow.mode === "exclude"} className={narrow.mode === "exclude" ? "active" : ""} onClick={() => setNarrow({ mode: "exclude" })}>
                  Leave them out
                </button>
                <button type="button" role="radio" aria-checked={narrow.mode === "include"} className={narrow.mode === "include" ? "active" : ""} onClick={() => setNarrow({ mode: "include" })}>
                  Show only them
                </button>
              </div>
            </div>
          )}
          {!maps && (categories.data?.length ?? 0) > 0 && (
            <div className="narrow-group">
              <h3>{narrow.mode === "include" ? "Only these categories" : "Leave out categories"}</h3>
              <div className="pick-list">
                {(categories.data ?? []).map((c) => (
                  <label key={c.id} className={`pick${narrow.categories.includes(c.name) ? " on" : ""}`}>
                    <input type="checkbox" checked={narrow.categories.includes(c.name)} onChange={() => setNarrow({ categories: toggleName(narrow.categories, c.name) })} />
                    {c.name}
                  </label>
                ))}
              </div>
            </div>
          )}
          {heroNames.length > 0 && !maps && (
            <div className="narrow-group">
              <h3>{narrow.mode === "include" ? "Only these heroes" : "Leave out heroes"}</h3>
              <div className="pick-list pick-scroll">
                {heroNames.map((name) => (
                  <label key={name} className={`pick${narrow.heroes.includes(name) ? " on" : ""}`}>
                    <input type="checkbox" checked={narrow.heroes.includes(name)} onChange={() => setNarrow({ heroes: toggleName(narrow.heroes, name) })} />
                    {name}
                  </label>
                ))}
              </div>
            </div>
          )}
          <div className="narrow-group narrow-dates">
            <DateChoice id="added" label="Added" value={narrow.added} onChange={(added) => setNarrow({ added })} />
            <DateChoice id="updated" label="Updated" value={narrow.updated} onChange={(updated) => setNarrow({ updated })} />
            <label className={`pick${narrow.hideOutdated ? " on" : ""}`} title={`Not updated since ${outdatedDay}, the day of the last big game update (Settings > Mods Store).`}>
              <input type="checkbox" checked={narrow.hideOutdated} onChange={() => setNarrow({ hideOutdated: !narrow.hideOutdated })} />
              Hide outdated {noun === "work in progress" ? "works in progress" : `${noun}s`} (not updated since {formatDate(outdatedBefore ?? 0)})
            </label>
          </div>
          <p className="faint small">
            {narrow.mode === "include"
              ? "With \"Show only them\", a mod shows when its category or its hero is ticked. "
              : "With \"Leave them out\", a mod is left out when its category or its hero is ticked. "}
            GameBanana's list can filter by one category only, so for the rest DCMM reads the list page by page and leaves out what
            does not match; then the store shows "Load more" instead of page numbers.
          </p>
        </section>
      )}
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
            scan ? (
              <>
                {!scan.done && <Button onClick={() => setFilters({ page: page + 1 })}>Look further</Button>}
                <Button onClick={() => change({ narrow: { ...NO_NARROWING, mode: narrow.mode } })}>
                  Clear these filters
                </Button>
              </>
            ) : onlyFavorites ? (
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
          {scan
            ? scan.done
              ? `None of the ${plural(scan.looked, noun === "work in progress" ? "work" : noun)} DCMM looked at passes the filters in the Filters panel.`
              : `Nothing among the first ${scan.looked} passes the filters in the Filters panel. There are ${total} in this list.`
            : onlyFavorites && total === 0 && hiddenCount === 0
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
          <div className={`mod-grid${view === "list" ? " as-list" : ""}${results.loading && !scrolling ? " loading" : ""}`}>
            {records.map((mod) => (
              <ModCard key={`${mod.model}-${mod.id}`} mod={mod} nsfwMode={nsfwMode} showComments={sort === "comments" || sort === "latestComment"} />
            ))}
          </div>
          {scan ? (
            <div className="pager">
              <span className="muted">
                {plural(records.length, "result")} shown · looked at {scan.looked} of {total}
                {hiddenCount > 0 && ` · ${hiddenCount} hidden (NSFW)`}
                {scan.done && " · that is all of them"}
              </span>
              {!scan.done && (
                <Button size="sm" busy={results.loading} onClick={() => setFilters({ page: page + 1 })}>
                  Load more
                </Button>
              )}
            </div>
          ) : scrolling ? (
            <div className="pager">
              <span className="muted">
                {records.length} of {plural(total, "result")} shown
                {hiddenCount > 0 && ` · ${hiddenCount} hidden (NSFW)`}
                {!more && " · that is all of them"}
              </span>
              {more && (
                <Button size="sm" busy={results.loading} onClick={() => setFilters({ page: page + 1 })}>
                  Load more
                </Button>
              )}
            </div>
          ) : (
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
          )}
          {scrolling && (
            <EndOfList
              active={more && !results.loading && (page === 1 || askedAt.current !== records.length)}
              onReach={() => {
                askedAt.current = records.length;
                setFilters({ page: page + 1 });
              }}
            />
          )}
        </>
      )}
        </>
      )}
    </div>
  );
}
