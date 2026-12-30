// A PC whose date is wrong: every certificate is refused. What DCMM says in the store, in Settings > Network and for its own update.
import { spawnSync } from "node:child_process"; import { game, pc, sleep, start } from "./driver.mjs";
const ps = (command) => { const r = spawnSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }); return ((r.stdout ?? "") + (r.stderr ?? "")).trim(); };
const real = Date.now(), began = process.hrtime.bigint(); const back = () => { const now = new Date(real + Number((process.hrtime.bigint() - began) / 1_000_000n)); return ps(`Set-Date -Date ([DateTime]::Parse('${now.toISOString()}')) | Out-Null; Get-Date -Format s`); };
ps("Stop-Service w32time -ErrorAction SilentlyContinue; Stop-Service vmictimesync -ErrorAction SilentlyContinue");
for (const year of [2009, 2041]) {
  console.log(`---- ${year}:`, ps(`Set-Date -Date '${year}-01-03 10:00:00' | Out-Null; Get-Date -Format s`));
  try {
    const app = await start(pc(`Y${year}`, { gamePath: game(`G${year}`) })); await sleep(2500); const said = (r) => (r.error ? `${r.error.code}: ${r.error.message}` : JSON.stringify(r.ok)).slice(0, 420);
    console.log("the store:", said(await app.invoke("gb_top"))); console.log("the check:", said(await app.invoke("network_check")));
    console.log("its update:", said(await app.invoke("app_update_check"))); for (const l of [...new Set(app.log().split("\n").filter((l) => /\]\[(ERROR|WARN)\]/.test(l)).map((l) => l.slice(22, 330)))].slice(0, 8)) console.log("  |", l); await app.stop();
  } catch (e) { console.log("ERROR", e.message.slice(0, 300)); }
}
console.log("the date again:", back()); process.exit(0);
