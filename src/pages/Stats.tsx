import { ArrowDown, ArrowUp, RefreshCw } from "lucide-react";
import { useMemo, useState } from "react";
import { LiveMatch } from "../components/LiveMatch";
import { PartyPlanner } from "../components/PartyPlanner";
import { Button, Empty, PageHead, Segmented, Spinner } from "../components/ui";
import { api } from "../lib/api";
import { formatCount, percent } from "../lib/format";
import { useAsync } from "../lib/hooks";
import type { HeroStat } from "../lib/types";

type Period = "7" | "14" | "30";
type SortKey = "name" | "winRate" | "pickRate" | "matches" | "kda";

/** Lowest badge level of each rank tier (badge = tier * 10 + subrank). */
const RANKS: { label: string; min: number | null }[] = [
  { label: "All ranks", min: null },
  { label: "Ritualist and above", min: 61 },
  { label: "Emissary and above", min: 71 },
  { label: "Oracle and above", min: 81 },
  { label: "Phantom and above", min: 91 },
  { label: "Ascendant and above", min: 101 },
  { label: "Eternus", min: 111 },
];

const kda = (s: HeroStat) => (s.avgKills + s.avgAssists) / Math.max(1, s.avgDeaths);

const TABS = [
  { id: "heroes", label: "Heroes" },
  { id: "party", label: "Party" },
  { id: "live", label: "Live match" },
] as const;

/** Which one was open last, for as long as the window is. */
let lastTab: (typeof TABS)[number]["id"] = "heroes";

export function Stats() {
  const [tab, setTab] = useState(lastTab);
  return (
    <div className="page-inner">
      <div className="tabs" role="tablist" aria-label="Statistics">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            aria-selected={tab === t.id}
            className={`tab${tab === t.id ? " active" : ""}`}
            onClick={() => {
              lastTab = t.id;
              setTab(t.id);
            }}
          >
            {t.label}
          </button>
        ))}
      </div>
      {tab === "heroes" ? <HeroStats /> : tab === "party" ? <PartyStats /> : <LiveMatch />}
    </div>
  );
}

/** Which matches count: how long ago, and from which rank on. */
function Which({ period, rank, onPeriod, onRank }: { period: Period; rank: number; onPeriod: (p: Period) => void; onRank: (r: number) => void }) {
  return (
    <>
      <Segmented
        label="Period"
        value={period}
        onChange={onPeriod}
        options={[
          { value: "7", label: "7 days" },
          { value: "14", label: "14 days" },
          { value: "30", label: "30 days" },
        ]}
      />
      <select className="input" aria-label="Rank" value={rank} onChange={(e) => onRank(Number(e.target.value))}>
        {RANKS.map((r, index) => (
          <option key={r.label} value={index}>
            {r.label}
          </option>
        ))}
      </select>
    </>
  );
}

function PartyStats() {
  const [period, setPeriod] = useState<Period>("30");
  const [rank, setRank] = useState(0);
  return (
    <>
      <PageHead
        title="Party"
        sub="Each player offers up to three heroes in the queue and gets one of them. See how every line-up you can get does."
        actions={<Which period={period} rank={rank} onPeriod={setPeriod} onRank={setRank} />}
      />
      <PartyPlanner days={Number(period)} minBadge={RANKS[rank].min} />
    </>
  );
}

