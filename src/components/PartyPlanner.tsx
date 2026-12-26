// Stats > Party: which line-ups the queue can make of what a party offers,
// and how such line-ups do.

import { Plus, UserPlus, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import { formatCount, percent } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import { readPref, writePref } from "../lib/prefs";
import type { Hero, PartyRating } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Empty, Modal, Notice, Spinner } from "./ui";

const PLAYERS = 6;
/** The places for heroes a player offers. */
const PLACES = [0, 1, 2];
const OFFERED = PLACES.length;
const PREF = "party";

interface Player {
  name: string;
  heroes: number[];
}

/** The party of the last time; two players who offer nothing at first. */
function remembered(): Player[] {
  try {
    const list: unknown = JSON.parse(readPref(PREF) ?? "null");
    const read = (Array.isArray(list) ? list : []).slice(0, PLAYERS).map((p): Player => {
      const heroes: unknown[] = Array.isArray(p?.heroes) ? p.heroes : [];
      return { name: typeof p?.name === "string" ? p.name.slice(0, 40) : "", heroes: heroes.filter((h): h is number => Number.isInteger(h)).slice(0, OFFERED) };
    });
    if (read.length >= 2) return read;
  } catch (error) {
    logger.warn("the party of the last time could not be read", error);
  }
  return [
    { name: "", heroes: [] },
    { name: "", heroes: [] },
  ];
}

const nameOf = (players: Player[], i: number): string => players[i]?.name.trim() || (i === 0 ? "You" : `Player ${i + 1}`);

