// One match in detail: the scoreboard of both teams, who was ahead and by how
// much, and what a player had bought at any moment of the match.

import { Crown, LogOut, Pause, Play } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, AppError } from "../lib/api";
import { formatDateTime, matchLength, percent, plural } from "../lib/format";
import { logger } from "../lib/log";
import type { Building, Hero, MatchDetails, MatchPerson, MatchPlayer, MatchSoulsAt, MatchView, PlayerMatch, Purchase, ShopItem, ShopSlot } from "../lib/types";
import { Button, Empty, Modal, Spinner } from "./ui";

export const KIND_NAMES = { standard: "Standard", ranked: "Ranked", streetBrawl: "Street Brawl" } as const;
const SLOTS: { id: ShopSlot; label: string }[] = [
  { id: "weapon", label: "Weapon" },
  { id: "vitality", label: "Vitality" },
  { id: "spirit", label: "Spirit" },
];
const BUILDINGS: Record<Building, string> = { guardian: "Guardian", walker: "Walker", baseGuardian: "Base Guardian", shrine: "Shrine" };

const whole = (n: number) => n.toLocaleString("en-US");
/** 12345 as "12k", 2500 as "2.5k". */
const short = (n: number) => (Math.abs(n) >= 10_000 ? `${Math.round(n / 1000)}k` : Math.abs(n) >= 1000 ? `${Number((n / 1000).toFixed(1))}k` : String(n));

/** What a purchase had become at a moment: still there, or gone. */
const ownedAt = (b: Purchase, at: number) => b.at <= at && (b.until === null || b.until > at);

/** A player's souls at a moment, straight between two measurements. */
export function soulsAt(curve: MatchSoulsAt[], at: number): number {
  let before: MatchSoulsAt = { at: 0, souls: 0 };
  for (const point of curve) {
    if (point.at >= at) {
      const span = point.at - before.at;
      return span > 0 ? Math.round(before.souls + ((point.souls - before.souls) * (at - before.at)) / span) : point.souls;
    }
    before = point;
  }
  return before.souls;
}

interface Props {
  /** What the profile knows of the match already. */
  match: PlayerMatch;
  accountId: number;
  heroes: Map<number, Hero>;
  onClose: () => void;
}

export function MatchDialog({ match, accountId, heroes, onClose }: Props) {
  const [view, setView] = useState<MatchView | null>(null);
  const [problem, setProblem] = useState<{ code: string; message: string } | null>(null);
  const [tries, setTries] = useState(0);

  // biome-ignore lint/correctness/useExhaustiveDependencies: a new try asks again
  useEffect(() => {
    let gone = false;
    setProblem(null);
    api
      .matchDetails(match.id)
      .then((answer) => {
        if (!gone) setView(answer);
      })
      .catch((error: unknown) => {
        logger.warn(`the details of match ${match.id} could not be loaded`, error);
        if (!gone) setProblem(error instanceof AppError ? { code: error.code, message: error.message } : { code: "internal", message: String(error) });
      });
    return () => {
      gone = true;
    };
  }, [match.id, tries]);

  const heroName = heroes.get(match.heroId)?.name ?? `Hero #${match.heroId}`;
  return (
    <Modal
      size="xl"
      onClose={onClose}
      title={
        <span className="match-title">
          <HeroIcon hero={heroes.get(match.heroId)} />
          <span>
            <span className={match.won ? "good" : "bad"}>{match.won ? "Won" : "Lost"}</span> as {heroName}
          </span>
        </span>
      }
    >
      <p className="muted small match-when">
        {KIND_NAMES[match.kind]} · {matchLength(match.durationS)} · {formatDateTime(match.start)} · match {match.id}
      </p>
      {view ? (
        <Details view={view} accountId={accountId} heroes={heroes} />
      ) : problem ? (
        <>
          <Empty
            title={problem.code === "not_found" ? "No details of this match yet" : "The details could not be loaded"}
            actions={<Button onClick={() => setTries((n) => n + 1)}>Try again</Button>}
          >
            {problem.code === "not_found"
              ? "The Deadlock API knows that you played it, but has not received the match's record. It gets one when somebody who was in the match shares it, so it can still appear later."
              : problem.message}
          </Empty>
          <dl className="match-known">
            {[
              ["Kills / deaths / assists", `${match.kills} / ${match.deaths} / ${match.assists}`],
              ["Souls", whole(match.souls)],
              ["Last hits", whole(match.lastHits)],
              ["Denies", whole(match.denies)],
              ["Hero level", String(match.heroLevel)],
            ].map(([name, value]) => (
              <div key={name}>
                <dt>{name}</dt>
                <dd>{value}</dd>
              </div>
            ))}
          </dl>
        </>
      ) : (
        <Spinner label="Loading the match…" />
      )}
    </Modal>
  );
}