function HeroStats() {
  const [period, setPeriod] = useState<Period>("14");
  const [rank, setRank] = useState(0);
  const [sort, setSort] = useState<SortKey>("winRate");
  const [ascending, setAscending] = useState(false);

  const heroes = useAsync(() => api.getHeroes(), [], "hero list");
  const stats = useAsync(() => api.getHeroStats(Number(period), RANKS[rank].min, null), [period, rank], "hero stats");

  const rows = useMemo(() => {
    const byId = new Map((heroes.data ?? []).map((h) => [h.id, h]));
    const list = (stats.data ?? []).map((s) => ({ stat: s, hero: byId.get(s.heroId) ?? null, name: byId.get(s.heroId)?.name ?? `Hero #${s.heroId}` }));
    const value = (r: (typeof list)[number]) =>
      sort === "name" ? 0 : sort === "kda" ? kda(r.stat) : r.stat[sort];
    list.sort((a, b) => (sort === "name" ? a.name.localeCompare(b.name) : value(a) - value(b)));
    if (!ascending && sort !== "name") list.reverse();
    if (ascending && sort === "name") list.reverse();
    return list;
  }, [heroes.data, stats.data, sort, ascending]);

  const maxPick = Math.max(0.0001, ...rows.map((r) => r.stat.pickRate));
  const totalMatches = Math.round(rows.reduce((n, r) => n + r.stat.matches, 0) / 12);

  const header = (key: SortKey, label: string, numeric = true) => (
    <th className={numeric ? "num" : ""} aria-sort={sort === key ? (ascending ? "ascending" : "descending") : "none"}>
      <button
        type="button"
        className="th-button"
        onClick={() => {
          if (sort === key) setAscending((v) => !v);
          else {
            setSort(key);
            setAscending(false);
          }
        }}
      >
        {label}
        {sort === key && (ascending ? <ArrowUp size={12} aria-hidden /> : <ArrowDown size={12} aria-hidden />)}
      </button>
    </th>
  );

  return (
    <>
      <PageHead
        title="Stats"
        sub={stats.data ? `About ${formatCount(totalMatches)} matches in the selected window. Data: deadlock-api.com` : "Win and pick rates from public match data."}
        actions={
          <>
            <Which period={period} rank={rank} onPeriod={setPeriod} onRank={setRank} />
            <Button variant="ghost" icon={<RefreshCw size={15} aria-hidden />} busy={stats.loading} onClick={stats.reload}>
              Refresh
            </Button>
          </>
        }
      />

      {stats.loading && !stats.data ? (
        <Spinner label="Loading statistics…" />
      ) : stats.error ? (
        <Empty title="Statistics are unavailable" actions={<Button onClick={stats.reload}>Try again</Button>}>
          {stats.error}
        </Empty>
      ) : rows.length === 0 ? (
        <Empty title="No matches in this window">Try a longer period or a wider rank range.</Empty>
      ) : (
        <div className={`table-wrap${stats.loading ? " loading" : ""}`}>
          <table className="table stats-table">
            <thead>
              <tr>
                <th className="num">#</th>
                {header("name", "Hero", false)}
                {header("winRate", "Win rate")}
                {header("pickRate", "Pick rate")}
                {header("matches", "Matches")}
                {header("kda", "KDA")}
                <th className="num">K / D / A</th>
              </tr>
            </thead>
            <tbody>
              {rows.map(({ stat, hero, name }, index) => (
                <tr key={stat.heroId}>
                  <td className="num faint">{index + 1}</td>
                  <td>
                    <span className="hero-cell">
                      {hero?.icon ? <img src={hero.icon} alt="" loading="lazy" /> : <span className="hero-blank" />}
                      {name}
                    </span>
                  </td>
                  <td className="num">
                    <span className={`rate ${stat.winRate >= 0.5 ? "up" : "down"}`}>{percent(stat.winRate)}</span>
                    <span className="bar">
                      <span className={stat.winRate >= 0.5 ? "up" : "down"} style={{ width: `${Math.min(100, Math.abs(stat.winRate - 0.5) * 1000)}%` }} />
                    </span>
                  </td>
                  <td className="num">
                    {percent(stat.pickRate)}
                    <span className="bar">
                      <span style={{ width: `${(stat.pickRate / maxPick) * 100}%` }} />
                    </span>
                  </td>
                  <td className="num">{formatCount(stat.matches)}</td>
                  <td className="num">{kda(stat).toFixed(2)}</td>
                  <td className="num muted">
                    {stat.avgKills.toFixed(1)} / {stat.avgDeaths.toFixed(1)} / {stat.avgAssists.toFixed(1)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {heroes.error && <p className="faint small">Hero names could not be loaded ({heroes.error}); showing ids.</p>}
    </>
  );
}
