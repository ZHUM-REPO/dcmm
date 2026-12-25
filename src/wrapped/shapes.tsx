// The drawings of Deadlock Wrapped: moons, stars and dials, all plain SVG.

/** A moon with `fill` (0 to 1) of its face lit. */
export function Moon({ fill, size, glow = false }: { fill: number; size?: number; glow?: boolean }) {
  const f = Math.min(1, Math.max(0, fill));
  const r = 46;
  const rx = r * Math.abs(1 - 2 * f);
  return (
    <svg className={`moon${glow ? " glow" : ""}`} viewBox="-50 -50 100 100" width={size} height={size} aria-hidden>
      <circle r={r} className="moon-dark" />
      {f > 0.004 && <path className="moon-lit" d={`M0 ${-r}A${r} ${r} 0 0 1 0 ${r}A${rx} ${r} 0 0 ${f < 0.5 ? 0 : 1} 0 ${-r}Z`} />}
      <circle r={r} className="moon-rim" />
    </svg>
  );
}

/** A number between 0 and 1 that is the same every time for the same `n`. */
export function chance(n: number): number {
  const x = Math.sin(n * 127.1 + 311.7) * 43758.5453;
  return x - Math.floor(x);
}

/** A sky of small stars; a few of them twinkle. */
export function Sky({ seed = 1, stars = 90 }: { seed?: number; stars?: number }) {
  return (
    <svg className="wr-sky" viewBox="0 0 1600 900" preserveAspectRatio="xMidYMid slice" aria-hidden>
      {Array.from({ length: stars }, (_, i) => {
        const x = chance(seed * 97 + i) * 1600;
        const y = chance(seed * 57 + i * 3) * 900;
        const r = 0.6 + chance(i * 7 + seed) * 1.7;
        const twinkles = i % 9 === 0;
        return twinkles ? (
          // biome-ignore lint/suspicious/noArrayIndexKey: stars of a drawn sky
          <path key={i} className="twinkle" style={{ animationDelay: `${(i % 5) * 0.7}s` }} transform={`translate(${x} ${y}) scale(${r * 1.6})`} d={STAR} />
        ) : (
          // biome-ignore lint/suspicious/noArrayIndexKey: stars of a drawn sky
          <circle key={i} cx={x} cy={y} r={r} />
        );
      })}
    </svg>
  );
}

/** A four-pointed star around 0,0, five units long. */
export const STAR = "M0 -5C.5 -1 1 -.5 5 0C1 .5 .5 1 0 5C-.5 1 -1 .5 -5 0C-1 -.5 -.5 -1 0 -5Z";

/** The matches of a run as a line of stars, climbing or falling. */
export function StarLine({ length, falling = false }: { length: number; falling?: boolean }) {
  // More than this many stars would sit on top of each other.
  const n = Math.min(length, 18);
  const step = n > 1 ? 880 / (n - 1) : 0;
  const points = Array.from({ length: n }, (_, i) => {
    const t = n > 1 ? i / (n - 1) : 0.5;
    const drift = (chance(i * 13 + (falling ? 5 : 2)) - 0.5) * 46;
    return [60 + (n > 1 ? i * step : 440), (falling ? 50 + t * 150 : 200 - t * 150) + (i === 0 || i === n - 1 ? 0 : drift)] as const;
  });
  return (
    <svg className={`star-line${falling ? " falling" : ""}`} viewBox="0 0 1000 250" aria-hidden>
      <polyline points={points.map((p) => p.join(",")).join(" ")} pathLength={1} />
      {points.map(([x, y], i) => (
        <g key={`${x}`} transform={`translate(${x} ${y})`}>
          <path d={STAR} className="star" style={{ animationDelay: `${0.3 + i * (1.3 / n)}s` }} />
        </g>
      ))}
    </svg>
  );
}

const point = (angle: number, radius: number) => [Math.sin(angle) * radius, -Math.cos(angle) * radius] as const;

/** How many matches start in each hour, around a clock with 24 hours. */
export function DayDial({ hours, best }: { hours: number[]; best: number }) {
  const most = Math.max(1, ...hours);
  return (
    <svg className="day-dial" viewBox="-232 -212 464 424" role="img" aria-label={`Matches by hour; most start at ${hourName(best)}`}>
      <circle r="62" className="dial-face" />
      <circle r="176" className="dial-edge" />
      {hours.map((n, hour) => {
        const angle = (hour / 24) * Math.PI * 2;
        const [x1, y1] = point(angle, 72);
        const [x2, y2] = point(angle, 76 + (n / most) * 90);
        // biome-ignore lint/suspicious/noArrayIndexKey: one line per hour
        return <line key={hour} x1={x1} y1={y1} x2={x2} y2={y2} className={hour === best ? "best" : n === 0 ? "none" : undefined} style={{ animationDelay: `${0.2 + hour * 0.035}s` }} />;
      })}
      {[0, 6, 12, 18].map((hour) => {
        const [x, y] = point((hour / 24) * Math.PI * 2, 190);
        return (
          <text key={hour} x={x} y={y + 5} textAnchor="middle">
            {hourName(hour)}
          </text>
        );
      })}
      <g transform="translate(0 0) scale(.72)">
        <circle r="46" className="moon-dark" />
        <path className="moon-lit" d="M0 -46A46 46 0 0 1 0 46A18 46 0 0 0 0 -46Z" />
      </g>
    </svg>
  );
}

/** "10 PM" */
export function hourName(hour: number): string {
  return `${hour % 12 === 0 ? 12 : hour % 12} ${hour < 12 ? "AM" : "PM"}`;
}
