// "Did you know": shows the hints of lib/hints.ts, one at a time, beside what
// they are about. None comes over an open window, or while something is
// clicked or typed.

import { Lightbulb } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { type Hint, HINTS, changeProgress, hintDone, hintTiming, hintsFor, useHintProgress } from "../lib/hints";
import { logger } from "../lib/log";
import { useApp } from "../store/app";
import { Button } from "./ui";

interface Shown {
  hint: Hint;
  control: HTMLElement;
  box: DOMRect;
}

/** The first control of the hint that can be seen and is not covered. */
function visible(hint: Hint): HTMLElement | null {
  for (const control of document.querySelectorAll<HTMLElement>(hint.at)) {
    const box = control.getBoundingClientRect();
    if (box.width === 0 || box.top < 0 || box.left < 0 || box.bottom > window.innerHeight || box.right > window.innerWidth) continue;
    const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
    if (top && (control.contains(top) || top.contains(control))) return control;
  }
  return null;
}

const WIDTH = 300;
const HEIGHT = 170;

/** Beside a control in the sidebar, below or above one on a page. */
function place(box: DOMRect): React.CSSProperties {
  if (box.right < 260 && box.right + WIDTH + 24 < window.innerWidth) return { left: box.right + 14, top: Math.min(box.top - 6, window.innerHeight - HEIGHT) };
  const left = Math.max(12, Math.min(box.left, window.innerWidth - WIDTH - 12));
  return box.bottom + HEIGHT < window.innerHeight ? { left, top: box.bottom + 12 } : { left, bottom: window.innerHeight - box.top + 12 };
}

export function Hints() {
  const page = useApp((s) => s.page);
  const on = useHintProgress((s) => s.on);
  const [shown, setShown] = useState<Shown | null>(null);
  const now = useRef<Shown | null>(null);
  now.current = shown;
  /** When somebody last did something. */
  const touched = useRef(Date.now());

  useEffect(() => {
    touched.current = Date.now();
    changeProgress((p) => ({ visits: { ...p.visits, [page]: (p.visits[page] ?? 0) + 1 } }));
  }, [page]);

  // What has been used needs no hint any more.
  useEffect(() => {
    const noticed = (kind: "click" | "contextmenu" | "input") => (event: Event) => {
      touched.current = Date.now();
      const target = event.target instanceof Element ? event.target : null;
      const { done } = useHintProgress.getState();
      for (const hint of HINTS) {
        if ((hint.used ?? "click") !== kind || done.includes(hint.id) || !target?.closest(hint.at)) continue;
        hintDone(hint.id);
        if (now.current?.hint.id === hint.id) setShown(null);
      }
    };
    const kinds = (["click", "contextmenu", "input"] as const).map((kind) => [kind, noticed(kind)] as const);
    const moved = () => {
      touched.current = Date.now();
    };
    for (const [kind, listener] of kinds) document.addEventListener(kind, listener, true);
    document.addEventListener("keydown", moved, true);
    document.addEventListener("wheel", moved, { capture: true, passive: true });
    return () => {
      for (const [kind, listener] of kinds) document.removeEventListener(kind, listener, true);
      document.removeEventListener("keydown", moved, true);
      document.removeEventListener("wheel", moved, true);
    };
  }, []);

  // Looks from time to time whether one may come.
  useEffect(() => {
    if (!on) return;
    const look = () => {
      if (now.current || Date.now() - touched.current < hintTiming.still || document.hidden || document.querySelector(".modal, .drop-overlay")) return;
      if (document.activeElement instanceof HTMLInputElement || document.activeElement instanceof HTMLTextAreaElement) return;
      for (const hint of hintsFor(useApp.getState(), useHintProgress.getState())) {
        const control = visible(hint);
        if (!control) continue;
        logger.info(`hint "${hint.id}" is shown`);
        changeProgress({ last: Date.now() });
        setShown({ hint, control, box: control.getBoundingClientRect() });
        return;
      }
    };
    const timer = window.setInterval(look, hintTiming.look);
    return () => window.clearInterval(timer);
  }, [on]);

  // It stays beside its control, and goes with it: when a page or a window is
  // opened, the hint was not what was wanted.
  useEffect(() => {
    if (!shown) return;
    const { hint, control } = shown;
    let gone = false;
    const leave = () => {
      // The next look can come before the page is drawn without the hint.
      if (gone) return;
      gone = true;
      logger.info(`hint "${hint.id}" went without an answer`);
      changeProgress((p) => ({ ignored: { ...p.ignored, [hint.id]: (p.ignored[hint.id] ?? 0) + 1 } }));
      setShown(null);
    };
    const follow = () => {
      if (!control.isConnected || document.querySelector(".modal")) return leave();
      const box = control.getBoundingClientRect();
      if (box.bottom < 0 || box.top > window.innerHeight || box.width === 0) return leave();
      setShown((s) => (s && (s.box.top !== box.top || s.box.left !== box.left || s.box.width !== box.width) ? { ...s, box } : s));
    };
    const timer = window.setInterval(follow, 120);
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && leave();
    document.addEventListener("keydown", onKey);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("keydown", onKey);
    };
  }, [shown?.hint.id]);

  if (!shown) return null;
  const { hint, control, box } = shown;
  const answer = (what: string) => {
    logger.info(`hint "${hint.id}": ${what}`);
    hintDone(hint.id);
    setShown(null);
  };
  return (
    <>
      <div className="hint-ring" style={{ left: box.left - 4, top: box.top - 4, width: box.width + 8, height: box.height + 8 }} aria-hidden />
      <aside className="hint" role="status" aria-label="Did you know?" style={{ width: WIDTH, ...place(box) }}>
        <p className="hint-kicker">
          <Lightbulb size={14} aria-hidden /> Did you know?
        </p>
        <h3>{hint.title}</h3>
        <p>{hint.text}</p>
        <div className="row">
          <Button
            size="sm"
            variant="primary"
            onClick={() => {
              answer("shown");
              if (hint.show) hint.show(control);
              else control.click();
            }}
          >
            Show me
          </Button>
          <Button size="sm" onClick={() => answer("got it")}>
            Got it
          </Button>
          <span className="grow" />
          <button
            type="button"
            className="link small"
            onClick={() => {
              answer("no more hints");
              changeProgress({ on: false });
              useApp.getState().toast("info", "No more hints. Settings > Application can bring them back.");
            }}
          >
            No more hints
          </button>
        </div>
      </aside>
    </>
  );
}
