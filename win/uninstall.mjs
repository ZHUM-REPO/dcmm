// The uninstaller with its windows, the way somebody uses it: Enter on each of them. The Server Picker's rule has to go with DCMM.
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ps = (command) => { const r = spawnSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }); return (r.stdout + r.stderr).trim(); };
const rules = () => ps("(Get-NetFirewallRule -DisplayName 'DCMM Server Picker*' -ErrorAction SilentlyContinue | ForEach-Object { $_.DisplayName }) -join ', '");
const home = join(process.env.LOCALAPPDATA, "Programs", "DCMM"), data = join(process.env.APPDATA, "com.dcmm.modmanager");
spawnSync("setup.exe", ["/S"]); await sleep(12000); spawnSync("taskkill", ["/IM", "dcmm.exe"]); await sleep(4000); spawnSync("taskkill", ["/IM", "dcmm.exe", "/F"]); await sleep(1500);
console.log("installed:", readdirSync(home).join(", "), "| data folder:", existsSync(data));
ps("netsh advfirewall firewall add rule name=\"DCMM Server Picker - ams\" dir=out action=block remoteip=1.1.1.1"); console.log("rules:", rules());
writeFileSync("enter.ps1", `$w = New-Object -ComObject WScript.Shell
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$before = @(Get-Process | ForEach-Object { $_.Id })
Start-Process '${join(home, "dcmm-uninstall.exe")}'
for ($i = 0; $i -lt 6; $i++) { Start-Sleep -Milliseconds 700; 'new: ' + (@(Get-Process | Where-Object { $before -notcontains $_.Id } | ForEach-Object { "$($_.Name)($($_.MainWindowHandle)) [$($_.MainWindowTitle)]" }) -join ', ') }
$none = 0
for ($i = 0; $i -lt 60 -and $none -lt 12; $i++) {
  Start-Sleep -Milliseconds 700
  $p = @(Get-Process | Where-Object { $before -notcontains $_.Id -and $_.Name -notmatch 'conhost|powershell|dllhost|svchost' -and $_.MainWindowHandle -ne 0 })
  if (-not $p.Count) { $none++; continue }
  $none = 0; $q = $p[0]
  $e = [System.Windows.Automation.AutomationElement]::FromHandle($q.MainWindowHandle)
  $t = @($e.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join ' / '
  "$($q.Name) [$($q.MainWindowTitle)] $($t -replace '\\s+', ' ')"
  [void]$w.AppActivate($q.Id); Start-Sleep -Milliseconds 300; $w.SendKeys('{ENTER}')
}`);
const said = spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "enter.ps1"], { encoding: "utf8" }); await sleep(1500);
for (const l of [...new Set((said.stdout + said.stderr).trim().split(/\r?\n/))].slice(0, 14)) console.log("  window:", l.slice(0, 700));
console.log(`the program is ${existsSync(join(home, "dcmm.exe")) ? "STILL THERE" : "gone"}, the folder ${existsSync(home) ? `holds ${readdirSync(home).join(", ") || "nothing"}` : "is gone"}, rules: ${rules() || "none"}, data folder: ${existsSync(data)}`);
console.log("in the registry:", ps("(Get-ChildItem HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall -ErrorAction SilentlyContinue | ForEach-Object { $_.PSChildName }) -join ', '") || "nothing", "| dcmm: link:", ps("Test-Path HKCU:\\Software\\Classes\\dcmm"));
process.exit(0);
