// Things as some people have them: folders with odd names, write-protected files, no rights in the game folder, no WebView2.
import { spawn, spawnSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, root, sleep, start, vpk } from "./driver.mjs";
process.env.DCMM_OFFLINE = "1";
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const ps = (command) => { const r = spawnSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }); return ((r.stdout ?? "") + (r.stderr ?? "")).trim(); };
const odd = (app) => app.log().split("\n").filter((l) => /\]\[(ERROR|WARN)\]/.test(l) && !/selfupdate|gamebanana|deadlock-api|127\.0\.0\.1:9|could not (be reached|connect)|network/i.test(l)).map((l) => l.slice(12, 330));
const say = (app) => { const l = [...new Set(odd(app))]; console.log(l.length ? l.slice(0, 9).map((x) => "     | " + x).join("\n") : "     nothing odd in the log"); };
const made = (n) => { mkdirSync(join(root, "in"), { recursive: true }); const f = join(root, "in", `Skin ${n}_dir.vpk`); writeFileSync(f, vpk("sounds", `odd${n}`, "vsnd_c", Buffer.alloc(9000 + n, String(n)))); return f; };
const add = (app, n) => app.invoke("add_local_mod", { request: { archive: null, parts: [{ label: `Skin ${n}_dir.vpk`, path: made(n) }], name: `Skin ${n}`, category: null, hero: null, thumbnail: null, description: null, separate: false } });
const vpks = (g) => { const d = join(g, "game/citadel/addons"); return existsSync(d) ? readdirSync(d).filter((f) => f.endsWith(".vpk")).length : 0; };
const err = (r) => (r.error ? `${r.error.code}: ${r.error.message}` : "ok");
const patched = (g) => /citadel\/addons/.test(readFileSync(join(g, "game/citadel/gameinfo.gi"), "utf8"));
const part = async (name, work) => { console.log(`== ${name}`); try { await work(); } catch (e) { bad++; console.log("FAILED", String(e.stack ?? e).slice(0, 500)); } };

