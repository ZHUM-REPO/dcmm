// Installed, used, taken off and installed again: is everything there again? And with Yes to "delete my data": is all of it gone, and the game as it was?
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "playwright-core";
import { game, root, sleep, vpk } from "./driver.mjs";
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const ps = (command) => { const r = spawnSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }); return ((r.stdout ?? "") + (r.stderr ?? "")).trim(); };
const local = process.env.LOCALAPPDATA, home = join(local, "Programs", "DCMM"), data = join(process.env.APPDATA, "com.dcmm.modmanager"), logs = join(local, "com.dcmm.modmanager");
const attach = async () => { for (let i = 0; i < 80; i++) { try { const b = await chromium.connectOverCDP("http://127.0.0.1:9222", { timeout: 4000 }); const p = b.contexts()[0].pages().find((x) => /tauri|localhost/.test(x.url())); if (p && (await p.evaluate("!!document.querySelector('nav, .modal')"))) return { page: p, close: () => b.close().catch(() => {}) }; await b.close(); } catch {} await sleep(500); } throw new Error("the window does not answer"); };
const invoke = async (page, cmd, args = {}) => { const r = await page.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)}).then((ok) => ({ ok }), (error) => ({ error }))`); if (r.error) throw new Error(`${cmd}: ${JSON.stringify(r.error).slice(0, 200)}`); return r.ok; };
const open = () => { spawn(join(home, "dcmm.exe"), [], { cwd: home, stdio: "ignore", detached: true, env: { ...process.env, HTTPS_PROXY: "http://127.0.0.1:9", HTTP_PROXY: "http://127.0.0.1:9" } }).unref(); return attach(); };
const close = async () => { ps("(Get-Process dcmm -ErrorAction SilentlyContinue).CloseMainWindow()"); for (let i = 0; i < 260; i++) { if (!ps("(Get-Process dcmm -ErrorAction SilentlyContinue).Id")) return i / 4; await sleep(500); } ps("Stop-Process -Name dcmm -Force"); return "had to be ended"; };
// `keys`: what is pressed on the window that asks about the data.
const remove = (keys) => { writeFileSync("enter.ps1", `$w = New-Object -ComObject WScript.Shell
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$before = @(Get-Process | ForEach-Object { $_.Id }); Start-Process '${join(home, "dcmm-uninstall.exe")}'; $none = 0
for ($i = 0; $i -lt 60 -and $none -lt 10; $i++) { Start-Sleep -Milliseconds 700
  $p = @(Get-Process | Where-Object { $before -notcontains $_.Id -and $_.Name -match '^(Un|Au_|dcmm-uninstall)' -and $_.MainWindowHandle -ne 0 }); if (-not $p.Count) { $none++; continue }; $none = 0; $q = $p[0]
  $t = @([System.Windows.Automation.AutomationElement]::FromHandle($q.MainWindowHandle).FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }) -join ' / '
  [void]$w.AppActivate($q.Id); Start-Sleep -Milliseconds 300; if ($t -match 'Also delete your DCMM data') { $w.SendKeys('${keys}') } else { $w.SendKeys('{ENTER}') } }`); const r = spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "enter.ps1"], { encoding: "utf8" }); return ((r.stdout ?? "") + (r.stderr ?? "")).trim().slice(0, 200); };
const setup = async () => { const r = spawnSync("setup.exe", ["/S"]); await sleep(3000); return r.status; };
const g = game("Reinstalled"); const before = readFileSync(join(g, "game/citadel/gameinfo.gi"), "utf8"); mkdirSync(join(root, "in"), { recursive: true });
try {
  ok("installed", (await setup()) === 0 && existsSync(join(home, "dcmm.exe"))); mkdirSync(data, { recursive: true }); writeFileSync(join(data, "settings.json"), JSON.stringify({ onboarded: true, gamePath: g, checkUpdatesOnStart: false, enableNewMods: true }));
  let { page, close: off } = await open(); await sleep(2000);
  for (let i = 0; i < 3; i++) { const f = join(root, "in", `Kept ${i}_dir.vpk`); writeFileSync(f, vpk("sounds", `kept${i}`, "vsnd_c", Buffer.alloc(9000 + i, String(i)))); await invoke(page, "add_local_mod", { request: { archive: null, parts: [{ label: `Kept ${i}_dir.vpk`, path: f }], name: `Kept ${i}`, category: null, hero: null, thumbnail: null, description: null, separate: false } }); }
  await invoke(page, "set_mods_enabled", { enabled: true }); const s = (await invoke(page, "bootstrap")).settings; await invoke(page, "save_settings", { settings: { ...s, zoom: 110 } }); await sleep(1500);
  const one = (await invoke(page, "bootstrap")).library; await off(); console.log("     closed after", await close(), "s; its folders:", readdirSync(data).join(", ").slice(0, 200));
  console.log("     taken off, data kept:", await remove("n") || "done"); await sleep(1500); ok("the program is gone, the data is not", !existsSync(join(home, "dcmm.exe")) && existsSync(join(data, "library.json")), readdirSync(data).length + " things in the data folder");
  ok("installed again", (await setup()) === 0 && existsSync(join(home, "dcmm.exe"))); ({ page, close: off } = await open()); await sleep(2000); const two = await invoke(page, "bootstrap");
  ok("the same mods, in the same order, on", JSON.stringify(two.library.mods.map((m) => m.id)) === JSON.stringify(one.mods.map((m) => m.id)) && two.library.deploy.inSync, two.library.mods.map((m) => m.name).join(", ")); ok("and the settings", two.settings.zoom === 110 && two.settings.gamePath === g, `${two.settings.zoom} ${two.settings.gamePath}`);
  console.log("     its shortcuts:", ps("@(Get-ChildItem \"$env:APPDATA\\Microsoft\\Windows\\Start Menu\\Programs\",\"$env:USERPROFILE\\Desktop\" -Filter 'DCMM*' -Recurse -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName }) -join ', '"));
  // As the uninstaller advises: the game is put back first.
  await invoke(page, "set_mods_enabled", { enabled: false }); await sleep(1500); await off(); await close(); console.log("     taken off with its data:", await remove("y") || "done"); await sleep(2500);
  ok("everything of DCMM's is gone", !existsSync(join(home, "dcmm.exe")) && !existsSync(data) && !existsSync(logs), [home, data, logs].filter((f) => existsSync(f)).map((f) => `${f}: ${readdirSync(f).slice(0, 6).join(", ")}`).join("; "));
  ok("the game's file is as it was", readFileSync(join(g, "game/citadel/gameinfo.gi"), "utf8") === before); console.log("     left in addons:", existsSync(join(g, "game/citadel/addons")) ? readdirSync(join(g, "game/citadel/addons")).join(", ") || "nothing" : "no such folder");
  console.log("     registry:", ps("@('HKCU:\\Software\\Classes\\dcmm','HKCU:\\Software\\DCMM','HKCU:\\Software\\DCMM session','HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\DCMM' | Where-Object { Test-Path $_ }) -join ', '") || "nothing left");
} catch (e) { bad++; console.log("FAILED", String(e.stack ?? e).slice(0, 600)); }
console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
