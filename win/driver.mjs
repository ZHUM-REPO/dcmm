// Drives the published program on a real Windows, through the debugging port of its window. Same words as the
// trials here use (scratch/e2e/driver.mjs).
import { spawn, execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { chromium } from "playwright-core";
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const root = resolve("run");
/** A PC of its own: a folder with a portable copy. */
export function pc(name, settings = {}) {
  const dir = join(root, name); rmSync(dir, { recursive: true, force: true }); mkdirSync(join(dir, "dcmm-data"), { recursive: true });
  for (const f of ["dcmm.exe", "WebView2Loader.dll"]) cpSync(join("exe", f), join(dir, f));
  writeFileSync(join(dir, "dcmm-data", "settings.json"), JSON.stringify({ onboarded: true, checkUpdatesOnStart: false, logLevel: "debug", enableNewMods: true, ...settings }));
  return dir;
}
export async function start(dir, args = [], running = null) {
  // DCMM_OFFLINE: what it asks the internet for ends at a port where nobody listens.
  const env = process.env.DCMM_OFFLINE ? { ...process.env, HTTPS_PROXY: "http://127.0.0.1:9", HTTP_PROXY: "http://127.0.0.1:9" } : process.env;
  const child = running ?? spawn(join(dir, "dcmm.exe"), args, { cwd: dir, stdio: "ignore", env });
  let browser;
  for (let i = 0; i < 60 && !browser; i++) { await sleep(500); try { browser = await chromium.connectOverCDP("http://127.0.0.1:9222"); } catch {} }
  if (!browser) throw new Error("the window did not answer");
  let page; for (let i = 0; i < 40 && !page; i++) { page = browser.contexts()[0].pages().find((p) => /tauri|localhost/.test(p.url())); if (!page) await sleep(300); }
  if (!page) page = browser.contexts()[0].pages()[0];
  const soon = (asked, ms = 30_000) => Promise.race([asked, new Promise((_, no) => setTimeout(() => no(new Error("no answer from the page")), ms).unref())]);
  const run = (js, args) => `(function(){ ${js} }).apply(null, ${JSON.stringify(args)})`;
  const app = {
    page, child, dir,
    // A page that crashed and was opened again by DCMM never answers what was asked before.
    exec: (js, ...args) => soon(page.evaluate(run(js, args))),
    invoke: (cmd, args = {}) => soon(page.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)}).then((ok) => ({ ok }), (error) => ({ error }))`), 120_000),
    clickText: async (css, text) => { const ok = await page.evaluate(run("const e=[...document.querySelectorAll(arguments[0])].find(x=>x.textContent.includes(arguments[1])&&!x.disabled); if(e) e.click(); return !!e;", [css, text])); if (!ok) throw new Error(`no ${css} "${text}"`); },
    until: async (js, what, ...args) => { for (let i = 0; i < 300; i++) { if (await page.evaluate(run(js, args)).catch(() => false)) return; await sleep(100); } throw new Error(`waited for ${what}`); },
    log: () => { const d = join(dir, "dcmm-data", "logs"); return existsSync(d) ? readdirSync(d).filter((f) => f.endsWith(".log")).map((f) => readFileSync(join(d, f), "utf8")).join("") : ""; },
    /** Closes the window. How long that took is in `ended`; after two minutes and a half it is ended from outside. */
    stop: async () => { const from = Date.now(); let said = ""; try { said = execFileSync("powershell", ["-NoProfile", "-Command", `$p = Get-Process -Id ${child.pid}; "$($p.CloseMainWindow()) [$($p.MainWindowTitle)]"`]).toString().trim(); } catch (e) { said = String(e).slice(0, 80); }
      for (let i = 0; i < 600 && child.exitCode === null; i++) await sleep(250); app.ended = `${((Date.now() - from) / 1000).toFixed(1)} s, asked: ${said}`;
      if (child.exitCode === null) { child.kill(); await sleep(500); } try { await browser.close(); } catch {} await sleep(500); return child.exitCode; },
  };
  // Nobody is there to answer a dialog of Windows: it is as if somebody pressed Cancel.
  if (process.env.NO_DIALOGS) await page.route(/ipc\.localhost\/plugin(%3A|:)dialog/, (route) => { app.dialogs = (app.dialogs ?? 0) + 1; return route.fulfill({ status: 200, headers: { "content-type": "application/json", "tauri-response": "ok", "access-control-allow-origin": "*", "access-control-expose-headers": "Tauri-Response" }, body: "null" }); });
  // Or somebody is there, and always presses Cancel.
  if (process.env.CANCEL_DIALOGS) { const by = spawn("powershell", ["-NoProfile", "-File", "cancel.ps1", String(child.pid)], { stdio: ["ignore", "pipe", "ignore"] }); app.cancelled = ""; by.stdout.on("data", (d) => { app.cancelled += d; }); }
  await app.until("return !!document.querySelector('nav, .modal')", "the window"); await sleep(1200);
  return app;
}
const z = (s) => Buffer.concat([Buffer.from(s), Buffer.from([0])]);
/** A VPK with one file in it. */
export function vpk(folder, name, ending, body) {
  const entry = Buffer.alloc(18); entry.writeUInt16LE(0x7fff, 6); entry.writeUInt32LE(body.length, 12); entry.writeUInt16LE(0xffff, 16);
  const tree = Buffer.concat([z(ending), z(folder), z(name), entry, Buffer.from([0, 0, 0])]); const head = Buffer.alloc(12); head.writeUInt32LE(0x55aa1234, 0); head.writeUInt32LE(1, 4); head.writeUInt32LE(tree.length, 8);
  return Buffer.concat([head, tree, body]);
}
/** A pretend Deadlock. */
export function game(name) {
  const dir = join(root, name); rmSync(dir, { recursive: true, force: true }); mkdirSync(join(dir, "game/citadel/cfg"), { recursive: true });
  writeFileSync(join(dir, "game/citadel/gameinfo.gi"), '"GameInfo"\n{\n\tgame \t\t"citadel"\n\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcore\n\t\t}\n\t}\n}\n');
  return dir;
}
