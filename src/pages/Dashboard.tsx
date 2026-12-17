import {
  ArrowRight,
  ChevronLeft,
  ChevronRight,
  CircleCheck,
  Clock,
  Dices,
  Download,
  ExternalLink,
  Eye,
  FolderOpen,
  Heart,
  Package,
  Plus,
  RefreshCw,
  Sparkles,
  TrendingUp,
  Users,
} from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { ModCard } from "../components/ModCard";
import { Button, Empty, Notice, PageHead, Spinner } from "../components/ui";
import { api, pickModFiles } from "../lib/api";
import { formatCount, plural, timeAgo } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import type { GbSummary, GbTopSub, Hero } from "../lib/types";
import { activeDownloads, updateCount, useApp } from "../store/app";

/** How many categories put their most liked mod into the large banner. */
const FEATURED = 6;
/** Mods per "Popular in ..." row. */
const ROW = 12;
/** How many categories get a row of their own. */
const SHELVES = 3;
/** Seconds before the banner moves on by itself. */
const ROTATE_SECONDS = 9;

/** What the banner says above a mod's name. */
type Pick = { mod: GbSummary; kicker: string; description?: string | null };

/** The large banner at the top: GameBanana's top mod of the week, then the
 *  most liked mods of the largest categories, one at a time. */
function Featured({ picks }: { picks: Pick[] }) {
  const mods = picks.map((p) => p.mod);
  const showMod = useApp((s) => s.showMod);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);
  const [index, setIndex] = useState(0);
  const [paused, setPaused] = useState(false);
  const count = mods.length;
  const current = mods[Math.min(index, count - 1)];
  const pick = picks[Math.min(index, count - 1)];

  useEffect(() => {
    if (paused || count < 2) return;
    const timer = window.setInterval(() => setIndex((i) => (i + 1) % count), ROTATE_SECONDS * 1000);
    return () => window.clearInterval(timer);
  }, [paused, count]);

  if (!current) return null;
  const veiled = current.nsfw && nsfwMode !== "show";
  const image = current.images[0] ?? current.thumbnail;
  const open = () => showMod({ model: current.model, id: current.id });
  const step = (by: number) => setIndex((i) => (i + by + count) % count);

  return (
    <section
      className="featured"
      aria-roledescription="carousel"
      aria-label="Most liked mods"
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}
      onFocus={() => setPaused(true)}
      onBlur={() => setPaused(false)}
    >
      <div className="featured-stage">
        {image && <img key={current.id} className={`featured-art${veiled ? " veiled" : ""}`} src={image} alt="" loading="lazy" />}
        <div className="featured-shade" aria-hidden />
        {count > 1 && (
          <>
            <button type="button" className="featured-arrow prev" aria-label="Previous mod" onClick={() => step(-1)}>
              <ChevronLeft size={18} aria-hidden />
            </button>
            <button type="button" className="featured-arrow next" aria-label="Next mod" onClick={() => step(1)}>
              <ChevronRight size={18} aria-hidden />
            </button>
          </>
        )}
        <div className="featured-text">
          <div className="featured-kicker">
            <Sparkles size={13} aria-hidden /> {pick.kicker}
          </div>
          <h2 className="featured-title">{current.name}</h2>
          {pick.description && <p className="featured-description">{pick.description}</p>}
          <div className="featured-by">
            By <strong>{current.author ?? "unknown"}</strong>
          </div>
          <div className="featured-meta">
            {(current.rootCategory ?? current.category) && <span className="featured-tag">{current.rootCategory ?? current.category}</span>}
            <span className="row-tight" title="Likes">
              <Heart size={13} aria-hidden /> {formatCount(current.likes)}
            </span>
            {current.views > 0 && (
              <span className="row-tight" title="Views">
                <Eye size={13} aria-hidden /> {formatCount(current.views)}
              </span>
            )}
          </div>
        </div>
        <button type="button" className="featured-view" onClick={open}>
          View Mod <ArrowRight size={15} aria-hidden />
        </button>
      </div>
      {count > 1 && (
        <div className="featured-tabs" role="tablist" aria-label="Featured mods">
          {mods.map((mod, i) => (
            <button
              key={mod.id}
              type="button"
              role="tab"
              aria-selected={i === index}
              className={`featured-tab${i === index ? " active" : ""}`}
              title={mod.name}
              onClick={() => setIndex(i)}
            >
              {picks[i].kicker.startsWith("Top mod of the week") ? "This week" : (mod.rootCategory ?? mod.category ?? "Mod")}
            </button>
          ))}
        </div>
      )}
    </section>
  );
}

