// The chapters of Deadlock Wrapped. A chapter is left out when there is
// nothing to tell (no ranked matches, no teammates seen twice, ...).

import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { isCalm } from "../lib/motion";
import { Avatar } from "../components/Avatar";
import { matchLength, percent, plural } from "../lib/format";
import type { Hero, HeroRecord, PlayerMatch, WrappedRun, WrappedStory, WrappedYear } from "../lib/types";
import { DayDial, Moon, STAR, Sky, StarLine, chance, hourName } from "./shapes";
import { SharePicture } from "./SharePicture";
import { ALL_ROUNDER, TYPES, traitName, traitPhrase, traitValue } from "./traits";

export interface Chapter {
  id: string;
  /** Its name in the list of chapters. */
  name: string;
  /** How long it stays when the story plays by itself. */
  seconds: number;
  /** The class that gives it its colors. */
  tone: string;
  style?: CSSProperties;
  body: ReactNode;
}

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const day = (unix: number) => new Date(unix * 1000).toLocaleDateString("en-US", { month: "long", day: "numeric" });
const count = (n: number) => Math.round(n).toLocaleString("en-US");
const hoursOf = (seconds: number) => Math.round(seconds / 3600);
const matchesText = (n: number) => plural(n, "match", "matches");
const kda = (r: { kills: number; deaths: number; assists: number }) => (r.kills + r.assists) / Math.max(1, r.deaths);
/** The first place of the largest number. */
const top = (list: number[]) => list.indexOf(Math.max(...list));
/** Movement is left out: Windows asks for it, or Settings > Application does. */
export const calm = isCalm;

