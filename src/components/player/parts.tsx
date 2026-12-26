// Pieces of the player page that stand on the overview and on pages of one's
// own alike.

import { ChevronRight } from "lucide-react";
import type { ReactNode } from "react";
import { matchLength, percent, plural, timeAgo } from "../../lib/format";
import type { Hero, HeroRecord, PlayerMatch, PlayerRecord } from "../../lib/types";
import { KIND_NAMES } from "../MatchDialog";

export type Heroes = Map<number, Hero>;

export const kdaOf = (r: { kills: number; deaths: number; assists: number }) => (r.kills + r.assists) / Math.max(1, r.deaths);
export const heroName = (heroes: Heroes, id: number): string => heroes.get(id)?.name ?? `Hero #${id}`;

export function HeroPicture({ heroes, id }: { heroes: Heroes; id: number }) {
  const url = heroes.get(id)?.icon;
  return url ? <img src={url} alt="" loading="lazy" /> : <span className="hero-blank" />;
}

/** One number, large, with what it is. */
export function Stat({ value, tone, children }: { value: string; tone?: "good" | "bad"; children: ReactNode }) {
  return (
    <div className="player-tile">
      <strong className={tone}>{value}</strong>
      <span>{children}</span>
    </div>
  );
}

export function WinRing({ record }: { record: PlayerRecord }) {
  const share = record.wins / record.matches;
  // Circumference of the ring: 2 * pi * 34.
  const ring = 213.63;
  return (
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
          {record.wins} W · {record.matches - record.wins} L
        </strong>
        <span>{plural(record.matches, "match", "matches")}</span>
      </div>
    </div>
  );
}

export function Kda({ record }: { record: PlayerRecord }) {
  const each = (n: number) => (n / record.matches).toFixed(1);
  return (
    <Stat value={kdaOf(record).toFixed(2)}>
      <span title="Kills / deaths / assists in a match, on average">
        KDA · {each(record.kills)} / {each(record.deaths)} / {each(record.assists)}
      </span>
    </Stat>
  );
}

export function Streak({ record }: { record: PlayerRecord }) {
  const what = record.streak > 0 ? (record.streak === 1 ? "win" : "wins") : record.streak === -1 ? "loss" : "losses";
  return (
    <Stat value={`${Math.abs(record.streak)} ${what}`} tone={record.streak > 0 ? "good" : "bad"}>
      in a row now
    </Stat>
  );
}

export const soulsAMinute = (r: { souls: number; timeS: number }): string => Math.round((r.souls * 60) / Math.max(1, r.timeS)).toLocaleString("en-US");

export function HeroLines({ list, heroes }: { list: HeroRecord[]; heroes: Heroes }) {
  return (
    <ul className="player-heroes">
      {list.map((h) => (
        <li key={h.heroId}>
          <span className="hero-cell">
            <HeroPicture heroes={heroes} id={h.heroId} />
            <strong className="truncate">{heroName(heroes, h.heroId)}</strong>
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
  );
}

export function MatchLines({ matches, heroes, onOpen }: { matches: PlayerMatch[]; heroes: Heroes; onOpen: (m: PlayerMatch) => void }) {
  return (
    <ul>
      {matches.map((m) => (
        <li key={m.id} className={m.won ? "won" : "lost"}>
          <button type="button" className="match-open" aria-label={`Details of the match ${m.won ? "won" : "lost"} as ${heroName(heroes, m.heroId)} ${timeAgo(m.start)}`} onClick={() => onOpen(m)}>
            <span className="hero-cell">
              <HeroPicture heroes={heroes} id={m.heroId} />
            </span>
            <span className="grow">
              <span className="block">
                <strong className={m.won ? "good" : "bad"}>{m.won ? "Won" : "Lost"}</strong> <strong>{heroName(heroes, m.heroId)}</strong>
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
  );
}

/** Matches per day of the last 13 weeks, a column per week. */
export function Activity({ days }: { days: number[] }) {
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