function HeroIcon({ hero }: { hero: Hero | undefined }) {
  return hero?.icon ? <img src={hero.icon} alt="" /> : <span className="hero-blank" />;
}

function Details({ view, accountId, heroes }: { view: MatchView; accountId: number; heroes: Map<number, Hero> }) {
  const { details } = view;
  const items = useMemo(() => new Map(view.items.map((i) => [i.id, i])), [view.items]);
  const people = useMemo(() => new Map(view.people.map((p) => [p.accountId, p])), [view.people]);
  const me = details.players.findIndex((p) => p.accountId === accountId);
  const mine = me >= 0 ? details.players[me].team : 0;
  const [chosen, setChosen] = useState(me >= 0 ? me : 0);
  const teamName = (team: number) => (me < 0 ? `Team ${team + 1}` : team === mine ? "Your team" : "Opponents");
  const total = (team: number) => details.players.filter((p) => p.team === team).reduce((n, p) => n + p.souls, 0);
  const player = details.players[chosen];

  return (
    <div className="match-details">
      <SoulLead details={details} mine={mine} teamName={teamName} />
      {[mine, 1 - mine].map((team) => (
        <section key={team} className={`match-team${details.winner === team ? " won" : ""}`} aria-label={teamName(team)}>
          <header>
            <h3>
              {teamName(team)}
              {details.winner !== null && <span className={details.winner === team ? "good" : "bad"}>{details.winner === team ? "won" : "lost"}</span>}
            </h3>
            <span className="faint small">
              {whole(total(team))} souls
              {view.ranks[team] && <> · average rank {view.ranks[team]?.name}</>}
              {took(details, team) && <> · took {took(details, team)}</>}
            </span>
          </header>
          <div className="table-wrap">
            <table className="table match-table">
              <thead>
                <tr>
                  <th>Player</th>
                  <th className="num">K / D / A</th>
                  <th className="num">Souls</th>
                  <th className="num">Hero damage</th>
                  <th className="num">Objectives</th>
                  <th className="num">Healing</th>
                  <th className="num" title="Share of shots that hit something">
                    Accuracy
                  </th>
                  <th>Items at the end</th>
                </tr>
              </thead>
              <tbody>
                {details.players.map((p, index) =>
                  p.team === team ? (
                    <Row
                      // biome-ignore lint/suspicious/noArrayIndexKey: the players of a finished match keep their places
                      key={index}
                      player={p}
                      person={people.get(p.accountId)}
                      hero={heroes.get(p.heroId)}
                      you={index === me}
                      chosen={index === chosen}
                      items={items}
                      durationS={details.durationS}
                      onChoose={() => setChosen(index)}
                    />
                  ) : null,
                )}
              </tbody>
            </table>
          </div>
        </section>
      ))}
      {player && (
        <Build
          key={chosen}
          player={player}
          name={chosen === me ? "Your" : `${people.get(player.accountId)?.name ?? heroes.get(player.heroId)?.name ?? "This player"}'s`}
          items={items}
          durationS={details.durationS}
        />
      )}
      <p className="faint small">Data: deadlock-api.com. Click a player to see their build.</p>
    </div>
  );
}

/** The buildings a team took from the other one, and the Mid Boss. */
function took(details: MatchDetails, team: number): string {
  const parts = (Object.keys(BUILDINGS) as Building[]).flatMap((building) => {
    const n = details.fallen.filter((f) => f.team !== team && f.building === building).length;
    return n > 0 ? [plural(n, BUILDINGS[building])] : [];
  });
  const rejuvenators = details.rejuvenators[team];
  if (rejuvenators > 0) parts.push(plural(rejuvenators, "Rejuvenator"));
  return parts.join(", ");
}

interface RowProps {
  player: MatchPlayer;
  person: MatchPerson | undefined;
  hero: Hero | undefined;
  you: boolean;
  chosen: boolean;
  items: Map<number, ShopItem>;
  durationS: number;
  onChoose: () => void;
}