/** A heading with a row of things that scrolls sideways. */
function Shelf({ icon, lead, accent, action, children }: { icon: ReactNode; lead: string; accent: string; action?: ReactNode; children: ReactNode }) {
  const track = useRef<HTMLDivElement>(null);
  const scroll = (direction: number) => {
    const el = track.current;
    if (el) el.scrollBy({ left: direction * Math.max(240, el.clientWidth * 0.8), behavior: "smooth" });
  };
  return (
    <section className="shelf">
      <div className="shelf-head">
        <h2 className="shelf-title">
          <span className="shelf-icon" aria-hidden>
            {icon}
          </span>
          {lead} <span className="shelf-accent">{accent}</span>
        </h2>
        <div className="row">
          <button type="button" className="shelf-arrow" aria-label={`Scroll ${lead} ${accent} back`} onClick={() => scroll(-1)}>
            <ChevronLeft size={16} aria-hidden />
          </button>
          <button type="button" className="shelf-arrow" aria-label={`Scroll ${lead} ${accent} on`} onClick={() => scroll(1)}>
            <ChevronRight size={16} aria-hidden />
          </button>
          {action}
        </div>
      </div>
      <div className="shelf-track" ref={track}>
        {children}
      </div>
    </section>
  );
}

/** The "Random" chip of Browse by Hero: one of the heroes, by chance. */
function RandomHeroChip({ heroes }: { heroes: Hero[] }) {
  const browseHero = useApp((s) => s.browseHero);
  return (
    <button
      type="button"
      className="hero-chip hero-chip-random"
      title="Mods for a hero picked by chance"
      onClick={() => {
        const hero = heroes[Math.floor(Math.random() * heroes.length)];
        logger.info(`random hero: ${hero.name}`);
        void browseHero(hero.name);
      }}
    >
      <span className="hero-chip-blank hero-chip-dice" aria-hidden>
        <Dices size={26} />
      </span>
      <span className="truncate">Random</span>
    </button>
  );
}

