// A line above or below zero, for a lead that changes sides.

import { useEffect, useId, useRef, useState } from "react";

export interface BalancePoint {
  /** Where on the way the value was, ascending. */
  at: number;
  value: number;
}

interface Props {
  /** At least two. */
  points: BalancePoint[];
  height: number;
  /** What it means to be above and below zero. */
  sides: [string, string];
  /** The chart in a sentence, for screen readers. */
  summary: string;
  ticks: { at: number; label: string }[];
  /** How a value is written at the axis. */
  axis: (value: number) => string;
  /** The values are counts: no axis ends between two of them. */
  counts?: boolean;
  /** Index of the point under the pointer. */
  chosen: number | null;
  onChoose: (index: number | null) => void;
}

const LEFT = 46;
const RIGHT = 12;
const TOP = 10;
const BOTTOM = 22;

/** A round number at or above `n` for the end of an axis. */
export function niceTop(n: number): number {
  if (n <= 0) return 1000;
  const unit = 10 ** Math.floor(Math.log10(n));
  return [1, 2, 2.5, 5, 10].map((k) => k * unit).find((k) => k >= n) ?? 10 * unit;
}

export function BalanceChart({ points, height, sides, summary, ticks, axis, counts = false, chosen, onChoose }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(720);
  const id = useId();
  // Drawn at the size it has on screen, so its text is as large as the page's.
  useEffect(() => {
    const element = box.current;
    if (!element) return;
    const measure = () => setWidth(Math.max(260, Math.round(element.clientWidth)));
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const last = points[points.length - 1].at;
  const most = Math.max(0, ...points.map((p) => p.value));
  const least = Math.max(0, ...points.map((p) => -p.value));
  // A side that was never reached keeps a quarter of the other one's height.
  const end = (own: number, other: number) => {
    const nice = niceTop(own > 0 ? own : niceTop(other) / 4);
    return counts ? Math.ceil(nice) : nice;
  };
  const top = most === 0 && least === 0 ? 1 : end(most, least);
  const low = -(most === 0 && least === 0 ? 1 : end(least, most));
  const x = (at: number) => LEFT + (at / last) * (width - LEFT - RIGHT);
  const y = (value: number) => TOP + ((top - value) / (top - low)) * (height - TOP - BOTTOM);
  const line = points.map((p, i) => `${i === 0 ? "M" : "L"}${x(p.at).toFixed(1)} ${y(p.value).toFixed(1)}`).join(" ");
  const area = `${line} L${x(last).toFixed(1)} ${y(0).toFixed(1)} L${x(0).toFixed(1)} ${y(0).toFixed(1)} Z`;
  const shown = chosen === null ? null : points[chosen];

  return (
    <div className="balance-chart" ref={box}>
      <svg
        width={width}
        height={height}
        viewBox={`0 0 ${width} ${height}`}
        role="img"
        aria-label={summary}
        onPointerMove={(e) => {
          const at = ((e.clientX - e.currentTarget.getBoundingClientRect().left - LEFT) / (width - LEFT - RIGHT)) * last;
          let nearest = 0;
          points.forEach((p, i) => {
            if (Math.abs(p.at - at) < Math.abs(points[nearest].at - at)) nearest = i;
          });
          onChoose(nearest);
        }}
        onPointerLeave={() => onChoose(null)}
      >
        <defs>
          <clipPath id={`${id}-above`}>
            <rect x="0" y="0" width={width} height={y(0)} />
          </clipPath>
          <clipPath id={`${id}-below`}>
            <rect x="0" y={y(0)} width={width} height={height - y(0)} />
          </clipPath>
        </defs>
        {ticks.map((t) => (
          <g key={t.at}>
            <line className="lead-grid" x1={x(t.at)} x2={x(t.at)} y1={TOP} y2={height - BOTTOM} />
            <text className="lead-label" x={x(t.at)} y={height - 6} textAnchor={x(t.at) > width - 40 ? "end" : x(t.at) < LEFT + 20 ? "start" : "middle"}>
              {t.label}
            </text>
          </g>
        ))}
        {[top, 0, low].map((value) => (
          <text key={value} className="lead-label" x={LEFT - 6} y={y(value) + (value === top ? 8 : value === low ? 0 : 4)} textAnchor="end">
            {axis(value)}
          </text>
        ))}
        <path className="lead-area ahead" d={area} clipPath={`url(#${id}-above)`} />
        <path className="lead-area behind" d={area} clipPath={`url(#${id}-below)`} />
        <line className="lead-zero" x1={LEFT} x2={width - RIGHT} y1={y(0)} y2={y(0)} />
        <path className="lead-line ahead" d={line} clipPath={`url(#${id}-above)`} />
        <path className="lead-line behind" d={line} clipPath={`url(#${id}-below)`} />
        <text className="lead-side" x={LEFT + 6} y={TOP + 9}>
          {sides[0]}
        </text>
        <text className="lead-side" x={LEFT + 6} y={height - BOTTOM - 4}>
          {sides[1]}
        </text>
        {shown && (
          <>
            <line className="lead-cross" x1={x(shown.at)} x2={x(shown.at)} y1={TOP} y2={height - BOTTOM} />
            <circle className={`lead-dot ${shown.value >= 0 ? "ahead" : "behind"}`} cx={x(shown.at)} cy={y(shown.value)} r="4.5" />
          </>
        )}
      </svg>
    </div>
  );
}
