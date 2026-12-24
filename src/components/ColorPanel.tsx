// The colors of a model, beside the 3D preview: click one on the model, say
// what it becomes, and save the result as a skin of its own.

import { ArrowRight, Paintbrush, RotateCcw, Save, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import { MAX_CHANGES, paintColor, rgbOf, UNCHANGED, USUAL_REACH, type ColorChange, type Recolor } from "../lib/recolor";
import type { HeroPicture } from "../lib/types";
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
export const cleaned = (recolor: Recolor): Recolor => ({ all: recolor.all, changes: recolor.changes.filter((c) => c.from !== c.to).map(({ from, to, reach, only }) => ({ from, to, reach, only })) });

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

interface Props {
  draft: ColorDraft;
  onDraft: (draft: ColorDraft) => void;
  /** The colors most of the model has. */
  main: string[];
  /** Something to say about the last click on the model. */
  note: string | null;
  lit: boolean;
  onLit: (lit: boolean) => void;
  /** While a slider is held: what the open change touches is lit up. */
  onPeek: (peek: boolean) => void;
  /** Differs from what is saved. */
  dirty: boolean;
  /** The skin it is made from; `null`: the game's own look. */
  from: string | null;
  /** The name of the skin made earlier whose colors are changed again. */
  made: string | null;
  suggested: string;
  /** The hero whose pictures can get the same colors; `null`: it is not known. */
  hero: string | null;
  /** They have them already (a skin made earlier). */
  painted: boolean;
  saving: boolean;
  onSave: (how: SaveHow) => void;
}

export interface SaveHow {
  name: string;
  /** New colors for the skin made earlier, instead of one more. */
  again: boolean;
  instead: boolean;
  pictures: boolean;
}

/** The hero's card with the colors as they are being changed. */
function PaintedCard({ hero, recolor }: { hero: string; recolor: Recolor }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [card, setCard] = useState<HeroPicture | null>(null);
  useEffect(() => {
    let current = true;
    api
      .heroPictures(hero, null)
      .then((all) => current && setCard(all.find((p) => p.kind === "card") ?? all[0] ?? null))
      .catch((e: unknown) => logger.warn(`preview: the pictures of ${hero} could not be loaded`, e));
    return () => {
      current = false;
    };
  }, [hero]);
  useEffect(() => {
    if (!card || !canvas.current) return;
    // Changes meant for one part of the model do not count for a picture.
    const paint = { ...recolor, changes: recolor.changes.filter((c) => c.only === null) };
    const pixels = new Uint8ClampedArray(card.pixels);
    const known = new Map<number, number[]>();
    for (let i = 0; i < pixels.length; i += 4) {
      if (pixels[i + 3] === 0) continue;
      const key = (pixels[i]! << 16) | (pixels[i + 1]! << 8) | pixels[i + 2]!;
      let color = known.get(key);
      if (!color) known.set(key, (color = paintColor(paint, [pixels[i]!, pixels[i + 1]!, pixels[i + 2]!]).color));
      [pixels[i], pixels[i + 1], pixels[i + 2]] = color as [number, number, number];
    }
    [canvas.current.width, canvas.current.height] = [card.width, card.height];
    canvas.current.getContext("2d")!.putImageData(new ImageData(pixels, card.width, card.height), 0, 0);
  }, [card, recolor]);
  return card ? <canvas ref={canvas} className="painted-card" role="img" aria-label={`The card of ${hero} with these colors`} /> : null;
}

export function ColorPanel({ draft, onDraft, main, note, lit, onLit, onPeek, dirty, from, made, suggested, hero, painted, saving, onSave }: Props) {
  const { recolor, open } = draft;
  const [name, setName] = useState(made ?? suggested);
  const [instead, setInstead] = useState(true);
  const [pictures, setPictures] = useState(painted);
  const nothing = cleaned(recolor);
  const empty = nothing.changes.length === 0 && recolor.all.hue === 0 && recolor.all.strength === 1 && recolor.all.light === 1;
  const set = (index: number, change: Partial<ColorChange>) => onDraft({ ...draft, recolor: { ...recolor, changes: recolor.changes.map((c, i) => (i === index ? { ...c, ...change } : c)) } });
  const remove = (index: number) =>
    onDraft({ recolor: { ...recolor, changes: recolor.changes.filter((_, i) => i !== index) }, parts: draft.parts.filter((_, i) => i !== index), open: open === index ? null : open !== null && open > index ? open - 1 : open });
  const start = (color: string) => {
    const next = takeUp(draft, color, null);
    if (next) onDraft(next);
  };
  // Those that already become something else are in the list of changes.
  const left = main.filter((color) => !paintColor(recolor, rgbOf(color)).weights.some((w) => w > 0.5));
  const hold = { onPointerDown: () => onPeek(true), onPointerUp: () => onPeek(false), onPointerCancel: () => onPeek(false), onKeyDown: () => onPeek(true), onKeyUp: () => onPeek(false), onBlur: () => onPeek(false) };

  return (
    <div className="colors">
      <p className={note ? "small colors-note" : "faint small"} role={note ? "status" : undefined}>
        {note ?? "Click a color on the model and choose what it becomes. Its shadows and folds change with it."}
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
            <li key={index} className={open === index ? "open" : ""}>
              <div className="color-change">
                <button type="button" className="color-change-open" aria-expanded={open === index} aria-label={`${change.from} becomes ${change.to}`} onClick={() => onDraft({ ...draft, open: open === index ? null : index })}>
                  <span className="swatch" style={{ background: change.from }} />
                  <ArrowRight size={14} aria-hidden />
                  <span className="swatch" style={{ background: change.to }} />
                  <span className="grow small muted">{change.from === change.to ? "choose a color" : change.to}</span>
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
        <span className="field-label">All colors</span>
        {SHIFTS.map(({ key, label, min, max, step, text }) => (
          <label key={key} className="color-slider">
            <span className="row small">
              <span className="grow">{label}</span>
              <span className="faint">{text(recolor.all[key])}</span>
            </span>
            <input type="range" aria-label={label} min={min} max={max} step={step} value={recolor.all[key]} onChange={(e) => onDraft({ ...draft, recolor: { ...recolor, all: { ...recolor.all, [key]: Number(e.target.value) } } })} />
          </label>
        ))}
      </div>
      {!empty && (
        <Button size="sm" variant="ghost" icon={<RotateCcw size={14} aria-hidden />} onClick={() => onDraft(draftOf(UNCHANGED))}>
          All colors as they were
        </Button>
      )}
      <form
        className="color-save"
        onSubmit={(e) => {
          e.preventDefault();
          onSave({ name, again: made !== null, instead: from !== null && made === null && instead, pictures });
        }}
      >
        <label className="field">
          <span className="field-label">Name</span>
          <input className="input" value={name} maxLength={120} onChange={(e) => setName(e.target.value)} />
        </label>
        {hero && (
          <label className="color-only small">
            <input type="checkbox" checked={pictures} onChange={(e) => setPictures(e.target.checked)} />
            The same colors for the pictures of {hero}: card, portrait and icons
          </label>
        )}
        {hero && pictures && <PaintedCard hero={hero} recolor={recolor} />}
        {from !== null && made === null && (
          <label className="color-only small">
            <input type="checkbox" checked={instead} onChange={(e) => setInstead(e.target.checked)} />
            Use it in place of "{from}"
          </label>
        )}
        <Button type="submit" variant="primary" icon={made ? <Save size={15} aria-hidden /> : <Paintbrush size={15} aria-hidden />} disabled={empty || !name.trim() || saving || (made !== null && !dirty && name.trim() === made && pictures === painted)}>
          {made ? "Save these colors" : "Save as a new skin"}
        </Button>
        {made && (
          <Button size="sm" disabled={empty || !name.trim() || saving || !dirty} onClick={() => onSave({ name: name.trim() === made ? `${made} 2` : name, again: false, instead: false, pictures })}>
            Save as another skin
          </Button>
        )}
        <span className="faint small">
          {empty
            ? "Nothing is changed yet."
            : `${nothing.changes.length > 0 ? `${plural(nothing.changes.length, "color")} changed. ` : ""}The skin it is made from stays as it is.`}
        </span>
      </form>
    </div>
  );
}
