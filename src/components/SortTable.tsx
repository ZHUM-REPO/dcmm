// A table that is sorted by clicking a column's name.

import { ArrowDown, ArrowUp } from "lucide-react";
import { type ReactNode, useMemo, useState } from "react";

export interface Column<T> {
  id: string;
  label: string;
  /** What the column is sorted by. Rows without a value come last. */
  value: (row: T) => number | string | null;
  show: (row: T) => ReactNode;
  /** An explanation for the pointer. */
  title?: string;
}

interface Props<T> {
  label: string;
  rows: T[];
  columns: Column<T>[];
  /** The column it is sorted by at first, largest on top. */
  first: string;
  rowKey: (row: T) => string | number;
  loading?: boolean;
}

export function SortTable<T>({ label, rows, columns, first, rowKey, loading = false }: Props<T>) {
  const [sort, setSort] = useState({ by: first, ascending: false });
  const words = useMemo(() => new Set(columns.filter((c) => rows.some((r) => typeof c.value(r) === "string")).map((c) => c.id)), [columns, rows]);
  const sorted = useMemo(() => {
    const column = columns.find((c) => c.id === sort.by) ?? columns[0];
    return [...rows].sort((a, b) => {
      const x = column.value(a);
      const y = column.value(b);
      if (x === null || y === null) return x === y ? 0 : x === null ? 1 : -1;
      const order = typeof x === "string" || typeof y === "string" ? String(x).localeCompare(String(y)) : x - y;
      return sort.ascending ? order : -order;
    });
  }, [rows, columns, sort]);

  return (
    <div className={`table-wrap${loading ? " loading" : ""}`}>
      <table className="table" aria-label={label}>
        <thead>
          <tr>
            {columns.map((c) => (
              <th key={c.id} className={words.has(c.id) ? "" : "num"} title={c.title} aria-sort={sort.by !== c.id ? "none" : sort.ascending ? "ascending" : "descending"}>
                <button
                  type="button"
                  className="th-button"
                  // Words start with A, numbers with the largest.
                  onClick={() => setSort({ by: c.id, ascending: sort.by === c.id ? !sort.ascending : words.has(c.id) })}
                >
                  {c.label}
                  {sort.by === c.id && (sort.ascending ? <ArrowUp size={12} aria-hidden /> : <ArrowDown size={12} aria-hidden />)}
                </button>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {sorted.map((row) => (
            <tr key={rowKey(row)}>
              {columns.map((c) => (
                <td key={c.id} className={words.has(c.id) ? "" : "num"}>
                  {c.show(row)}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
