// The Mods Store with another site than GameBanana.

import { ChevronLeft, ChevronRight, ExternalLink, LayoutGrid, List, RefreshCw, RotateCcw, Search, Settings, X } from "lucide-react";
import { useEffect } from "react";
import { api } from "../lib/api";
import { plural, timeAgo } from "../lib/format";
import { useAsync, useDebounced } from "../lib/hooks";
import { usePlace } from "../lib/place";
import { siteHost } from "../lib/sites";
import type { NsfwMode, Site, SiteFound } from "../lib/types";
import { useApp } from "../store/app";
import { SiteIcon } from "./ModSources";
import { NsfwList, type NsfwChoice } from "./NsfwList";
import { SiteCard } from "./SiteCard";
import { Button, Empty, Notice, Progress, Spinner } from "./ui";

const PER_PAGE = 24;
const AS_CHOICE = { shown: "show", hidden: "hide", only: "only" } as const;
const AS_SEARCH = { show: "shown", hide: "hidden", only: "only" } as const;

/** `site` stays the same one: the page makes a new list for another. */
export function SiteStore({ site }: { site: Site }) {
  const view = useApp((s) => s.siteView);
  const setSiteView = useApp((s) => s.setSiteView);
  const readSite = useApp((s) => s.readSite);
  const openSettings = useApp((s) => s.openSettings);
  const reading = useApp((s) => s.siteReading[site.key]);
  const busy = useApp((s) => !!s.busy[`site:${site.key}`]);
  const setting = useApp((s) => s.settings.nsfwMode);
  const storeView = useApp((s) => s.storeView);
  const setStoreView = useApp((s) => s.setStoreView);
  const typed = useDebounced(view.text.trim(), 250);
  const text = view.text.trim() === "" ? "" : typed;
  const nsfw = view.nsfw ?? (setting === "hide" ? "hidden" : "shown");
  // Shown although the settings leave NSFW out: at least blurred.
  const nsfwMode: NsfwMode = setting === "hide" ? "blur" : setting;
  const search = { text, hero: view.hero, category: view.category, nsfw, order: view.order };
  const results = useAsync<SiteFound>(() => api.siteMods(site.key, search, (view.page - 1) * PER_PAGE, PER_PAGE), [site.key, site.readAt, JSON.stringify(search), view.page], "mods of a site");
  const found = results.data;
  const pages = Math.max(1, Math.ceil((found?.total ?? 0) / PER_PAGE));
  // A list that became shorter can have fewer pages than the one looked at.
  useEffect(() => {
    if (found && view.page > pages) setSiteView({ page: pages });
  }, [found, view.page, pages, setSiteView]);
  usePlace(["site", site.key, JSON.stringify(search), view.page].join("|"), found, 0);
  const changed = view.text !== "" || view.hero !== null || view.category !== null || view.order !== "newest" || view.nsfw !== null;
  const reset = () => setSiteView({ text: "", hero: null, category: null, order: "newest", nsfw: null });
  const choice: NsfwChoice = AS_CHOICE[nsfw];

  return (
    <>
      <div className="site-head">
        <SiteIcon site={site} size={42} />
        <div className="grow">
          <p>
            <strong>{site.name}</strong> <span className="muted small">{siteHost(site)}</span>
          </p>
          <p className="muted small">
            Nobody checks what this site offers.{site.trusted ? " You said DCMM need not ask before it installs a mod from here." : " DCMM asks before it installs a mod from here."}
          </p>
        </div>
        {site.homepage && (
          <Button size="sm" variant="ghost" icon={<ExternalLink size={14} aria-hidden />} title={`Opens in your browser: ${site.homepage}`} onClick={() => void api.openExternal(site.homepage as string)}>
            Its website
          </Button>
        )}
        <Button size="sm" variant="ghost" icon={<Settings size={14} aria-hidden />} onClick={() => openSettings("sources")}>
          Mod sources
        </Button>
      </div>

      <div className="toolbar">
        <div className="search-box grow">
          <Search size={15} aria-hidden />
          <input className="input" type="search" placeholder="Search names, authors and tags" aria-label={`Search ${site.name}`} value={view.text} onChange={(e) => setSiteView({ text: e.target.value })} />
          {view.text && (
            <button type="button" className="search-clear" aria-label="Clear search" onClick={() => setSiteView({ text: "" })}>
              <X size={14} aria-hidden />
            </button>
          )}
        </div>
        <select className="input" aria-label="Category" value={view.category ?? ""} disabled={!found?.categories.length} onChange={(e) => setSiteView({ category: e.target.value || null })}>
          <option value="">All Categories</option>
          {found?.categories.map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
        <select className="input" aria-label="Hero" value={view.hero ?? ""} disabled={!found?.heroes.length} onChange={(e) => setSiteView({ hero: e.target.value || null })}>
          <option value="">All heroes</option>
          {found?.heroes.map((h) => (
            <option key={h}>{h}</option>
          ))}
        </select>
        <div className="toolbar-end">
          <select className="input" aria-label="Sort order" value={view.order} onChange={(e) => setSiteView({ order: e.target.value as typeof view.order })}>
            <option value="newest">Last updated</option>
            <option value="name">Name (A to Z)</option>
          </select>
          <NsfwList value={choice} blurred={nsfwMode === "blur"} onChange={(next) => setSiteView({ nsfw: AS_SEARCH[next] })} />
          {changed && (
            <Button icon={<RotateCcw size={15} aria-hidden />} title="Back to all categories and heroes, the usual order and no search" onClick={reset}>
              Reset
            </Button>
          )}
          <div className="view-toggle" role="group" aria-label="View">
            <button type="button" className={storeView === "grid" ? "active" : ""} aria-pressed={storeView === "grid"} aria-label="Grid view" title="Grid view" onClick={() => setStoreView("grid")}>
              <LayoutGrid size={15} aria-hidden />
            </button>
            <button type="button" className={storeView === "list" ? "active" : ""} aria-pressed={storeView === "list"} aria-label="List view" title="List view" onClick={() => setStoreView("list")}>
              <List size={15} aria-hidden />
            </button>
          </div>
          <Button
            icon={<RefreshCw size={15} aria-hidden className={busy ? "spin" : undefined} />}
            title={site.readAt === null ? "Read the site's list" : `Read the site's list again (read ${timeAgo(site.readAt)})`}
            aria-label="Read the list again"
            disabled={busy}
            onClick={() => void readSite(site.key)}
          />
        </div>
      </div>

      {busy && (
        <div className="site-reading small muted" role="status">
          <span>{reading ? `Reading the site's list: ${reading.read} of ${reading.of}` : "Reading the site's list…"}</span>
          <Progress value={reading ? reading.read / Math.max(1, reading.of) : null} />
        </div>
      )}
      {!busy && site.problem && (
        <Notice
          tone="warning"
          actions={
            <Button size="sm" onClick={() => void readSite(site.key)}>
              Try again
            </Button>
          }
        >
          The site's list could not be read: {site.problem}
          {site.readAt !== null && ` This is the list from ${timeAgo(site.readAt)}.`}
        </Notice>
      )}

      {!found ? (
        results.error ? (
          <Empty title="The list could not be opened" actions={<Button onClick={results.reload}>Try again</Button>}>
            {results.error}
          </Empty>
        ) : (
          !busy && <Spinner label="Opening the list…" />
        )
      ) : found.mods.length === 0 ? (
        !(busy && site.readAt === null) && (
          <Empty title="Nothing found" actions={changed ? <Button onClick={reset}>Show everything</Button> : undefined}>
            {site.mods === 0 ? "The site's list is empty." : "None of the site's mods match."}
            {found.unsaid > 0 && ` ${plural(found.unsaid, "mod")} left out because the site does not say whether ${found.unsaid === 1 ? "it is" : "they are"} NSFW: choose "NSFW Shown" above to list ${found.unsaid === 1 ? "it" : "them"}.`}
          </Empty>
        )
      ) : (
        <>
          <div className={`mod-grid${storeView === "list" ? " as-list" : ""}${results.loading ? " loading" : ""}`}>
            {found.mods.map((mod) => (
              <SiteCard key={mod.id} site={site} mod={mod} nsfwMode={nsfwMode} />
            ))}
          </div>
          <div className="pager">
            <Button size="sm" icon={<ChevronLeft size={15} aria-hidden />} disabled={view.page <= 1 || results.loading} onClick={() => setSiteView({ page: view.page - 1 })}>
              Previous
            </Button>
            <span className="muted">
              Page {view.page} of {pages} · {plural(found.total, "result")}
              {found.unsaid > 0 && (
                <span title="The site does not say whether they are NSFW"> · {found.unsaid} left out</span>
              )}
            </span>
            <Button size="sm" disabled={view.page >= pages || results.loading} onClick={() => setSiteView({ page: view.page + 1 })}>
              Next <ChevronRight size={15} aria-hidden />
            </Button>
          </div>
        </>
      )}
    </>
  );
}
