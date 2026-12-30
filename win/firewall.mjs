// The Server Picker with the real firewall of a real Windows: are the rules made, do they block Deadlock (and only it),
// and do they go again? The places are made up; their addresses are public name servers, which answer a question.
import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, root, sleep, start } from "./driver.mjs";
process.env.DCMM_OFFLINE = "1";
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const ps = (command) => { const r = spawnSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }); return (r.stdout + r.stderr).trim(); };
const profiles = () => ps("(Get-NetFirewallProfile | ForEach-Object { \"$($_.Name)=$($_.Enabled)\" }) -join ' '");
const rules = () => ps("Get-NetFirewallRule -DisplayName 'DCMM Server Picker*','Deadlock Server Blocker*' -ErrorAction SilentlyContinue | Sort-Object DisplayName | ForEach-Object { $a = $_ | Get-NetFirewallAddressFilter; $p = $_ | Get-NetFirewallApplicationFilter; \"$($_.DisplayName) | $($_.Enabled) $($_.Direction) $($_.Action) $($_.Profile) | $(@($a.RemoteAddress).Count) address(es) | $($p.Program)\" }");
mkdirSync(root, { recursive: true });
// A folder's name as people have them.
const deadlock = game("Ünï & Co's (x86) Spiele"); const bin = join(deadlock, "game", "bin", "win64"); mkdirSync(bin, { recursive: true });
copyFileSync(process.execPath, join(bin, "deadlock.exe"));
writeFileSync(join(root, "ask.cjs"), `const s = require("dgram").createSocket("udp4"); const q = Buffer.from("123401000001000000000000076578616d706c6503636f6d0000010001", "hex");
s.on("error", (e) => { console.log("refused " + e.code); process.exit(); }); s.on("message", () => { console.log("answer"); process.exit(); });
let n = 0; const again = () => { s.send(q, 53, process.argv[2], (e) => { if (e) { console.log("refused " + e.code); process.exit(); } }); if (++n < 4) setTimeout(again, 700); }; again(); setTimeout(() => { console.log("nothing"); process.exit(); }, 3500);`);
const ask = (program, ip) => execFileSync(program, [join(root, "ask.cjs"), ip], { encoding: "utf8" }).trim();
const reach = () => ({ game: [ask(join(bin, "deadlock.exe"), "1.1.1.1"), ask(join(bin, "deadlock.exe"), "8.8.8.8")].join("/"), others: [ask(process.execPath, "1.1.1.1"), ask(process.execPath, "8.8.8.8")].join("/") });
const many = Array.from({ length: 300 }, (_, i) => `9.9.${10 + (i >> 8)}.${i & 255}`);
const dir = pc("F", { gamePath: deadlock });
mkdirSync(join(dir, "dcmm-data", "cache"), { recursive: true });
writeFileSync(join(dir, "dcmm-data", "cache", "relays.json"), JSON.stringify({ revision: 1, fetched: Math.floor(Date.now() / 1000), locations: [
  { code: "ams", name: "Amsterdam (Netherlands)", region: "europe", relays: ["1.1.1.1", "2606:4700:4700::1111"] },
  { code: "dxb", name: "Dubai (United Arab Emirates)", region: "middleEast", relays: ["8.8.8.8"] },
  { code: "fra", name: "Frankfurt (Germany)", region: "europe", relays: many } ] }));
