// A small game for each season. They come in a file of their own, which is only
// read when the season's window is opened.

import { RotateCcw, Shuffle } from "lucide-react";
import { type CSSProperties, type MouseEvent, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { plural } from "../../lib/format";
import { isCalm } from "../../lib/motion";
import { ANIMALS, animalOf, cheer, keepGame, type Season, today, useSeason } from "../../lib/seasons";
import { Button, Segmented } from "../ui";
import { type Egg, EggArt } from "./Thing";

const kept = (name: string): unknown => useSeason.getState().kept.game[name];
const bestOf = (): number | null => {
  const best = kept("best");
  return typeof best === "number" ? best : null;
};

/** Numbers that are the same every time for one year. */
function dice(seed: number): () => number {
  let state = seed;
  return () => {
    state = (state * 1664525 + 1013904223) % 4294967296;
    return state / 4294967296;
  };
}

function shuffled<T>(list: readonly T[], roll: () => number = Math.random): T[] {
  const mixed = [...list];
  for (let i = mixed.length - 1; i > 0; i -= 1) {
    const j = Math.floor(roll() * (i + 1));
    [mixed[i], mixed[j]] = [mixed[j], mixed[i]];
  }
  return mixed;
}

// ---- Halloween: the house full of ghosts ------------------------------------------

const ROOMS = 15;
const ROUND = 30;
type Guest = { who: "ghost" | "cat"; until: number; caught: boolean };

function Ghosts() {
  const [guests, setGuests] = useState<Record<number, Guest>>({});
  const [left, setLeft] = useState(0);
  const [score, setScore] = useState(0);
  const [best, setBest] = useState(bestOf);
  const [over, setOver] = useState(false);
  const run = useRef({ ends: 0, next: 0, score: 0 });
  const playing = left > 0;

  const start = () => {
    run.current = { ends: Date.now() + ROUND * 1000, next: Date.now() + 400, score: 0 };
    setGuests({});
    setScore(0);
    setOver(false);
    setLeft(ROUND);
  };

  useEffect(() => {
    if (!playing) return;
    const timer = window.setInterval(() => {
      const now = Date.now();
      const { ends, next, score: points } = run.current;
      if (now >= ends) {
        setLeft(0);
        setGuests({});
        setOver(true);
        if (points > (bestOf() ?? 0)) {
          keepGame({ best: points });
          setBest(points);
          cheer();
        }
        return;
      }
      setLeft(Math.ceil((ends - now) / 1000));
      const gone = 1 - (ends - now) / (ROUND * 1000);
      setGuests((before) => {
        const still = Object.fromEntries(Object.entries(before).filter(([, g]) => g.until > now));
        if (now < next) return Object.keys(still).length === Object.keys(before).length ? before : still;
        const free = Array.from({ length: ROOMS }, (_, i) => i).filter((i) => !(i in still));
        // They hurry more and more.
        run.current.next = now + 760 - gone * 340;
        const room = free[Math.floor(Math.random() * free.length)];
        return { ...still, [room]: { who: Math.random() < 0.18 ? "cat" : "ghost", until: now + 1500 - gone * 560, caught: false } };
      });
    }, 80);
    return () => window.clearInterval(timer);
  }, [playing]);

  const look = (room: number) => {
    const guest = guests[room];
    if (!guest || guest.caught) return;
    run.current.score = Math.max(0, run.current.score + (guest.who === "ghost" ? 1 : -2));
    setScore(run.current.score);
    setGuests({ ...guests, [room]: { ...guest, caught: true, until: Date.now() + 260 } });
  };

  return (
    <section className="game ghosts" aria-label="The house full of ghosts">
      <div className="game-line">
        <span>{playing ? `${left} s left` : over ? `${plural(score, "point")}. ${score >= (best ?? 0) && score > 0 ? "That is your best!" : ""}` : "Every ghost at a window is a point. Leave the cat alone: it costs two."}</span>
        <span className="grow" />
        {playing && <strong>{plural(score, "point")}</strong>}
        {best !== null && <span className="muted">Best: {best}</span>}
        {!playing && (
          <Button size="sm" variant="primary" onClick={start}>
            {over ? "Once more" : "Ring the bell"}
          </Button>
        )}
      </div>
      <div className="house">
        <div className="house-roof" aria-hidden />
        <div className="house-rooms">
          {Array.from({ length: ROOMS }, (_, room) => {
            const guest = guests[room];
            return (
              <button
                // biome-ignore lint/suspicious/noArrayIndexKey: a window stays where it is
                key={room}
                type="button"
                className={`room${guest ? ` ${guest.who}${guest.caught ? " caught" : ""}` : ""}`}
                aria-label={`Window ${room + 1}${guest ? `: a ${guest.who}` : ""}`}
                disabled={!playing}
                onPointerDown={() => look(room)}
                onClick={(e) => e.detail === 0 && look(room)}
              >
                {guest?.who === "ghost" && (
                  <svg viewBox="0 0 30 34" aria-hidden>
                    <path d="M15 3c7 0 11 5 11 12v16l-4-3-3.5 3-3.5-3-3.5 3-3.5-3-4 3V15C4 8 8 3 15 3z" fill="#f4f1ff" />
                    <ellipse cx="11" cy="14" rx="1.9" ry="2.7" fill="#2b2140" />
                    <ellipse cx="19" cy="14" rx="1.9" ry="2.7" fill="#2b2140" />
                    <ellipse cx="15" cy="20.5" rx="2.2" ry="2.9" fill="#2b2140" />
                  </svg>
                )}
                {guest?.who === "cat" && (
                  <svg viewBox="0 0 30 34" aria-hidden>
                    <path d="M7 33c-1-7 0-10 2-12-2-2-3-5-3-7l1-9 5 4h6l5-4 1 9c0 2-1 5-3 7 2 2 3 5 2 12z" fill="#15101c" />
                    <path d="M9.5 14.5h4l-2 2.5zM16.5 14.5h4l-2 2.5z" fill="#ffd34d" />
                  </svg>
                )}
              </button>
            );
          })}
        </div>
      </div>
    </section>
  );
}

// ---- Christmas: the Advent calendar -----------------------------------------------

/** One for each door: something about DCMM that is easy to miss. */
const DOORS = [
  "Right-click a mod in your library: its menu has everything you can do with it.",
  "In the list view of the Mods Library you can drag a mod up. The higher one wins where two change the same thing.",
  "Drop a VPK or an archive anywhere on this window, and it is in your library.",
  "Shuffle on the Hero Skins page puts another skin on at every launch.",
  "Launch without mods gives you the game as Valve made it, for one evening or for good.",
  "Profiles are lists of their own: one for playing alone, one for friends, one for trying things.",
  "Share, in the menu of your profile, turns a whole profile into one line of text for a friend.",
  "Settings > Backups keeps states of your mods that you can go back to.",
  "Find a broken mod switches half of your mods off at a time, and finds the one that causes trouble in a few launches.",
  "The 3D preview can show what all the mods that are on make of a hero together.",
  "You can give a skin other colors on the Making Mods page and keep it as a mod of your own.",
  "A crosshair fits into one line of text. Paste one from another player on the Crosshairs page.",
  "Many older skins that went wrong with a game update can be repaired. DCMM does it on a copy of its own.",
  "The bookmark on a mod in the store keeps it for later. No account is needed.",
  "Groups in the Mods Library switch several mods with one click.",
  "Settings > Shortcuts lets you choose keys for most of what DCMM can do.",
  "Your profile has Deadlock Wrapped, your year in the game. December is a good time for it.",
  "The Server Picker keeps you out of regions you do not want to play in.",
  "Settings > Extras takes what you do not need out of the menu.",
  "Two skins for one hero? DCMM compares their files and asks which one the game should show.",
  "A sound mod can be heard before you install it: press play on its card.",
  "A picture of yours can be behind DCMM's pages, with any theme.",
  "On the Stats page your party can compare every line-up it could play.",
  "Merry Christmas! Thank you for having DCMM on your PC.",
];

function Advent({ season }: { season: Season }) {
  const trying = useSeason((s) => s.trying);
  const opened = useSeason((s) => s.kept.game.doors);
  const doors = useMemo(() => (Array.isArray(opened) ? (opened as number[]) : []), [opened]);
  const [shown, setShown] = useState<number | null>(doors.at(-1) ?? null);
  const order = useMemo(() => shuffled(Array.from({ length: 24 }, (_, i) => i + 1), dice(season.day.getFullYear())), [season]);
  const now = today();
  const day = now.getMonth() === 11 && now.getFullYear() === season.day.getFullYear() ? now.getDate() : trying ? 24 : 0;
  const open = (door: number) => {
    setShown(door);
    if (doors.includes(door)) return;
    keepGame({ doors: [...doors, door] });
    if (doors.length === 23) cheer();
  };
  return (
    <section className="game advent" aria-label="Advent calendar">
      <div className="game-line" role="status">
        {shown ? (
          <span>
            <strong>Door {shown}.</strong> {DOORS[shown - 1]}
          </span>
        ) : (
          <span>A door for every day until Christmas Eve, and something worth knowing behind each.</span>
        )}
      </div>
      <div className="advent-doors">
        {order.map((door) => {
          const isOpen = doors.includes(door);
          const locked = door > day;
          return (
            <button
              key={door}
              type="button"
              className={`door${isOpen ? " open" : ""}${door === 24 ? " last" : ""}${shown === door ? " shown" : ""}`}
              disabled={locked}
              aria-label={locked ? `Door ${door}, opens on December ${door}` : isOpen ? `Door ${door}, open` : `Open door ${door}`}
              title={locked ? `Opens on December ${door}` : undefined}
              onClick={() => open(door)}
            >
              <span className="door-inside" aria-hidden />
              <span className="door-leaf">{door}</span>
            </button>
          );
        })}
      </div>
      <p className="muted small">{doors.length === 24 ? "All 24 doors are open." : `${doors.length} of 24 doors are open.`}</p>
    </section>
  );
}

// ---- New Year: light up the sky ----------------------------------------------------

const DIGITS = ["01110100011001110101110011000101110", "00100011000010000100001000010001110", "01110100010000100010001000100011111", "11111000100010000010000011000101110", "00010001100101010010111110001000010", "11111100001111000001000011000101110", "00110010001000011110100011000101110", "11111000010001000100010000100001000", "01110100011000101110100011000101110", "01110100011000101111000010001001100"];
const SKY = { width: 640, height: 212, reach: 58, dot: 21 };
interface Dot {
  x: number;
  y: number;
  /** When it was lit, in seconds of the clock; 0: it is dark. */
  lit: number;
}
interface Rocket {
  x: number;
  y: number;
  from: number;
  age: number;
  hue: number;
}

function dotsOf(year: number): Dot[] {
  const digits = String(year).split("").map(Number);
  const wide = digits.length * 6 - 1;
  const left = (SKY.width - (wide - 1) * SKY.dot) / 2;
  return digits.flatMap((digit, d) =>
    [...DIGITS[digit]].flatMap((on, i) => (on === "1" ? [{ x: left + (d * 6 + (i % 5)) * SKY.dot, y: 40 + Math.floor(i / 5) * SKY.dot, lit: 0 }] : [])),
  );
}

/** What is left until midnight of New Year's Eve. */
function Countdown({ day }: { day: Date }) {
  const [now, setNow] = useState(today);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(today()), 1000);
    return () => window.clearInterval(timer);
  }, []);
  const left = Math.floor((day.getTime() - now.getTime()) / 1000);
  if (left <= 0) return null;
  const parts = [
    [Math.floor(left / 86_400), "day"],
    [Math.floor(left / 3600) % 24, "hour"],
    [Math.floor(left / 60) % 60, "minute"],
    [left % 60, "second"],
  ] as const;
  return (
    <div className="countdown" role="timer" aria-label={`Until ${day.getFullYear()}`}>
      {parts.map(([n, unit]) => (
        <span key={unit}>
          <strong>{String(n).padStart(2, "0")}</strong>
          <span className="muted small">{n === 1 ? unit : `${unit}s`}</span>
        </span>
      ))}
    </div>
  );
}

