// The colors of a model, beside the 3D preview: click one on the model and say
// what it becomes. `SaveSkin.tsx` makes a skin out of it.

import { ArrowRight, Ban, Plus, RotateCcw, X } from "lucide-react";
import { patternPicture } from "../lib/patternPicture";
import { MAX_COLORS, patternName, PATTERNS, type Pattern, type PatternKind } from "../lib/patterns";
import { allLike, changesSomething, hexOf, hueOf, isGray, isUnchanged, lightOf, MAX_CHANGES, paintColor, rgbOf, shadeOf, UNCHANGED, USUAL_REACH, type ColorChange, type Recolor } from "../lib/recolor";
import { Button } from "./ui";

/** What is being changed. `parts` holds the texture each color was picked from, if it was. */
export interface ColorDraft {
  recolor: Recolor;
  parts: (string | null)[];
  /** The change that is open, by its place in the list. */
  open: number | null;
}

export const draftOf = (recolor: Recolor): ColorDraft => ({ recolor, parts: recolor.changes.map((c) => c.only), open: null });

/** The changes that do something, as they are saved. */
export const cleaned = (recolor: Recolor): Recolor => ({
  all: recolor.all,
  changes: recolor.changes.filter(changesSomething).map(({ from, to, reach, only, pattern }) => ({ from, to, reach, only, ...(pattern ? { pattern } : {}) })),
});

/** Takes up a color of the model: opens the change it already belongs to, or starts one. */
export function takeUp(draft: ColorDraft, color: string, texture: string | null): ColorDraft | null {
  const { weights } = paintColor(draft.recolor, rgbOf(color), texture);
  const known = weights.reduce((last, w, i) => (w > 0.5 ? i : last), -1);
  if (known >= 0) return { ...draft, open: known };
  if (draft.recolor.changes.length >= MAX_CHANGES) return null;
  const change: ColorChange = { from: color, to: color, reach: USUAL_REACH, only: null };
  return { recolor: { ...draft.recolor, changes: [...draft.recolor.changes, change] }, parts: [...draft.parts, texture], open: draft.recolor.changes.length };
}

/** Colors to choose with one click. */
const READY = ["#c8323c", "#dd6b2a", "#e0b13a", "#76a83c", "#2f9a63", "#2aa3a3", "#2f7bd0", "#4a50c8", "#8546c0", "#cc4c96", "#ececec", "#8b8e96", "#26282f", "#75482c"];

const SHIFTS = [
  { key: "hue", label: "Hue", min: -180, max: 180, step: 1, text: (v: number) => `${v > 0 ? "+" : ""}${Math.round(v)}°` },
  { key: "strength", label: "Strength", min: 0, max: 2, step: 0.02, text: (v: number) => `${Math.round(v * 100)}%` },
  { key: "light", label: "Brightness", min: 0.4, max: 1.6, step: 0.02, text: (v: number) => `${Math.round(v * 100)}%` },
] as const;

/** The colors a pattern starts with after `to`: some of its shades, or one that stands out from it. */
function firstColors(kind: PatternKind, to: string): string[] {
  const dark = lightOf(to) < 0.45;
  const shade = (light: number) => shadeOf(to, dark ? light : -light);
  const other = dark ? "#e9e6df" : "#1d1e24";
  switch (kind) {
    case "camo":
      return [shade(0.16), shadeOf(to, dark ? 0.08 : 0.12), shade(0.3)];
    case "spots":
      return [shade(0.16), other];
    case "liquid":
    case "pixels":
      return [shade(0.16), shadeOf(to, dark ? 0.3 : 0.14)];
    case "galaxy":
      return [isGray(to) ? "#4b2f94" : shadeOf(to, dark ? 0.16 : -0.2, 1.2, 60), "#ffffff"];
    default:
      return [other];
  }
}

const same = (a: string[], b: string[]) => a.length === b.length && a.every((c, i) => c === b[i]);

/** What the change would have with another pattern: colors that were chosen by hand stay. */
function patternFor(kind: PatternKind, { to, pattern }: ColorChange): Pattern {
  const chosen = pattern && !same(pattern.colors, firstColors(pattern.kind, to));
  return { kind, colors: chosen ? pattern.colors : firstColors(kind, to), size: pattern?.size ?? 1 };
}

const picturedAs = (kind: PatternKind, colors: string[]) => {
  const picture = patternPicture(kind, colors);
  return picture ? { backgroundImage: `url(${picture})` } : { background: colors[0] };
};

const ORDER = ["First", "Second", "Third", "Fourth"];