console.log("the firewall:", profiles(), "| rules there before:", rules() || "none");
console.log("reached before:", JSON.stringify(reach()));
let app = await start(dir);
const standing = (r) => (r.ok ? r.ok.places.map((p) => `${p.code} ${JSON.stringify(p.block)}`).join(", ") : JSON.stringify(r.error));
try {
  let r = await app.invoke("relay_places", { refresh: false });
  ok("the places are listed, all open", r.ok?.places.length === 3 && r.ok.places.every((p) => p.block === "open"), standing(r)); console.log("     firewall off for:", JSON.stringify(r.ok?.firewallOff), "program:", r.ok?.program);
  ps("netsh advfirewall set publicprofile state off"); r = await app.invoke("relay_places", { refresh: false }); ok("a firewall that is off is said", r.ok?.firewallOff.includes("public"), JSON.stringify(r.ok?.firewallOff));
  ps("netsh advfirewall set allprofiles state on"); r = await app.invoke("relay_places", { refresh: false }); ok("and one that is on, too", r.ok?.firewallOff.length === 0, `${JSON.stringify(r.ok?.firewallOff)} ${profiles()}`);
  const before = reach(); ok("with the firewall on everything is reached", before.game === "answer/answer" && before.others === "answer/answer", JSON.stringify(before));

  let t = Date.now(); r = await app.invoke("relay_apply", { blocked: ["ams", "fra"], takeOver: false });
  ok(`two places blocked (${((Date.now() - t) / 1000).toFixed(1)} s)`, r.ok?.places.filter((p) => p.block !== "open").map((p) => p.code).join() === "ams,fra", standing(r)); console.log("    ", rules().replaceAll("\n", "\n     "));
  const blocked = reach(); ok("Deadlock does not reach the blocked place, but the other one", !blocked.game.startsWith("answer") && blocked.game.endsWith("/answer"), JSON.stringify(blocked)); ok("other programs reach both", blocked.others === "answer/answer");
  r = await app.invoke("relay_apply", { blocked: ["ams", "fra"], takeOver: false }); ok("the same once more changes nothing", !!r.ok, standing(r));
  r = await app.invoke("relay_apply", { blocked: ["dxb"], takeOver: false }); const other = reach();
  ok("another choice", r.ok?.places.filter((p) => p.block !== "open").map((p) => p.code).join() === "dxb" && other.game.startsWith("answer/") && !other.game.endsWith("/answer"), `${standing(r)} ${JSON.stringify(other)}`);

  // The page itself.
  await app.clickText("nav button", "Server Picker"); await sleep(2500);
  const shown = await app.exec("return document.querySelector('main')?.innerText.replace(/\\s+/g, ' ').slice(0, 700) ?? ''"); ok("the page shows it", /Dubai/.test(shown) && /Amsterdam/.test(shown), shown.slice(0, 420));
  // After a new start of DCMM it still stands.
  await app.stop(); app = await start(dir); r = await app.invoke("relay_places", { refresh: false }); ok("after a new start of DCMM it still stands", r.ok?.places.find((p) => p.code === "dxb")?.block === "dcmm", standing(r));

  r = await app.invoke("relay_apply", { blocked: [], takeOver: false }); const free = reach(); ok("everything open again, no rule is left", !!r.ok && rules() === "" && free.game === "answer/answer", `${standing(r)} ${rules()} ${JSON.stringify(free)}`);

  // Rules of the Deadlock Server Blocker, for all programs.
  ps("netsh advfirewall firewall add rule name=\"Deadlock Server Blocker - ams\" dir=out action=block remoteip=1.1.1.1"); r = await app.invoke("relay_places", { refresh: false }); ok("a rule of the Deadlock Server Blocker is seen", r.ok?.places.find((p) => p.code === "ams")?.block === "blocker", standing(r));
  r = await app.invoke("relay_apply", { blocked: ["ams"], takeOver: true }); const taken = reach(); ok("taken over: now only for Deadlock", !rules().includes("Blocker") && taken.others === "answer/answer" && !taken.game.startsWith("answer"), `${rules()} ${JSON.stringify(taken)}`);
  ps("netsh advfirewall firewall add rule name=\"Deadlock Server Blocker - dxb\" dir=out action=block remoteip=8.8.8.8"); r = await app.invoke("relay_apply", { blocked: [], takeOver: true }); ok("opened, with the Blocker's rule", rules() === "", `${standing(r)} ${rules()}`);

  // A plan somebody else wrote into the folder is refused.
  const helper = spawnSync(join(dir, "dcmm.exe"), ["--firewall-plan", join(root, "ask.cjs"), "00"]); ok("the helper takes no other file", helper.status === 2, String(helper.status));
  r = await app.invoke("relay_apply", { blocked: ["fra"], takeOver: false }); const all = spawnSync(join(dir, "dcmm.exe"), ["--firewall-open-all"]); await sleep(1500); ok("what the uninstaller calls takes the rules away", all.status === 0 && rules() === "", `${all.status} ${rules()}`);
  const odd = app.log().split("\n").filter((l) => /\]\[(ERROR|WARN)\]/.test(l) && !/gamebanana|deadlock-api|network|proxy|127\.0\.0\.1:9/i.test(l)); console.log(`log: ${odd.length} odd line(s)`); for (const l of odd.slice(0, 8)) console.log("  ", l.slice(0, 260));
} catch (e) { bad++; console.log("FAILED", String(e.stack ?? e).slice(0, 600)); for (const l of app.log().split("\n").slice(-15)) console.log("  |", l.slice(0, 240)); }
await app.stop();

// A folder that Windows' firewall takes no rule for.
{
  const percent = game("100% x"); mkdirSync(join(percent, "game", "bin", "win64"), { recursive: true }); copyFileSync(process.execPath, join(percent, "game", "bin", "win64", "deadlock.exe"));
  const other = pc("P", { gamePath: percent }); mkdirSync(join(other, "dcmm-data", "cache"), { recursive: true }); copyFileSync(join(dir, "dcmm-data", "cache", "relays.json"), join(other, "dcmm-data", "cache", "relays.json"));
  const app = await start(other); const r = await app.invoke("relay_apply", { blocked: ["ams"], takeOver: false }); console.log("     a folder with a percent sign:", JSON.stringify(r).slice(0, 300)); await app.stop();
}

// The setup program, a rule, and the uninstaller.
const local = process.env.LOCALAPPDATA, home = join(local, "Programs", "DCMM");
const set = spawnSync("setup.exe", ["/S"], { shell: false }); await sleep(4000); const there = existsSync(join(home, "dcmm.exe")); ok("installed", there, `${set.status} ${home}`);
if (there) {
  spawnSync("taskkill", ["/IM", "dcmm.exe", "/F"]); await sleep(800);
  ps("netsh advfirewall firewall add rule name=\"DCMM Server Picker - ams\" dir=out action=block remoteip=1.1.1.1"); ok("a rule is there", rules().includes("Picker - ams"));
  // With its windows, as somebody uses it: Enter on each of them.
  writeFileSync("enter.ps1", `$w = New-Object -ComObject WScript.Shell; Start-Process '${join(home, "")}'; for ($i = 0; $i -lt 45; $i++) { Start-Sleep -Milliseconds 700; $p = @(Get-Process | Where-Object { ($_.Name -like 'Un*' ) -and $_.MainWindowHandle -ne 0 }); if ($p.Count) { "$($p[0].Name) [$($p[0].MainWindowTitle)]"; [void]$w.AppActivate($p[0].Id); Start-Sleep -Milliseconds 300; $w.SendKeys('{ENTER}') } elseif ($i -gt 12) { break } }`);
  const said = spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "enter.ps1"], { encoding: "utf8" }); await sleep(1500);
  ok("uninstalled with its windows, and the rule went with it", !existsSync(join(home, "dcmm.exe")) && rules() === "", `${rules()} | ${[...new Set((said.stdout + said.stderr).trim().split(/\r?\n/))].join(" > ").slice(0, 400)}`);
}
console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
