// Deadlock Wrapped: the connected player's year as a story over the whole
// window. It plays by itself; arrows, the space bar, the chapter list and
// the buttons steer it.

import { ChevronLeft, ChevronRight, Pause, Play, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ErrorBoundary } from "../components/Overlays";
import { api } from "../lib/api";
import { logger } from "../lib/log";
import { openWindow } from "../lib/topWindow";
import type { Hero, WrappedStory } from "../lib/types";
import { useApp } from "../store/app";
import { Sky, calm, chaptersOf, type Chapter } from "./chapters";
import { Moon } from "./shapes";

export function Wrapped() {
  const open = useApp((s) => s.wrappedOpen);
  const player = useApp((s) => s.player);
  return open && player ? (
    <ErrorBoundary>
      <Theater key={player.accountId} />
    </ErrorBoundary>
  ) : null;
}

function Theater() {
  const show = useApp((s) => s.showWrapped);
  const [story, setStory] = useState<WrappedStory | null>(null);
  const [heroes, setHeroes] = useState<Hero[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const [year, setYear] = useState<number | null>(null);
  const [attempt, setAttempt] = useState(0);
  const box = useRef<HTMLDivElement>(null);

  // The story takes the keyboard while it is open and gives it back after.
  useEffect(() => {
    if (!box.current) return;
    const before = document.activeElement as HTMLElement | null;
    const place = openWindow(box.current);
    box.current.focus();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && place.isTop() && show(false);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      place.close();
      before?.focus?.();
    };
  }, [show]);

  useEffect(() => {
    let current = true;
    setProblem(null);
    setStory(null);
    Promise.all([api.playerWrapped(year), api.getHeroes().catch(() => [] as Hero[])])
      .then(([found, list]) => {
        if (!current) return;
        logger.info(`wrapped: ${found.year ? `${found.year.year} with ${found.year.matches} match(es)` : "no matches"}, ${found.strengths.length} strength(s)`);
        setHeroes(list);
        setStory(found);
      })
      .catch((e: unknown) => {
        logger.failed("wrapped could not be loaded", e);
        if (current) setProblem(e instanceof Error ? e.message : String(e));
      });
    return () => {
      current = false;
    };
  }, [year, attempt]);

  const chapters = useMemo(() => (story?.year ? chaptersOf(story, story.year, new Map(heroes.map((h) => [h.id, h]))) : null), [story, heroes]);

  return (
    <div className="wrapped" role="dialog" aria-modal="true" aria-label="Deadlock Wrapped" tabIndex={-1} ref={box}>
      {chapters && story ? (
        <Show key={story.year?.year} chapters={chapters} story={story} onYear={setYear} />
      ) : (
        <div className="wr-stage tone-night wr-waiting">
          <Sky stars={110} />
          <button type="button" className="wr-icon wr-leave" aria-label="Close" title="Close (Esc)" onClick={() => show(false)}>
            <X size={18} aria-hidden />
          </button>
          <div className="wr-body">
            <Moon fill={0.4} glow />
            {problem ? (
              <>
                <h2 className="wr-heading">Your year could not be loaded</h2>
                <p className="wr-note">{problem}</p>
                <button type="button" className="wr-button strong" onClick={() => setAttempt((n) => n + 1)}>
                  Try again
                </button>
              </>
            ) : story ? (
              <>
                <h2 className="wr-heading">There is no story to tell yet</h2>
                <p className="wr-note">The Deadlock API knows no Standard or Ranked match of this account. Play one, and look again a while later.</p>
              </>
            ) : (
              <p className="wr-lead" role="status">
                Gathering your year…
              </p>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

function Show({ chapters, story, onYear }: { chapters: Chapter[]; story: WrappedStory; onYear: (year: number) => void }) {
  const show = useApp((s) => s.showWrapped);
  const [at, setAt] = useState(0);
  // Nothing moves by itself for someone who asked their system for less motion.
  const [playing, setPlaying] = useState(() => !calm());
  const last = chapters.length - 1;
  const chapter = chapters[at];

  const go = useCallback((to: number) => setAt(Math.min(last, Math.max(0, to))), [last]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const on = e.target instanceof HTMLElement ? e.target.closest("button, select, input") : null;
      if (e.key === "ArrowRight" && !(on instanceof HTMLSelectElement)) setAt((n) => Math.min(last, n + 1));
      else if (e.key === "ArrowLeft" && !(on instanceof HTMLSelectElement)) setAt((n) => Math.max(0, n - 1));
      else if (e.key === " " && !on) {
        e.preventDefault();
        setPlaying((p) => !p);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [last]);

  return (
    <>
      <div className={`wr-stage ${chapter.tone}${playing ? "" : " paused"}`} style={chapter.style}>
        <Sky key={`sky-${chapter.id}`} seed={at + 1} />
        <div className="wr-body" key={chapter.id} data-chapter={chapter.id}>
          <ErrorBoundary>{chapter.body}</ErrorBoundary>
        </div>
        <div className="wr-top">
          <ol className="wr-progress" aria-hidden>
            {chapters.map((c, i) => (
              <li key={c.id} className={i < at ? "done" : i === at ? "now" : undefined}>
                {i === at && (
                  <span
                    key={c.id}
                    style={{ animationDuration: `${c.seconds}s` }}
                    onAnimationEnd={() => {
                      // The last chapter stays; without motion the bar ends at once and means nothing.
                      if (!calm() && playing && at < last) go(at + 1);
                    }}
                  />
                )}
              </li>
            ))}
          </ol>
          <div className="wr-controls">
            <span className="wr-name">Deadlock Wrapped {story.year?.year}</span>
            {story.years.length > 1 && (
              <select aria-label="Year" value={story.year?.year} onChange={(e) => onYear(Number(e.target.value))}>
                {story.years.map((y) => (
                  <option key={y} value={y}>
                    {y}
                  </option>
                ))}
              </select>
            )}
            <button type="button" className="wr-icon" aria-label={playing ? "Pause" : "Play"} title={playing ? "Pause (space)" : "Play (space)"} onClick={() => setPlaying((p) => !p)}>
              {playing ? <Pause size={17} aria-hidden /> : <Play size={17} aria-hidden />}
            </button>
            <button type="button" className="wr-icon" aria-label="Close" title="Close (Esc)" onClick={() => show(false)}>
              <X size={18} aria-hidden />
            </button>
          </div>
        </div>
        <button type="button" className="wr-icon wr-step back" aria-label="Previous chapter" disabled={at === 0} onClick={() => go(at - 1)}>
          <ChevronLeft size={22} aria-hidden />
        </button>
        <button type="button" className="wr-icon wr-step on" aria-label="Next chapter" disabled={at === last} onClick={() => go(at + 1)}>
          <ChevronRight size={22} aria-hidden />
        </button>
      </div>
      <nav className="wr-list" aria-label="Chapters">
        <ol>
          {chapters.map((c, i) => (
            <li key={c.id}>
              <button type="button" aria-current={i === at ? "step" : undefined} onClick={() => go(i)}>
                <Moon fill={i < at ? 1 : i === at ? 0.5 : 0} size={14} />
                {c.name}
              </button>
            </li>
          ))}
        </ol>
      </nav>
    </>
  );
}