export function PartyPlanner({ days, minBadge }: { days: number; minBadge: number | null }) {
  const [players, setPlayersState] = useState(remembered);
  const [picking, setPicking] = useState<{ player: number; place: number } | null>(null);
  const [all, setAll] = useState(false);
  const setPlayers = (next: Player[]) => {
    writePref(PREF, JSON.stringify(next));
    setPlayersState(next);
  };
  const change = (i: number, patch: Partial<Player>) => setPlayers(players.map((p, n) => (n === i ? { ...p, ...patch } : p)));
  const heroes = useAsync(() => api.getHeroes(), [], "hero list");
  const byId = useMemo(() => new Map((heroes.data ?? []).map((h) => [h.id, h])), [heroes.data]);

  // Only what is offered counts, not how somebody is called.
  const offers = JSON.stringify(players.map((p) => p.heroes));
  const ready = players.filter((p) => p.heroes.length > 0).length >= 2;
  const rating = useAsync<PartyRating | null>(() => (ready ? api.partyRate(JSON.parse(offers), days, minBadge) : Promise.resolve(null)), [offers, ready, days, minBadge], "party");
  useEffect(() => setAll(false), [offers]);

  // The heroes the connected account played most, for the first player.
  const player = useApp((s) => s.player);
  const mine = useAsync(() => (player ? api.playerOverview(false, { kind: null, since: null, until: null }) : Promise.resolve(null)), [player?.accountId], "most played heroes").data;
  const usual = mine?.records.all.heroes.slice(0, OFFERED).map((h) => h.heroId) ?? [];
  // A line-up has one hero for each player who offers any, in their order.
  const who = players.map((p, i) => ({ p, i })).filter(({ p }) => p.heroes.some((h) => byId.size === 0 || byId.has(h)));
  const found = rating.data;
  const shown = found ? (all ? found.lineups : found.lineups.slice(0, 8)) : [];
  return (
    <div className="party">
      <section aria-label="Players">
        {players.map((p, i) => (
          // biome-ignore lint/suspicious/noArrayIndexKey: a player is their place
          <div key={i} className="party-player">
            <input className="input" aria-label={`Name of player ${i + 1}`} placeholder={nameOf([], i)} value={p.name} maxLength={40} onChange={(e) => change(i, { name: e.target.value })} />
            {PLACES.map((place) => {
              const id = p.heroes[place];
              const hero = id === undefined ? undefined : byId.get(id);
              // Places are filled from the left.
              if (id === undefined && place > p.heroes.length) return <span key={place} className="party-hero none" />;
              return (
                <button
                  key={place}
                  type="button"
                  className={`party-hero${id === undefined ? " empty" : ""}`}
                  aria-label={id === undefined ? `Add a hero for ${nameOf(players, i)}` : `${hero?.name ?? `Hero #${id}`}, offered by ${nameOf(players, i)}`}
                  title={id === undefined ? "Add a hero" : `${hero?.name ?? `Hero #${id}`}: choose another one, or none`}
                  onClick={() => setPicking({ player: i, place })}
                >
                  {id === undefined ? <Plus size={16} aria-hidden /> : hero?.icon ? <img src={hero.icon} alt="" /> : `#${id}`}
                </button>
              );
            })}
            {i === 0 && p.heroes.length === 0 && usual.length > 0 && (
              <Button size="sm" variant="ghost" onClick={() => change(0, { heroes: usual })}>
                My most played
              </Button>
            )}
            {players.length > 2 && (
              <button type="button" className="mini danger" aria-label={`Take ${nameOf(players, i)} out of the party`} title="Take out of the party" onClick={() => setPlayers(players.filter((_, n) => n !== i))}>
                <X size={14} aria-hidden />
              </button>
            )}
          </div>
        ))}
        {players.length < PLAYERS && (
          <Button size="sm" icon={<UserPlus size={14} aria-hidden />} onClick={() => setPlayers([...players, { name: "", heroes: [] }])}>
            Add a player
          </Button>
        )}
      </section>

      {!ready ? (
        <Empty title="Who wants to play what?">Give at least two players the heroes they offer in the queue, up to three each. The game gives each of them one.</Empty>
      ) : rating.error ? (
        <Empty title="The line-ups could not be rated" actions={<Button onClick={rating.reload}>Try again</Button>}>
          {rating.error}
        </Empty>
      ) : !found ? (
        <Spinner label="Looking at how these heroes do together…" />
      ) : found.lineups.length === 0 ? (
        <Notice tone="warning">These players want the same heroes, so no line-up is possible. Give one of them another hero.</Notice>
      ) : (
        <section aria-label="Line-ups" className={rating.loading ? "loading" : undefined}>
          {found.usual !== null && (
            <p>
              <strong className={`party-usual ${found.usual >= 0.5 ? "good" : "bad"}`}>{percent(found.usual)}</strong> of such matches are won
              {found.lineups.length > 1 && ", on average over the line-ups you can get"}.
            </p>
          )}
          {found.advice.length > 0 && (
            <ul className="party-advice small">
              {found.advice.map((a) => (
                <li key={a.player}>
                  {nameOf(players, a.player)}: {byId.get(a.hero)?.name ?? `Hero #${a.hero}`}
                  {a.insteadOf === null ? " as one more choice" : ` instead of ${byId.get(a.insteadOf)?.name ?? `Hero #${a.insteadOf}`}`} would add {(a.adds * 100).toFixed(1)} points
                </li>
              ))}
            </ul>
          )}
          <div className="table-wrap">
            <table className="table" aria-label="Your line-ups">
              <thead>
                <tr>
                  {who.map(({ i }) => (
                    <th key={i}>{nameOf(players, i)}</th>
                  ))}
                  <th className="num">Won</th>
                  <th className="num">{who.length === 2 ? "Matches together" : ""}</th>
                </tr>
              </thead>
              <tbody>
                {shown.map((l) => (
                  <tr key={l.heroes.join()}>
                    {l.heroes.map((id) => (
                      <td key={id}>
                        <span className="hero-cell">
                          {byId.get(id)?.icon ? <img src={byId.get(id)?.icon ?? ""} alt="" loading="lazy" /> : <span className="hero-blank" />}
                          {byId.get(id)?.name ?? `Hero #${id}`}
                        </span>
                      </td>
                    ))}
                    <td className="num">
                      <span className={`rate ${l.share >= 0.5 ? "up" : "down"}`}>{percent(l.share)}</span>
                    </td>
                    <td className="num faint">{l.matches === null ? "estimated" : formatCount(l.matches)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {found.lineups.length > shown.length && (
            <Button size="sm" variant="ghost" onClick={() => setAll(true)}>
              Show all {found.lineups.length}
            </Button>
          )}
          <p className="faint small">
            These are everybody's matches in that time, not yours. {who.length > 2 && "No line-up of three or more was played often enough, so it is estimated from how its heroes do alone and two by two. "}
            Data: deadlock-api.com
          </p>
        </section>
      )}

      {picking && (
        <HeroChoice
          heroes={heroes.data ?? []}
          taken={players[picking.player].heroes}
          now={players[picking.player].heroes[picking.place]}
          who={nameOf(players, picking.player)}
          onClose={() => setPicking(null)}
          onChoose={(id) => {
            const next = [...players[picking.player].heroes];
            if (id === null) next.splice(picking.place, 1);
            else next[picking.place] = id;
            change(picking.player, { heroes: next });
            setPicking(null);
          }}
        />
      )}
    </div>
  );
}

function HeroChoice({ heroes, taken, now, who, onChoose, onClose }: { heroes: Hero[]; taken: number[]; now: number | undefined; who: string; onChoose: (id: number | null) => void; onClose: () => void }) {
  const sorted = useMemo(() => [...heroes].sort((a, b) => a.name.localeCompare(b.name)), [heroes]);
  return (
    <Modal
      title={`A hero for ${who}`}
      onClose={onClose}
      footer={
        now !== undefined && (
          <Button variant="ghost" onClick={() => onChoose(null)}>
            None here
          </Button>
        )
      }
    >
      {heroes.length === 0 ? (
        <p className="muted">The list of heroes could not be loaded.</p>
      ) : (
        <div className="party-choice">
          {sorted.map((h) => (
            <button key={h.id} type="button" className={h.id === now ? "active" : ""} disabled={taken.includes(h.id) && h.id !== now} onClick={() => onChoose(h.id)}>
              {h.icon ? <img src={h.icon} alt="" loading="lazy" /> : <span className="hero-blank" />}
              <span className="truncate">{h.name}</span>
            </button>
          ))}
        </div>
      )}
    </Modal>
  );
}
