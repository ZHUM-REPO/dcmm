// Where a long list was scrolled to. A page is one scroll area for whatever it
// shows, so without this the store's next page would open at the end of the
// list, where the button for it is.
import { useEffect, useLayoutEffect, useRef } from "react";

/** Where lists were left, by their key; the one left last is at the end. */
const places = new Map<string, number>();
const KEPT = 30;

const pageElement = () => document.querySelector<HTMLElement>("main.page");

function leave(key: string, top: number) {
  places.delete(key);
  places.set(key, top);
  if (places.size > KEPT) places.delete(places.keys().next().value as string);
}

/** Something that is opened inside a page begins at its beginning. */
export function useFromTop(what: unknown) {
  useLayoutEffect(() => {
    const page = pageElement();
    if (page) page.scrollTop = 0;
  }, [what]);
}

/**
 * Keeps the place in a list. `key` says which list it is, `data` is what has
 * arrived for it (null while there is nothing to see; the key itself for a list
 * that does not have to be loaded).
 *
 * A list that is opened again stands where it was left. One that turned into
 * another (its next page, another order, a search) is shown from its beginning
 * as soon as it is there, unless that was a way back: `depth` is higher for a
 * list that was opened out of another one, such as the mods of an author.
 */
export function usePlace(key: string, data: unknown, depth = 0) {
  // The list that is in place now. Only its scrolling counts: a page that is
  // still empty reports 0.
  const shown = useRef<string | null>(null);
  const seen = useRef<unknown>(null);
  const depthBefore = useRef<number | null>(null);
  useFromTop(null);

  useLayoutEffect(() => {
    if (data === null) shown.current = null;
    if (data === null || data === seen.current) {
      seen.current = data;
      return;
    }
    seen.current = data;
    const page = pageElement();
    if (shown.current === key || !page) return;
    shown.current = key;
    const first = depthBefore.current === null;
    const wayBack = first || depth < (depthBefore.current ?? 0);
    depthBefore.current = depth;
    // Whoever has begun to scroll before the list was there is left alone.
    if (first && page.scrollTop !== 0) return;
    page.scrollTop = wayBack ? (places.get(key) ?? 0) : 0;
  }, [key, data, depth]);

  useEffect(() => {
    const page = pageElement();
    if (!page) return;
    const remember = () => {
      if (shown.current === key) leave(key, page.scrollTop);
    };
    page.addEventListener("scroll", remember, { passive: true });
    return () => page.removeEventListener("scroll", remember);
  }, [key]);
}
