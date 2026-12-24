// A match while it goes on: what the bar at the top of the game's screen
// shows, with the way it went so far. The bar writes it into the game's log;
// see crates/dcmm-core/src/live.rs.

import { Radio, Skull, WifiOff } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import { formatCount, heroKey, matchLength, percent } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import type { Hero, LiveGame, LivePlayer, LiveTeam, LiveView } from "../lib/types";
import { useApp } from "../store/app";
import { BalanceChart } from "./BalanceChart";
import { Badge, Button, Empty, Notice, Spinner } from "./ui";

/** Between two looks, in milliseconds; the bar writes every two seconds. */
const EVERY = 2000;

const souls = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(n));

function useLive(): { view: LiveView | null; problem: string | null; again: () => void } {
  const [view, setView] = useState<LiveView | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [turn, setTurn] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `turn` asks at once
  useEffect(() => {
    let gone = false;
    let timer = 0;
    const ask = async () => {
      try {
        const next = await api.liveView();
        if (gone) return;
        setView(next);
        setProblem(null);
      } catch (e) {
        logger.warn("live match: it could not be read", e);
        if (!gone) setProblem((e as { message?: string })?.message ?? String(e));
      }
      if (!gone) timer = window.setTimeout(() => void ask(), EVERY);
    };
    void ask();
    return () => {
      gone = true;
      window.clearTimeout(timer);
    };
  }, [turn]);
  return { view, problem, again: () => setTurn((t) => t + 1) };
}

/** What it is, before it is switched on. */
function Intro({ onStart, busy }: { onStart: () => void; busy: boolean }) {
  return (
    <section className="card live-intro">
      <Radio size={34} aria-hidden />
      <div>
        <h2>See your match here while you play</h2>
        <p>
          Souls, levels, kills and damage of all twelve players, and how the lead went, for example on a second screen. DCMM adds a small script to the bar at the top of the game's screen. It writes what the bar
          shows into the game's log on this PC, and DCMM reads it there. It knows nothing that you do not see yourself, and nothing leaves your PC.
        </p>
        <p className="muted small">Like a HUD mod it changes the game's interface. Valve has let such mods be so far, but has not promised anything.</p>
        <Button variant="primary" busy={busy} onClick={onStart}>
          Switch it on
        </Button>
      </div>
    </section>
  );
}

/** `counted`: the game has counted kills, assists and damage at least once. */
function PlayerRow({ player, hero, counted }: { player: LivePlayer; hero: Hero | undefined; counted: boolean }) {
  const count = (n: number | null) => (counted && n !== null ? formatCount(n) : "–");
  return (
    <tr className={`${player.me ? "me" : ""}${player.dead ? " dead" : ""}`}>
      <td>
        <span className="hero-cell">
          {hero?.icon ? <img src={hero.icon} alt="" /> : <span className="hero-blank" />}
          <span className="live-who">
            <strong>{hero?.name ?? (player.hero || "?")}</strong>
            <span className="faint small truncate">{player.me ? `${player.name} (you)` : player.name}</span>
          </span>
          {player.dead && (
            <Badge tone="danger" title="Dead">
              <Skull size={12} aria-hidden /> {player.backIn !== null ? `${player.backIn} s` : "dead"}
            </Badge>
          )}
          {player.disconnected && (
            <Badge tone="warning" title="Has lost the connection">
              <WifiOff size={12} aria-hidden /> away
            </Badge>
          )}
        </span>
      </td>
      <td className="num">{player.level ?? "–"}</td>
      <td className="num">{player.souls === null ? "–" : souls(player.souls)}</td>
      <td className="num">
        {count(player.kills)} / {player.deaths ?? "–"} / {count(player.assists)}
      </td>
      <td className="num">{count(player.objectiveDamage)}</td>
    </tr>
  );
}

