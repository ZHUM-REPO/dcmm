// Saves what was changed on a skin in the 3D preview (its colors, its parts)
// as a skin of its own, or in the one that was made this way before.

import { Paintbrush, Save } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import { isUnchanged, paintColor, type Recolor } from "../lib/recolor";
import type { HeroPicture } from "../lib/types";
import { cleaned } from "./ColorPanel";
import { Button } from "./ui";

export interface SaveHow {
  name: string;
  /** Changes the skin made earlier, instead of making one more. */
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

interface Props {
  recolor: Recolor;
  /** How many parts of the model are hidden. */
  hidden: number;
  /** Nothing of the model would be left. */
  bare: boolean;
  /** Differs from what is saved. */
  dirty: boolean;
  /** The skin it is made from; `null`: the game's own look. */
  from: string | null;
  /** The name of the skin made earlier that is changed again. */
  made: string | null;
  suggested: string;
  /** The hero whose pictures can get the same colors; `null`: it is not known. */
  hero: string | null;
  /** They have them already (a skin made earlier). */
  painted: boolean;
  saving: boolean;
  /** What was typed is kept while the other tab is looked at. */
  away: boolean;
  onSave: (how: SaveHow) => void;
}

export function SaveSkin({ recolor, hidden, bare, dirty, from, made, suggested, hero, painted, saving, away, onSave }: Props) {
  const [name, setName] = useState(made ?? suggested);
  const [instead, setInstead] = useState(true);
  const [pictures, setPictures] = useState(painted);
  const colors = !isUnchanged(recolor);
  const empty = (!colors && hidden === 0) || bare;
  const changes = cleaned(recolor).changes.length;
  const what = [changes > 0 && `${plural(changes, "color")} changed`, hidden > 0 && `${plural(hidden, "part")} hidden`].filter(Boolean).join(", ");
  if (away) return null;

  return (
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
      {hero && colors && (
        <label className="color-only small">
          <input type="checkbox" checked={pictures} onChange={(e) => setPictures(e.target.checked)} />
          The same colors for the pictures of {hero}: card, portrait and icons
        </label>
      )}
      {hero && colors && pictures && <PaintedCard hero={hero} recolor={recolor} />}
      {from !== null && made === null && (
        <label className="color-only small">
          <input type="checkbox" checked={instead} onChange={(e) => setInstead(e.target.checked)} />
          Use it in place of "{from}"
        </label>
      )}
      <Button type="submit" variant="primary" icon={made ? <Save size={15} aria-hidden /> : <Paintbrush size={15} aria-hidden />} disabled={empty || !name.trim() || saving || (made !== null && !dirty && name.trim() === made && pictures === painted)}>
        {made ? "Save the changes" : "Save as a new skin"}
      </Button>
      {made && (
        <Button size="sm" disabled={empty || !name.trim() || saving || !dirty} onClick={() => onSave({ name: name.trim() === made ? `${made} 2` : name, again: false, instead: false, pictures })}>
          Save as another skin
        </Button>
      )}
      <span className="faint small">
        {bare ? "Every part is hidden: something has to stay." : empty ? "Nothing is changed yet." : `${what ? `${what}. ` : ""}The skin it is made from stays as it is.`}
      </span>
    </form>
  );
}
