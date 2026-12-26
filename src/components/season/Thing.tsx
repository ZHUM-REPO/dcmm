// The small things a season hides on DCMM's pages, drawn here.

import type { ReactNode } from "react";
import type { SeasonId } from "../../lib/seasons";

/** Paints for things that come in several colors. */
const PAINTS = [
  ["#ff9fb8", "#fff3b8", "#8fd6a0"],
  ["#8fc7ff", "#ffffff", "#ffb070"],
  ["#c7b2ff", "#ffe07a", "#ff8fa8"],
  ["#96dcb4", "#fff6d8", "#7fb0ff"],
];

export interface Egg {
  /** From the top down: a color and a pattern for each band. */
  bands: { color: string; pattern: "plain" | "dots" | "stripes" | "waves" }[];
}

const SHELL = "M14 2.5c4.6 0 9 7.4 9 14a9 9 0 0 1-18 0c0-6.6 4.4-14 9-14z";

/** An egg with bands of color, in a box of 28 by 28. */
export function EggArt({ egg, id }: { egg: Egg; id: string }) {
  const tall = 24 / egg.bands.length;
  return (
    <>
      <clipPath id={id}>
        <path d={SHELL} />
      </clipPath>
      <g clipPath={`url(#${id})`}>
        {egg.bands.map((band, i) => {
          const y = 2 + i * tall;
          return (
            // The bands never change places.
            // biome-ignore lint/suspicious/noArrayIndexKey: they are told apart by their place
            <g key={i}>
              <rect x="4" y={y} width="20" height={tall + 0.3} fill={band.color} />
              {band.pattern === "dots" && [7, 11.7, 16.3, 21].map((x) => <circle key={x} cx={x} cy={y + tall / 2} r={Math.min(1.3, tall / 4)} fill="#ffffff" fillOpacity="0.85" />)}
              {band.pattern === "stripes" && [5, 8, 11, 14, 17, 20, 23].map((x) => <rect key={x} x={x - 0.6} y={y} width="1.2" height={tall} fill="#ffffff" fillOpacity="0.7" />)}
              {band.pattern === "waves" && <path d={`M4 ${y + tall / 2}q1.7-${tall / 2.4} 3.4 0t3.4 0 3.4 0 3.4 0 3.4 0 3.4 0`} fill="none" stroke="#ffffff" strokeOpacity="0.85" strokeWidth="1.1" />}
            </g>
          );
        })}
      </g>
      <path d={SHELL} fill="none" stroke="rgba(0, 0, 0, 0.28)" strokeWidth="0.8" />
      <path d="M9.6 8.4c.9-1.8 2-3 3-3.6" fill="none" stroke="#ffffff" strokeOpacity="0.8" strokeWidth="1.2" strokeLinecap="round" />
    </>
  );
}

const hiddenEgg = (index: number): Egg => {
  const [a, b, c] = PAINTS[index % PAINTS.length];
  const patterns = ["dots", "waves", "stripes", "plain"] as const;
  return {
    bands: [
      { color: a, pattern: "plain" },
      { color: b, pattern: "plain" },
      { color: c, pattern: patterns[index % 4] },
      { color: b, pattern: "plain" },
      { color: a, pattern: patterns[(index + 1) % 4] },
    ],
  };
};

const star = (cx: number, cy: number, out: number, inside: number) =>
  Array.from({ length: 10 }, (_, i) => {
    const angle = -Math.PI / 2 + (i * Math.PI) / 5;
    const r = i % 2 === 0 ? out : inside;
    return `${(cx + Math.cos(angle) * r).toFixed(2)},${(cy + Math.sin(angle) * r).toFixed(2)}`;
  }).join(" ");

function art(season: SeasonId, index: number): ReactNode {
  if (season === "halloween") {
    return (
      <>
        <path d="M13 6.6c0-2 .9-3.4 2.8-4l1 1.5c-1.2.5-1.6 1.3-1.6 2.5z" fill="#6f9a45" />
        <ellipse cx="8.6" cy="16" rx="6.2" ry="8" fill="#e8741c" />
        <ellipse cx="19.4" cy="16" rx="6.2" ry="8" fill="#e8741c" />
        <ellipse cx="14" cy="16" rx="6" ry="8.6" fill="#ff9436" />
        <path d="M8 14.6l2.6-3 2.2 3zM15.2 14.6l2.4-3 2.4 3zM8.4 18.4c1.2 1 2 .2 2.8.2s1.4 1.2 2.8 1.2 2-1.2 2.8-1.2 1.6.8 2.8-.2c-.4 3-2.6 4.6-5.6 4.6s-5.2-1.6-5.6-4.6z" fill="#3a1a08" />
      </>
    );
  }
  if (season === "christmas") {
    const [body, rim] = [["#f7cf5b", "#c98f1c"], ["#ff8d80", "#b53b30"], ["#a9d8ff", "#4f86b8"], ["#f7cf5b", "#c98f1c"]][index % 4];
    return (
      <>
        <polygon points={star(14, 15, 12, 5.6)} fill={body} stroke={rim} strokeWidth="1.4" strokeLinejoin="round" />
        <polygon points={star(14, 15, 5.4, 2.5)} fill="#ffffff" fillOpacity="0.75" />
      </>
    );
  }
  if (season === "newYear") {
    return (
      <>
        <path d="M14 15c1 4 2 7 5 11" fill="none" stroke="#3c8f52" strokeWidth="2" strokeLinecap="round" />
        {[45, 135, 225, 315].map((turn) => (
          <path key={turn} d="M14 14c-3.6-1.4-5.4-3.6-5.4-6A2.9 2.9 0 0 1 14 6.5a2.9 2.9 0 0 1 5.4 1.5c0 2.4-1.8 4.6-5.4 6z" transform={`rotate(${turn} 14 14)`} fill={turn % 90 === 45 ? "#5cc474" : "#4caf65"} stroke="#2f7d45" strokeWidth="0.7" />
        ))}
      </>
    );
  }
  if (season === "lunarNewYear") {
    return (
      <>
        <rect x="6" y="2.5" width="16" height="23" rx="2" fill="#d8322a" stroke="#8f1814" strokeWidth="1" />
        <path d="M6 5c4 6 12 6 16 0V4.5a2 2 0 0 0-2-2H8a2 2 0 0 0-2 2z" fill="#b8241e" />
        <circle cx="14" cy="13.5" r="4.2" fill="#f6c652" stroke="#c18a1b" strokeWidth="0.9" />
        <rect x="12.3" y="11.8" width="3.4" height="3.4" fill="none" stroke="#c18a1b" strokeWidth="1" />
      </>
    );
  }
  return <EggArt egg={hiddenEgg(index)} id={`egg-${index}`} />;
}

export function Thing({ season, index, size = 28 }: { season: SeasonId; index: number; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 28 28" aria-hidden>
      {art(season, index)}
    </svg>
  );
}