function Team({ title, team, heroes, counted }: { title: string; team: LiveTeam; heroes: Map<string, Hero>; counted: boolean }) {
  const players = useMemo(() => [...team.players].sort((a, b) => (b.souls ?? 0) - (a.souls ?? 0)), [team.players]);
  return (
    <section className="card live-team" aria-label={title}>
      <h2>
        {title} <span className="muted small">{souls(team.souls)} souls</span>
      </h2>
      <table className="table">
        <thead>
          <tr>
            <th>Hero</th>
            <th className="num" title="Level">
              Lvl
            </th>
            <th className="num">Souls</th>
            <th className="num">K / D / A</th>
            <th className="num" title="Damage to objectives: guardians, walkers and what is behind them">
              Obj.
            </th>
          </tr>
        </thead>
        <tbody>
          {players.map((p) => (
            <PlayerRow key={`${p.hero} ${p.name}`} player={p} hero={heroes.get(heroKey(p.hero))} counted={counted} />
          ))}
        </tbody>
      </table>
    </section>
  );
}

function Game({ game }: { game: LiveGame }) {
  const list = useAsync(() => api.getHeroes(), [], "hero list");
  const heroes = useMemo(() => new Map((list.data ?? []).map((h) => [heroKey(h.name), h])), [list.data]);
  const [chosen, setChosen] = useState<number | null>(null);
  const { friends, enemies, moments, clock, counted } = game;
  const lead = friends.souls - enemies.souls;
  const me = friends.players.find((p) => p.me);
  const points = moments.map((m) => ({ at: m.at, value: m.lead }));
  const last = points.at(-1)?.at ?? 0;
  const step = last > 2400 ? 600 : last > 900 ? 300 : last > 240 ? 60 : 30;
  const at = chosen === null ? null : moments[chosen];
  return (
    <>
      <header className="card live-head">
        <div className="live-side">
          <strong>{souls(friends.souls)}</strong>
          <span className="muted small">your team{counted !== null && ` · ${friends.kills} kills`}</span>
        </div>
        <div className="live-clock">
          <Badge tone={game.over ? "muted" : "success"}>{game.over ? "Over" : "Live"}</Badge>
          <strong>{clock === null ? "–:––" : matchLength(clock)}</strong>
          <span className={lead === 0 ? "muted" : lead > 0 ? "up" : "down"}>{lead === 0 ? "even" : `${souls(Math.abs(lead))} ${lead > 0 ? "ahead" : "behind"}`}</span>
        </div>
        <div className="live-side">
          <strong>{souls(enemies.souls)}</strong>
          <span className="muted small">their team{counted !== null && ` · ${enemies.kills} kills`}</span>
        </div>
      </header>
      {me && me.souls !== null && clock !== null && clock > 0 && (
        <dl className="live-me">
          <div>
            <dt>Your souls a minute</dt>
            <dd>{Math.round(me.souls / (clock / 60))}</dd>
          </div>
          <div>
            <dt>Your share of the team's souls</dt>
            <dd>{friends.souls > 0 ? percent(me.souls / friends.souls) : "–"}</dd>
          </div>
          <div>
            <dt>Kills you had a part in</dt>
            <dd>{counted !== null && friends.kills > 0 ? percent(Math.min(1, ((me.kills ?? 0) + (me.assists ?? 0)) / friends.kills)) : "–"}</dd>
          </div>
        </dl>
      )}
      {points.length > 1 && last > 0 && (
        <section className="card">
          <h2>
            Lead in souls{" "}
            {at && (
              <span className="muted small">
                {matchLength(at.at)}: {souls(Math.abs(at.lead))} {at.lead >= 0 ? "ahead" : "behind"}
                {at.mine !== null && `, you had ${souls(at.mine)}`}
              </span>
            )}
          </h2>
          <BalanceChart
            points={points}
            height={190}
            sides={["Your team is ahead", "Their team is ahead"]}
            summary={`Your team is ${souls(Math.abs(lead))} souls ${lead >= 0 ? "ahead" : "behind"} after ${matchLength(last)}.`}
            ticks={Array.from({ length: Math.floor(last / step) + 1 }, (_, i) => ({ at: i * step, label: matchLength(i * step) }))}
            axis={(value) => (value === 0 ? "0" : souls(Math.abs(value)))}
            chosen={chosen !== null && chosen < points.length ? chosen : null}
            onChoose={setChosen}
          />
        </section>
      )}
      <div className="live-teams">
        <Team title="Your team" team={friends} heroes={heroes} counted={counted !== null} />
        <Team title="Their team" team={enemies} heroes={heroes} counted={counted !== null} />
      </div>
      {counted !== clock && (
        <p className="muted small">
          {counted === null
            ? "Kills and assists come with your first look at the scoreboard in the game (Tab): Deadlock counts them only while it is open. Deaths are counted all the time."
            : `Kills, assists and damage are from ${matchLength(counted)}, your last look at the scoreboard (Tab): Deadlock counts them only while it is open. Deaths are counted all the time.`}
        </p>
      )}
    </>
  );
}

