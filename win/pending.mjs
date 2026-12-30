// A PC whose way to the internet swallows everything: connections open and nothing ever comes back. Do the questions of the page that wait
// for the internet keep others from getting through, and does the button of the setup still work?
import { createServer } from "node:net";
import { mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, sleep, start, vpk } from "./driver.mjs";
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
let taken = 0; const hole = createServer((s) => { taken++; s.on("error", () => {}); }); await new Promise((r) => hole.listen(9911, "127.0.0.1", r));
const g = game("Deadlock"), addons = join(g, "game/citadel/addons"); mkdirSync(addons, { recursive: true });
for (let i = 1; i <= 8; i++) writeFileSync(join(addons, `pak0${i}_dir.vpk`), vpk("models/heroes", `file${i}`, "vmdl_c", Buffer.alloc(3e6, String(i))));
const app = await start(pc("Hole", { gamePath: g, onboarded: false, proxy: { mode: "own", kind: "http", host: "127.0.0.1", port: 9911, user: "", bypass: "" } })); const p = app.page, box = p.locator(".modal").first();
const quick = async (what) => { const from = Date.now(); const said = await Promise.race([p.evaluate("window.__TAURI_INTERNALS__.invoke('get_library').then((l) => 'answered: ' + l.mods.length + ' mods', (e) => 'refused ' + JSON.stringify(e))"), sleep(60000).then(() => "no answer in 60 s")]); const ms = Date.now() - from; ok(what, ms < 1500 && said.startsWith("answered"), `${ms} ms, ${said}; ${taken} connections swallowed so far`); };
try {
  await quick("the library answers at the start");
  for (const n of [6, 20, 60]) {
    await p.evaluate(`(() => { window.waiting = (window.waiting ?? 0); for (let i = 0; i < ${n}; i++) { window.waiting++; window.__TAURI_INTERNALS__.invoke('gb_details', { model: 'Mod', id: 700000 + i + ${n} * 100 }).then(() => window.waiting--, () => window.waiting--); } })()`);
    await sleep(1200); await quick(`the library answers while ${await p.evaluate("window.waiting")} questions wait for the internet`);
  }
  for (let i = 0; i < 8 && !(await box.locator('button:has-text("to the library")').count()); i++) { const next = box.locator(".modal-foot button.btn-primary"); console.log("     then:", (await next.innerText()).trim()); await next.click(); await sleep(1200); }
  const from = Date.now(); await box.locator('button:has-text("to the library")').click(); let done = false;
  for (let i = 0; i < 480 && !done; i++) { await sleep(250); done = (await box.locator('button:has-text("to the library")').count()) === 0; }
  ok("the button of the setup works all the same", done && Date.now() - from < 8000, `${((Date.now() - from) / 1000).toFixed(1)} s, still waiting for the internet: ${await p.evaluate("window.waiting")}`);
  const skip = Date.now(); await box.locator('button:has-text("Skip the setup")').click(); let gone = false; for (let i = 0; i < 100 && !gone; i++) { await sleep(100); gone = (await p.locator(".modal").count()) === 0; }
  ok("the setup closes", gone, `${Date.now() - skip} ms`);
} catch (e) { bad++; console.log("FAILED", String(e.stack ?? e).slice(0, 600)); }
console.log("     addons:", readdirSync(addons).join(", ")); console.log(app.log().split("\n").filter((x) => /import_unmanaged|took over|deployed|ERROR|WARN/.test(x)).map((x) => `  | ${x.slice(12, 230)}`).slice(-30).join("\n"));
await Promise.race([app.stop(), sleep(20000)]); console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
