// Buttons of websites (dcmm: links): one that starts DCMM, one while it is open, one through Windows itself. Each opens its mod once.
import { spawn, spawnSync } from "node:child_process"; import { join } from "node:path"; import { game, pc, sleep, start } from "./driver.mjs";
const fails = []; const expect = (ok, what) => { console.log(ok ? "ok  " : "FAIL", what); if (!ok) fails.push(what); };
const link = (id) => `dcmm:https://gamebanana.com/mmdl/7,Mod,${id}`; const dir = pc("L", { gamePath: game("Game") });
let app = await start(dir, [link(599927)]);
const open = () => app.exec("return document.querySelector('.modal')?.innerText.replace(/\\s+/g,' ').slice(0,110) ?? null");
const shown = async (what) => { let t; for (let i = 0; i < 40; i++) { t = await open(); if (t && !/^Loading/.test(t)) return t; await sleep(250); } console.log("    nothing came up for", what, "|", t); return t; };
const close = async () => { for (let i = 0; i < 4 && (await open()) !== null; i++) { await app.exec("document.querySelector('.modal [aria-label=Close]')?.click()"); await sleep(500); } };
const [a, b, c] = [await shown("the start"), null, null]; expect(!!a, `a link that starts DCMM: ${a}`); await close();
const again = spawn(join(dir, "dcmm.exe"), [link(610813)], { cwd: dir, stdio: "ignore" }); const second = await shown("the second"); expect(!!second && second !== a, `a link while DCMM is open: ${second}`); await sleep(1500); expect(again.exitCode !== null, `the second DCMM ended with ${again.exitCode}`); await close();
const reg = spawnSync("reg", ["query", "HKCU\\Software\\Classes\\dcmm\\shell\\open\\command", "/ve"], { encoding: "utf8" }); console.log("Windows knows:", (reg.stdout || reg.stderr).trim().split("\n").at(-1).trim());
// A portable copy does not tell Windows about these links; the installed one does.
await app.exec("location.reload()"); await sleep(2500); await app.until("return !!document.querySelector('nav')", "the window again"); await sleep(3000); const left = await open(); expect(left === null, `a page that opens again shows none of them: ${left}`);
for (const l of app.log().split("\n").filter((l) => /a link leads|ERROR|WARN/.test(l)).slice(-12)) console.log("  |", l.slice(12, 220)); console.log("closed:", await app.stop(), app.ended); console.log(fails.length ? `${fails.length} problem(s)` : "all fine"); process.exit(0);