const PLACES: Partial<Record<string, string>> = {
  menu: "You are in the main menu.",
  hideout: "You are in the hideout.",
  queue: "Looking for a match…",
};

export function LiveMatch() {
  const { view, problem, again } = useLive();
  const launch = useApp((s) => s.settings.launch);
  const saveSettings = useApp((s) => s.saveSettings);
  const applyNow = useApp((s) => s.applyNow);
  const [busy, setBusy] = useState(false);
  const save = async (change: Parameters<typeof saveSettings>[0]) => {
    setBusy(true);
    await saveSettings(change);
    setBusy(false);
    again();
  };
  if (!view) return problem ? <Empty title="The match could not be read">{problem}</Empty> : <Spinner label="Looking for your match…" />;
  if (!view.on) return <Intro busy={busy} onStart={() => void save({ liveView: true, launch: { ...launch, consoleLog: true } })} />;
  const game = view.live?.game ?? null;
  const place = view.live ? PLACES[view.live.scene.phase] : undefined;
  return (
    <>
      {!view.logging && (
        <Notice
          tone="warning"
          actions={
            <Button busy={busy} onClick={() => void save({ launch: { ...launch, consoleLog: true } })}>
              Switch it on
            </Button>
          }
        >
          Deadlock has to write its console log for this. The launch option is off.
        </Notice>
      )}
      {!view.applied &&
        (view.running ? (
          <Notice tone="warning">The bar is not in the game yet. It gets there when Deadlock is closed and your changes are applied.</Notice>
        ) : (
          <Notice tone="warning" actions={<Button onClick={() => void applyNow().then(again)}>Apply</Button>}>
            The bar is not in the game folder yet.
          </Notice>
        ))}
      {game ? (
        <Game game={game} />
      ) : !view.running ? (
        <Empty icon={<Radio size={40} />} title="Deadlock is not running">
          Start it with mods, and your match shows here.
        </Empty>
      ) : !view.modded ? (
        <Empty icon={<Radio size={40} />} title="Deadlock runs without mods">
          The live view is a part of your mods. Start Deadlock with "Launch modded".
        </Empty>
      ) : !view.live ? (
        <Empty icon={<Radio size={40} />} title="Deadlock writes no log">
          It was started before the live view was switched on. Start it once more.
        </Empty>
      ) : (
        <Empty icon={<Radio size={40} />} title={place ?? "Waiting for the first numbers"}>
          {place ? "Your next match shows here by itself." : "They come a few seconds after the bar is on the screen."}
        </Empty>
      )}
      <p className="faint small">
        The numbers are those of the bar in the game.{" "}
        <button type="button" className="link small" disabled={busy} onClick={() => void save({ liveView: false })}>
          Switch the live view off
        </button>
      </p>
    </>
  );
}