function LightUp({ season }: { season: Season }) {
  const year = season.day.getFullYear();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const sky = useRef({ dots: dotsOf(year), rockets: [] as Rocket[], clock: 1 });
  const [used, setUsed] = useState(0);
  const [dark, setDark] = useState(() => dotsOf(year).length);
  const [best, setBest] = useState(bestOf);
  const done = dark === 0;

  const burst = useCallback((x: number, y: number) => {
    const { dots, clock } = sky.current;
    for (const dot of dots) if (dot.lit === 0 && Math.hypot(dot.x - x, dot.y - y) <= SKY.reach) dot.lit = clock + Math.random() * 0.25;
    setDark(dots.filter((d) => d.lit === 0).length);
  }, []);

  const launch = (x: number, y: number) => {
    if (done) return;
    setUsed((n) => n + 1);
    if (isCalm()) burst(x, y);
    else sky.current.rockets.push({ x, y, from: SKY.width / 2 + (x - SKY.width / 2) * 0.35, age: -0.55, hue: Math.floor(Math.random() * 360) });
  };

  useEffect(() => {
    if (!done || used === 0) return;
    const before = bestOf();
    if (before === null || used < before) {
      keepGame({ best: used });
      setBest(used);
    }
    cheer();
  }, [done, used]);

  useEffect(() => {
    const c = canvasRef.current?.getContext("2d");
    if (!c) return;
    let request = 0;
    let last = performance.now();
    const step = (time: number) => {
      const s = sky.current;
      const seconds = Math.min(0.1, (time - last) / 1000);
      last = time;
      s.clock += seconds;
      c.clearRect(0, 0, SKY.width, SKY.height);
      for (const dot of s.dots) {
        const on = dot.lit > 0 && s.clock >= dot.lit;
        const fresh = on ? Math.max(0, 1 - (s.clock - dot.lit) * 1.6) : 0;
        if (on) {
          c.fillStyle = `rgba(255, 214, 110, ${0.16 + fresh * 0.4})`;
          c.beginPath();
          c.arc(dot.x, dot.y, 10 + fresh * 7, 0, Math.PI * 2);
          c.fill();
        }
        c.fillStyle = on ? (isCalm() ? "#ffd66e" : `hsl(45, 100%, ${70 + 14 * Math.sin(s.clock * 3 + dot.x)}%)`) : "rgba(255, 255, 255, 0.17)";
        c.beginPath();
        c.arc(dot.x, dot.y, on ? 5 : 3, 0, Math.PI * 2);
        c.fill();
      }
      for (const r of s.rockets) {
        const before = r.age;
        r.age += seconds;
        if (r.age < 0) {
          const way = 1 + r.age / 0.55;
          c.fillStyle = "#fff3cf";
          c.fillRect(r.from + (r.x - r.from) * way - 1.5, SKY.height + (r.y - SKY.height) * way, 3, 9);
          continue;
        }
        if (before < 0) burst(r.x, r.y);
        const reach = SKY.reach * (1 - Math.exp(-r.age * 6));
        for (let i = 0; i < 30; i += 1) {
          const angle = (i / 30) * Math.PI * 2;
          c.fillStyle = `hsla(${r.hue + (i % 3) * 16}, 95%, 72%, ${Math.max(0, 1 - r.age / 1.1)})`;
          c.fillRect(r.x + Math.cos(angle) * reach - 1.5, r.y + Math.sin(angle) * reach + r.age * r.age * 20 - 1.5, 3, 3);
        }
      }
      s.rockets = s.rockets.filter((r) => r.age < 1.1);
      request = requestAnimationFrame(step);
    };
    request = requestAnimationFrame(step);
    return () => cancelAnimationFrame(request);
  }, [burst]);

  const click = (e: MouseEvent<HTMLCanvasElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    launch(((e.clientX - box.left) / box.width) * SKY.width, ((e.clientY - box.top) / box.height) * SKY.height);
  };
  const anywhere = () => {
    const left = sky.current.dots.filter((d) => d.lit === 0);
    const dot = left[Math.floor(Math.random() * left.length)];
    if (dot) launch(dot.x, dot.y);
  };
  const again = () => {
    sky.current = { ...sky.current, dots: dotsOf(year), rockets: [] };
    setUsed(0);
    setDark(sky.current.dots.length);
  };

  return (
    <section className="game light-up" aria-label={`Light up ${year}`}>
      <Countdown day={season.day} />
      <div className="game-line">
        <span role="status">{done ? `${year} shines, with ${plural(used, "rocket")}.${best === used ? " That is your best!" : ""}` : used === 0 ? `Click into the sky to send a rocket up. How few do you need to light up ${year}?` : `${plural(used, "rocket")}, ${plural(dark, "light")} to go`}</span>
        <span className="grow" />
        {best !== null && <span className="muted">Best: {best}</span>}
        {done ? (
          <Button size="sm" variant="primary" icon={<RotateCcw size={13} aria-hidden />} onClick={again}>
            Once more
          </Button>
        ) : (
          <Button size="sm" onClick={anywhere}>
            Launch one
          </Button>
        )}
      </div>
      {/* The button beside it does the same without a mouse. */}
      <canvas ref={canvasRef} className="night" width={SKY.width} height={SKY.height} data-dark={dark} onClick={click} />
    </section>
  );
}

