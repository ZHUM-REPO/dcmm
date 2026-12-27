// The one place where the lists are: a Durable Object with a SQLite database
// of its own. Cloudflare runs exactly one of it and answers one request after
// the other, so nothing here can get in the way of something else.
//
// Lists of numbers go into a statement as one JSON text: it can hold 100
// values at most.

import * as broken from "./broken.js";
import { Refusal } from "./checks.js";
import * as crosshairs from "./crosshairs.js";
import * as files from "./files.js";
import { json, refused } from "./json.js";
import { TABLES, today } from "./tables.js";

/** More than DCMM ever sends at once. */
export const LONGEST = 16 * 1024;

/** What was sent, if it is a small JSON object. */
function read(text) {
  if (text.length > LONGEST) throw new Refusal(413, "that is too much at once");
  let sent;
  try {
    sent = JSON.parse(text);
  } catch {
    throw new Refusal(400, "that is no JSON"); // quiet: the one who asked hears it
  }
  if (sent === null || typeof sent !== "object" || Array.isArray(sent)) throw new Refusal(400, "that is not what DCMM sends");
  return sent;
}

/** As much of a database as the lists need. */
const database = ({ sql, transactionSync }) => ({
  all: (text, ...values) => sql.exec(text, ...values).toArray(),
  first: (text, ...values) => sql.exec(text, ...values).toArray()[0] ?? null,
  /** All of it, or nothing. */
  together: (work) => transactionSync(work),
});

export class Lists {
  constructor(state) {
    const { storage } = state;
    this.db = database({ sql: storage.sql, transactionSync: (work) => storage.transactionSync(work) });
    this.tidied = 0;
  }

  /** Makes what is missing, and once a day takes away what is too old. The
   *  day is written down: Cloudflare starts this object anew many times a day. */
  prepare() {
    if (this.tidied === today()) return;
    for (const table of TABLES) this.db.all(table);
    if (this.db.first("SELECT day FROM tidied")?.day !== today()) {
      console.log(`tidied: ${broken.tidy(this.db)} old report(s) of broken mods, ${crosshairs.tidy(this.db)} crosshair(s) nobody liked`);
      this.db.all("INSERT INTO tidied (id, day) VALUES (1, ?) ON CONFLICT (id) DO UPDATE SET day = excluded.day", today());
    }
    this.tidied = today();
  }

  async fetch(request) {
    try {
      const { pathname, searchParams } = new URL(request.url);
      const sent = request.method === "POST" ? read(await request.text()) : null;
      this.prepare();
      return this.answer(request.method, pathname, searchParams, sent);
    } catch (error) {
      return refused(request, error);
    }
  }

  answer(method, path, query, sent) {
    const id = Number(path.split("/")[3]);
    const ways = {
      "GET /v1/broken": () => json(broken.count(this.db, query), 200, 300),
      "GET /v1/crosshairs": () => json(crosshairs.page(this.db, query), 200, 60),
      "POST /v1/broken": () => json(broken.vote(this.db, sent)),
      "POST /v1/files/find": () => json(files.find(this.db, sent)),
      "POST /v1/files": () => json(files.note(this.db, sent)),
      "POST /v1/crosshairs": () => json(crosshairs.add(this.db, sent)),
      "POST /v1/crosshairs/:id/like": () => json(crosshairs.like(this.db, id, sent)),
      "POST /v1/crosshairs/:id/remove": () => json(crosshairs.remove(this.db, id, sent)),
    };
    const way = `${method} ${path.replace(/^\/v1\/crosshairs\/\d+\//, "/v1/crosshairs/:id/")}`;
    if (!Object.hasOwn(ways, way)) throw new Refusal(404, "there is nothing here");
    return ways[way]();
  }
}
