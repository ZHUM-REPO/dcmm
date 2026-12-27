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

async function votes(db, files, build) {
  const { results } = await db
    .prepare(
      `SELECT file, kind, COUNT(*) AS votes FROM broken
       WHERE file IN (SELECT value FROM json_each(?)) AND day > ? AND (kind <> ? OR build = ?)
       GROUP BY file, kind`,
    )
    .bind(JSON.stringify(files), today() - KEPT_DAYS, KINDS.works, build)
    .all();
  const answer = {};
  for (const { file, kind, votes } of results) (answer[file] ??= {})[names[kind]] = votes;
  return { files: answer };
}

/** A vote, a changed one, or (`kind` null) one that is taken back. The answer
 *  is how many said what about the file now. */
export async function vote(db, sent) {
  const [file, by] = [whole(sent.file, "the file"), mark(sent.by)];
  if (sent.kind === null) {
    await db.prepare("DELETE FROM broken WHERE file = ? AND by = ?").bind(file, by).run();
    return votes(db, [file], whole(sent.build, "the build"));
  }
  const kind = Object.hasOwn(KINDS, sent.kind) ? KINDS[sent.kind] : 0;
  if (kind === 0) throw new Refusal(400, "there is no such kind of problem");
  const build = whole(sent.build, "the build");
  await db
    .prepare(
      `INSERT INTO broken (file, by, model, mod, kind, build, day) VALUES (?, ?, ?, ?, ?, ?, ?)
       ON CONFLICT (file, by) DO UPDATE SET kind = excluded.kind, build = excluded.build, day = excluded.day`,
    )
    .bind(file, by, model(sent.model), whole(sent.mod, "the mod"), kind, build, today())
    .run();
  return votes(db, [file], build);
}
