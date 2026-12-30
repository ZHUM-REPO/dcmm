// The processes of the window are ended from outside, on a real Windows: does DCMM come back?
import { spawnSync } from "node:child_process";
import { readFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { game, pc, sleep, start } from "./driver.mjs";
process.env.DCMM_OFFLINE = "1";
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const ps = (command) => { const r = spawnSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }); return (r.stdout + r.stderr).trim(); };
const parts = () => JSON.parse(ps("@(Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | ForEach-Object { @{ id = $_.ProcessId; what = $(if ($_.CommandLine -match '--type=([a-z-]+)') { $Matches[1] } else { 'browser' }) } }) | ConvertTo-Json -Compress") || "[]");
const all = () => { const p = parts(); return Array.isArray(p) ? p : [p]; };
const kill = (what) => { const p = all().find((x) => x.what === what); if (!p) return `no ${what}`; ps(`Stop-Process -Id ${p.id} -Force`); return `${what} ${p.id}`; };
const dcmm = () => ps("@(Get-Process dcmm -ErrorAction SilentlyContinue | ForEach-Object { $_.Id }) -join ','");
const windows = (id) => { const r = spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "look.ps1", "-Id", String(id)], { encoding: "utf8" }); return (r.stdout + r.stderr).trim().replace(/\s+/g, " ").slice(0, 500); };
const see = async (js) => { for (let i = 0; i < 40; i++) { let browser; try { browser = await chromium.connectOverCDP("http://127.0.0.1:9222", { timeout: 4000 }); const page = browser.contexts()[0].pages().find((p) => /tauri|localhost/.test(p.url())); const v = await Promise.race([page.evaluate(js), sleep(3000).then(() => null)]); if (v) return v; } catch {} finally { try { await browser?.close(); } catch {} } await sleep(500); } return null; };
// The bar comes a moment after the page.
const SAID = "document.querySelector('.game-update-bar')?.textContent ?? null";
const BAR = "document.querySelector('nav') ? (document.querySelector('.game-update-bar')?.textContent ?? 'the page without a bar') : null";
const lines = (dir) => (existsSync(join(dir, "dcmm-data", "logs", "dcmm.log")) ? readFileSync(join(dir, "dcmm-data", "logs", "dcmm.log"), "utf8") : "").split("\n").filter((l) => /page crashed|web view|starts itself|loaded again|not be loaded|PANIC|DCMM is closed|starting on|cannot start/.test(l)).map((l) => l.slice(12, 260));
const dir = pc("C", { gamePath: game("Crash") }); let app = await start(dir); const since = Date.now(), first = dcmm();
console.log("processes:", all().map((p) => p.what).join(" "));
console.log("killed:", kill("renderer")); let bar = await see(SAID); ok("the page is back, and says so", /window crashed/.test(bar ?? ""), bar?.slice(0, 200)); ok("in the same program", dcmm() === first, `${first} ${dcmm()}`);
console.log("killed:", kill("gpu-process")); await sleep(4000); bar = await see(BAR); ok("without the graphics process it goes on", !!bar, bar?.slice(0, 80));
for (let i = 0; i < 3; i++) { console.log("killed:", kill("renderer")); await sleep(3500); }
console.log("after four crashes in a minute:", windows(first)); console.log(lines(dir).map((l) => "  | " + l).join("\n"));
// The whole web view, more than a minute after the start: DCMM starts itself again.
await sleep(Math.max(0, 75_000 - (Date.now() - since)));
console.log("killed:", kill("browser")); await sleep(9000); const second = dcmm(); ok("without its web view DCMM starts itself again", second !== "" && second !== first, `${first} -> ${second}`); bar = await see(SAID); ok("and has its window", /window crashed/.test(bar ?? ""), bar?.slice(0, 200));
console.log(lines(dir).slice(-9).map((l) => "  | " + l).join("\n"));
// Right after the start: it does not go round for ever, but says what is wrong.
console.log("killed:", kill("browser")); await sleep(6000); console.log("right after a start:", windows(dcmm() || 0)); ps("$w = New-Object -ComObject WScript.Shell; [void]$w.AppActivate([int](Get-Process dcmm)[0].Id); Start-Sleep -Milliseconds 400; $w.SendKeys('{ESC}n')"); await sleep(4000); console.log("DCMM after the answer No:", dcmm() || "is closed"); console.log(lines(dir).slice(-4).map((l) => "  | " + l).join("\n"));
// DCMM itself is ended from outside, as in a crash: the next start says so, and a report can be made.
ps("Get-Process dcmm -ErrorAction SilentlyContinue | Stop-Process -Force"); await sleep(1500);
app = await start(dir); await see("document.querySelector('.game-update-bar button') ? 1 : null"); await app.page.locator('.game-update-bar button:has-text("Not now")').first().click().catch(() => {}); await sleep(800); ps(`Stop-Process -Id ${app.child.pid} -Force`); await sleep(1500);
app = await start(dir); const told = app.page.locator('.game-update-bar:has-text("did not close as it should the last time")'); await told.waitFor({ timeout: 15_000 }).then(() => ok("a crash of DCMM itself is told at the next start", true), () => ok("a crash of DCMM itself is told at the next start", false));
await told.locator('button:has-text("Report it")').click().catch(() => {}); await app.page.locator('button:has-text("Only save the file")').click({ timeout: 15_000 }).catch((e) => ok("the window for a report", false, String(e).slice(0, 200))); await sleep(5000);
const saved = ps("Get-ChildItem \"$env:USERPROFILE\\Downloads\" -Filter 'dcmm-report*' | ForEach-Object { $_.FullName }"); ok("the report is saved", /dcmm-report/.test(saved), saved);
if (saved) console.log("     in it:", spawnSync("7z", ["l", "-ba", "-slt", saved.split(/\r?\n/)[0]], { encoding: "utf8" }).stdout.split(/\r?\n/).filter((l) => l.startsWith("Path = ")).map((l) => l.slice(7)).join(", ").slice(0, 400));
console.log("     closing:", await app.stop(), app.ended);
ps("Get-Process dcmm -ErrorAction SilentlyContinue | Stop-Process -Force"); console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
