// Small parts of a mod in the Mods Library.

import { Wrench } from "lucide-react";
import { Badge } from "../ui";
import { needsWhat } from "../../lib/health";
import type { ModHealth } from "../../lib/types";
import { cannot, isOutdated, problemsText } from "./words";

/** "Outdated", "Fixed" or "Original files" on a mod made for an older game
 *  version; nothing otherwise. Cards show it as a flag on the picture. */
export function HealthMark({ health, flag = false }: { health: ModHealth | undefined; flag?: boolean }) {
  if (!health || !isOutdated(health)) return null;
  const problems = problemsText(health);
  const needs = needsWhat(health);
  const mark =
    health.status === "fixable"
      ? { label: "Outdated", tone: "warning" as const, cls: "flag flag-warning", title: `Made for an older version of Deadlock (${problems}). Open the mod to fix it.` }
      : health.status === "fixed"
        ? { label: "Fixed", tone: "success" as const, cls: "flag flag-success", title: `Made for an older version of Deadlock (${problems}). DCMM fixes what it can in the game; the mod files are unchanged.` }
        : needs
          ? { label: needs, tone: "warning" as const, cls: "flag flag-warning", title: "Files this mod needs are in a mod that is switched off. Open it to switch that one on." }
          : health.status === "needsUpdate"
          ? { label: "Needs update", tone: "muted" as const, cls: "flag", title: `Made for an older version of Deadlock (${problems}). DCMM cannot ${cannot(health)}; an update of the mod would.` }
          : { label: "Original files", tone: "muted" as const, cls: "flag", title: `Made for an older version of Deadlock (${problems}). You chose to use its files as they are.` };
  const icon = health.status === "fixable" || health.status === "fixed" ? <Wrench size={11} aria-hidden /> : null;
  return flag ? (
    <span className={`${mark.cls} health-mark`} title={mark.title}>
      {icon} {mark.label}
    </span>
  ) : (
    <Badge tone={mark.tone} title={mark.title}>
      {icon} {mark.label}
    </Badge>
  );
}

/** Choosing several mods to change together. */
export interface Selecting {
  /** In selection mode: a click on a mod selects it instead of opening it. */
  active: boolean;
  selected: boolean;
  /** `range`: Shift was held, so every mod since the last one clicked follows. */
  onSelect: (range: boolean) => void;
}

/** The tick box of a mod in selection mode. */
export function SelectBox({ name, selecting, className }: { name: string; selecting: Selecting; className: string }) {
  return (
    <input
      type="checkbox"
      className={className}
      aria-label={`Select ${name}`}
      title="Shift-click to select every mod from the last one you clicked"
      checked={selecting.selected}
      onChange={() => undefined}
      onClick={(e) => selecting.onSelect(e.shiftKey)}
    />
  );
}