/** The newest mods on GameBanana, as a short list. */
function LatestMods({ mods, loading, onSeeAll }: { mods: GbSummary[]; loading: boolean; onSeeAll: () => void }) {
  const showMod = useApp((s) => s.showMod);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);
  return (
    <section className="card latest-mods" aria-label="Latest mods">
      <div className="card-head">
        <h2>
          <Clock size={16} aria-hidden /> Latest mods
        </h2>
        <Button size="sm" variant="ghost" onClick={onSeeAll}>
          See all <ArrowRight size={14} aria-hidden />
        </Button>
      </div>
      {loading ? (
        <Spinner label="Loading from GameBanana…" />
      ) : mods.length === 0 ? (
        <p className="muted">GameBanana listed no new mods just now.</p>
      ) : (
        <ul className="latest-list">
          {mods.map((mod) => (
            <li key={`${mod.model}-${mod.id}`}>
              <button type="button" className="latest-item" onClick={() => showMod({ model: mod.model, id: mod.id })}>
                <span className={`latest-thumb${mod.nsfw && nsfwMode !== "show" ? " veiled" : ""}`}>{mod.thumbnail && <img src={mod.thumbnail} alt="" loading="lazy" />}</span>
                <span className="latest-text">
                  <span className="latest-name truncate">{mod.name}</span>
                  <span className="faint small truncate">
                    {mod.author ? `By ${mod.author}` : "Unknown author"} · {mod.hero ?? mod.category ?? mod.rootCategory ?? "Mod"} · {timeAgo(mod.dateAdded)}
                  </span>
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function HeroChip({ hero }: { hero: Hero }) {
  const browseHero = useApp((s) => s.browseHero);
  return (
    <button type="button" className="hero-chip" title={`Find mods for ${hero.name}`} onClick={() => void browseHero(hero.name)}>
      {hero.icon ? <img src={hero.icon} alt="" loading="lazy" /> : <span className="hero-chip-blank" aria-hidden />}
      <span className="truncate">{hero.name}</span>
    </button>
  );
}

export function Dashboard() {
  const game = useApp((s) => s.game);
  const library = useApp((s) => s.library);
  const downloads = useApp((s) => s.downloads);
  const busy = useApp((s) => s.busy);
  const navigate = useApp((s) => s.navigate);
  const openSettings = useApp((s) => s.openSettings);
  const setModsEnabled = useApp((s) => s.setModsEnabled);
  const checkUpdates = useApp((s) => s.checkUpdates);
  const updateMods = useApp((s) => s.updateMods);
  const importPaths = useApp((s) => s.importPaths);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);

  const updates = updateCount(library);
  const queued = activeDownloads(downloads);
  const unmanaged = library.deploy?.unmanaged ?? [];
  const patched = game.gameinfo?.patched ?? false;

  const browseFeatured = useApp((s) => s.browseFeatured);
  const browseStore = useApp((s) => s.browseStore);
  // The newest mods (a few more than shown: hidden mature ones are left out).
  const latest = useAsync(() => api.gbList({ model: "Mod", page: 1, perPage: 8, sort: "newest", categoryId: null, search: null }), [], "latest mods");
  const heroes = useAsync(() => api.getHeroes(), [], "hero list");
  const patches = useAsync(() => api.getPatches(), [], "patch notes");
  // The most liked mods of the largest categories: the first of each goes
  // into the banner, the first few categories also get a row of their own.
  const rows = useAsync(
    async () => {
      const categories = await api.gbCategories("Mod");
      const top = [...categories].sort((a, b) => b.count - a.count).slice(0, FEATURED);
      logger.debug(`dashboard: loading the most liked mods of ${top.map((c) => c.name).join(", ") || "no category"}`);
      const loaded = await Promise.allSettled(
        top.map(async (category) => ({
          category,
          page: await api.gbList({ model: "Mod", page: 1, perPage: ROW, sort: "likes", categoryId: category.id, search: null }),
        })),
      );
      const ok = loaded.flatMap((r) => (r.status === "fulfilled" ? [r.value] : []));
      const failed = loaded.find((r) => r.status === "rejected");
      if (failed && failed.status === "rejected") {
        logger.warn(`dashboard: ${loaded.length - ok.length} of ${loaded.length} category lists failed: ${String(failed.reason)}`);
        if (ok.length === 0) throw failed.reason;
      }
      return ok;
    },
    [],
    "dashboard rows",
  );

  // GameBanana's own top lists, and what its staff featured most recently.
  const top = useAsync<GbTopSub[]>(() => api.gbTop(), [], "top lists");
  const staffPicks = useAsync(() => api.gbList({ model: "Mod", page: 1, perPage: ROW, sort: "newest", categoryId: null, search: null, featured: true }), [], "featured mods");

  const allowed = (mod: GbSummary) => !(mod.nsfw && nsfwMode === "hide");
  // Trending: today's, this week's and this month's top mods, each once.
  const trending: GbSummary[] = [];
  for (const period of ["today", "week", "month"] as const) {
    for (const entry of (top.data ?? []).filter((t) => t.period === period)) {
      if (!trending.some((m) => m.id === entry.mod.id && m.model === entry.mod.model)) trending.push(entry.mod);
    }
  }
  const weekly = (top.data ?? []).find((t) => t.period === "week" && !t.mod.nsfw && (t.mod.images.length > 0 || t.mod.thumbnail));
  // The banner shows no veiled picture: it would be one large blur.
  const featured = (rows.data ?? []).flatMap(({ page }) => {
    const pick = page.records.find((m) => !m.nsfw && (m.images.length > 0 || m.thumbnail));
    return pick ? [pick] : [];
  });
  const shelves = (rows.data ?? []).slice(0, SHELVES);
  // The top lists carry only a small picture: the banner asks for the mod's own pictures.
  const weeklyKey = weekly ? `${weekly.mod.model}:${weekly.mod.id}` : "";
  const weeklyPage = useAsync(async () => (weekly ? api.gbDetails(weekly.mod.model, weekly.mod.id) : null), [weeklyKey], "the week's top mod");
  const weeklyMod = weekly && weeklyPage.data && weeklyPage.data.id === weekly.mod.id && weeklyPage.data.images.length > 0 ? { ...weekly.mod, images: weeklyPage.data.images, views: weeklyPage.data.views } : weekly?.mod;
  const picks: Pick[] = [
    ...(weekly && weeklyMod ? [{ mod: weeklyMod, kicker: "Top mod of the week on GameBanana", description: weekly.description }] : []),
    ...featured
      .filter((m) => !(weekly && weekly.mod.id === m.id))
      .map((m) => ({ mod: m, kicker: `Most liked in ${m.rootCategory ?? m.category ?? "mods"}` })),
  ];

  const importUnmanaged = async () => {
    const updated = await run("unmanaged", () => api.importUnmanaged(unmanaged), `Imported ${plural(unmanaged.length, "file")}`);
    if (updated) setLibrary(updated);
  };

  const counters = [
    { label: "Installed", value: library.mods.length, icon: <Package size={17} aria-hidden />, page: "library" as const },
    { label: "Updates", value: updates, icon: <RefreshCw size={17} aria-hidden />, page: "library" as const },
    { label: "In queue", value: queued, icon: <Download size={17} aria-hidden />, page: "downloads" as const },
  ];

  return (
    <div className="page-inner dashboard">
      <PageHead title="Dashboard" sub="Discover the most liked and popular mods" />

      {!game.found && (
        <Notice tone="danger" actions={<Button size="sm" onClick={() => openSettings("game")}>Open settings</Button>}>
          <strong>{game.problem ?? "Deadlock was not found."}</strong> You can still download mods; they are applied
          once the game folder is set.
        </Notice>
      )}
      {game.found && game.gameinfo && !patched && (
        <Notice
          tone="warning"
          actions={
            <Button size="sm" variant="primary" busy={busy.gameinfo} onClick={() => void setModsEnabled(true)}>
              Switch mods on
            </Button>
          }
        >
          <strong>Mods are switched off.</strong> gameinfo.gi does not list the addons folder (first run, a vanilla
          launch, or a game update reset it).
        </Notice>
      )}
      {game.problem && game.found && <Notice tone="danger">{game.problem}</Notice>}
      {unmanaged.length > 0 && (
        <Notice
          tone="info"
          actions={
            <Button size="sm" busy={busy.unmanaged} onClick={() => void importUnmanaged()}>
              Import into library
            </Button>
          }
        >
          {plural(unmanaged.length, "VPK")} in the addons folder {unmanaged.length === 1 ? "was" : "were"} not installed by
          DCMM ({unmanaged.slice(0, 3).join(", ")}
          {unmanaged.length > 3 ? ", …" : ""}). They keep working as they are; importing lets you toggle and reorder them.
        </Notice>
      )}

      {rows.loading ? (
        <div className="featured featured-wait">
          <Spinner label="Loading from GameBanana…" />
        </div>
      ) : rows.error ? (
        <Empty title="GameBanana could not be reached" actions={<Button onClick={rows.reload}>Try again</Button>}>
          {rows.error}
        </Empty>
      ) : (
        <Featured picks={picks} />
      )}

      <div className="dash-strip">
        {counters.map((c) => (
          <button key={c.label} type="button" className="counter" onClick={() => navigate(c.page)}>
            <span className="counter-icon">{c.icon}</span>
            <span>
              <span className="counter-label">{c.label}</span>
              <span className="counter-value">{c.value}</span>
            </span>
          </button>
        ))}
        <span className="grow" />
        <div className="dash-actions">
          <Button icon={<Plus size={15} aria-hidden />} busy={busy.import} onClick={async () => importPaths(await pickModFiles())}>
            Add mod files
          </Button>
          <Button variant="primary" onClick={() => navigate("browse")}>
            Browse Store <ArrowRight size={15} aria-hidden />
          </Button>
        </div>
      </div>

      {(heroes.data?.length ?? 0) > 0 && (
        <Shelf icon={<Users size={17} />} lead="Browse by" accent="Hero">
          <RandomHeroChip heroes={heroes.data ?? []} />
          {(heroes.data ?? []).map((hero) => (
            <HeroChip key={hero.id} hero={hero} />
          ))}
        </Shelf>
      )}

      {trending.filter(allowed).length > 0 && (
        <Shelf icon={<TrendingUp size={17} />} lead="Trending on" accent="GameBanana">
          {trending.filter(allowed).map((mod) => (
            <ModCard key={`trend-${mod.model}-${mod.id}`} mod={mod} />
          ))}
        </Shelf>
      )}

      {(staffPicks.data?.records ?? []).filter(allowed).length > 0 && (
        <Shelf
          icon={<Sparkles size={17} />}
          lead="Featured by"
          accent="GameBanana"
          action={
            <Button size="sm" variant="ghost" onClick={browseFeatured}>
              See all <ArrowRight size={14} aria-hidden />
            </Button>
          }
        >
          {(staffPicks.data?.records ?? []).filter(allowed).map((mod) => (
            <ModCard key={`staff-${mod.model}-${mod.id}`} mod={mod} />
          ))}
        </Shelf>
      )}

      {shelves.map(({ category, page }) => {
        const mods = page.records.filter(allowed);
        if (mods.length === 0) return null;
        return (
          <Shelf
            key={category.id}
            icon={<TrendingUp size={17} />}
            lead="Popular in"
            accent={category.name}
            action={
              // The store on this category, most liked first, like the row.
              <Button size="sm" variant="ghost" onClick={() => browseStore({ rootId: category.id, sort: "likes" })}>
                See all <ArrowRight size={14} aria-hidden />
              </Button>
            }
          >
            {mods.map((mod) => (
              <ModCard key={`${mod.model}-${mod.id}`} mod={mod} />
            ))}
          </Shelf>
        );
      })}

      <div className="dash-grid">
        <LatestMods mods={(latest.data?.records ?? []).filter(allowed).slice(0, 5)} loading={latest.loading && !latest.data} onSeeAll={() => browseStore({ sort: "newest" })} />
        <section className="card">
          <div className="card-head">
            <h2>Updates</h2>
            <Button size="sm" variant="ghost" icon={<RefreshCw size={14} aria-hidden />} busy={busy.updates} onClick={() => void checkUpdates()}>
              Check now
            </Button>
          </div>
          {updates === 0 ? (
            <p className="muted row">
              <CircleCheck size={16} aria-hidden /> Everything installed from GameBanana is up to date as of the last check.
            </p>
          ) : (
            <>
              <ul className="plain-list">
                {library.mods
                  .filter((m) => m.update)
                  .slice(0, 5)
                  .map((m) => (
                    <li key={m.id} className="row">
                      <span className="grow truncate">{m.name}</span>
                      <span className="faint small">{m.update?.fileName}</span>
                    </li>
                  ))}
              </ul>
              <Button variant="primary" size="sm" busy={busy["update-all"]} onClick={() => void updateMods(null)}>
                Update {updates === 1 ? "it" : `all ${updates}`}
              </Button>
            </>
          )}
        </section>

        <section className="card">
          <div className="card-head">
            <h2>Game folder</h2>
            <Button size="sm" variant="ghost" icon={<FolderOpen size={14} aria-hidden />} disabled={!game.found} onClick={() => void api.openFolder("addons")}>
              Open addons
            </Button>
          </div>
          <dl className="facts">
            <dt>Folder</dt>
            <dd className="truncate" title={game.path ?? undefined}>{game.found ? game.path : "Not found"}</dd>
            <dt>Status</dt>
            <dd>{!game.found ? "Not found" : patched ? "Ready for mods" : "Vanilla (mods off)"}</dd>
            <dt>Deployed</dt>
            <dd>
              {library.deploy
                ? `${plural(library.deploy.deployed, "VPK")}${library.deploy.inSync ? ", in sync" : `, ${plural(library.deploy.pending, "change")} pending`}`
                : game.found
                  ? "unknown"
                  : "nothing yet"}
            </dd>
            <dt>Detection</dt>
            <dd>{!game.found ? "Not detected" : game.manual ? "Folder chosen by hand" : "Found through Steam"}</dd>
          </dl>
        </section>

        <section className="card">
          <div className="card-head">
            <h2>Latest patch notes</h2>
            {patches.error && (
              <Button size="sm" variant="ghost" onClick={patches.reload}>
                Retry
              </Button>
            )}
          </div>
          {patches.loading ? (
            <Spinner />
          ) : patches.error ? (
            <p className="muted">Patch notes are unavailable right now ({patches.error})</p>
          ) : (
            <ul className="plain-list patches">
              {(patches.data ?? []).slice(0, 3).map((patch) => (
                <li key={patch.title + patch.date}>
                  <div className="row">
                    <strong className="grow truncate">{patch.title}</strong>
                    <span className="faint small nowrap">
                      {Number.isNaN(Date.parse(patch.date)) ? patch.date : timeAgo(Date.parse(patch.date) / 1000)}
                    </span>
                  </div>
                  <p className="muted small clamp-2">{patch.excerpt}</p>
                  {patch.link && (
                    <button type="button" className="link small" onClick={() => void api.openExternal(patch.link)}>
                      Read on the forum <ExternalLink size={11} aria-hidden />
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
          <p className="faint small">Source: deadlock-api.com</p>
        </section>
      </div>
    </div>
  );
}