/** A pattern in place of the new color: which one, its other colors and its size. */
function PatternChoice({ change, onChange }: { change: ColorChange; onChange: (pattern: Pattern | undefined) => void }) {
  const { to, pattern } = change;
  const colors = pattern?.colors ?? [];
  const recolored = (next: string[]) => pattern && onChange({ ...pattern, colors: next });
  return (
    <div className="pattern-choice">
      <div className="pattern-tiles" role="group" aria-label="Pattern">
        <button type="button" className={`pattern-tile${pattern ? "" : " active"}`} aria-pressed={!pattern} title="One color" aria-label="One color" onClick={() => onChange(undefined)}>
          <Ban size={15} aria-hidden />
        </button>
        {PATTERNS.map(({ kind, label }) => (
          <button
            key={kind}
            type="button"
            className={`pattern-tile${pattern?.kind === kind ? " active" : ""}`}
            aria-pressed={pattern?.kind === kind}
            title={label}
            aria-label={label}
            style={picturedAs(kind, [to, ...patternFor(kind, change).colors])}
            onClick={() => onChange(patternFor(kind, change))}
          />
        ))}
      </div>
      {pattern && (
        <>
          <div className="pattern-colors">
            <span className="grow small">{patternName(pattern.kind)}: other colors</span>
            {colors.map((color, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: two colors of a pattern can be the same
              <span key={i} className="pattern-color">
                <input type="color" aria-label={`${ORDER[i + 1]} color of the pattern`} title="Choose the color" value={color} onChange={(e) => recolored(colors.map((c, k) => (k === i ? e.target.value : c)))} />
                {colors.length > 1 && (
                  <button type="button" title="Without this color" aria-label={`Without the ${ORDER[i + 1]!.toLowerCase()} color`} onClick={() => recolored(colors.filter((_, k) => k !== i))}>
                    <X size={10} aria-hidden />
                  </button>
                )}
              </span>
            ))}
            {colors.length < MAX_COLORS - 1 && (
              <button type="button" className="mini" title="One more color" aria-label="One more color for the pattern" onClick={() => recolored([...colors, shadeOf(to, colors.length === 1 ? -0.2 : 0.18)])}>
                <Plus size={14} aria-hidden />
              </button>
            )}
          </div>
          <label className="color-slider">
            <span className="row small">
              <span className="grow">Size of the pattern</span>
              <span className="faint">{Math.round(pattern.size * 100)}%</span>
            </span>
            <input type="range" aria-label="Size of the pattern" min={-2} max={2} step={0.1} value={Math.log2(pattern.size)} onChange={(e) => onChange({ ...pattern, size: Math.round(2 ** Number(e.target.value) * 100) / 100 })} />
          </label>
        </>
      )}
    </div>
  );
}

/** What a color has become, as a color input wants it. */
const likeness = (recolor: Recolor, rgb: [number, number, number]) => hexOf(paintColor({ ...recolor, changes: [] }, rgb).color);

interface Props {
  draft: ColorDraft;
  onDraft: (draft: ColorDraft) => void;
  /** The colors most of the model has. */
  main: string[];
  /** What to do here; left out: for a model that can be clicked. */
  hint?: string;
  /** Something to say about the last click on the model. */
  note: string | null;
  lit: boolean;
  onLit: (lit: boolean) => void;
  /** While a slider is held: what the open change touches is lit up. */
  onPeek: (peek: boolean) => void;
  /** A color can become a pattern here. */
  patterns?: boolean;
}