// ---- Lunar New Year: pairs ---------------------------------------------------------

const PAIRS = 6;

function Pairs({ season }: { season: Season }) {
  const [name] = animalOf(season.day.getFullYear());
  const deal = useCallback(() => {
    // The year's own animal is always among them.
    const others = shuffled(ANIMALS.filter(([n]) => n !== name)).slice(0, PAIRS - 1);
    const animals = [...others, ...ANIMALS.filter(([n]) => n === name)];
    return shuffled([...animals, ...animals]);
  }, [name]);
  const [cards, setCards] = useState(deal);
  const [up, setUp] = useState<number[]>([]);
  const [paired, setPaired] = useState<string[]>([]);
  const [tries, setTries] = useState(0);
  const [best, setBest] = useState(bestOf);
  const done = paired.length === PAIRS;

  const turn = (i: number) => {
    if (up.includes(i) || paired.includes(cards[i][0]) || done) return;
    // Two that do not belong together lie face down again with the next one.
    const now = up.length === 2 ? [i] : [...up, i];
    setUp(now);
    if (now.length < 2) return;
    const count = tries + 1;
    setTries(count);
    if (cards[now[0]][0] !== cards[now[1]][0]) return;
    const all = [...paired, cards[i][0]];
    setPaired(all);
    setUp([]);
    if (all.length < PAIRS) return;
    const before = bestOf();
    if (before === null || count < before) {
      keepGame({ best: count });
      setBest(count);
    }
    cheer();
  };
  const again = () => {
    setCards(deal());
    setUp([]);
    setPaired([]);
    setTries(0);
  };

  return (
    <section className="game pairs" aria-label="Pairs">
      <div className="game-line">
        <span role="status">
          {done ? `All pairs with ${plural(tries, "try", "tries")}.${best === tries ? " That is your best!" : ""}` : tries === 0 ? `Find the pairs. ${season.day.getFullYear()} is the year of the ${name}, and it is among them.` : `${paired.length} of ${PAIRS} pairs, ${plural(tries, "try", "tries")}`}
        </span>
        <span className="grow" />
        {best !== null && <span className="muted">Best: {best}</span>}
        {(done || tries > 0) && (
          <Button size="sm" variant={done ? "primary" : "default"} icon={<RotateCcw size={13} aria-hidden />} onClick={again}>
            Deal again
          </Button>
        )}
      </div>
      <div className="pair-cards">
        {cards.map(([animal, sign], i) => {
          const isPaired = paired.includes(animal);
          const open = isPaired || up.includes(i);
          return (
            <button
              // biome-ignore lint/suspicious/noArrayIndexKey: a card stays where it was dealt
              key={i}
              type="button"
              className={`pair-card${open ? " open" : ""}${isPaired ? " paired" : ""}`}
              aria-label={open ? animal : `Card ${i + 1}, face down`}
              onClick={() => turn(i)}
            >
              {open ? (
                <>
                  <span className="pair-sign" lang="zh-Hant">
                    {sign}
                  </span>
                  <span className="small">{animal}</span>
                </>
              ) : (
                <span className="pair-back" aria-hidden />
              )}
            </button>
          );
        })}
      </div>
    </section>
  );
}

