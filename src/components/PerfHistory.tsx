// What was done with the performance configs, with a way back: the last step
// can be undone, and any older version of a config brought back.

import { History, Undo2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatDateTime, plural, timeAgo } from "../lib/format";
import { logger } from "../lib/log";
import { menuLabel, valueWords } from "../lib/perfDraft";
import type { PerfDiff, PerfStep } from "../lib/types";
import { Button } from "./ui";

const SHOWN = 5;

/** "fps_max 240 → 165", "r_shadows left out", "cl_mine 1", "Shadow quality Ultra → Low". */
function said(d: PerfDiff): string {
  const name = menuLabel(d.name) ?? d.name.replace(/^video\//, "");
  if (d.after === null) return `${name} left out`;
  const after = valueWords(d.name, d.after);
  return d.before === null ? `${name} ${after}` : `${name} ${valueWords(d.name, d.before)} → ${after}`;
}

const WORDS: Record<PerfStep["done"], string> = { added: "added", used: "put into use", turnedOff: "turned off", changed: "changed", removed: "deleted" };

interface PerfHistoryProps {
  /** Changes whenever something was done: the list is read again. */
  mark: unknown;
  busy: boolean;
  onUndo: () => void;
  onBack: (step: PerfStep) => void;
}

export function PerfHistory({ mark, busy, onUndo, onBack }: PerfHistoryProps) {
  const [steps, setSteps] = useState<PerfStep[]>([]);
  const [all, setAll] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `mark` is what makes the list old
  useEffect(() => {
    let here = true;
    api
      .perfHistory()
      .then((next) => here && setSteps(next))
      .catch((e: unknown) => logger.warn("the history of the performance configs could not be read", e));
    return () => {
      here = false;
    };
  }, [mark]);
  const [last] = steps;
  if (!last) return null;
  return (
    <section className="perf-history" aria-label="History">
      <header className="row">
        <History size={16} aria-hidden className="faint" />
        <h2>History</h2>
        <span className="grow" />
        <Button size="sm" icon={<Undo2 size={14} aria-hidden />} busy={busy} title={`Takes back that "${last.name}" was ${WORDS[last.done]}`} onClick={onUndo}>
          Undo the last step
        </Button>
      </header>
      <ul>
        {(all ? steps : steps.slice(0, SHOWN)).map((step) => (
          <li key={step.id}>
            <div className="grow">
              <strong>{step.name}</strong> {WORDS[step.done]}
              {step.done === "changed" && (
                <div className="faint small mono perf-diffs">
                  {step.diffs.length === 0 ? "its name or author" : step.diffs.slice(0, 4).map(said).join(" · ")}
                  {step.diffs.length > 4 && ` · and ${plural(step.diffs.length - 4, "more", "more")}`}
                </div>
              )}
            </div>
            <span className="faint small" title={formatDateTime(step.at)}>
              {timeAgo(step.at)}
            </span>
            {!step.kept ? (
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => onBack(step)}>
                Bring it back
              </Button>
            ) : (
              !step.same && (
                <Button size="sm" variant="ghost" disabled={busy} title="Gives the config the settings and values it had then. Its name stays, and this can be undone." onClick={() => onBack(step)}>
                  {step.done === "changed" ? "As before this" : "As it was then"}
                </Button>
              )
            )}
          </li>
        ))}
      </ul>
      {steps.length > SHOWN && (
        <Button size="sm" variant="ghost" onClick={() => setAll(!all)}>
          {all ? "Show less" : `Show all ${steps.length}`}
        </Button>
      )}
    </section>
  );
}
