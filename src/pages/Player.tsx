import { ChevronRight, ExternalLink, LogIn, LogOut, Play, RefreshCw, Search, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Avatar } from "../components/Avatar";
import { KIND_NAMES, MatchDialog } from "../components/MatchDialog";
import { steamPage } from "../components/PlayerButton";
import { Form, HeroesTab, ItemsTab, PeopleTab } from "../components/PlayerStats";
import { Badge, Button, Empty, Notice, PageHead, Segmented, Spinner } from "../components/ui";
import { api } from "../lib/api";
import { formatDate, matchLength, percent, playTime, plural, timeAgo } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import { dayStart } from "../lib/storeFilter";
import type { FoundPlayer, Hero, MatchKind, PlayerMatch, PlayerOverview, PlayerRecord, Which } from "../lib/types";
import { useApp } from "../store/app";
import { Moon } from "../wrapped/shapes";

type Kind = "all" | MatchKind;
type Tab = "overview" | "heroes" | "items" | "people";
const TABS: { id: Tab; label: string }[] = [
  { id: "overview", label: "Overview" },
  { id: "heroes", label: "Heroes" },
  { id: "items", label: "Items" },
  { id: "people", label: "People" },
];

export function PlayerPage() {
  const player = useApp((s) => s.player);
  return player ? <Profile key={player.accountId} /> : <Connect />;
}

// -- connecting an account --------------------------------------------------------

