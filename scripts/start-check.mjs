// Starts a finished build once and waits until it is up.
//
// Updates install themselves, so a program that cannot start has to be found
// here and not on somebody's computer. It runs as a portable copy in an empty
// folder: nothing of an installed DCMM is read or changed.
//
//   node scripts/start-check.mjs target/release/dcmm.exe
import { spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";

const WAIT_SECONDS = 120;
/** What the log has to say: the program is up, and so is its interface. */
const SIGNS = [/\[dcmm\] startup complete/, /\[ui\] ready: /];

if (!process.argv[2]) {
  console.error("usage: node scripts/start-check.mjs <program>");
  process.exit(2);
}
const program = resolve(process.argv[2]);
const folder = mkdtempSync(join(tmpdir(), "dcmm-start-"));
mkdirSync(join(folder, "dcmm-data"));
const copy = join(folder, basename(program));
copyFileSync(program, copy);
const logFile = join(folder, "dcmm-data", "logs", "dcmm.log");
const readLog = () => (existsSync(logFile) ? readFileSync(logFile, "utf8") : "");
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

const started = Date.now();
const app = spawn(copy, [], { cwd: folder, stdio: ["ignore", "inherit", "inherit"] });
let ended = null;
app.on("error", (error) => (ended = `it could not be started: ${error.message}`));
app.on("exit", (code, signal) => (ended ??= `it closed by itself (${signal ?? `exit code ${code}`})`));

let problem = `it was not up after ${WAIT_SECONDS} seconds`;
while (Date.now() - started < WAIT_SECONDS * 1000) {
  await sleep(500);
  if (ended) {
    problem = ended;
    break;
  }
  if (SIGNS.every((sign) => sign.test(readLog()))) {
    const seconds = ((Date.now() - started) / 1000).toFixed(1);
    // It has to stay up, too.
    await sleep(3000);
    problem = ended ?? (readLog().includes("PANIC") ? "something in it crashed" : null);
    if (!problem) console.log(`${basename(program)} was up after ${seconds} seconds`);
    break;
  }
}

if (!ended) app.kill();
const log = readLog();
console.log(log ? `--- its log\n${log.trimEnd()}\n---` : "--- it wrote no log");
if (problem) {
  const missing = SIGNS.filter((sign) => !sign.test(log)).map(String);
  console.error(`start check failed: ${problem}${missing.length ? `; not in the log: ${missing.join(", ")}` : ""}`);
}
try {
  rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
} catch {
  // Windows may still hold a file of the web view; the folder is a temporary one.
}
process.exit(problem ? 1 : 0);
