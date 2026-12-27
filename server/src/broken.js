// Reports of broken mods: one vote of a copy of DCMM for one file of a mod. A
// newer file of the mod begins without any, so the author's repair counts.

import { mark, model, numbers, Refusal, whole } from "./checks.js";
import { today } from "./tables.js";

/** What can be said about a file. */
export const KINDS = { crash: 1, looks: 2, sound: 3, nothing: 4, works: 5 };
const names = Object.fromEntries(Object.entries(KINDS).map(([name, number]) => [number, name]));
/** Older votes do not count any more. */
export const KEPT_DAYS = 120;

/** `?files=1,2&build=5`: how many said what. "It works" counts only for the
 *  version of the game somebody has; what is broken mostly stays broken. */
export const count = (db, query) => votes(db, numbers(query.get("files"), 100, "files"), whole(Number(query.get("build")), "the build"));

function votes(db, files, build) {
  const rows = db.all(
    `SELECT file, kind, COUNT(*) AS votes FROM broken
     WHERE file IN (SELECT value FROM json_each(?)) AND day > ? AND (kind <> ? OR build = ?)
     GROUP BY file, kind`,
    JSON.stringify(files),
    today() - KEPT_DAYS,
    KINDS.works,
    build,
  );
  const answer = {};
  for (const { file, kind, votes } of rows) (answer[file] ??= {})[names[kind]] = votes;
  return { files: answer };
}

/** A vote, a changed one, or (`kind` null) one that is taken back. The answer
 *  is how many said what about the file now. */
export function vote(db, sent) {
  const [file, by, build] = [whole(sent.file, "the file"), mark(sent.by), whole(sent.build, "the build")];
  if (sent.kind === null) {
    db.all("DELETE FROM broken WHERE file = ? AND by = ?", file, by);
    return votes(db, [file], build);
  }
  const kind = Object.hasOwn(KINDS, sent.kind) ? KINDS[sent.kind] : 0;
  if (kind === 0) throw new Refusal(400, "there is no such kind of problem");
  db.all(
    `INSERT INTO broken (file, by, model, mod, kind, build, day) VALUES (?, ?, ?, ?, ?, ?, ?)
     ON CONFLICT (file, by) DO UPDATE SET kind = excluded.kind, build = excluded.build, day = excluded.day`,
    ...[file, by, model(sent.model), whole(sent.mod, "the mod"), kind, build, today()],
  );
  return votes(db, [file], build);
}

/** Votes that do not count any more go. How many there were. */
export const tidy = (db) => db.all("DELETE FROM broken WHERE day <= ? RETURNING 1 AS gone", today() - KEPT_DAYS).length;
