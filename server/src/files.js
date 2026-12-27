// Which mod a file belongs to. Whoever installs a mod from GameBanana can let
// DCMM note here which file its VPK came from; whoever finds a VPK with a name
// that says nothing can ask.

import { list, model, modelName, print, whole } from "./checks.js";
import { today } from "./tables.js";

export async function find(db, sent) {
  const prints = [...new Set(list(sent.prints, 100, "checksums").map(print))];
  const { results } = await db
    .prepare("SELECT print, file, model, mod, seen FROM files WHERE print IN (SELECT value FROM json_each(?)) ORDER BY seen DESC, file DESC")
    .bind(JSON.stringify(prints))
    .all();
  const found = {};
  for (const row of results) {
    // The same VPK can be in several downloads: the best known come first, three at most.
    const known = (found[row.print] ??= []);
    if (known.length < 3) known.push({ model: modelName(row.model), mod: row.mod, file: row.file, seen: row.seen });
  }
  return { found };
}

export async function note(db, sent) {
  const rows = list(sent.files, 50, "files").map((f) => [print(f.print), whole(f.file, "the file"), model(f.model), whole(f.mod, "the mod")]);
  await db
    .prepare(
      `INSERT INTO files (print, file, model, mod, day)
       SELECT value ->> 0, value ->> 1, value ->> 2, value ->> 3, ?2 FROM json_each(?1) WHERE true
       ON CONFLICT (print, file) DO UPDATE SET seen = seen + 1, day = excluded.day`,
    )
    .bind(JSON.stringify(rows), today())
    .run();
  return { ok: true };
}
