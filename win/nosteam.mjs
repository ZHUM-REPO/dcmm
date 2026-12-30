// A PC without Steam, and one where Steam is gone but its links are not: DCMM asks Windows to open something, and Windows
// asks somebody back. Does DCMM go on?
import { pc, game, start, sleep } from "./driver.mjs"; import { spawnSync, execFileSync } from "node:child_process";
process.env.DCMM_OFFLINE = "1"; const say = (...a) => console.log(...a); let wrong = 0;
const g = game("Deadlock"); const reg = (...a) => { try { execFileSync("reg", a, { stdio: "ignore" }); } catch (e) { say("reg", String(e).slice(0, 100)); } };
const ask = (app, cmd, args = {}, most = 4000) => app.page.evaluate(([cmd, args, most]) => new Promise((done) => { const t = performance.now(); const end = (w) => done(`${w} (${Math.round(performance.now() - t)} ms)`); setTimeout(() => end("NO ANSWER"), most); window.__TAURI_INTERNALS__.invoke(cmd, args).then(() => end("ok"), (e) => end(`error ${e.code}: ${e.message}`)); }), [cmd, args, most]);
const windows = () => (spawnSync("powershell", ["-NoProfile", "-Command", "Get-Process | Where-Object { $_.MainWindowTitle } | ForEach-Object { \"$($_.ProcessName): $($_.MainWindowTitle)\" }"], { encoding: "utf8" }).stdout ?? "").split(/\r?\n/).filter((l) => l && !/WindowsTerminal/.test(l)).join(" | ");
const things = [["launch", "launch_game", { modded: true }], ["verify", "steam_verify", {}], ["downloads of Steam", "open_steam_downloads", {}], ["a page", "open_external", { url: "https://gamebanana.com/mods/1" }], ["a folder", "open_folder", { kind: "logs" }], ["gameinfo", "gameinfo_open", {}]];
for (const round of ["without Steam", "with a link to a Steam that is gone"]) {
  say(`===== ${round}`);
  if (round !== "without Steam") { reg("add", "HKCU\\Software\\Classes\\steam", "/ve", "/d", "URL:steam protocol", "/f"); reg("add", "HKCU\\Software\\Classes\\steam", "/v", "URL Protocol", "/d", "", "/f"); reg("add", "HKCU\\Software\\Classes\\steam\\shell\\open\\command", "/ve", "/d", '"C:\\Gone\\steam.exe" -- "%1"', "/f"); }
  let n = 0; for (const [what, cmd, args] of round === "without Steam" ? things : things.slice(0, 3)) {
    const app = await start(pc(`${round.split(" ")[1]}${n++}`, { gamePath: g })); await sleep(2000); say(`== ${what}`);
    const openings = []; for (let i = 0; i < 5; i++) { openings.push(ask(app, cmd, args, 12_000)); await sleep(700); }
    for (const c of [["store_get", { name: "favorites" }], ["app_update_status"], ["follows"], ["get_library"], ["game_status"], ["player_accounts"], ["perf_state"], ["read_log", { lines: 5 }], ["match_data_state"]]) { const a = await ask(app, c[0], c[1] ?? {}); if (!/^ok/.test(a)) { wrong++; say("   WRONG", c[0], a); } }
    for (const o of openings) say("   opened:", (await o).slice(0, 230)); say("   windows:", windows());
    say(app.log().split("\n").filter((l) => /not opened|stood still|not answered|takes steam|waits for the library/.test(l)).map((l) => "   | " + l.slice(12, 220)).join("\n"));
    app.child.kill(); await sleep(1200); spawnSync("taskkill", ["/F", "/IM", "OpenWith.exe"], { stdio: "ignore" }); spawnSync("taskkill", ["/F", "/IM", "notepad.exe"], { stdio: "ignore" }); await sleep(800);
  }
}
say(wrong ? `${wrong} WRONG` : "all fine"); process.exit(0);
