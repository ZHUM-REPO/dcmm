// DCMM's core is ended at random moments while it works, on a real Windows. ../win/killer.exe does it (scratch/killer).
import { spawnSync } from "node:child_process"; import { existsSync, readFileSync, rmSync } from "node:fs"; import { resolve } from "node:path";
let seed = Number(process.argv[2] ?? 1); const minutes = Number(process.argv[3] ?? 12), end = Date.now() + minutes * 60_000; process.env.KILLER_FAR = "C:\\killer-far"; let wrong = 0, rounds = 0; const during = {};
while (Date.now() < end) {
  const base = resolve("k", "run"), log = resolve("k", "run.log"); rmSync(log, { force: true });
  const r = spawnSync(resolve("../win/killer.exe"), ["judge", base, "120", String(seed)], { encoding: "utf8", env: { ...process.env, ...(seed % 2 ? { NOMOVE: "1" } : {}) }, timeout: 900_000, maxBuffer: 1 << 28 }); const out = `${r.stdout ?? ""}${r.stderr ?? ""}`;
  if (/nothing lost/.test(out)) { rounds += 120; for (const [, k, n] of (out.match(/Ended during: (\{.*\})/)?.[1] ?? "").matchAll(/"([\w-]+)": (\d+)/g)) during[k] = (during[k] ?? 0) + Number(n); const refused = out.split("refused: ")[1]?.trim(); if (refused !== "{}") console.log(`seed ${seed}: refused ${refused?.slice(0, 900)}`); }
  else { wrong++; console.log(`== seed ${seed} (${r.status} ${r.error ?? ""})`); console.log(out.split("\n").filter((l) => !/^ {4}ok/.test(l)).map((l) => l.slice(0, 600)).slice(-34).join("\n")); if (existsSync(log)) console.log(readFileSync(log, "utf8").trim().split("\n").slice(-22).map((l) => "  | " + l.slice(0, 260)).join("\n")); if (wrong > 3) break; }
  seed++;
}
console.log(`${rounds} endings without a loss, ${wrong} run(s) with something wrong; ended during ${JSON.stringify(during)}`); process.exit(0);
