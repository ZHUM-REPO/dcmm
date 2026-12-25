import { useApp } from "../store/app";
import { api } from "./api";
import { useAsync } from "./hooks";

export interface StoredList<T> {
  /** `null` until it was read. */
  list: T[] | null;
  /** Why it could not be read. */
  error: string | null;
  reload: () => void;
  /** Whether it is saved. Before the list was read nothing is. */
  save: (next: T[]) => Promise<boolean>;
}

/**
 * A list of the window's own that is kept on disk. It can be changed only when
 * it was read: a change before that would take the place of all that was there.
 */
export function useStoredList<T>(name: string, parse: (entry: T) => T | null): StoredList<T> {
  const run = useApp((s) => s.run);
  const read = (found: T[] | null) =>
    (Array.isArray(found) ? found : []).flatMap((entry): T[] => {
      const good = entry ? parse(entry) : null;
      return good ? [good] : [];
    });
  const stored = useAsync(() => api.storeGet<T[]>(name).then(read), [name], `the list "${name}"`);
  const save = async (next: T[]) => {
    if (stored.data === null) return false;
    stored.setData(next);
    return (await run(name, () => api.storeSet(name, next))) !== undefined;
  };
  return { list: stored.data, error: stored.error, reload: stored.reload, save };
}