/** A number that counts up when its chapter opens. */
function Count({ to, format = count }: { to: number; format?: (n: number) => string }) {
  const [now, setNow] = useState(() => (calm() ? to : 0));
  useEffect(() => {
    if (calm()) return setNow(to);
    let frame = 0;
    const start = performance.now();
    const step = (t: number) => {
      const p = Math.min(1, (t - start) / 1300);
      setNow(to * (1 - (1 - p) ** 4));
      if (p < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [to]);
  return <>{format(now)}</>;
}

function Facts({ items }: { items: { value: ReactNode; label: ReactNode }[] }) {
  return (
    <dl className="wr-facts">
      {items.map((item, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: a fixed list
        <div key={i} style={{ animationDelay: `${0.5 + i * 0.15}s` }}>
          <dd>{item.value}</dd>
          <dt>{item.label}</dt>
        </div>
      ))}
    </dl>
  );
}

// -- the chapters ----------------------------------------------------------------------

function Opening({ story, year }: { story: WrappedStory; year: WrappedYear }) {
  return (
    <div className="wr-opening">
      <Moon fill={0.86} glow />
      <p className="wr-kicker">Deadlock Wrapped</p>
      <h2 className="wr-year" aria-label={String(year.year)}>
        {String(year.year)
          .split("")
          .map((digit, i) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: the digits of one year
            <span key={i} aria-hidden style={{ animationDelay: `${0.25 + i * 0.16}s` }}>
              {digit}
            </span>
          ))}
      </h2>
      <p className="wr-lead">
        <Avatar player={story.player} size={34} />
        <strong>{story.player.name}</strong>, this {story.complete ? "was" : "is"} your year{story.complete ? "" : " so far"}.
      </p>
    </div>
  );
}

function Months({ year }: { year: WrappedYear }) {
  const most = Math.max(1, ...year.months.map((m) => m.matches));
  const busiest = top(year.months.map((m) => m.matches));
  return (
    <div className="wr-split wr-months">
      <div>
        <p className="wr-kicker">Twelve moons</p>
        <h2 className="wr-big">
          <Count to={year.matches} />
        </h2>
        <p className="wr-lead">{year.matches === 1 ? "match" : "matches"} played, on {plural(year.daysPlayed, "different day")}.</p>
      </div>
      <ol className="moon-row">
        {year.months.map((m, i) => (
          <li key={MONTHS[i]} className={i === busiest ? "full" : undefined} style={{ animationDelay: `${0.3 + i * 0.08}s` }} title={`${MONTHS[i]}: ${matchesText(m.matches)}`}>
            <Moon fill={m.matches / most} glow={i === busiest} />
            <strong>{m.matches || "–"}</strong>
            <span>{MONTHS[i].slice(0, 3)}</span>
          </li>
        ))}
      </ol>
      <Facts
        items={[
          { value: <Count to={hoursOf(year.timeS)} />, label: hoursOf(year.timeS) === 1 ? "hour in matches" : "hours in matches" },
          { value: percent(year.wins / year.matches, 0), label: `won (${count(year.wins)} of ${count(year.matches)})` },
          { value: MONTHS[busiest], label: `your fullest moon, ${matchesText(year.months[busiest].matches)}` },
          ...(year.brawl.matches > 0 ? [{ value: count(year.brawl.matches), label: `Street Brawl ${year.brawl.matches === 1 ? "match" : "matches"} on top` }] : []),
        ]}
      />
    </div>
  );
}

function Clock({ year }: { year: WrappedYear }) {
  const hour = top(year.hours);
  const weekday = top(year.weekdays);
  const mostDay = Math.max(1, ...year.weekdays);
  const mood =
    hour >= 5 && hour < 12 ? "The city was still asleep." : hour >= 12 && hour < 17 ? "Broad daylight, no shame." : hour >= 17 && hour < 23 ? "Prime time, like a proper show." : "Nobody does good deeds at that hour.";
  return (
    <div className="wr-clock">
      <DayDial hours={year.hours} best={hour} />
      <div>
        <p className="wr-kicker">Your hour</p>
        <h2 className="wr-title">{hourName(hour)}</h2>
        <p className="wr-lead">
          is when you started the most matches. {mood}
        </p>
        <ol className="week-bars" aria-label="Matches by day of the week">
          {year.weekdays.map((n, i) => (
            <li key={WEEKDAYS[i]} className={i === weekday ? "best" : undefined} title={`${WEEKDAYS[i]}: ${matchesText(n)}`}>
              <span style={{ height: `${(n / mostDay) * 100}%`, animationDelay: `${0.5 + i * 0.07}s` }} />
              <em>{WEEKDAYS[i].slice(0, 1)}</em>
            </li>
          ))}
        </ol>
        <p className="wr-note">
          {WEEKDAYS[weekday]} is your day. Your longest one was {day(year.busiestDay.at)}, with {matchesText(year.busiestDay.matches)}.
        </p>
      </div>
    </div>
  );
}

function TopHero({ record, hero, year }: { record: HeroRecord; hero: Hero | undefined; year: WrappedYear }) {
  const name = hero?.name ?? `Hero #${record.heroId}`;
  return (
    <div className="wr-hero">
      {hero?.background && <img className="wr-hero-art" src={hero.background} alt="" />}
      {(hero?.card ?? hero?.icon) && (
        <div className="wr-hero-pose">
          <img src={hero?.card ?? hero?.icon ?? ""} alt="" />
        </div>
      )}
      <div className="wr-hero-text">
        <p className="wr-kicker">You kept coming back to</p>
        <h2 className={`wr-title${name.length > 9 ? " long" : ""}`}>{name}</h2>
        <div className="share-bar">
          <span style={{ width: `${(record.matches / year.matches) * 100}%` }} />
        </div>
        <p className="wr-note">
          {percent(record.matches / year.matches, 0)} of your matches ({count(record.matches)} of {count(year.matches)})
        </p>
        <Facts
          items={[
            { value: percent(record.wins / record.matches, 0), label: "won together" },
            { value: kda(record).toFixed(2), label: "KDA" },
            { value: hoursOf(record.timeS) >= 2 ? `${count(hoursOf(record.timeS))} h` : `${Math.round(record.timeS / 60)} min`, label: "side by side" },
          ]}
        />
      </div>
    </div>
  );
}

const ROMAN = ["I", "II", "III", "IV", "V"];

function FiveCards({ year, byId }: { year: WrappedYear; byId: Map<number, Hero> }) {
  const five = year.heroes.slice(0, 5);
  return (
    <div className="wr-five">
      <p className="wr-kicker">The cards you were dealt</p>
      <h2 className="wr-heading">{five.length === 1 ? "One hero, all year" : `Your ${["two", "three", "four", "five"][five.length - 2]} most played heroes`}</h2>
      <ol className="tarot-row">
        {five.map((h, i) => {
          const hero = byId.get(h.heroId);
          return (
            <li key={h.heroId} className="tarot" style={{ "--hero": hero?.color ?? "#8f86c9", "--tilt": `${(i - (five.length - 1) / 2) * 2.4}deg`, animationDelay: `${0.25 + i * 0.16}s` } as CSSProperties}>
              <span className="tarot-number">{ROMAN[i]}</span>
              <div className="tarot-art">{hero?.card ? <img src={hero.card} alt="" /> : <Moon fill={0.3 + i * 0.12} />}</div>
              <strong>{hero?.name ?? `Hero #${h.heroId}`}</strong>
              <span>{matchesText(h.matches)}</span>
              <span>{percent(h.wins / h.matches, 0)} won</span>
            </li>
          );
        })}
      </ol>
      <p className="wr-note">
        {year.heroes.length === five.length ? `You played ${plural(year.heroes.length, "hero", "heroes")} this year.` : `You played ${year.heroes.length} different heroes this year.`}
      </p>
    </div>
  );
}

function BestMatch({ match, hero }: { match: PlayerMatch; hero: Hero | undefined }) {
  const name = hero?.name ?? `Hero #${match.heroId}`;
  return (
    <div className="wr-best">
      <article className="playbill">
        <header>
          <span>One night only</span>
          <strong>{day(match.start)}</strong>
          <span>{match.kind === "ranked" ? "Ranked" : "Standard"}</span>
        </header>
        <div className="playbill-main">
          {(hero?.pose ?? hero?.card) && <img src={hero?.pose ?? hero?.card ?? ""} alt="" />}
          <div>
            <p>Starring</p>
            <h2 className={name.length > 10 ? "long" : undefined}>{name}</h2>
            <p className="playbill-score">
              <b>
                <Count to={match.kills} />
              </b>
              <i>kills</i>
              <b>
                <Count to={match.deaths} />
              </b>
              <i>deaths</i>
              <b>
                <Count to={match.assists} />
              </b>
              <i>assists</i>
            </p>
          </div>
        </div>
        <footer>
          <span>
            <b>{count(match.souls)}</b> souls
          </span>
          <span>
            <b>{matchLength(match.durationS)}</b> long
          </span>
          <span>
            <b>{match.lastHits}</b> last hits
          </span>
          <span className="playbill-stamp">{match.won ? "Won" : "Lost"}</span>
        </footer>
      </article>
      <p className="wr-note">
        Your match of the year: DCMM's pick by kills and assists against deaths, souls a minute, and the win.
      </p>
    </div>
  );
}

function Streaks({ year, byId }: { year: WrappedYear; byId: Map<number, Hero> }) {
  const when = (run: WrappedRun) => (run.days <= 1 ? `on ${day(run.to)}` : `from ${day(run.from)} to ${day(run.to)}`);
  // The hero played most during the run.
  const hero = (run: WrappedRun) => {
    const counts = new Map<number, number>();
    for (const id of run.heroes) counts.set(id, (counts.get(id) ?? 0) + 1);
    const [id, n] = [...counts].sort((a, b) => b[1] - a[1])[0] ?? [0, 0];
    const name = byId.get(id)?.name;
    return name && run.length > 2 && n * 2 >= run.length ? `, mostly as ${name}` : "";
  };
  return (
    <div className="wr-streaks">
      {year.winRun && (
        <section>
          <StarLine length={year.winRun.length} />
          <h2 className="wr-title">
            <Count to={year.winRun.length} /> {year.winRun.length === 1 ? "win" : "wins in a row"}
          </h2>
          <p className="wr-lead">
            Your best run, {when(year.winRun)}
            {hero(year.winRun)}.
          </p>
        </section>
      )}
      {year.lossRun && (
        <section className="lost">
          <StarLine length={year.lossRun.length} falling />
          <h2 className="wr-heading">
            {year.lossRun.length} {year.lossRun.length === 1 ? "loss" : "losses in a row"}
          </h2>
          <p className="wr-note">{year.lossRun.length === 1 ? "You never lost twice in a row. Remarkable." : `The stars fell too, ${when(year.lossRun)}. It happens to everyone.`}</p>
        </section>
      )}
    </div>
  );
}

/** Ranks as steps: six to a tier, so a new tier is one step up. */
const steps = (badge: number) => Math.floor(badge / 10) * 6 + (badge % 10);

function RankStairs({ story, year }: { story: WrappedStory; year: WrappedYear }) {
  const rank = year.rank;
  if (!rank) return null;
  const values = rank.points.map((p) => steps(p.badge));
  const low = Math.min(...values) - 1;
  const high = Math.max(...values) + 1;
  const x = (i: number) => 40 + (rank.points.length > 1 ? (i / (rank.points.length - 1)) * 920 : 460);
  const y = (v: number) => 270 - ((v - low) / (high - low)) * 230;
  const line = values.map((v, i) => `${i === 0 ? "M" : `H${x(i)}V`}${i === 0 ? `${x(0)} ${y(v)}` : y(v)}`).join("");
  const peakAt = rank.points.findIndex((p) => p.badge === rank.peak);
  const change = steps(rank.last) - steps(rank.first);
  const names = story.ranks;
  return (
    <div className="wr-rank">
      <p className="wr-kicker">The long way up</p>
      <h2 className="wr-title long">
        {names?.peak?.image && <img src={names.peak.image} alt="" />}
        {names?.peak?.name ?? "Your peak"}
      </h2>
      <p className="wr-lead">was the highest rank you reached, on {day(rank.peakAt)}.</p>
      <svg className="rank-stairs" viewBox="0 0 1000 300" role="img" aria-label={`Your rank over the year, from ${names?.first?.name ?? "the start"} to ${names?.last?.name ?? "the end"}`}>
        <path d={`${line}V290H${x(0)}Z`} className="area" />
        <path d={line} className="line" pathLength={1} />
        <g transform={`translate(${x(peakAt)} ${y(steps(rank.peak))}) scale(3.4)`}>
          <path d={STAR} className="star" style={{ animationDelay: "1.4s" }} />
        </g>
      </svg>
      <Facts
        items={[
          { value: names?.first?.name ?? "–", label: "where you began" },
          { value: names?.last?.name ?? "–", label: change === 0 ? "where you stand, the same step" : `where you stand, ${Math.abs(change)} ${Math.abs(change) === 1 ? "step" : "steps"} ${change > 0 ? "up" : "down"}` },
          { value: percent(rank.wins / rank.matches, 0), label: `of ${count(rank.matches)} ranked matches won` },
        ]}
      />
    </div>
  );
}

function Company({ story }: { story: WrappedStory }) {
  const [first, ...others] = story.teammates;
  return (
    <div className="wr-company">
      <p className="wr-kicker">In good company</p>
      <div className="company-first">
        <Avatar player={first} size={132} />
        <div>
          <h2 className={`wr-title${first.name.length > 10 ? " long" : ""}`}>{first.name}</h2>
          <p className="wr-lead">
            stood beside you in {matchesText(first.matches)}. You won {first.wins === first.matches ? "every one" : first.wins} of them.
          </p>
        </div>
      </div>
      {others.length > 0 && (
        <ul>
          {others.map((mate, i) => (
            <li key={mate.accountId} style={{ animationDelay: `${0.7 + i * 0.14}s` }}>
              <Avatar player={mate} size={58} />
              <strong className="truncate">{mate.name}</strong>
              <span>
                {matchesText(mate.matches)}, {percent(mate.wins / mate.matches, 0)} won
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Medals({ story }: { story: WrappedStory }) {
  const m = story.medals;
  const placed = m.first + m.second + m.third;
  return (
    <div className="wr-medals">
      <p className="wr-kicker">Curtain calls</p>
      <h2 className="wr-big">
        <Count to={m.first > 0 ? m.first : placed} />
      </h2>
      <p className="wr-lead">
        {m.first > 0 ? `${m.first === 1 ? "time" : "times"} the best player of the match.` : `${placed === 1 ? "time" : "times"} among the best three players of the match.`}
      </p>
      <div className="podium" aria-hidden>
        {[
          { n: m.second, place: "2nd" },
          { n: m.first, place: "1st" },
          { n: m.third, place: "3rd" },
        ].map(({ n, place }) => (
          <div key={place} className={`place-${place}`}>
            <strong>{n}</strong>
            <span>{place}</span>
          </div>
        ))}
      </div>
      <p className="wr-note">
        The game itself names the best three of a match. It did in {matchesText(m.matches)} of yours, and you were among them in {percent(placed / Math.max(1, m.matches), 0)}.
      </p>
    </div>
  );
}

function PlayerTypeCard({ story }: { story: WrappedStory }) {
  const type = story.mainTrait ? TYPES[story.mainTrait] : ALL_ROUNDER;
  const best = story.strengths[0];
  return (
    <div className="wr-type">
      <div className="type-card">
        <span className="type-card-back" aria-hidden>
          <Moon fill={0.5} />
        </span>
        <div className="type-card-front">
          <p>How you play</p>
          <Moon fill={(best?.beats ?? 50) / 100} glow />
          <h2>{type.name}</h2>
          <p>{type.line}</p>
        </div>
      </div>
      <div className="type-measures">
        {story.mainTrait && best && (
          <p className="wr-lead">
            Your typical match beats <strong>{Math.floor(best.beats)}%</strong> of all matches {traitPhrase(best.of)}.
          </p>
        )}
        <ul>
          {story.strengths.slice(0, 6).map((s, i) => (
            <li key={s.of}>
              <span>{traitName(s.of)}</span>
              <span className="faint">{traitValue(s.of, s.value)}</span>
              <b>{Math.floor(s.beats)}</b>
              <i>
                <em style={{ width: `${s.beats}%`, animationDelay: `${0.8 + i * 0.12}s` }} />
              </i>
            </li>
          ))}
        </ul>
        <p className="wr-note">Out of 100: the share of everybody's matches in the last 30 days that yours beats.</p>
      </div>
    </div>
  );
}

// -- putting it together ------------------------------------------------------------------

export function chaptersOf(story: WrappedStory, year: WrappedYear, byId: Map<number, Hero>): Chapter[] {
  const first = year.heroes[0];
  const topHero = byId.get(first.heroId);
  const best = year.best;
  const m = story.medals;
  const all: (Chapter | false)[] = [
    { id: "opening", name: `Your ${year.year}`, seconds: 7, tone: "tone-night", body: <Opening story={story} year={year} /> },
    { id: "months", name: "Your months", seconds: 11, tone: "tone-moon", body: <Months year={year} /> },
    { id: "clock", name: "Your hour", seconds: 11, tone: "tone-dusk", body: <Clock year={year} /> },
    { id: "hero", name: "Your hero", seconds: 10, tone: "tone-hero", style: { "--hero": topHero?.color ?? "#8f86c9" } as CSSProperties, body: <TopHero record={first} hero={topHero} year={year} /> },
    year.heroes.length > 1 && { id: "five", name: "Your cards", seconds: 11, tone: "tone-velvet", body: <FiveCards year={year} byId={byId} /> },
    !!best && { id: "best", name: "Best match", seconds: 11, tone: "tone-stage", body: <BestMatch match={best} hero={byId.get(best.heroId)} /> },
    year.matches > 2 && { id: "streaks", name: "Streaks", seconds: 11, tone: "tone-stars", body: <Streaks year={year} byId={byId} /> },
    !!year.rank && { id: "rank", name: "Your rank", seconds: 11, tone: "tone-violet", body: <RankStairs story={story} year={year} /> },
    story.teammates.length > 0 && { id: "company", name: "Your company", seconds: 10, tone: "tone-amber", body: <Company story={story} /> },
    m.first + m.second + m.third > 0 && { id: "medals", name: "Curtain calls", seconds: 9, tone: "tone-gold", body: <Medals story={story} /> },
    story.strengths.length > 0 && { id: "type", name: "How you play", seconds: 13, tone: "tone-jade", body: <PlayerTypeCard story={story} /> },
    { id: "picture", name: "Keep it", seconds: 20, tone: "tone-night", body: <SharePicture story={story} year={year} hero={topHero} /> },
  ];
  return all.filter((c): c is Chapter => !!c);
}

export { Sky, chance };