function Row({ player, person, hero, you, chosen, items, durationS, onChoose }: RowProps) {
  const kept = player.purchases.filter((b) => ownedAt(b, durationS)).map((b) => items.get(b.item));
  return (
    <tr className={`${you ? "you" : ""}${chosen ? " chosen" : ""}`}>
      <td>
        <button type="button" className="match-player" aria-pressed={chosen} aria-label={`Show the build of ${person?.name ?? hero?.name ?? "this player"}`} onClick={onChoose}>
          <HeroIcon hero={hero} />
          <span className="grow">
            <span className="truncate match-who">
              {person?.name ?? <span className="faint">Name not known</span>}
              {you && <span className="match-you">you</span>}
            </span>
            <span className="faint small">
              {hero?.name ?? `Hero #${player.heroId}`} · level {player.level}
            </span>
          </span>
          {player.mvp !== null && player.mvp <= 3 && (
            <span className="match-mvp" title={player.mvp === 1 ? "The match's most valuable player" : `Number ${player.mvp} of the match`}>
              <Crown size={13} aria-hidden /> {player.mvp === 1 ? "MVP" : player.mvp}
            </span>
          )}
          {player.leftAt !== null && player.leftAt < durationS && (
            <span className="match-left" title={`Left the match at ${matchLength(player.leftAt)}`}>
              <LogOut size={13} aria-hidden /> left
            </span>
          )}
        </button>
      </td>
      <td className="num nowrap">
        {player.kills} / {player.deaths} / {player.assists}
      </td>
      <td className="num">{whole(player.souls)}</td>
      <td className="num">{whole(player.heroDamage)}</td>
      <td className="num">{whole(player.objectiveDamage)}</td>
      <td className="num">{whole(player.healing)}</td>
      <td className="num" title={player.headshots === null ? undefined : `${percent(player.headshots, 0)} of the hits on heroes were headshots`}>
        {player.accuracy === null ? "–" : percent(player.accuracy, 0)}
      </td>
      <td>
        <span className="match-items">
          {kept.map((item, i) =>
            item ? (
              // biome-ignore lint/suspicious/noArrayIndexKey: an item can be bought twice
              <ItemIcon key={i} item={item} />
            ) : null,
          )}
        </span>
      </td>
    </tr>
  );
}

function ItemIcon({ item, note }: { item: ShopItem; note?: string }) {
  const title = `${item.name}${note ? `, ${note}` : ""} (${whole(item.cost)} souls)`;
  return (
    <span className={`shop-item ${item.slot}`} title={title} role="img" aria-label={title}>
      {item.image ? <img src={item.image} alt="" loading="lazy" /> : item.name.slice(0, 2)}
    </span>
  );
}

// -- who was ahead ----------------------------------------------------------------

// Drawn at the width it has in a wide window, so its text is as large as the page's.
const CHART = { width: 1078, height: 190, left: 46, right: 10, top: 10, bottom: 22 } as const;

/** A round number at or above `n` for the end of an axis. */
export function niceTop(n: number): number {
  if (n <= 0) return 1000;
  const unit = 10 ** Math.floor(Math.log10(n));
  return [1, 2, 2.5, 5, 10].map((k) => k * unit).find((k) => k >= n) ?? 10 * unit;
}

