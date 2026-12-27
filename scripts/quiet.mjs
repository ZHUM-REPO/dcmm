// Looks for places where an error would pass without anybody hearing of it:
// no line in the log, and no word on why that is right. Part of `npm run lint`.
//
// Such a place either says something (logger, log::, an error handed on) or has
// a comment that says why nothing has to be said:
//
//     let _ = window.set_focus(); // quiet: it is a kindness, nothing depends on it
//
// It reads the text, not the types, so it knows only the usual ways.

import { readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const files = (dir, kind) =>
  readdirSync(join(root, dir), { recursive: true, withFileTypes: true })
    .filter((f) => f.isFile() && kind.test(f.name))
    .map((f) => join(f.parentPath, f.name));

const found = [];
let looked = 0;
/** What explains a silence: on the line itself, or right above it. */
const explained = (lines, at) => /\/\/ quiet: \S/.test(lines[at]) || /^\s*\/\/ quiet: \S/.test(lines[at - 1] ?? "") || /^\s*\/\/ quiet: \S/.test(lines[at + 1] ?? "");
const tell = (file, at, line, why) => found.push(`${relative(root, file)}:${at + 1}: ${why}\n    ${line.trim().slice(0, 150)}`);

// ---- Rust: files, folders and results nobody looks at ----
const TOLD = /\?|\.ctx\(|map_err|inspect_err|log::|Err\([a-z]\w*\)|\|e\|/;
const DROPPED = /\.ok\(\)|\.unwrap_or|\.is_ok|\.is_err\(\)|\.map_or|let Ok\(|\.into_iter\(\)\.flatten\(\)/;
const READS = /\b(fs::(read|read_to_string|write|rename|copy|remove_file|remove_dir_all|create_dir_all|set_permissions)|File::(open|create)|read_json|read_json_strict|write_json|atomic_write)(::<[^>]*>)?\(/;
for (const file of [...files("crates/dcmm-core/src", /\.rs$/), ...files("src-tauri/src", /\.rs$/)]) {
  if (/(^|[\\/])(\w+_)?tests\.rs$|testutil\.rs$/.test(file)) continue;
  const lines = readFileSync(file, "utf8").split("\n");
  // The tests stand at the end of a file.
  const tests = lines.findIndex((l, i) => /^\s*#\[cfg\(test\)\]/.test(l) && /^\s*(pub(\(crate\))? )?mod \w+ \{/.test(lines[i + 1] ?? ""));
  const end = tests < 0 ? lines.length : tests;
  looked += end;
  for (let i = 0; i < end; i++) {
    const line = lines[i];
    if (/^\s*\/\//.test(line)) continue;
    if (/\blet _ = /.test(line) && !explained(lines, i)) tell(file, i, line, "a result is thrown away");
    const listing = /\bfs::read_dir\(/.test(line);
    if (!listing && !READS.test(line)) continue;
    // The whole statement, up to its end or the block it opens.
    let statement = line;
    for (let j = i; j < end - 1 && j < i + 14 && !/;\s*(\/\/.*)?$|\{\s*$|,\s*$/.test(lines[j]); j++) statement += ` ${lines[j + 1].trim()}`;
    // The first arm of a match: what happens to an error stands below.
    if (/\bmatch\b.*\{\s*$/.test(statement)) continue;
    if (TOLD.test(statement) || explained(lines, i)) continue;
    if (listing && !/util\.rs$/.test(file)) tell(file, i, line, "a folder that cannot be read looks empty (util::entries says so in the log)");
    else if (DROPPED.test(statement)) tell(file, i, line, "a file that cannot be read or written looks as if it were not there (util::bytes_of, text_of and read_json_or_new say so in the log)");
  }
}

// ---- The window: errors that are caught and forgotten ----
for (const file of files("src", /\.tsx?$/)) {
  // The made-up backend of the browser preview and the checks.
  if (/[\\/]mock\w*\.ts$/.test(file)) continue;
  const lines = readFileSync(file, "utf8").split("\n");
  looked += lines.length;
  for (const [i, line] of lines.entries()) {
    if (!/\bcatch \{|\.catch\(\(\) =>|\.then\(.*, \(\) => /.test(line) || explained(lines, i)) continue;
    // A command that fails has a line of its own (see `logCommands`).
    if (!/\bcatch \{/.test(line) && lines.slice(Math.max(0, i - 3), i + 1).some((l) => /\bapi\s*\.\w+\(|\bapi$/.test(l))) continue;
    const block = lines.slice(i + 1, i + 6).join("\n").split(/^\s*\}/m)[0] ?? "";
    if (/logger\.|toast\(|console\./.test(line + block)) continue;
    tell(file, i, line, "an error is caught and nobody hears of it");
  }
}

if (found.length > 0) {
  console.error(`${found.length} place(s) where an error would pass without a word:\n\n${found.join("\n")}\n\nWrite a line to the log, or say why not with "// quiet: ...".`);
  process.exit(1);
}
console.log(`No error passes without a word (${looked} lines looked through).`);
