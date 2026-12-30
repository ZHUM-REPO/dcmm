// The published program on a computer that was just switched on, doing nothing: does its window stay well?
import { execFileSync, spawnSync } from "node:child_process";
import { game, pc, sleep, start } from "./driver.mjs";
process.env.DCMM_OFFLINE = "1"; process.env.CANCEL_DIALOGS = "1";
const look = (id) => { const r = spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "look.ps1", "-Id", String(id)], { encoding: "utf8" }); return (r.stdout + r.stderr).trim().replace(/\s+/g, " ").slice(0, 700); };
const t0 = Date.now(); const at = () => `${((Date.now() - t0) / 1000).toFixed(0)}`.padStart(4);
const dir = pc("I", { gamePath: game("Idle") }); const app = await start(dir); app.page.on("crash", () => console.log(at(), "THE PAGE CRASHED"));
let before = "", lines = 0, still = 0;
while (Date.now() - t0 < 9 * 60_000) {
  const now = look(app.child.pid), plain = now.slice(9); if (plain !== before) { console.log(at(), now); before = plain; }
  const answer = await Promise.race([app.page.evaluate("document.visibilityState + ' ' + (document.hasFocus() ? 'focus' : 'no focus')").catch((e) => `ERROR ${String(e).slice(0, 120)}`), sleep(4000).then(() => "NO ANSWER in 4 s")]);
  if (/ERROR|NO ANSWER/.test(answer)) console.log(at(), "the page:", answer);
  const n = app.log().split("\n").length; still = n === lines ? still + 1 : 0; if (still === 3) console.log(at(), "the log stands still at", n, "lines:", app.log().trim().split("\n").at(-1).slice(0, 160)); lines = n;
  if (app.child.exitCode !== null) { console.log(at(), "it has ended with", app.child.exitCode); break; }
  await sleep(7000);
}
console.log(at(), "closing:", await app.stop(), app.ended); process.exit(0);
