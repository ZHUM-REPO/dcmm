// The tables. Every one is made when it is missing, at the first request after
// a deployment, so nobody has to prepare the database.
//
// Nothing in them says who somebody is. `by` is a scrambled number that DCMM
// makes anew for every file and every crosshair: it can only tell that the
// same copy of DCMM voted on the same thing before.

const TABLES = [
  // One vote of a copy of DCMM about one file of a mod.
  `CREATE TABLE IF NOT EXISTS broken (
    file INTEGER NOT NULL, by TEXT NOT NULL, model INTEGER NOT NULL, mod INTEGER NOT NULL,
    kind INTEGER NOT NULL, build INTEGER NOT NULL, day INTEGER NOT NULL,
    PRIMARY KEY (file, by)) WITHOUT ROWID`,
  "CREATE INDEX IF NOT EXISTS broken_by_day ON broken (day)",
  // Which file of a mod on GameBanana holds a VPK with this checksum.
  `CREATE TABLE IF NOT EXISTS files (
    print TEXT NOT NULL, file INTEGER NOT NULL, model INTEGER NOT NULL, mod INTEGER NOT NULL,
    seen INTEGER NOT NULL DEFAULT 1, day INTEGER NOT NULL,
    PRIMARY KEY (print, file)) WITHOUT ROWID`,
  // Crosshairs: their values, and nothing somebody typed.
  `CREATE TABLE IF NOT EXISTS crosshairs (
    id INTEGER PRIMARY KEY, look TEXT NOT NULL UNIQUE, by TEXT NOT NULL,
    likes INTEGER NOT NULL DEFAULT 0, day INTEGER NOT NULL)`,
  "CREATE INDEX IF NOT EXISTS crosshairs_by_likes ON crosshairs (likes DESC, id DESC)",
  `CREATE TABLE IF NOT EXISTS likes (
    crosshair INTEGER NOT NULL, by TEXT NOT NULL,
    PRIMARY KEY (crosshair, by)) WITHOUT ROWID`,
];

/** Databases that have their tables: one entry while this copy of the server runs. */
const made = new WeakMap();

/** The database, with its tables. */
export async function tables(db) {
  if (!made.has(db)) {
    const making = db.batch(TABLES.map((sql) => db.prepare(sql)));
    made.set(db, making);
    // Did not work: the next request tries again.
    making.catch(() => made.delete(db));
  }
  await made.get(db);
  return db;
}

/** Days since 1970: exact enough, and says less than a time. */
export const today = (now = Date.now()) => Math.floor(now / 86_400_000);