// ---- Easter: paint an egg ----------------------------------------------------------

const COLORS = ["#ff8fa8", "#ffb070", "#ffe07a", "#8fd6a0", "#7fc4ff", "#a99bff", "#fff6e6", "#5b4b8a"];
const PATTERNS = ["plain", "dots", "stripes", "waves"] as const;
type Pattern = (typeof PATTERNS)[number];
const BANDS = 5;

const anyEgg = (): Egg => ({ bands: Array.from({ length: BANDS }, () => ({ color: COLORS[Math.floor(Math.random() * COLORS.length)], pattern: PATTERNS[Math.floor(Math.random() * PATTERNS.length)] })) });

function isEgg(value: unknown): value is Egg {
  const bands = (value as Egg | undefined)?.bands;
  return Array.isArray(bands) && bands.length === BANDS && bands.every((b) => COLORS.includes(b.color) && PATTERNS.includes(b.pattern));
}

function PaintEgg() {
  const [egg, setEgg] = useState<Egg>(() => {
    const painted = kept("egg");
    return isEgg(painted) ? painted : { bands: Array.from({ length: BANDS }, () => ({ color: COLORS[6], pattern: "plain" as const })) };
  });
  const [band, setBand] = useState(2);
  const paint = (next: Egg) => {
    setEgg(next);
    keepGame({ egg: next });
  };
  const change = (to: Partial<Egg["bands"][number]>) => paint({ bands: egg.bands.map((b, i) => (i === band ? { ...b, ...to } : b)) });
  return (
    <section className="game paint" aria-label="Paint an egg">
      <svg className="paint-egg" viewBox="0 0 28 28" role="img" aria-label="Your egg">
        <EggArt egg={egg} id="your-egg" />
        {egg.bands.map((_, i) => (
          // A click on the egg chooses the band; the buttons beside it do the same.
          // biome-ignore lint/suspicious/noArrayIndexKey: the bands never change places
          // biome-ignore lint/a11y/noStaticElementInteractions: the buttons beside it do the same
          <rect key={i} x="4" y={2 + (i * 24) / BANDS} width="20" height={24 / BANDS} fill="transparent" onClick={() => setBand(i)} />
        ))}
      </svg>
      <div className="paint-tools">
        <p>An egg of your own. Choose a band, then its color and pattern.</p>
        <Segmented<string> label="Band" value={String(band)} options={egg.bands.map((_, i) => ({ value: String(i), label: String(i + 1) }))} onChange={(b) => setBand(Number(b))} />
        <div className="paint-colors" role="radiogroup" aria-label="Color">
          {COLORS.map((color) => (
            <button key={color} type="button" role="radio" aria-checked={egg.bands[band].color === color} aria-label={`Color ${color}`} className={egg.bands[band].color === color ? "active" : ""} style={{ background: color } as CSSProperties} onClick={() => change({ color })} />
          ))}
        </div>
        <Segmented<Pattern>
          label="Pattern"
          value={egg.bands[band].pattern}
          options={[
            { value: "plain", label: "Plain" },
            { value: "dots", label: "Dots" },
            { value: "stripes", label: "Stripes" },
            { value: "waves", label: "Waves" },
          ]}
          onChange={(pattern) => change({ pattern })}
        />
        <div className="row">
          <Button size="sm" icon={<Shuffle size={13} aria-hidden />} onClick={() => paint(anyEgg())}>
            Surprise me
          </Button>
          <span className="muted small">DCMM keeps it until next year.</span>
        </div>
      </div>
    </section>
  );
}

export default function Games({ season }: { season: Season }) {
  switch (season.id) {
    case "halloween":
      return <Ghosts />;
    case "christmas":
      return <Advent season={season} />;
    case "newYear":
      return <LightUp season={season} />;
    case "lunarNewYear":
      return <Pairs season={season} />;
    default:
      return <PaintEgg />;
  }
}