await part("a copy in a folder with an odd, long name", async () => {
  const name = "Zoë's Spiele & Mods 100% (日本語) " + "sehr langer Name ".repeat(5).trim(); const g = game(`Deadlock von ${name}`), dir = pc(name, { gamePath: g });
  let app = await start(dir); ok("it starts", true, `${dir.length} characters`); const r = [await add(app, 1), await add(app, 2)]; ok("mods are added", r.every((x) => x.ok), r.map(err).join(" / ")); const on = await app.invoke("set_mods_enabled", { enabled: true }); await sleep(1500); ok("and in the game", !on.error && vpks(g) === 2 && patched(g), `${err(on)} ${vpks(g)}`);
  await app.stop(); app = await start(dir); const lib = (await app.invoke("bootstrap")).ok.library; ok("and there after a new start", lib.mods.length === 2 && lib.deploy.inSync); say(app); await app.stop(); ok("its web data lies beside it", existsSync(join(dir, "dcmm-data", "webview")));
});
await part("write-protected files in the game folder", async () => {
  const g = game("Protected files"), dir = pc("W1", { gamePath: g }); const gi = join(g, "game/citadel/gameinfo.gi"); ps(`attrib +R '${gi}'`); let app = await start(dir); await add(app, 1); await add(app, 2); let r = await app.invoke("set_mods_enabled", { enabled: true }); await sleep(1500);
  ok("a protected gameinfo.gi is changed all the same", !r.error && patched(g), err(r)); ok("and is protected again", (statSync(gi).mode & 0o200) === 0); ps(`Get-ChildItem '${join(g, "game/citadel/addons")}' | ForEach-Object { $_.IsReadOnly = $true }`);
  const lib = (await app.invoke("bootstrap")).ok.library; r = await app.invoke("set_mod_enabled", { id: lib.mods[0].id, enabled: false }); await sleep(1500); ok("a mod with protected files can be switched off", !r.error && vpks(g) === 1, `${err(r)} ${vpks(g)}`); r = await app.invoke("set_mods_enabled", { enabled: false }); await sleep(1500); ok("and all of them", !r.error && !patched(g), `${err(r)} ${vpks(g)} left, patched ${patched(g)}`); say(app); await app.stop();
});
await part("no rights to write in the game folder", async () => {
  const g = game("No rights"), dir = pc("W2", { gamePath: g }); mkdirSync(join(g, "game/citadel/addons"), { recursive: true }); const app = await start(dir); await add(app, 1); const me = ps("whoami"); ps(`icacls '${join(g, "game/citadel")}' /deny '${me}:(OI)(CI)(W,D,DC)'`);
  const r = await app.invoke("set_mods_enabled", { enabled: true }); await sleep(1200); console.log("     the answer:", err(r)); const lib = (await app.invoke("bootstrap")).ok.library; console.log("     in the library:", JSON.stringify({ applyError: lib.applyError, inSync: lib.deploy?.inSync, pending: lib.deploy?.pending })); await app.clickText("nav button", "Mods Library"); await sleep(1500); console.log("     the window:", (await app.exec("return [...document.querySelectorAll('.toast, .notice, [role=alert]')].map((e) => e.innerText.replace(/\\s+/g, ' ')).join(' || ')")).slice(0, 500));
  ps(`icacls '${join(g, "game/citadel")}' /remove:d '${me}'`); const again = await app.invoke("apply_mods", { force: true }).catch(() => null); await sleep(1500); console.log("     with the rights back:", again ? err(again) : "", vpks(g), "file(s), patched", patched(g)); say(app); await app.stop();
});
await part("no rights in DCMM's own data folder", async () => {
  const g = game("Own data"), dir = pc("W3", { gamePath: g }); const app = await start(dir); await add(app, 1); const me = ps("whoami"), data = join(dir, "dcmm-data"); ps(`icacls '${data}' /deny '${me}:(OI)(CI)(W,D,DC)'`); const r = await add(app, 2); console.log("     a new mod:", err(r)); const b = await app.invoke("bootstrap"); ok("what is shown is what is there", b.ok?.library.mods.length === 1, String(b.ok?.library.mods.length)); ps(`icacls '${data}' /remove:d '${me}'`); const r2 = await add(app, 2); ok("with the rights back it works", !r2.error, err(r2)); say(app); await app.stop();
});
await part("a PC without WebView2", async () => {
  const dir = pc("N", { gamePath: game("NoView") }); mkdirSync(join(root, "nothing"), { recursive: true }); ps(`New-Item -Path 'HKLM:\\Software\\Policies\\Microsoft\\Edge\\WebView2\\BrowserExecutableFolder' -Force | Out-Null; New-ItemProperty -Path 'HKLM:\\Software\\Policies\\Microsoft\\Edge\\WebView2\\BrowserExecutableFolder' -Name dcmm.exe -Value '${join(root, "nothing")}' -Force | Out-Null`);
  const child = spawn(join(dir, "dcmm.exe"), [], { cwd: dir, stdio: "ignore" }); await sleep(9000);
  const text = ps(`Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes; $p = Get-Process -Id ${child.pid} -ErrorAction SilentlyContinue; if (-not $p) { 'it has ended' } else { $e = [System.Windows.Automation.AutomationElement]::RootElement.FindAll('Children', (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty, ${child.pid}))); foreach ($w in $e) { \\"[$($w.Current.Name)] \\" + (@($w.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }) -join ' / ') } }`.replaceAll('\\"', '"'));
  ok("it says why it cannot start", /WebView2/.test(text), text.replace(/\s+/g, " ").slice(0, 700)); child.kill(); const log = join(dir, "dcmm-data", "logs", "dcmm.log"); console.log(existsSync(log) ? readFileSync(log, "utf8").split("\n").filter((l) => /ERROR|cannot/.test(l)).slice(-4).map((l) => "     | " + l.slice(12, 300)).join("\n") : "     no log");
});
console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
