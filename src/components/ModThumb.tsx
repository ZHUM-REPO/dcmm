import { useEffect, useRef, useState } from "react";
import { api, isTauri } from "../lib/api";
import { drawCover, lacksCover, markOf, pictureOf, type Covers } from "../lib/covers";
import { logger } from "../lib/log";
import { readPref, writePref } from "../lib/prefs";
import type { InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { Thumb } from "./ui";

/** The picture of a mod in the library: its own, or the one DCMM made. */
export function ModThumb({ mod, ...rest }: { mod: InstalledMod; alt: string; blur?: boolean; className?: string }) {
  const picture = useApp((s) => pictureOf(mod, s.covers ?? {}));
  return <Thumb {...rest} src={picture} />;
}

/** Time for the window to settle before the first picture, and between two. */
const WAIT = isTauri ? { first: 5000, next: 700, hidden: 15000 } : { first: 60, next: 20, hidden: 200 };
const FAILED = "covers.failed";

/** States of mods no picture could be made of, so that this is not tried at
 *  every start. */
function readFailed(): Record<string, string> {
  try {
    return JSON.parse(readPref(FAILED) ?? "{}") as Record<string, string>;
  } catch {
    // quiet: then the pictures are tried once more.
    return {};
  }
}

/** Draws pictures of skins that have none, one after another, while nothing
 *  else goes on. Shows nothing itself. */
export function CoverMaker() {
  const mods = useApp((s) => s.library.mods);
  const covers = useApp((s) => s.covers);
  const quiet = useApp((s) => s.settings.makeCovers && !s.gameRunning && !s.previewing && !s.picturing && !s.launching?.open && s.game.found);
  const [turn, setTurn] = useState(0);
  const [stopped, setStopped] = useState(false);
  const failed = useRef(readFailed());
  const working = useRef(false);

  useEffect(() => {
    api
      .covers()
      .then((found) => {
        const all: Covers = {};
        for (const c of found) (all[c.modId] ??= {})[c.mark] = c.picture;
        useApp.setState({ covers: all });
      })
      .catch((e: unknown) => logger.warn("covers: the pictures that were made could not be read", e));
  }, []);

  useEffect(() => {
    if (!quiet || !covers || stopped || working.current) return;
    const mod = mods.find((m) => lacksCover(m, covers) && failed.current[m.id] !== markOf(m));
    if (!mod) return;
    const mark = markOf(mod);
    const draw = async () => {
      if (document.hidden) {
        // Nothing is drawn in a window nobody sees.
        window.setTimeout(() => setTurn((t) => t + 1), WAIT.hidden);
        return;
      }
      working.current = true;
      try {
        const picture = await drawCover(mod);
        if (picture) {
          await api.coverSave(mod.id, mark, picture);
          useApp.setState((s) => ({ covers: { ...s.covers, [mod.id]: { ...s.covers?.[mod.id], [mark]: picture } } }));
        } else {
          logger.debug(`covers: "${mod.name}" has no model to make a picture of`);
          failed.current[mod.id] = mark;
        }
      } catch (e) {
        logger.warn(`covers: no picture of "${mod.name}" could be made`, e);
        failed.current[mod.id] = mark;
        // Without a graphics card for it the others fail as well.
        if (e instanceof Error && e.message.startsWith("WebGL")) setStopped(true);
      }
      working.current = false;
      writePref(FAILED, JSON.stringify(failed.current));
      setTurn((t) => t + 1);
    };
    const timer = window.setTimeout(() => void draw(), turn === 0 ? WAIT.first : WAIT.next);
    return () => window.clearTimeout(timer);
  }, [quiet, covers, mods, turn, stopped]);

  return null;
}