export function ColorPanel({ draft, onDraft, main, hint, note, lit, onLit, onPeek, patterns = true }: Props) {
  const { recolor, open } = draft;
  const set = (index: number, change: Partial<ColorChange>) => onDraft({ ...draft, recolor: { ...recolor, changes: recolor.changes.map((c, i) => (i === index ? { ...c, ...change } : c)) } });
  const remove = (index: number) =>
    onDraft({ recolor: { ...recolor, changes: recolor.changes.filter((_, i) => i !== index) }, parts: draft.parts.filter((_, i) => i !== index), open: open === index ? null : open !== null && open > index ? open - 1 : open });
  const start = (color: string) => {
    const next = takeUp(draft, color, null);
    if (next) onDraft(next);
  };
  // Those that already become something else are in the list of changes.
  const shift = recolor.all;
  const all = (change: Partial<Recolor["all"]>) => {
    const { one, ...rest } = { ...shift, ...change };
    onDraft({ ...draft, recolor: { ...recolor, all: one ? { ...rest, one } : rest } });
  };
  const first = main[0] ? rgbOf(main[0]) : null;
  const left = main.filter((color) => !paintColor(recolor, rgbOf(color)).weights.some((w) => w > 0.5));
  const hold = { onPointerDown: () => onPeek(true), onPointerUp: () => onPeek(false), onPointerCancel: () => onPeek(false), onKeyDown: () => onPeek(true), onKeyUp: () => onPeek(false), onBlur: () => onPeek(false) };

  return (
    <div className="colors">
      <p className={note ? "small colors-note" : "faint small"} role={note ? "status" : undefined}>
        {note ?? hint ?? "Click a color on the model and choose what it becomes. Its shadows and folds change with it."}
      </p>
      {left.length > 0 && (
        <div className="field">
          <span className="field-label">Main colors</span>
          <div className="swatches">
            {left.map((color) => (
              <button key={color} type="button" className="swatch" style={{ background: color }} title={`Change ${color}`} aria-label={`Change ${color}`} disabled={recolor.changes.length >= MAX_CHANGES} onClick={() => start(color)} />
            ))}
          </div>
        </div>
      )}
      {recolor.changes.length > 0 && (
        <ul className="color-changes" aria-label="Changed colors">
          {recolor.changes.map((change, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: a color is known by its place
            <li key={index} className={open === index ? "open" : ""}>
              <div className="color-change">
                <button type="button" className="color-change-open" aria-expanded={open === index} aria-label={`${change.from} becomes ${change.pattern ? patternName(change.pattern.kind).toLowerCase() : change.to}`} onClick={() => onDraft({ ...draft, open: open === index ? null : index })}>
                  <span className="swatch" style={{ background: change.from }} />
                  <ArrowRight size={14} aria-hidden />
                  <span className="swatch pictured" style={change.pattern ? picturedAs(change.pattern.kind, [change.to, ...change.pattern.colors]) : { background: change.to }} />
                  <span className="grow small muted">{change.pattern ? patternName(change.pattern.kind) : change.from === change.to ? "choose a color" : change.to}</span>
                </button>
                <button type="button" className="mini" title="Leave this color as it was" aria-label={`Leave ${change.from} as it was`} onClick={() => remove(index)}>
                  <X size={14} aria-hidden />
                </button>
              </div>
              {open === index && (
                <div className="color-change-more">
                  <div className="swatches">
                    <input type="color" aria-label={`New color instead of ${change.from}`} title="Any other color" value={change.to} onChange={(e) => set(index, { to: e.target.value })} />
                    {READY.map((color) => (
                      <button key={color} type="button" className={`swatch${change.to === color ? " active" : ""}`} style={{ background: color }} title={color} aria-label={`Make it ${color}`} onClick={() => set(index, { to: color })} />
                    ))}
                  </div>
                  {patterns && (
                    <PatternChoice
                      change={change}
                      onChange={(pattern) => {
                        const { pattern: _, ...rest } = change;
                        onDraft({ ...draft, recolor: { ...recolor, changes: recolor.changes.map((c, i) => (i === index ? (pattern ? { ...rest, pattern } : rest) : c)) } });
                      }}
                    />
                  )}
                  <label className="color-slider">
                    <span className="row small">
                      <span className="grow">Similar colors</span>
                      <span className="faint">few to many</span>
                    </span>
                    <input type="range" aria-label="How many similar colors change along" min={0.03} max={0.6} step={0.01} value={change.reach} {...hold} onChange={(e) => set(index, { reach: Number(e.target.value) })} />
                  </label>
                  {draft.parts[index] && (
                    <label className="color-only small" title={draft.parts[index] ?? undefined}>
                      <input type="checkbox" checked={change.only !== null} onChange={(e) => set(index, { only: e.target.checked ? draft.parts[index]! : null })} />
                      Only on the part it was picked from
                    </label>
                  )}
                </div>
              )}
            </li>
          ))}
        </ul>
      )}
      {recolor.changes.length > 0 && (
        <label className="color-only small">
          <input type="checkbox" checked={lit} disabled={open === null} onChange={(e) => onLit(e.target.checked)} />
          Light up what the open color touches
        </label>
      )}
      <div className="field">
        <span className="field-label">Everything in one color</span>
        <div className="swatches">
          <input type="color" aria-label="Everything in this color" title="Any other color" value={shift.one && first ? likeness(recolor, first) : "#808080"} onChange={(e) => all(allLike(first, rgbOf(e.target.value)))} />
          {READY.map((color) => (
            <button key={color} type="button" className="swatch" style={{ background: color }} title={color} aria-label={`Everything in ${color}`} onClick={() => all(allLike(first, rgbOf(color)))} />
          ))}
        </div>
      </div>
      <div className="field">
        <span className="field-label">All colors</span>
        {SHIFTS.map(({ key, label, min, max, step, text }) => (
          <label key={key} className="color-slider">
            <span className="row small">
              <span className="grow">{label}</span>
              <span className="faint">{key === "hue" && shift.one ? `${Math.round(shift.hue)}°` : text(shift[key])}</span>
            </span>
            <input type="range" aria-label={label} min={min} max={max} step={step} value={shift[key]} onChange={(e) => all({ [key]: Number(e.target.value) })} />
          </label>
        ))}
        <label className="color-only small">
          <input type="checkbox" checked={!!shift.one} onChange={(e) => all({ one: e.target.checked, hue: e.target.checked && first ? hueOf(first) : 0 })} />
          One hue for all of them
        </label>
      </div>
      {!isUnchanged(recolor) && (
        <Button size="sm" variant="ghost" icon={<RotateCcw size={14} aria-hidden />} onClick={() => onDraft(draftOf(UNCHANGED))}>
          All colors as they were
        </Button>
      )}
    </div>
  );
}
