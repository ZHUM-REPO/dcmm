// Which part of DCMM's rule does Windows' own tool refuse? The same words, with one thing left out or changed each time.
import { spawnSync } from "node:child_process";
import { mkdirSync, copyFileSync } from "node:fs";
const plain = "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Deadlock\\game\\bin\\win64\\deadlock.exe", odd = "D:\\a\\Ünï & Co's (x86) 100% Spiele\\game\\bin\\win64\\deadlock.exe";
const words = "description=Keeps Deadlock away from these relays. Made by DCMM (Server Picker).";
const rule = (o = {}) => ["advfirewall", "firewall", "add", "rule", "name=DCMM Server Picker - tst", "dir=out", "action=block", "enable=yes", "profile=any", `program=${o.program ?? plain}`, `remoteip=${o.ips ?? "1.1.1.1"}`, words].filter((a) => !(o.without ?? []).some((w) => a.startsWith(w)));
const run = (what, args) => { const r = spawnSync("netsh", args, { encoding: "utf8" }); console.log(`${String(r.status).padStart(3)} ${what}: ${(r.stdout + r.stderr).trim().replace(/\s+/g, " ").slice(0, 260)}`); spawnSync("netsh", ["advfirewall", "firewall", "delete", "rule", "name=DCMM Server Picker - tst"]); };
run("as DCMM does, plain path", rule());
run("odd path", rule({ program: odd }));
run("plain path, IPv4 and IPv6", rule({ ips: "1.1.1.1,2606:4700:4700::1111" }));
run("300 addresses", rule({ ips: Array.from({ length: 300 }, (_, i) => `9.9.${10 + (i >> 8)}.${i & 255}`).join(",") }));
for (const w of ["description", "profile", "enable", "program", "remoteip"]) run(`without ${w}`, rule({ without: [w] }));
run("umlauts only", rule({ program: "D:\\a\\Ünï\\game\\bin\\win64\\deadlock.exe" }));
run("percent only", rule({ program: "D:\\a\\100% x\\game\\bin\\win64\\deadlock.exe" }));
run("ampersand only", rule({ program: "D:\\a\\a & b\\game\\bin\\win64\\deadlock.exe" }));
run("apostrophe only", rule({ program: "D:\\a\\Co's\\game\\bin\\win64\\deadlock.exe" }));
run("address that is 0 at the end", rule({ ips: "9.9.10.0,9.9.10.1" }));
process.exit(0);
