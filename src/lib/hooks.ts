import { useCallback, useEffect, useRef, useState } from "react";
import { logger } from "./log";

export interface AsyncState<T> {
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
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, tick]);

  const reload = useCallback(() => setTick((t) => t + 1), []);
  return { data, error, loading, reload, setData };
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