function Connect() {
  const signingIn = useApp((s) => s.steamSigningIn);
  const signIn = useApp((s) => s.signInWithSteam);
  const cancel = useApp((s) => s.cancelSteamSignIn);
  const connect = useApp((s) => s.connectPlayer);
  const busy = useApp((s) => s.busy);
  const accounts = useAsync(() => api.playerAccounts(), [], "Steam accounts of this PC");
  const [text, setText] = useState("");
  const [searching, setSearching] = useState(false);
  const [found, setFound] = useState<FoundPlayer[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  const search = async () => {
    if (!text.trim() || searching) return;
    setSearching(true);
    setProblem(null);
    try {
      setFound(await api.playerSearch(text.trim()));
    } catch (e) {
      logger.warn("the player search failed", e);
      setFound(null);
      setProblem(e instanceof Error ? e.message : String(e));
    } finally {
      setSearching(false);
    }
  };

  return (
    <div className="page-inner">
      <PageHead title="Your player profile" sub="Connect your Steam account to see your Deadlock matches, heroes, streaks and rank here." />

      <section className="player-connect">
        <div className="grow">
          <h2>Sign in through Steam</h2>
          <p className="muted">
            Steam's own page opens in your browser. You sign in there, never in DCMM: Steam only tells DCMM which account is yours, not
            your password, and DCMM can change nothing on it.
          </p>
        </div>
        {signingIn ? (
          <div className="row">
            <Spinner label="Finish signing in in your browser" />
            <Button icon={<X size={15} aria-hidden />} onClick={() => void cancel()}>
              Cancel
            </Button>
          </div>
        ) : (
          <Button variant="primary" icon={<LogIn size={16} aria-hidden />} onClick={() => void signIn()}>
            Sign in through Steam
          </Button>
        )}
      </section>

      {accounts.data && accounts.data.length > 0 && (
        <section>
          <h2>Accounts on this PC</h2>
          <p className="muted small">Steam remembers these here. Picking one needs no sign-in.</p>
          <ul className="account-list">
            {accounts.data.map((a) => (
              <li key={a.accountId}>
                <Avatar player={{ name: a.name, avatar: null }} size={34} />
                <div className="grow">
                  <strong>{a.name}</strong>
                  <div className="faint small">
                    Account {a.accountId}
                    {a.lastLogin > 0 && ` · signed in ${timeAgo(a.lastLogin)}`}
                  </div>
                </div>
                {a.mostRecent && <Badge tone="accent">Used last</Badge>}
                <Button size="sm" busy={busy[`player:${a.accountId}`]} aria-label={`Use ${a.name}`} onClick={() => void connect(a.accountId, a.name, true)}>
                  Use this account
                </Button>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section>
        <h2>Find an account</h2>
        <form
          className="row player-search"
          onSubmit={(e) => {
            e.preventDefault();
            void search();
          }}
        >
          <input
            className="input grow"
            value={text}
            maxLength={200}
            aria-label="Name, Steam ID or profile link"
            placeholder="Name, Steam ID or link to a Steam profile"
            onChange={(e) => setText(e.target.value)}
          />
          <Button icon={<Search size={15} aria-hidden />} busy={searching} disabled={!text.trim()} type="submit">
            Search
          </Button>
        </form>
        {problem && <Notice tone="warning">{problem}</Notice>}
        {found?.length === 0 && <p className="muted">No Deadlock player was found for that. A Steam ID or the link to the profile finds an account for sure.</p>}
        {found && found.length > 0 && (
          <ul className="account-list">
            {found.map((p) => (
              <li key={p.accountId}>
                <Avatar player={p} size={34} />
                <div className="grow">
                  <strong>{p.name}</strong>
                  <div className="faint small">
                    Account {p.accountId} · {plural(p.recentMatches, "match", "matches")} in the last 30 days
                  </div>
                </div>
                <Button size="sm" busy={busy[`player:${p.accountId}`]} aria-label={`Use ${p.name}`} onClick={() => void connect(p.accountId, p.name, false)}>
                  Use this account
                </Button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}

// -- the profile ----------------------------------------------------------------------

const kdaOf = (r: { kills: number; deaths: number; assists: number }) => (r.kills + r.assists) / Math.max(1, r.deaths);

function Profile() {
  const player = useApp((s) => s.player);
  const setPlayer = useApp((s) => s.setPlayer);
  const disconnect = useApp((s) => s.disconnectPlayer);
  const showWrapped = useApp((s) => s.showWrapped);
  const heroes = useAsync(() => api.getHeroes(), [], "hero list");
  const [data, setData] = useState<PlayerOverview | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [kind, setKind] = useState<Kind>("all");
  const [tab, setTab] = useState<Tab>("overview");
  // Which time counts: all of it, a ranked season (by its id), or from one day to another.
  const [time, setTime] = useState("all");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const seasons = useAsync(() => api.playerSeasons(), [], "ranked seasons").data;
  const span = useMemo(() => {
    const season = seasons?.find((s) => s.id === time);
    if (season) return { since: season.since, until: season.until };
    return time === "dates" ? { since: dayStart(from), until: dayStart(to, 1) } : { since: null, until: null };
  }, [seasons, time, from, to]);
  const which = useMemo<Which>(() => ({ kind: kind === "all" ? null : kind, ...span }), [kind, span]);

  const asked = useRef(0);
  const load = async (refresh: boolean) => {
    const ask = ++asked.current;
    setLoading(true);
    setProblem(null);
    try {
      const overview = await api.playerOverview(refresh, which);
      if (ask !== asked.current) return;
      setData(overview);
      setPlayer(overview.player);
    } catch (e) {
      if (ask !== asked.current) return;
      logger.warn("the player profile could not be loaded", e);
      setProblem(e instanceof Error ? e.message : String(e));
    } finally {
      if (ask === asked.current) setLoading(false);
    }
  };
  useEffect(() => {
    void load(false);
    // Once per connected account, and again for another time.
  }, [span]);

  const byId = useMemo(() => new Map((heroes.data ?? []).map((h) => [h.id, h])), [heroes.data]);
  if (!player) return null;
  const counts = data?.records;

  return (
    <div className="page-inner">
      <header className="player-head">
        <Avatar player={player} size={84} />
        <div className="grow">
          <h1 className="truncate">{player.name}</h1>
          <div className="muted small">
            Account {player.accountId} ·{" "}
            {player.connectedBy === "signIn" ? "signed in through Steam" : player.connectedBy === "thisPc" ? "an account of this PC" : "found by search"}
            {data?.since && ` · matches since ${formatDate(data.since)}`}
          </div>
          <div className="row player-rank">
            {data?.rank ? (
              <>
                {data.rank.image && <img src={data.rank.image} alt="" />}
                <strong style={{ color: `color-mix(in srgb, ${data.rank.color} 55%, var(--text))` }}>{data.rank.name}</strong>
              </>
            ) : (
              data && <span className="faint">No rank from recent ranked matches</span>
            )}
          </div>
        </div>
        <div className="row wrap player-actions">
          <Button size="sm" variant="ghost" icon={<ExternalLink size={14} aria-hidden />} onClick={() => void api.openExternal(steamPage(player.accountId))}>
            Steam page
          </Button>
          <Button size="sm" variant="ghost" icon={<LogOut size={14} aria-hidden />} onClick={() => void disconnect()}>
            Disconnect
          </Button>
          <Button size="sm" icon={<RefreshCw size={14} aria-hidden />} busy={loading} onClick={() => void load(true)}>
            Refresh
          </Button>
        </div>
      </header>

      {data?.notes.map((note) => (
        <Notice key={note} tone="warning">
          {note}
        </Notice>
      ))}
      {!data && loading && <Spinner label="Loading your matches…" />}
      {problem && (
        <Empty title="Your matches could not be loaded" actions={<Button onClick={() => void load(true)}>Try again</Button>}>
          {problem}
        </Empty>
      )}
      {data && data.since === null && (
        <Empty title="No matches known yet">
          The Deadlock API has no matches of this account. It collects them on its own, so they can appear later.
        </Empty>
      )}
      {data && counts && data.since !== null && (
        <>
          <button type="button" className="wrapped-banner" onClick={() => showWrapped(true)}>
            <Moon fill={0.62} size={46} />
            <span className="grow">
              <strong>Deadlock Wrapped</strong>
              <span>Your year in Deadlock as a story: your months, heroes, best match, streaks and how you play.</span>
            </span>
            <span className="wrapped-banner-play">
              Play it <Play size={14} aria-hidden />
            </span>
          </button>
          <div className="row wrap player-which">
            <Segmented
              label="Kind of match"
              value={kind}
              onChange={setKind}
              options={[
                { value: "all", label: `All (${counts.all.matches})` },
                { value: "standard", label: `Standard (${counts.standard.matches})` },
                { value: "ranked", label: `Ranked (${counts.ranked.matches})` },
                { value: "streetBrawl", label: `Street Brawl (${counts.streetBrawl.matches})` },
              ]}
            />
            <select
              className="input"
              aria-label="Time"
              value={time}
              onChange={(e) => {
                logger.debug(`player page: time "${e.target.value}"`);
                setTime(e.target.value);
              }}
            >
              <option value="all">All time</option>
              {seasons?.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name} ({s.until * 1000 > Date.now() ? `since ${formatDate(s.since)}` : `${formatDate(s.since)} to ${formatDate(s.until)}`})
                </option>
              ))}
              <option value="dates">From one day to another</option>
            </select>
            {time === "dates" && (
              <>
                <input type="date" className="input" aria-label="From this day on" value={from} max={to || undefined} onChange={(e) => setFrom(e.target.value)} />
                <span className="faint small">to</span>
                <input type="date" className="input" aria-label="Up to this day" value={to} min={from || undefined} onChange={(e) => setTo(e.target.value)} />
              </>
            )}
          </div>
          {counts[kind].matches === 0 ? (
            time === "all" ? (
              <Empty title="No matches of this kind">Pick another kind above.</Empty>
            ) : (
              <Empty title="No matches in this time">Pick another time or kind above.</Empty>
            )
          ) : (
            <>
              <div className="tabs player-tabs" role="tablist" aria-label="About your matches">
                {TABS.map((t) => (
                  <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} className={`tab${tab === t.id ? " active" : ""}`} onClick={() => setTab(t.id)}>
                    {t.label}
                  </button>
                ))}
              </div>
              {tab === "overview" && <Summary record={counts[kind]} data={data} kind={kind} byId={byId} />}
              {tab === "heroes" && <HeroesTab record={counts[kind]} which={which} heroes={byId} />}
              {tab === "items" && <ItemsTab key={kind} record={counts[kind]} which={which} heroes={byId} />}
              {tab === "people" && <PeopleTab which={which} />}
            </>
          )}
        </>
      )}
      <p className="faint small">
        Data: deadlock-api.com, a community project that is not part of Valve. It can miss matches, and new ones take a while to appear.
      </p>
    </div>
  );
}

function Summary({ record, data, kind, byId }: { record: PlayerRecord; data: PlayerOverview; kind: Kind; byId: Map<number, Hero> }) {
  const [shown, setShown] = useState(10);
  const [open, setOpen] = useState<PlayerMatch | null>(null);
  useEffect(() => setShown(10), [kind, data]);
  const losses = record.matches - record.wins;
  const share = record.wins / record.matches;
  const matches = data.matches.filter((m) => kind === "all" || m.kind === kind);
  const each = (n: number) => (n / record.matches).toFixed(1);
  const heroName = (id: number) => byId.get(id)?.name ?? `Hero #${id}`;
  const icon = (id: number) => {
    const url = byId.get(id)?.icon;
    return url ? <img src={url} alt="" loading="lazy" /> : <span className="hero-blank" />;
  };
  // Circumference of the ring: 2 * pi * 34.
  const ring = 213.63;
  return (
    <>
      <div className="player-tiles">
        <div className="player-tile win-ring">
          <svg viewBox="0 0 80 80" role="img" aria-label={`${percent(share, 0)} of matches won`}>
            <circle cx="40" cy="40" r="34" className="ring-lost" />
            <circle cx="40" cy="40" r="34" className="ring-won" strokeDasharray={`${share * ring} ${ring}`} transform="rotate(-90 40 40)" />
            <text x="40" y="45" textAnchor="middle">
              {percent(share, 0)}
            </text>
          </svg>
          <div>
            <strong>
              {record.wins} W · {losses} L
            </strong>
            <span>{plural(record.matches, "match", "matches")}</span>
          </div>
        </div>
        <div className="player-tile">
          <strong>{playTime(record.timeS)}</strong>
          <span>played</span>
        </div>
        <div className="player-tile">
          <strong>{Math.round((record.souls * 60) / Math.max(1, record.timeS)).toLocaleString("en-US")}</strong>
          <span>souls a minute</span>
        </div>
        <div className="player-tile">
          <strong>{kdaOf(record).toFixed(2)}</strong>
          <span title="Kills / deaths / assists in a match, on average">
            KDA · {each(record.kills)} / {each(record.deaths)} / {each(record.assists)}
          </span>
        </div>
        <div className="player-tile">
          <strong className={record.streak > 0 ? "good" : "bad"}>
            {Math.abs(record.streak)} {record.streak > 0 ? (record.streak === 1 ? "win" : "wins") : record.streak === -1 ? "loss" : "losses"}
          </strong>
          <span>in a row now</span>
        </div>
        <div className="player-tile">
          <strong>{record.longestWins}</strong>
          <span>most wins in a row</span>
        </div>
      </div>

      <Form matches={matches} record={record} heroName={heroName} />

      <div className="player-columns">
        <div className="col">
          <section>
            <h2>Most played heroes</h2>
            <ul className="player-heroes">
              {record.heroes.slice(0, 6).map((h) => (
                <li key={h.heroId}>
                  <span className="hero-cell">
                    {icon(h.heroId)}
                    <strong className="truncate">{heroName(h.heroId)}</strong>
                  </span>
                  <span className="faint small nowrap">{kdaOf(h).toFixed(2)} KDA</span>
                  <span className="nowrap">
                    <span className={h.wins * 2 >= h.matches ? "good" : "bad"}>{percent(h.wins / h.matches, 0)}</span>{" "}
                    <span className="faint small">
                      {h.wins} W · {h.matches - h.wins} L
                    </span>
                  </span>
                </li>
              ))}
            </ul>
          </section>
          <Activity days={data.activity} />
        </div>
        <section className="player-matches">
          <h2>Matches</h2>
          <ul>
            {matches.slice(0, shown).map((m) => (
              <li key={m.id} className={m.won ? "won" : "lost"}>
                <button type="button" className="match-open" aria-label={`Details of the match ${m.won ? "won" : "lost"} as ${heroName(m.heroId)} ${timeAgo(m.start)}`} onClick={() => setOpen(m)}>
                  <span className="hero-cell">{icon(m.heroId)}</span>
                  <span className="grow">
                    <span className="block">
                      <strong className={m.won ? "good" : "bad"}>{m.won ? "Won" : "Lost"}</strong> <strong>{heroName(m.heroId)}</strong>
                    </span>
                    <span className="block faint small" title={new Date(m.start * 1000).toLocaleString()}>
                      {KIND_NAMES[m.kind]} · {matchLength(m.durationS)} · {timeAgo(m.start)}
                    </span>
                  </span>
                  <span className="match-score">
                    <strong>
                      {m.kills} / {m.deaths} / {m.assists}
                    </strong>
                    <span className="faint small">{Math.round(m.souls / 1000)}k souls</span>
                  </span>
                  <ChevronRight size={16} className="faint" aria-hidden />
                </button>
              </li>
            ))}
          </ul>
          {open && <MatchDialog match={open} accountId={data.player.accountId} heroes={byId} onClose={() => setOpen(null)} />}
          {matches.length === 0 && <p className="muted">None of the newest {data.matches.length} matches is of this kind.</p>}
          {matches.length > shown && (
            <Button size="sm" variant="ghost" onClick={() => setShown((n) => n + 20)}>
              Show more
            </Button>
          )}
        </section>
      </div>
    </>
  );
}

/** Matches per day of the last 13 weeks, a column per week. */
function Activity({ days }: { days: number[] }) {
  const most = Math.max(1, ...days);
  const today = new Date();
  const label = (index: number) => {
    const day = new Date(today.getFullYear(), today.getMonth(), today.getDate() - (days.length - 1 - index));
    return `${day.toLocaleDateString("en-US", { day: "numeric", month: "short" })}: ${plural(days[index], "match", "matches")}`;
  };
  return (
    <section>
      <h2>Last 13 weeks</h2>
      <div className="activity" role="img" aria-label={`${days.reduce((n, d) => n + d, 0)} matches on ${days.filter((d) => d > 0).length} days of the last 13 weeks`}>
        {days.map((n, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: one square per day
          <span key={i} title={label(i)} className={n === 0 ? "none" : undefined} style={n > 0 ? { opacity: 0.35 + 0.65 * (n / most) } : undefined} />
        ))}
      </div>
      <p className="faint small">Every kind of match, a column per week, today at the bottom right.</p>
    </section>
  );
}
