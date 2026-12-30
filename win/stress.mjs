// Twice in about 150 pages of random clicks the page crashed just when the trial asked for the whole state. Is it that question, or DCMM?
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { game, pc, root, sleep, start, vpk } from "./driver.mjs";
process.env.DCMM_OFFLINE = "1"; const part = Number(process.argv[2] ?? 1) % 3;
mkdirSync(join(root, "in"), { recursive: true });
const dir = pc("S", { gamePath: game("Stress"), logLevel: "info" }); const app = await start(dir);
for (let i = 0; i < 40; i++) { const file = join(root, "in", `Skin ${i}_dir.vpk`); writeFileSync(file, vpk(i % 2 ? "models/heroes_staging/haze" : "sounds", `x${i % 5}`, i % 2 ? "vmdl_c" : "vsnd_c", Buffer.alloc(20000 + i, String(i)))); await app.invoke("add_local_mod", { request: { archive: null, parts: [{ label: `Skin ${i}_dir.vpk`, path: file }], name: `Skin ${i}`, category: null, hero: null, thumbnail: null, description: null, separate: false } }); }
const attach = async () => { for (let i = 0; i < 60; i++) { try { const b = await chromium.connectOverCDP("http://127.0.0.1:9222", { timeout: 4000 }); const p = b.contexts()[0].pages().find((x) => /tauri|localhost/.test(x.url())); if (p && (await Promise.race([p.evaluate("!!document.querySelector('nav')"), sleep(3000).then(() => false)]))) return p; await b.close(); } catch {} await sleep(500); } throw new Error("the window does not answer any more"); };
const ways = {
  1: ["the whole state, handed to the trial", (p) => p.evaluate("window.__TAURI_INTERNALS__.invoke('bootstrap').then((ok) => ({ ok }))")],
  2: ["the whole state, only looked at in the page", (p) => p.evaluate("window.__TAURI_INTERNALS__.invoke('bootstrap').then((ok) => JSON.stringify(ok).length)")],
  0: ["the page loaded anew, nothing asked by the trial", async (p) => { await p.reload({ waitUntil: "commit" }); await sleep(700); }],
};
const [what, way] = ways[part]; let page = app.page, crashes = 0, n = 0; const until = Date.now() + 22 * 60_000; await page.reload(); await sleep(2500);
while (Date.now() < until && crashes < 6 && n < 40_000) { try { await way(page); n++; } catch (e) { crashes++; console.log(`after ${n} times: ${String(e).split("\n")[0].slice(0, 160)}`); try { page = await attach(); } catch (e2) { console.log(String(e2).slice(0, 200)); break; } } }
console.log(`${what}: ${n} times, ${crashes} crash(es)`);
for (const l of app.log().split("\n").filter((l) => /page crashed|web view|loaded again|PANIC/.test(l)).slice(0, 14)) console.log("  |", l.slice(12, 260));
const dumps = existsSync(join(dir, "dcmm-data", "webview")) ? readdirSync(join(dir, "dcmm-data", "webview"), { recursive: true }).map(String).filter((f) => f.endsWith(".dmp")) : []; console.log("crash files:", dumps.length, dumps.slice(0, 3).join(", "));
if (dumps.length) { // What does Windows' own debugger say about the first one?
  const cdb = "C:\\Program Files (x86)\\Windows Kits\\10\\Debuggers\\x64\\cdb.exe"; if (existsSync(cdb)) { const r = spawnSync(cdb, ["-z", join(dir, "dcmm-data", "webview", dumps[0]), "-c", ".ecxr; k 14; .exr -1; q"], { encoding: "utf8", timeout: 120_000 }); console.log(r.stdout.split(/\r?\n/).filter((l) => /Exception|Child-SP|msedge|ntdll|KERNEL|Parameter|^ ?[0-9a-f]{2} /i.test(l)).slice(0, 26).join("\n").slice(0, 2600)); } else console.log("no debugger here"); }
await app.stop(); process.exit(0);
