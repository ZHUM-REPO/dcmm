// The parts of the player page beyond the overview: how it has been going
// lately, and the numbers per hero, per item and per person met.

import { ExternalLink } from "lucide-react";
import { type ReactNode, useMemo, useState } from "react";
import { api } from "../lib/api";
import { formatDate, matchLength, percent, playTime, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import type { Hero, HeroNumbers, HeroRecord, ItemRecord, MatchKind, MetPerson, PlayerMatch, PlayerRecord, ShopItem, ShopSlot } from "../lib/types";
import { Avatar } from "./Avatar";
import { BalanceChart } from "./BalanceChart";
import { ItemIcon } from "./MatchDialog";
import { steamPage } from "./PlayerButton";
import { type Column, SortTable } from "./SortTable";
import { Button, Empty, Segmented, Spinner } from "./ui";

const whole = (n: number) => Math.round(n).toLocaleString("en-US");
const kda = (r: { kills: number; deaths: number; assists: number }) => (r.kills + r.assists) / Math.max(1, r.deaths);

/** "62 %" with the matches behind it. */
function Won({ wins, matches }: { wins: number; matches: number }) {
  return (
    <span className="nowrap">
      <span className={wins * 2 >= matches ? "good" : "bad"}>{percent(wins / matches, 0)}</span>{" "}
      <span className="faint small">
        {wins} W · {matches - wins} L
      </span>
    </span>
  );
}

// -- form ---------------------------------------------------------------------------

/** Matches the form looks back at. */
const FORM_MATCHES = 50;

/** Wins minus losses over the newest matches (given newest first). */
export function Form({ matches, record, heroName }: { matches: PlayerMatch[]; record: PlayerRecord; heroName: (id: number) => string }) {
  const [at, setAt] = useState<number | null>(null);
  const recent = useMemo(() => matches.slice(0, FORM_MATCHES).reverse(), [matches]);
  const points = useMemo(() => {
    let balance = 0;
    return [{ at: 0, value: 0 }, ...recent.map((m, i) => ({ at: i + 1, value: (balance += m.won ? 1 : -1) }))];
  }, [recent]);
  if (recent.length < 5) return null;

  const wins = recent.filter((m) => m.won).length;
  const signed = (n: number) => (n > 0 ? `+${n}` : n < 0 ? `−${-n}` : "0");
  const total = signed(points[points.length - 1].value);
  const match = at !== null && at > 0 ? recent[at - 1] : null;
  const usual = record.matches > recent.length ? `, ${percent(record.wins / record.matches, 0)} over all ${whole(record.matches)}` : "";
  const says = `${total} over the last ${recent.length} matches: ${wins} W · ${recent.length - wins} L, ${percent(wins / recent.length, 0)} won${usual}`;
  return (
    <section className="player-form" aria-label="Form">
      <header>
        <h2>Form</h2>
        <span className="muted small" aria-live="polite">
          {match ? `${formatDate(match.start)}, ${match.won ? "won" : "lost"} as ${heroName(match.heroId)}: ${signed(points[at ?? 0].value)}` : says}
        </span>
      </header>
      <BalanceChart
        points={points}
        height={130}
        sides={["More wins than losses", "More losses than wins"]}
        summary={`Wins minus losses: ${says}.`}
        ticks={[
          { at: 0, label: `${recent.length} matches ago` },
          { at: recent.length, label: "now" },
        ]}
        axis={signed}
        counts
        chosen={at}
        onChoose={setAt}
      />
    </section>
  );
}

// -- shared by the tables ---------------------------------------------------------------

const LEAST = [1, 3, 5, 10, 20, 50];

/** Leaves out what was seen too rarely to say much. */
function AtLeast({ value, most, onChange }: { value: number; most: number; onChange: (n: number) => void }) {
  return (
    <select className="input" aria-label="Fewest matches" value={value} onChange={(e) => onChange(Number(e.target.value))}>
      {LEAST.filter((n) => n === 1 || n <= most).map((n) => (
        <option key={n} value={n}>
          {n === 1 ? "Any number of matches" : `At least ${n} matches`}
        </option>
      ))}
    </select>
  );
}

function Unavailable({ what, error, retry }: { what: string; error: string; retry: () => void }) {
  return (
    <Empty title={`${what} could not be loaded`} actions={<Button onClick={retry}>Try again</Button>}>
      {error}
    </Empty>
  );
}

interface TabProps {
  record: PlayerRecord;
  /** `null` for all kinds of matches. */
  kind: MatchKind | null;
  heroes: Map<number, Hero>;
}

function heroCell(id: number, heroes: Map<number, Hero>): ReactNode {
  const hero = heroes.get(id);
  return (
    <span className="hero-cell">
      {hero?.icon ? <img src={hero.icon} alt="" loading="lazy" /> : <span className="hero-blank" />}
      {hero?.name ?? `Hero #${id}`}
    </span>
  );
}

// -- heroes -----------------------------------------------------------------------------

interface HeroRow {
  record: HeroRecord;
  /** From the matches the Deadlock API has a full record of. */
  numbers: HeroNumbers | undefined;
}

export function HeroesTab({ record, kind, heroes }: TabProps) {
  const [least, setLeast] = useState(1);
  const numbers = useAsync(() => api.playerHeroes(kind), [kind], "numbers per hero");
  const rows = useMemo<HeroRow[]>(() => {
    const byHero = new Map((numbers.data ?? []).map((n) => [n.heroId, n]));
    return record.heroes.filter((h) => h.matches >= least).map((h) => ({ record: h, numbers: byHero.get(h.heroId) }));
  }, [record, numbers.data, least]);
  const columns = useMemo<Column<HeroRow>[]>(() => {
    const perMinute = (n: number, h: HeroRecord) => (h.timeS > 0 ? (n * 60) / h.timeS : 0);
    const from = (pick: (n: HeroNumbers) => number, write: (n: number) => string) => ({
      value: (r: HeroRow) => (r.numbers ? pick(r.numbers) : null),
      show: (r: HeroRow) => (r.numbers ? write(pick(r.numbers)) : "–"),
    });
    return [
      { id: "hero", label: "Hero", value: (r) => heroes.get(r.record.heroId)?.name ?? `Hero #${r.record.heroId}`, show: (r) => heroCell(r.record.heroId, heroes) },
      { id: "matches", label: "Matches", value: (r) => r.record.matches, show: (r) => whole(r.record.matches) },
      { id: "won", label: "Won", value: (r) => r.record.wins / r.record.matches, show: (r) => <Won wins={r.record.wins} matches={r.record.matches} /> },
      { id: "kda", label: "KDA", title: "Kills and assists for each death", value: (r) => kda(r.record), show: (r) => kda(r.record).toFixed(2) },
      { id: "souls", label: "Souls/min", value: (r) => perMinute(r.record.souls, r.record), show: (r) => whole(perMinute(r.record.souls, r.record)) },
      { id: "damage", label: "Damage/min", title: "Damage to heroes a minute", ...from((n) => n.damagePerMin, whole) },
      { id: "objectives", label: "Objectives/min", title: "Damage to objectives a minute", ...from((n) => n.objectiveDamagePerMin, whole) },
      { id: "accuracy", label: "Accuracy", title: "Share of shots that hit something", ...from((n) => n.accuracy, (n) => percent(n, 0)) },
      { id: "headshots", label: "Headshots", title: "Share of the hits on heroes", ...from((n) => n.headshots, (n) => percent(n, 0)) },
      { id: "mvp", label: "MVP", title: "Matches as the most valuable player", ...from((n) => n.mvp, whole) },
      { id: "time", label: "Played", value: (r) => r.record.timeS, show: (r) => playTime(r.record.timeS) },
    ];
  }, [heroes]);

  return (
    <>
      <div className="row wrap player-filters">
        <span className="muted small grow">{plural(record.heroes.length, "hero", "heroes")} in {plural(record.matches, "match", "matches")}</span>
        <AtLeast value={least} most={record.heroes[0]?.matches ?? 0} onChange={setLeast} />
      </div>
      <SortTable label="Your heroes" rows={rows} columns={columns} first="matches" rowKey={(r) => r.record.heroId} loading={numbers.loading} />
      {numbers.error && (
        <p className="muted small">
          Damage, accuracy and awards could not be loaded ({numbers.error}){" "}
          <Button size="sm" variant="ghost" onClick={numbers.reload}>
            Try again
          </Button>
        </p>
      )}
    </>
  );
}

// -- items ------------------------------------------------------------------------------

interface ItemRow {
  record: ItemRecord;
  item: ShopItem;
}
const SLOT_NAMES: Record<ShopSlot, string> = { weapon: "Weapon", vitality: "Vitality", spirit: "Spirit" };

export function ItemsTab({ record, kind, heroes }: TabProps) {
  const [hero, setHero] = useState<number | null>(null);
  const [slot, setSlot] = useState<ShopSlot | "all">("all");
  const [least, setLeast] = useState(record.matches >= 30 ? 3 : 1);
  // A hero that was not played in this kind of match has no items there.
  const picked = hero !== null && record.heroes.some((h) => h.heroId === hero) ? hero : null;
  const answer = useAsync(() => api.playerItems(kind, picked), [kind, picked], "numbers per item");
  const base = picked === null ? record : (record.heroes.find((h) => h.heroId === picked) ?? record);
  const usual = base.wins / Math.max(1, base.matches);
  const rows = useMemo<ItemRow[]>(() => {
    const shop = new Map((answer.data?.shop ?? []).map((i) => [i.id, i]));
    return (answer.data?.items ?? []).flatMap((r) => {
      const item = shop.get(r.item);
      return item && (slot === "all" || item.slot === slot) && r.matches >= least ? [{ record: r, item }] : [];
    });
  }, [answer.data, slot, least]);
  const columns = useMemo<Column<ItemRow>[]>(() => {
    const won = (r: ItemRow) => r.record.wins / r.record.matches;
    return [
      {
        id: "item",
        label: "Item",
        value: (r) => r.item.name,
        show: (r) => (
          <span className="hero-cell">
            <ItemIcon item={r.item} />
            {r.item.name}
          </span>
        ),
      },
      { id: "slot", label: "Kind", value: (r) => SLOT_NAMES[r.item.slot], show: (r) => SLOT_NAMES[r.item.slot] },
      { id: "cost", label: "Price", value: (r) => r.item.cost, show: (r) => whole(r.item.cost) },
      { id: "matches", label: "Matches", value: (r) => r.record.matches, show: (r) => whole(r.record.matches) },
      { id: "won", label: "Won", value: won, show: (r) => <Won wins={r.record.wins} matches={r.record.matches} /> },
      {
        id: "against",
        label: "vs. usual",
        title: `Compared with the ${percent(usual, 0)} you win ${picked === null ? "in all these matches" : "with this hero"}`,
        value: (r) => won(r) - usual,
        show: (r) => {
          const points = Math.round((won(r) - usual) * 100);
          return <span className={points > 0 ? "good" : points < 0 ? "bad" : "faint"}>{points > 0 ? `+${points}` : points < 0 ? `−${-points}` : "0"}%</span>;
        },
      },
      { id: "bought", label: "Bought at", title: "On average", value: (r) => r.record.boughtAt, show: (r) => matchLength(r.record.boughtAt) },
    ];
  }, [usual, picked]);

  return (
    <>
      <div className="row wrap player-filters">
        <Segmented
          label="Kind of item"
          value={slot}
          onChange={setSlot}
          options={[
            { value: "all", label: "All items" },
            { value: "weapon", label: "Weapon" },
            { value: "vitality", label: "Vitality" },
            { value: "spirit", label: "Spirit" },
          ]}
        />
        <span className="grow" />
        <select className="input" aria-label="Hero" value={picked ?? ""} onChange={(e) => setHero(e.target.value === "" ? null : Number(e.target.value))}>
          <option value="">Every hero</option>
          {record.heroes.map((h) => (
            <option key={h.heroId} value={h.heroId}>
              {heroes.get(h.heroId)?.name ?? `Hero #${h.heroId}`} ({h.matches})
            </option>
          ))}
        </select>
        <AtLeast value={least} most={Math.max(least, base.matches)} onChange={setLeast} />
      </div>
      {!answer.data && answer.loading ? (
        <Spinner label="Loading your items…" />
      ) : answer.error ? (
        <Unavailable what="Your items" error={answer.error} retry={answer.reload} />
      ) : rows.length === 0 ? (
        <Empty title="No items here">Lower the number of matches or pick another hero.</Empty>
      ) : (
        <>
          <SortTable label="Your items" rows={rows} columns={columns} first="matches" rowKey={(r) => r.item.id} loading={answer.loading} />
          <p className="faint small">Whoever is ahead can buy more, so expensive items look better than they are. Compare items of a similar price.</p>
        </>
      )}
    </>
  );
}

// -- people -----------------------------------------------------------------------------

export function PeopleTab({ kind }: { kind: MatchKind | null }) {
  const [friends, setFriends] = useState(false);
  const answer = useAsync(() => api.playerPeople(kind, friends), [kind, friends], "people met");
  if (!answer.data && answer.loading) return <Spinner label="Loading the people you met…" />;
  if (answer.error) return <Unavailable what="The people you met" error={answer.error} retry={answer.reload} />;
  const { mates, opponents } = answer.data ?? { mates: [], opponents: [] };
  return (
    <div className={`player-people${answer.loading ? " loading" : ""}`}>
      <section>
        <header>
          <h2>On your team</h2>
          <label className="check-line small">
            <input type="checkbox" checked={friends} onChange={(e) => setFriends(e.target.checked)} />
            Steam friends only
          </label>
        </header>
        <People people={mates} empty={friends ? "No Steam friend was on your team twice, or their list of friends is private." : "Nobody was on your team twice."} />
      </section>
      <section>
        <header>
          <h2>Against you</h2>
        </header>
        <People people={opponents} empty="Nobody was on the other team twice." />
      </section>
    </div>
  );
}

function People({ people, empty }: { people: MetPerson[]; empty: string }) {
  if (people.length === 0) return <p className="muted">{empty}</p>;
  return (
    <ul className="player-heroes">
      {people.map((p) => (
        <li key={p.accountId}>
          <Avatar player={{ name: p.name ?? "?", avatar: p.avatar }} size={30} />
          <span className="grow">
            {p.name ? <strong className="truncate">{p.name}</strong> : <span className="faint">Name not known</span>}
            <span className="block faint small">{plural(p.matches, "match", "matches")}</span>
          </span>
          <Won wins={p.wins} matches={p.matches} />
          <button type="button" className="btn btn-ghost btn-sm btn-icon" aria-label={`Steam page of ${p.name ?? "this player"}`} title="Steam page" onClick={() => void api.openExternal(steamPage(p.accountId))}>
            <ExternalLink size={14} aria-hidden />
          </button>
        </li>
      ))}
    </ul>
  );
}