function SoulLead({ details, mine, teamName }: { details: MatchDetails; mine: number; teamName: (team: number) => string }) {
  const [at, setAt] = useState<number | null>(null);
  const [table, setTable] = useState(false);
  const points = useMemo(() => {
    const list = details.souls.map((s) => ({ at: s.at, lead: s.teams[mine] - s.teams[1 - mine], teams: s.teams }));
    return list.length > 0 && list[0].at > 0 ? [{ at: 0, lead: 0, teams: [0, 0] as [number, number] }, ...list] : list;
  }, [details.souls, mine]);
  if (points.length < 2) return null;

  const last = points[points.length - 1].at;
  const top = niceTop(Math.max(...points.map((p) => p.lead), 0) || Math.max(...points.map((p) => -p.lead)) / 4);
  const low = -niceTop(Math.max(...points.map((p) => -p.lead), 0) || top / 4);
  const x = (t: number) => CHART.left + (t / last) * (CHART.width - CHART.left - CHART.right);
  const y = (lead: number) => CHART.top + ((top - lead) / (top - low)) * (CHART.height - CHART.top - CHART.bottom);
  const line = points.map((p, i) => `${i === 0 ? "M" : "L"}${x(p.at).toFixed(1)} ${y(p.lead).toFixed(1)}`).join(" ");
  const area = `${line} L${x(last).toFixed(1)} ${y(0).toFixed(1)} L${x(0).toFixed(1)} ${y(0).toFixed(1)} Z`;
  const best = points.reduce((a, b) => (b.lead > a.lead ? b : a));
  const worst = points.reduce((a, b) => (b.lead < a.lead ? b : a));
  const says = (lead: number) => (lead === 0 ? "even" : `${lead > 0 ? teamName(mine) : teamName(1 - mine)} ahead by ${whole(Math.abs(lead))}`);
  const summary = `Souls: ${best.lead > 0 ? `${says(best.lead)} at most, at ${matchLength(best.at)}` : `${teamName(mine)} never ahead`}; ${
    worst.lead < 0 ? `${says(worst.lead)} at most, at ${matchLength(worst.at)}` : `${teamName(1 - mine)} never ahead`
  }; ${says(points[points.length - 1].lead)} at the end.`;
  const shown = at === null ? null : points[at];
  const step = [60, 120, 300, 600, 900, 1200].find((s) => last / s <= 9) ?? 1800;

  return (
    <section className="soul-lead" aria-label="Soul lead">
      <header>
        <h3>Soul lead</h3>
        <span className="faint small" aria-live="polite">
          {shown ? `${matchLength(shown.at)}: ${says(shown.lead)} (${short(shown.teams[mine])} to ${short(shown.teams[1 - mine])})` : `${says(points[points.length - 1].lead)} at the end`}
        </span>
        <Button size="sm" variant="ghost" aria-expanded={table} onClick={() => setTable(!table)}>
          {table ? "Hide the numbers" : "Show the numbers"}
        </Button>
      </header>
      <svg
        viewBox={`0 0 ${CHART.width} ${CHART.height}`}
        role="img"
        aria-label={summary}
        onPointerMove={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          const time = (((e.clientX - box.left) / box.width) * CHART.width - CHART.left) / (CHART.width - CHART.left - CHART.right);
          let nearest = 0;
          points.forEach((p, i) => {
            if (Math.abs(p.at / last - time) < Math.abs(points[nearest].at / last - time)) nearest = i;
          });
          setAt(nearest);
        }}
        onPointerLeave={() => setAt(null)}
      >
        <defs>
          <clipPath id="lead-ahead">
            <rect x="0" y="0" width={CHART.width} height={y(0)} />
          </clipPath>
          <clipPath id="lead-behind">
            <rect x="0" y={y(0)} width={CHART.width} height={CHART.height - y(0)} />
          </clipPath>
        </defs>
        {Array.from({ length: Math.floor(last / step) }, (_, i) => (i + 1) * step).map((t) => (
          <g key={t}>
            <line className="lead-grid" x1={x(t)} x2={x(t)} y1={CHART.top} y2={CHART.height - CHART.bottom} />
            <text className="lead-label" x={Math.min(x(t), CHART.width - 20)} y={CHART.height - 6} textAnchor="middle">
              {matchLength(t)}
            </text>
          </g>
        ))}
        {[top, 0, low].map((value) => (
          <text key={value} className="lead-label" x={CHART.left - 6} y={y(value) + (value === top ? 8 : value === low ? 0 : 4)} textAnchor="end">
            {value === 0 ? "0" : `+${short(Math.abs(value))}`}
          </text>
        ))}
        <path className="lead-area ahead" d={area} clipPath="url(#lead-ahead)" />
        <path className="lead-area behind" d={area} clipPath="url(#lead-behind)" />
        <line className="lead-zero" x1={CHART.left} x2={CHART.width - CHART.right} y1={y(0)} y2={y(0)} />
        <path className="lead-line ahead" d={line} clipPath="url(#lead-ahead)" />
        <path className="lead-line behind" d={line} clipPath="url(#lead-behind)" />
        <text className="lead-side" x={CHART.left + 6} y={CHART.top + 9}>
          {teamName(mine)} ahead
        </text>
        <text className="lead-side" x={CHART.left + 6} y={CHART.height - CHART.bottom - 4}>
          {teamName(1 - mine)} ahead
        </text>
        {shown && (
          <>
            <line className="lead-cross" x1={x(shown.at)} x2={x(shown.at)} y1={CHART.top} y2={CHART.height - CHART.bottom} />
            <circle className={`lead-dot ${shown.lead >= 0 ? "ahead" : "behind"}`} cx={x(shown.at)} cy={y(shown.lead)} r="4.5" />
          </>
        )}
      </svg>
      {table && (
        <table className="table lead-table">
          <thead>
            <tr>
              <th>Time</th>
              <th className="num">{teamName(mine)}</th>
              <th className="num">{teamName(1 - mine)}</th>
              <th>Lead</th>
            </tr>
          </thead>
          <tbody>
            {points.map((p) => (
              <tr key={p.at}>
                <td>{matchLength(p.at)}</td>
                <td className="num">{whole(p.teams[mine])}</td>
                <td className="num">{whole(p.teams[1 - mine])}</td>
                <td>{says(p.lead)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}

// -- a player's build -------------------------------------------------------------

/** How long "Play" takes for a whole match. */
const PLAY_MS = 12_000;

function Build({ player, name, items, durationS }: { player: MatchPlayer; name: string; items: Map<number, ShopItem>; durationS: number }) {
  const [at, setAt] = useState(durationS);
  const [playing, setPlaying] = useState(false);
  const clock = useRef(0);

  useEffect(() => {
    if (!playing) return;
    clock.current = performance.now();
    const timer = window.setInterval(() => {
      const now = performance.now();
      const step = ((now - clock.current) / PLAY_MS) * durationS;
      clock.current = now;
      setAt((t) => Math.min(durationS, t + step));
    }, 100);
    return () => window.clearInterval(timer);
  }, [playing, durationS]);
  useEffect(() => {
    if (playing && at >= durationS) setPlaying(false);
  }, [playing, at, durationS]);

  const owned = player.purchases.filter((b) => ownedAt(b, at));
  const spent = (slot: ShopSlot) => owned.reduce((n, b) => n + (items.get(b.item)?.slot === slot ? (items.get(b.item)?.cost ?? 0) : 0), 0);
  const became = (b: Purchase) => {
    if (b.until === null) return "Kept";
    if (b.gone === "sold") return `Sold at ${matchLength(b.until)}`;
    const next = player.purchases.find((o) => o !== b && o.at === b.until);
    const into = next && items.get(next.item);
    return `Became part of ${into ? into.name : "another item"} at ${matchLength(b.until)}`;
  };

  if (player.purchases.length === 0) {
    return (
      <section className="match-build" aria-label="Build">
        <h3>{name} build</h3>
        <p className="muted">No purchases are recorded for this player.</p>
      </section>
    );
  }
  return (
    <section className="match-build" aria-label="Build">
      <header>
        <h3>{name} build</h3>
        <span className="faint small">
          at {matchLength(Math.round(at))} · {whole(soulsAt(player.curve, at))} souls earned
        </span>
      </header>
      <div className="build-time">
        <Button
          size="sm"
          icon={playing ? <Pause size={14} aria-hidden /> : <Play size={14} aria-hidden />}
          onClick={() => {
            if (!playing && at >= durationS) setAt(0);
            setPlaying(!playing);
          }}
        >
          {playing ? "Pause" : "Play"}
        </Button>
        <input
          type="range"
          aria-label="Time of the match"
          aria-valuetext={matchLength(Math.round(at))}
          min={0}
          max={durationS}
          step={1}
          value={Math.round(at)}
          onChange={(e) => {
            setPlaying(false);
            setAt(Number(e.target.value));
          }}
        />
      </div>
      <div className="build-slots">
        {SLOTS.map((slot) => {
          const mine = owned.filter((b) => items.get(b.item)?.slot === slot.id);
          return (
            <div key={slot.id} className={`build-slot ${slot.id}`} data-slot={slot.id}>
              <div className="build-slot-head">
                <strong>{slot.label}</strong>
                <span className="faint small">{whole(spent(slot.id))} souls</span>
              </div>
              <div className="match-items">
                {mine.length === 0 && <span className="faint small">Nothing yet</span>}
                {mine.map((b, i) => {
                  const item = items.get(b.item);
                  // biome-ignore lint/suspicious/noArrayIndexKey: an item can be bought twice
                  return item ? <ItemIcon key={i} item={item} note={`bought at ${matchLength(b.at)}`} /> : null;
                })}
              </div>
            </div>
          );
        })}
      </div>
      <details className="build-list">
        <summary>All {plural(player.purchases.length, "purchase")}</summary>
        <div className="table-wrap">
          <table className="table">
            <thead>
              <tr>
                <th className="num">Time</th>
                <th>Item</th>
                <th className="num">Price</th>
                <th>What became of it</th>
              </tr>
            </thead>
            <tbody>
              {player.purchases.map((b, i) => {
                const item = items.get(b.item);
                return item ? (
                  // biome-ignore lint/suspicious/noArrayIndexKey: an item can be bought twice
                  <tr key={i}>
                    <td className="num">{matchLength(b.at)}</td>
                    <td>
                      <span className="hero-cell">
                        <ItemIcon item={item} />
                        {item.name}
                      </span>
                    </td>
                    <td className="num">{whole(item.cost)}</td>
                    <td className="muted">{became(b)}</td>
                  </tr>
                ) : null;
              })}
            </tbody>
          </table>
        </div>
      </details>
    </section>
  );
}
