import { type Dispatch, type SetStateAction, useCallback, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import { logger } from "./log";

interface AsyncState<T> {
  data: T | null;
  error: string | null;
  loading: boolean;
  reload: () => void;
  setData: (data: T | null) => void;
}

/** Loads data when `deps` change; ignores answers that arrive out of order. */
export function useAsync<T>(loader: () => Promise<T>, deps: unknown[], label = "load"): AsyncState<T> {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [tick, setTick] = useState(0);
  const request = useRef(0);

  useEffect(() => {
    const current = ++request.current;
    setLoading(true);
    setError(null);
    loader()
      .then((result) => {
        if (current === request.current) setData(result);
      })
      .catch((e: unknown) => {
        if (current !== request.current) return;
        const message = e instanceof Error ? e.message : String(e);
        logger.warn(`${label} failed`, e);
        setError(message);
      })
      .finally(() => {
        if (current === request.current) setLoading(false);
      });
    // The loader closes over `deps`; listing it would reload on every render.
  }, [...deps, tick]);

  const reload = useCallback(() => setTick((t) => t + 1), []);
  return { data, error, loading, reload, setData };
}

/** Whether a media query holds, and again whenever that changes. */
export function useMedia(query: string): boolean {
  return useSyncExternalStore(
    (changed) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", changed);
      return () => media.removeEventListener("change", changed);
    },
    () => window.matchMedia(query).matches,
  );
}

/** Returns `value` after it has stopped changing for `delay` ms. */
export function useDebounced<T>(value: T, delay: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delay);
    return () => window.clearTimeout(timer);
  }, [value, delay]);
  return debounced;
}

/** Drafts of pages that were left before they were saved, by name. */
const left = new Map<string, unknown>();

/**
 * What is being changed in a form, next to what is saved. A new saved value
 * takes the place of the draft while nothing was changed since it was sent;
 * what somebody types while an earlier change is still being saved stays.
 *
 * `send` saves `to`: the form shows it right away and goes on from there. If
 * it could not be saved it counts as changed, until somebody decides.
 *
 * With a `name` the draft is still there when somebody comes back to the page.
 */
export function useDraft<T>(saved: T, name?: string): [T, Dispatch<SetStateAction<T>>, (to: T, save: () => Promise<boolean>) => Promise<boolean>] {
  const key = JSON.stringify(saved);
  const [draft, setDraft] = useState(() => (name && left.has(name) ? (left.get(name) as T) : saved));
  const [sent, setSent] = useState(0);
  /** What the draft started from. */
  const from = useRef(key);
  const latest = useRef(key);
  // Before the page is painted: a form must not show an empty draft next to
  // what was just read, with a Save button that would write it.
  useLayoutEffect(() => {
    const before = from.current;
    from.current = latest.current = key;
    setDraft((now) => (JSON.stringify(now) === before ? (JSON.parse(key) as T) : now));
  }, [key, sent]);
  useEffect(() => {
    if (!name) return;
    if (JSON.stringify(draft) === key) left.delete(name);
    else left.set(name, draft);
  }, [draft, key, name]);
  const send = async (to: T, save: () => Promise<boolean>) => {
    from.current = JSON.stringify(to);
    setDraft(to);
    const done = await save();
    if (done) setSent((n) => n + 1);
    else from.current = latest.current;
    return done;
  };
  return [draft, setDraft, send];
}
