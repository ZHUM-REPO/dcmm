// What the tiles of a page of one's own show.

import { useMemo } from "react";
import { api } from "../../lib/api";
import { percent, playTime, plural } from "../../lib/format";
import { useAsync } from "../../lib/hooks";
import { TILES, type Tile } from "../../lib/playerPages";
import type { HeroRecord, PlayerMatch, PlayerOverview, PlayerRecord, Which } from "../../lib/types";
import { Avatar } from "../Avatar";
import { ItemIcon } from "../MatchDialog";
import { Form } from "../PlayerStats";
import { Spinner } from "../ui";
import { Activity, HeroLines, heroName, HeroPicture, type Heroes, Kda, kdaOf, MatchLines, soulsAMinute, Stat, Streak, WinRing } from "./parts";

export interface Around {
  record: PlayerRecord;
  data: PlayerOverview;
  /** The newest matches of the chosen kind. */
  matches: PlayerMatch[];
  which: Which;
  heroes: Heroes;
  onOpen: (m: PlayerMatch) => void;
}

const share = (r: { wins: number; matches: number }) => r.wins / Math.max(1, r.matches);

function Won({ wins, matches }: { wins: number; matches: number }) {
  return (
    <span className="nowrap">
      <span className={wins * 2 >= matches ? "good" : "bad"}>{percent(wins / matches, 0)}</span> <span className="faint small">of {matches}</span>
    </span>
  );
}

function OneHero({ tile, around: { record, heroes } }: { tile: Tile; around: Around }) {
  const id = tile.hero ?? record.heroes[0]?.heroId;
  const one = record.heroes.find((h) => h.heroId === id);
  if (id === undefined) return <p className="muted small">No hero yet.</p>;
  return (
    <div className="own-hero">
      <span className="hero-cell">
        <HeroPicture heroes={heroes} id={id} />
        <strong className="truncate">{heroName(heroes, id)}</strong>
      </span>
      {one ? (
        <dl>
          <div>
            <dt>Won</dt>
            <dd>
              <Won wins={one.wins} matches={one.matches} />
            </dd>
          </div>
          <div>
            <dt>KDA</dt>
            <dd>{kdaOf(one).toFixed(2)}</dd>
          </div>
          <div>
            <dt>Souls/min</dt>
            <dd>{soulsAMinute(one)}</dd>
          </div>
          <div>
            <dt>Played</dt>
            <dd>{playTime(one.timeS)}</dd>
          </div>
        </dl>
      ) : (
        <p className="muted small">Not played in these matches.</p>
      )}
    </div>
  );
}

const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

function Weekdays({ matches }: { matches: PlayerMatch[] }) {
  const days = useMemo(() => {
    const all = DAYS.map((name) => ({ name, matches: 0, wins: 0 }));
    for (const m of matches) {
      // Sunday is 0 for JavaScript, and the last day here.
      const day = all[(new Date(m.start * 1000).getDay() + 6) % 7];
      day.matches += 1;
      if (m.won) day.wins += 1;
    }
    return all;
  }, [matches]);
  const most = Math.max(1, ...days.map((d) => d.matches));
  if (matches.length === 0) return <p className="muted small">No matches of this kind among the newest.</p>;
  return (
    <>
      <ul className="own-days">
        {days.map((d) => (
          <li key={d.name} title={`${d.name}: ${plural(d.matches, "match", "matches")}${d.matches > 0 ? `, ${percent(share(d), 0)} won` : ""}`}>
            <span className={`small ${d.matches === 0 ? "faint" : d.wins * 2 >= d.matches ? "good" : "bad"}`}>{d.matches === 0 ? "–" : percent(share(d), 0)}</span>
            <span className="own-bar">
              <span style={{ height: `${(d.matches / most) * 100}%` }} />
            </span>
            <span className="faint small">{d.name}</span>
          </li>
        ))}
      </ul>
      <p className="faint small">Your newest {matches.length} matches: how many on each day, and the share you won.</p>
    </>
  );
}

function BestHeroes({ list, heroes }: { list: HeroRecord[]; heroes: Heroes }) {
  // With few matches nothing would be left at ten: then three have to do.
  const least = list.some((h) => h.matches >= 10) ? 10 : 3;
  const best = list.filter((h) => h.matches >= least).sort((a, b) => share(b) - share(a));
  return best.length === 0 ? <p className="muted small">No hero has {least} matches yet.</p> : <HeroLines list={best.slice(0, 6)} heroes={heroes} />;
}

