// The parts of a model, beside the 3D preview: hide some of them, such as a
// backpack or a hat. `SaveSkin.tsx` makes a skin out of it.

import { Eye, EyeOff, RotateCcw } from "lucide-react";
import type { ScenePart } from "../lib/viewer3d";
import { Button } from "./ui";

/** "models/.../haze_backpack.vmat" as "haze backpack". */
export const partName = (path: string) =>
  path
    .replace(/^.*\//, "")
    .replace(/\.vmat$/, "")
    .replace(/_/g, " ")
    .trim() || "part";

interface Props {
  parts: ScenePart[];
  hidden: ReadonlySet<string>;
  onToggle: (path: string) => void;
  onAll: () => void;
  /** The part that is pointed at, here or on the model. */
  marked: string | null;
  onMark: (path: string | null) => void;
}

export function PartsPanel({ parts, hidden, onToggle, onAll, marked, onMark }: Props) {
  const whole = parts.reduce((sum, p) => sum + p.triangles, 0);
  return (
    <div className="colors">
      <p className="faint small">
        {parts.length === 1
          ? "This model is made in one piece, so nothing of it can be hidden."
          : "Click a part of the model to hide it, or use the list. There can be a hole under it: most models have no body under their clothes."}
      </p>
      {parts.length > 1 && (
        <ul className="model-parts" aria-label="Parts of the model">
          {parts.map((part) => {
            const off = hidden.has(part.path);
            const share = Math.round((part.triangles / whole) * 100);
            return (
              <li key={part.path} className={[off ? "off" : "", marked === part.path ? "marked" : ""].join(" ").trim()} onMouseEnter={() => onMark(part.path)} onMouseLeave={() => onMark(null)}>
                <button type="button" role="switch" aria-checked={!off} title={part.path} onClick={() => onToggle(part.path)} onFocus={() => onMark(part.path)} onBlur={() => onMark(null)}>
                  {off ? <EyeOff size={15} aria-hidden /> : <Eye size={15} aria-hidden />}
                  <span className="grow">{partName(part.path)}</span>
                  <span className="faint small" title={part.here ? `${part.triangles.toLocaleString("en-US")} triangles` : "Another choice in the View tab shows it"}>
                    {part.here ? (share < 1 ? "< 1%" : `${share}%`) : "not in view"}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {parts.some((p) => hidden.has(p.path)) && (
        <Button size="sm" variant="ghost" icon={<RotateCcw size={14} aria-hidden />} onClick={onAll}>
          Show all parts again
        </Button>
      )}
    </div>
  );
}
