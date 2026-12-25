// What the 3D preview loads besides the model: what it can move in, the
// animation it is shown in, and effects.

import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { readEffects, type Effects } from "../lib/effects/player";
import { logger } from "../lib/log";
import { firstMove, type Move, type Moves } from "../lib/moves";
import type { EffectChoices, EffectsOf, PaintFrom, PreviewWith } from "../lib/types";
import { readMotion, type Motion } from "../lib/viewer/scene";

const STILL: Moves = { list: [], lent: false };
/** Animations kept for switching back and forth; most are below a megabyte. */
const KEPT_MOVES = 12;
/** Effects kept the same way; some have pictures of a few megabytes. */
const KEPT_EFFECTS = 4;

/** Puts something last in the row and forgets what has been in it longest. */
function keep<T>(kept: Map<string, T>, key: string, value: T, most: number) {
  kept.delete(key);
  kept.set(key, value);
  while (kept.size > most) kept.delete(kept.keys().next().value as string);
}

export interface Wanted {
  from: PaintFrom;
  path: string;
  shownWith: PreviewWith;
  plain: boolean;
  /** The name of the animation; `null`: the usual one. */
  name: string | null;
}

/** What the model can be shown in, and the animation it is shown in. Without
 *  any the model can be looked at all the same, so problems are only logged. */
export function useMotion({ from, path, shownWith, plain, name }: Wanted) {
  const origin = JSON.stringify([from, path, shownWith, plain]);
  const [found, setFound] = useState<{ origin: string; path: string; moves: Moves }>({ origin: "", path: "", moves: STILL });
  const [shown, setShown] = useState<{ path: string; move: Move; motion: Motion } | null>(null);
  const kept = useRef(new Map<string, Motion>());

  useEffect(() => {
    let current = true;
    api
      .previewMoves(from, path, shownWith, plain)
      .catch((e: Error) => {
        logger.warn(`preview: the animations of ${path} could not be listed`, e);
        return STILL;
      })
      .then((moves) => current && setFound({ origin, path, moves }));
    return () => {
      current = false;
    };
    // `origin` stands for all of them.
  }, [origin]);

  // A comparison with the same model keeps the list until the new one is there.
  const { list: moves, lent } = found.path === path ? found.moves : STILL;
  const chosen = name === "" ? null : (moves.find((m) => m.name === name) ?? firstMove(moves));
  const clip = chosen?.path ?? null;
  useEffect(() => {
    if (!chosen) return setShown(null);
    const key = `${found.origin} ${chosen.path}`;
    const show = (motion: Motion) => {
      keep(kept.current, key, motion, KEPT_MOVES);
      setShown({ path, move: chosen, motion });
    };
    const ready = kept.current.get(key);
    if (ready) return show(ready);
    let current = true;
    api
      .previewMove(from, path, shownWith, plain, chosen.path)
      .then((bytes) => current && show(readMotion(bytes)))
      .catch((e: Error) => {
        logger.warn(`preview: ${chosen.path} could not be shown`, e);
        if (current) setShown(null);
      });
    return () => {
      current = false;
    };
  }, [found, clip]);

  return { moves, lent, chosen, shown: shown?.path === path && chosen ? shown : null };
}

/** Effects of a model: without `of` those it shows by itself; `null`: none.
 *  It can be looked at without them, so problems are only logged. */
export function useEffects({ from, path, shownWith, plain }: Omit<Wanted, "name">, of: EffectsOf | null): Effects | null {
  const origin = JSON.stringify([from, path, shownWith, plain, of]);
  const [found, setFound] = useState<{ origin: string; effects: Effects | null }>({ origin: "", effects: null });
  const kept = useRef(new Map<string, Effects>());
  useEffect(() => {
    if (!of) return;
    const show = (effects: Effects) => {
      keep(kept.current, origin, effects, KEPT_EFFECTS);
      setFound({ origin, effects });
    };
    const ready = kept.current.get(origin);
    if (ready) return show(ready);
    let current = true;
    api
      .previewEffects(from, path, shownWith, plain, of)
      .then((bytes) => current && show(readEffects(bytes)))
      .catch((e: Error) => logger.warn(`preview: the effects of ${of.effect ?? of.clip ?? path} could not be loaded`, e));
    return () => {
      current = false;
    };
    // `origin` stands for all of them.
  }, [origin]);
  return found.origin === origin ? found.effects : null;
}

const NO_CHOICE: EffectChoices[] = [];

/** The effects a hero can be shown with. `null`: they are being looked for. */
export function useChoices({ from, path, shownWith, plain }: Omit<Wanted, "name">, hero: boolean): EffectChoices[] | null {
  const origin = JSON.stringify([from, path, shownWith, plain]);
  const [found, setFound] = useState<{ origin: string; path: string; choices: EffectChoices[] } | null>(null);
  useEffect(() => {
    if (!hero) return;
    let current = true;
    api
      .previewChoices(from, path, shownWith, plain)
      .catch((e: Error) => {
        logger.warn(`preview: the effects ${path} can be shown with were not listed`, e);
        return NO_CHOICE;
      })
      .then((choices) => current && setFound({ origin, path, choices }));
    return () => {
      current = false;
    };
    // `origin` stands for all of them.
  }, [origin, hero]);
  if (!hero) return NO_CHOICE;
  // A comparison with the same model keeps the list until the new one is there.
  return found?.path === path ? found.choices : null;
}