function GoodItems({ around: { record, which } }: { around: Around }) {
  const answer = useAsync(() => api.playerItems(which, null), [which], "numbers per item");
  const rows = useMemo(() => {
    const shop = new Map((answer.data?.shop ?? []).map((i) => [i.id, i]));
    // Seen too rarely, an item says nothing.
    const least = Math.max(5, record.matches * 0.05);
    return (answer.data?.items ?? [])
      .flatMap((r) => {
        const item = shop.get(r.item);
        return item && r.matches >= least ? [{ item, r, more: share(r) - share(record) }] : [];
      })
      .sort((a, b) => b.more - a.more)
      .slice(0, 6);
  }, [answer.data, record]);
  if (answer.loading && !answer.data) return <Spinner label="Loading your items…" />;
  if (answer.error) return <p className="muted small">Your items could not be loaded ({answer.error}).</p>;
  if (rows.length === 0) return <p className="muted small">Too few matches to say.</p>;
  return (
    <ul className="player-heroes">
      {rows.map(({ item, r, more }) => (
        <li key={item.id}>
          <span className="hero-cell">
            <ItemIcon item={item} />
            <strong className="truncate">{item.name}</strong>
          </span>
          <span className={more >= 0 ? "good nowrap" : "bad nowrap"}>
            {more >= 0 ? "+" : "−"}
            {Math.abs(Math.round(more * 100))}%
          </span>
          <Won wins={r.wins} matches={r.matches} />
        </li>
      ))}
    </ul>
  );
}

function Mates({ which }: { which: Which }) {
  const answer = useAsync(() => api.playerPeople(which, false), [which], "people met");
  if (answer.loading && !answer.data) return <Spinner label="Loading the people you met…" />;
  if (answer.error) return <p className="muted small">They could not be loaded ({answer.error}).</p>;
  const mates = answer.data?.mates.slice(0, 6) ?? [];
  if (mates.length === 0) return <p className="muted small">Nobody was on your team twice.</p>;
  return (
    <ul className="player-heroes">
      {mates.map((p) => (
        <li key={p.accountId}>
          <Avatar player={{ name: p.name ?? "?", avatar: p.avatar }} size={30} />
          <strong className="truncate grow">{p.name ?? "Name not known"}</strong>
          <Won wins={p.wins} matches={p.matches} />
        </li>
      ))}
    </ul>
  );
}

function Rank({ data }: { data: PlayerOverview }) {
  if (!data.rank) return <Stat value="–">no rank from recent ranked matches</Stat>;
  return (
    <div className="player-tile own-rank">
      {data.rank.image && <img src={data.rank.image} alt="" />}
      <div>
        <strong style={{ color: `color-mix(in srgb, ${data.rank.color} 55%, var(--text))` }}>{data.rank.name}</strong>
        <span>your rank</span>
      </div>
    </div>
  );
}

/** The inside of a tile. */
export function Widget({ tile, around }: { tile: Tile; around: Around }) {
  const { record, data, matches, which, heroes, onOpen } = around;
  const titled = (inside: React.ReactNode) => (
    <section className="own-box">
      <h2>{TILES[tile.kind].name}</h2>
      {inside}
    </section>
  );
  switch (tile.kind) {
    case "won":
      return <WinRing record={record} />;
    case "kda":
      return <Kda record={record} />;
    case "souls":
      return <Stat value={soulsAMinute(record)}>souls a minute</Stat>;
    case "played":
      return <Stat value={playTime(record.timeS)}>played</Stat>;
    case "streak":
      return <Streak record={record} />;
    case "longest":
      return <Stat value={String(record.longestWins)}>most wins in a row</Stat>;
    case "rank":
      return <Rank data={data} />;
    case "hero":
      return (
        <section className="own-box">
          <OneHero tile={tile} around={around} />
        </section>
      );
    case "form":
      return matches.length >= 5 ? <Form matches={matches} record={record} heroName={(id) => heroName(heroes, id)} /> : titled(<p className="muted small">It takes five matches of this kind.</p>);
    case "heroes":
      return titled(<HeroLines list={record.heroes.slice(0, 6)} heroes={heroes} />);
    case "best":
      return titled(<BestHeroes list={record.heroes} heroes={heroes} />);
    case "days":
      return titled(<Weekdays matches={matches} />);
    case "activity":
      return (
        <div className="own-box">
          <Activity days={data.activity} />
        </div>
      );
    case "matches":
      return titled(<MatchLines matches={matches.slice(0, 8)} heroes={heroes} onOpen={onOpen} />);
    case "items":
      return titled(<GoodItems around={around} />);
    case "people":
      return titled(<Mates which={which} />);
  }
}
