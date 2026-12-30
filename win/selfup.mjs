// The published version on a real Windows, installed as people have it: it finds the new one on GitHub, fetches it while
// it is open, and puts it in place at the next start. Nothing here is prepared for it.
// selfup.mjs <channel> <the version it has to become> [its number of the old kind, for copies from before 1.0.0.30]
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { game, root, sleep, vpk } from "./driver.mjs";
const [channel, wanted, called = wanted] = process.argv.slice(2);
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const ps = (command) => { const r = spawnSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }); return ((r.stdout ?? "") + (r.stderr ?? "")).trim(); };
const local = process.env.LOCALAPPDATA, home = join(local, "Programs", "DCMM"), data = join(process.env.APPDATA, "com.dcmm.modmanager"), logs = join(local, "com.dcmm.modmanager", "logs");
const attach = async (tries = 80) => {
  for (let i = 0; i < tries; i++) {
    try {
      const b = await chromium.connectOverCDP("http://127.0.0.1:9222", { timeout: 4000 });
      const page = b.contexts()[0].pages().find((x) => /tauri|localhost/.test(x.url()));
      if (page && (await page.evaluate("!!document.querySelector('nav, .modal')"))) return { page, off: () => b.close().catch(() => {}) };
      await b.close();
    } catch {}
    await sleep(1000);
  }
  throw new Error("the window did not answer");
};
const invoke = async (page, cmd, args = {}) => { const r = await page.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)}).then((ok) => ({ ok }), (error) => ({ error }))`); if (r.error) throw new Error(`${cmd}: ${JSON.stringify(r.error)}`); return r.ok; };
const open = () => { spawn(join(home, "dcmm.exe"), [], { cwd: home, stdio: "ignore", detached: true }).unref(); return attach(); };
const running = () => ps("(Get-Process dcmm -ErrorAction SilentlyContinue).Id");
const close = async () => { ps("(Get-Process dcmm -ErrorAction SilentlyContinue).CloseMainWindow()"); for (let i = 0; i < 260; i++) { if (!running()) return i / 2; await sleep(500); } return "never"; };
const version = () => ps(`(Get-Item '${join(home, "dcmm.exe")}').VersionInfo.ProductVersion`);
const log = () => (existsSync(logs) ? readdirSync(logs).map((f) => readFileSync(join(logs, f), "utf8")).join("") : "");
const g = game("Played"); mkdirSync(join(root, "in"), { recursive: true });
try {
  const r = spawnSync("setup.exe", ["/S"]); await sleep(3000); ok("installed", r.status === 0 && existsSync(join(home, "dcmm.exe")), version());
  mkdirSync(data, { recursive: true }); writeFileSync(join(data, "settings.json"), JSON.stringify({ onboarded: true, gamePath: g, enableNewMods: true, updateChannel: channel }));
  let { page, off } = await open(); const from = (await invoke(page, "app_update_status")).current; console.log("     open:", from);
  for (let i = 0; i < 3; i++) { const f = join(root, "in", `Kept ${i}_dir.vpk`); writeFileSync(f, vpk("sounds", `kept${i}`, "vsnd_c", Buffer.alloc(9000 + i, String(i)))); await invoke(page, "add_local_mod", { request: { archive: null, parts: [{ label: `Kept ${i}`, path: f }], fonts: [], name: `Kept ${i}`, separate: false, link: null } }).catch((e) => console.log("     not added:", String(e).slice(0, 200))); }
  const before = (await invoke(page, "bootstrap")).library.mods.map((m) => m.name);
  let s; for (let i = 0; i < 180; i++) { s = await invoke(page, "app_update_status"); if (s.phase === "ready" || s.error) break; await sleep(1000); }
  ok("it found the new one by itself and fetched it", s.version === called && s.phase === "ready", JSON.stringify({ phase: s.phase, version: s.version, error: s.error, notes: s.notes }));
  await off(); console.log("     closed after", await close(), "s");
  // The next start: the old one starts the installer and ends, and the installer opens the new one.
  const at = Date.now(); spawn(join(home, "dcmm.exe"), [], { cwd: home, stdio: "ignore", detached: true }).unref();
  for (let i = 0; i < 120 && !version().replace("+", ".").startsWith(wanted); i++) await sleep(1000);
  ({ page, off } = await attach(120)); s = await invoke(page, "app_update_status"); ok("the next start opens the new one", s.current === wanted, `${s.current}, after ${((Date.now() - at) / 1000).toFixed(0)} s, from ${s.updatedFrom}; the file says ${version()}`);
  await sleep(2500); console.log("     it shows:", (await page.evaluate("[...document.querySelectorAll('.modal')].map((m) => m.innerText.replace(/\\s+/g, ' ').slice(0, 420)).join(' || ')")) || "no window");
  const after = (await invoke(page, "bootstrap")).library; ok("the mods are there", JSON.stringify(after.mods.map((m) => m.name)) === JSON.stringify(before) && before.length === 3, before.join(", ")); ok("one DCMM is open", running().split(/\s+/).length === 1);
  await off(); console.log("     closed after", await close(), "s"); ({ page, off } = await open()); s = await invoke(page, "app_update_status"); ok("and the start after that opens as usual", s.current === wanted); await off(); await close();
} catch (e) { bad++; console.log("FAILED", String(e.stack ?? e).slice(0, 600)); }
console.log(log().split("\n").filter((x) => /selfupdate|\]\[ERROR\]|DCMM [0-9.]+ starting/.test(x)).map((x) => `  | ${x.slice(12, 260)}`).slice(0, 30).join("\n"));
console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
