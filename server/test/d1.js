// A stand-in for Cloudflare's database, made of the SQLite that comes with
// Node: as much of its interface as the server uses.

import { DatabaseSync } from "node:sqlite";

export function d1() {
  const db = new DatabaseSync(":memory:");
  const statement = (sql, values = []) => ({
    bind: (...more) => statement(sql, more),
    all: async () => ({ results: db.prepare(sql).all(...values) }),
    first: async () => db.prepare(sql).get(...values) ?? null,
    run: async () => ({ meta: { changes: Number(db.prepare(sql).run(...values).changes) } }),
  });
  return {
    prepare: (sql) => statement(sql),
    // All or nothing, as there.
    batch: async (all) => {
      db.exec("BEGIN");
      try {
        const done = [];
        for (const one of all) done.push(await one.run());
        db.exec("COMMIT");
        return done;
      } catch (error) {
        db.exec("ROLLBACK");
        throw error;
      }
    },
  };
}
