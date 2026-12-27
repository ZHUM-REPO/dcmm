// A stand-in for what Cloudflare gives the server, made of the SQLite that
// comes with Node: one object with its storage, as much of it as is used.

import { DatabaseSync } from "node:sqlite";
import { Lists } from "../src/lists.js";

export function lists() {
  const db = new DatabaseSync(":memory:");
  const sql = {
    exec: (text, ...values) => {
      const rows = db.prepare(text).all(...values);
      return { toArray: () => rows };
    },
  };
  // All or nothing, as there.
  const transactionSync = (work) => {
    db.exec("BEGIN");
    try {
      const done = work();
      db.exec("COMMIT");
      return done;
    } catch (error) {
      db.exec("ROLLBACK");
      throw error;
    }
  };
  const storage = { sql, transactionSync };
  let object = null;
  return {
    storage,
    /** What stands in the database. */
    all: (text, ...values) => db.prepare(text).all(...values),
    /** As when Cloudflare starts the object again. */
    restart: () => {
      object = null;
    },
    idFromName: (name) => name,
    get: () => {
      object ??= new Lists({ storage });
      return { fetch: (url, init) => object.fetch(new Request(url, init)) };
    },
  };
}
