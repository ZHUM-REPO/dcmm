// A monkey at the published program on a real Windows: clicks, types and switches at random, without the internet.
//   node monkey.mjs [first seed] [steps] ; one run for every page
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, root, sleep, start, vpk } from "./driver.mjs";
process.env.DCMM_OFFLINE = "1"; process.env.CANCEL_DIALOGS = "1";
const WATCH = process.argv[4] === "watch"; const ONLY = (process.argv[4] ?? "").startsWith("only=") ? process.argv[4].slice(5).replaceAll("_", " ") : null; const PAGES = WATCH ? ["Mods Library", "Hero Skins", "Making Mods"] : ["Mods Library", "Settings", "Making Mods", "Hero Skins", "Crosshairs", "Performance", "Server Browser", "Server Picker", "Downloads", "Stats", "Dashboard", "Mods Store"];
const first0 = Number(process.argv[2] ?? 1), steps = Number(process.argv[3] ?? 150);
mkdirSync(join(root, "in"), { recursive: true }); mkdirSync(join(root, "results"), { recursive: true }); const here = root;
const HEROES = ["haze", "abrams", "infernus", "vindicta", "wraith"];
const TEXTS = ["a", "Haze", "  ", "<b>&\"'", "0", "-1", "99999999999", "https://gamebanana.com/mods/1", "ümläut 日本語", "x".repeat(300)];
// What leaves the window or opens one of the system's own dialogs, which nothing here can close.
const NEVER = /^(close|minimize|maximize|restore)$|…|\.\.\.|choose|pick a|open folder|open the folder|open page|show in|in folder|open the log|open log|browser|on gamebanana|gamebanana page|steam page|export|save as|save a copy|sign in|install now|restart|download page|website|source code|license|add mod files|add files|import file|open file|report|open cfg|open in editor|open game|with the file/i;
const things = () => app.exec(`
  const layers = [...document.querySelectorAll(".modal, [role=dialog], [role=menu]")]; const root = layers.at(-1) ?? document.body;
  const all = [...root.querySelectorAll('button, input, select, textarea, [role="button"], [role="tab"], [role="menuitem"], summary, th')];
  document.querySelectorAll("[data-monkey]").forEach((e) => e.removeAttribute("data-monkey"));
  return all.filter((e) => { const b = e.getBoundingClientRect(); return b.width > 2 && b.height > 2 && !e.disabled && e.getAttribute("aria-disabled") !== "true" && getComputedStyle(e).visibility !== "hidden"; })
    .map((e, i) => { e.setAttribute("data-monkey", String(i)); const own = (e.getAttribute("aria-label") ?? "").trim(); const text = (e.textContent ?? "").trim().replace(/\\s+/g, " "); return { i, tag: e.tagName.toLowerCase(), type: e.getAttribute("type") ?? "", name: (own || text).slice(0, 60), title: (e.getAttribute("title") ?? "").slice(0, 60), options: e.options ? e.options.length : 0, top: root === document.body }; });`);

const look = (id) => { const r = spawnSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "look.ps1", "-Id", String(id)], { encoding: "utf8" }); return (r.stdout + r.stderr).trim().replace(/\s+/g, " ").slice(0, 900); };
/** What Windows' own debugger says about the crash files of the page. */
const inquest = (dir) => {
  const at = join(dir, "dcmm-data", "webview"), dumps = existsSync(at) ? readdirSync(at, { recursive: true }).map(String).filter((f) => f.endsWith(".dmp")) : [];
  console.log(`   crash files: ${dumps.length} ${dumps.slice(0, 2).join(", ")}`); const cdb = "C:\\Program Files (x86)\\Windows Kits\\10\\Debuggers\\x64\\cdb.exe";
  for (const l of app.log().split("\n").filter((l) => /page crashed|web view|loaded again/.test(l)).slice(-6)) console.log("  !", l.slice(12, 240));
  if (dumps.length && existsSync(cdb)) { const r = spawnSync(cdb, ["-z", join(at, dumps[0]), "-c", ".ecxr; k 16; .exr -1; q"], { encoding: "utf8", timeout: 120_000 }); console.log((r.stdout ?? "").split(/\r?\n/).filter((l) => /Exception|Child-SP|msedge|ntdll|KERNEL|Parameter|^ ?[0-9a-f]{2} /i.test(l)).slice(0, 28).map((l) => "  ? " + l).join("\n").slice(0, 2600)); }
};
const memory = () => { try { return execFileSync("powershell", ["-NoProfile", "-Command", "(Get-Process dcmm,msedgewebview2 -ErrorAction SilentlyContinue | ForEach-Object { '{0}:{1}' -f $_.Name.Substring(0,4), [int]($_.WorkingSet64/1MB) }) -join ' '"]).toString().trim(); } catch (e) { return String(e).slice(0, 80); } };
let app, state = 1; const roll = (below) => { state = (state * 16807) % 2147483647; return Math.floor((state / 2147483647) * below); };
for (const [n, first] of PAGES.entries()) {
  if (ONLY && first !== ONLY) continue;
  const seed = first0 + n; state = seed * 48271;
  const deadlock = game(`Deadlock${n}`), dir = pc(`M${n}`, { gamePath: deadlock });
  app = await start(dir);
  for (let i = 0; i < 8; i++) { const file = join(root, "in", `Skin ${i}_dir.vpk`); if (!existsSync(file)) writeFileSync(file, vpk(i % 2 ? `models/heroes_staging/${HEROES[i % 5]}` : "sounds", `x${i % 5}`, i % 2 ? "vmdl_c" : "vsnd_c", Buffer.alloc(50000 + i, String(i))));
    await app.invoke("add_local_mod", { request: { archive: null, parts: [{ label: `Skin ${i}_dir.vpk`, path: file }], name: `Skin ${i}`, category: null, hero: null, thumbnail: null, description: null, separate: false } }); }
  await app.page.reload(); await app.until("return !!document.querySelector('nav')", "the window"); await sleep(1500);
  console.log(`== ${first}`);
const did = [], bad = [], used = [memory()]; let crashed = null;
app.page.on("crash", () => { crashed = `the page crashed after step ${did.length}: ${did.slice(-12).join(" > ")}`; });
try {
  await app.until("return !!document.querySelector('nav')", "the window"); await sleep(2500);
  await app.exec("window.__faults = []; window.addEventListener('error', (e) => window.__faults.push('error ' + e.message)); window.addEventListener('unhandledrejection', (e) => window.__faults.push('rejection ' + (e.reason?.message ?? JSON.stringify(e.reason)))); window.open = () => null;");
  if (first) await app.clickText("nav button", first);
  for (let step = 0; step < steps; step++) {
    const all = (await things()).filter((t) => !NEVER.test(t.name) && !NEVER.test(t.title) && t.type !== "file" && t.type !== "color");
    if (all.length === 0) { await app.exec("document.querySelector('.modal button[aria-label=Close]')?.click(); document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))"); await sleep(300); if ((await things()).length === 0) { bad.push(`step ${step}: nothing can be used`); break; } continue; }
    const t = all[roll(all.length)]; let what = `${t.tag} "${t.name || t.title}"`;
    const js = "const e = document.querySelector(`[data-monkey=\"${arguments[0]}\"]`); if (!e) return false;";
    if (roll(22) === 0) { what = "Escape"; await app.exec("(document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))"); }
    else if (t.tag === "select") { const n = roll(Math.max(1, t.options)); what += ` option ${n}`; await app.exec(`${js} Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "selectedIndex").set.call(e, arguments[1]); e.dispatchEvent(new Event("change", { bubbles: true })); return true;`, t.i, n); }
    else if (t.tag === "textarea" || (t.tag === "input" && /^(|text|search|number|url|password|date|range)$/.test(t.type))) {
      const text = t.type === "number" || t.type === "range" ? String(roll(100)) : t.type === "date" ? "2026-12-01" : TEXTS[roll(TEXTS.length)]; what += ` = ${JSON.stringify(text.slice(0, 20))}`;
      await app.exec(`${js} const proto = e.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype; Object.getOwnPropertyDescriptor(proto, "value").set.call(e, arguments[1]); e.dispatchEvent(new Event("input", { bubbles: true })); e.dispatchEvent(new Event("change", { bubbles: true })); return true;`, t.i, text);
    } else await app.exec(`${js} e.click(); return true;`, t.i);
    did.push(what); if (roll(3) > 0) await sleep(roll(350)); if (did.length % 40 === 0) used.push(memory());
    if (WATCH && did.length % 5 === 0) { const w = look(app.child.pid); if (/Tauri Window[^;]*DISABLED|HUNG/.test(w)) { console.log(`   at step ${did.length} the window is closed off: ${w}\n   steps: ${did.slice(-9).join(" > ")}`); bad.push("the window is closed off"); break; } }
    const s = await app.exec("return { there: !!document.querySelector('.app'), crashed: !!document.querySelector('.crash, [data-crash]'), wide: document.documentElement.scrollWidth > innerWidth + 1, faults: window.__faults ? window.__faults.splice(0) : ['the page was loaded again'] }");
    for (const f of s.faults) bad.push(`step ${step} (${what}): ${f}`);
    if (!s.there || s.crashed || s.wide) { bad.push(`step ${step} (${what}): ${!s.there || s.crashed ? "the page has crashed" : "wider than the window"}`); 0 && await app.shot(`${here}/results/monkey-${seed}-${step}.png`); if (!s.there || s.crashed) break; }
  }
} catch (e) { bad.push(`FAILED ${String(e).slice(0, 400)}`); }
finally {
  await sleep(1500); const log = app.log().split("\n");
  console.log(`seed ${seed}: ${did.length} steps, ${bad.length} thing(s) wrong`); for (const b of bad.slice(0, 14)) console.log("  ", b.slice(0, 400)); if (bad.length) console.log("   before the end:", did.slice(-10).join(" > ").slice(0, 900));
  const odd = log.filter((l) => /\]\[ERROR\]|panic/i.test(l)); console.log(`   ${log.length} lines of log, ${odd.length} errors`); { const held = log.filter((l) => /stood still|not answered for|answers again|waits for the library|has not opened it/.test(l)); const kinds = new Map(); for (const l of held) { const k = l.slice(34, 200).replace(/\d+ (ms|s)\b/g, "N $1"); kinds.set(k, [...(kinds.get(k) ?? []), Number(/(\d+) (ms|s)\b/.exec(l)?.[1] ?? 0)]); } for (const [k, n] of kinds) console.log(`   ${n.length} x ${k} [${n.slice(0, 12).join(", ")}]`); } for (const l of [...new Set(odd.map((l) => l.slice(12, 300)))].slice(0, 14)) console.log("  ", l);
  writeFileSync(`${here}/results/monkey-${seed}.steps.txt`, did.join("\n")); writeFileSync(`${here}/results/monkey-${seed}.log.txt`, log.join("\n"));

    used.push(memory()); console.log(`   MB: ${used.join(" | ")}`);
    if (crashed) { console.log(`   ${crashed.slice(0, 1200)}`); inquest(dir); for (const l of log.slice(-22)) console.log("  |", l.slice(0, 260)); console.log(`   the program itself: ${app.child.exitCode === null ? "still runs" : `ended with ${app.child.exitCode}`}`); await app.stop(); continue; }
    const ask = async (which, cmd) => which.invoke(cmd); let before; try { before = (await ask(app, "bootstrap")).ok; } catch (e) { crashed ??= `the page crashed (${String(e).split("\n")[0].slice(0, 90)}) after: ${did.slice(-12).join(" > ")}`; }
    if (crashed && /no answer/.test(crashed)) { // It hangs. Who waits for what?
      const alive = await Promise.race([app.page.evaluate("1 + 1").catch((e) => String(e).slice(0, 80)), sleep(5000).then(() => "no")]); console.log(`   THE WINDOW HANGS; the page itself answers: ${alive}`);
      const probe = (cmd, args = {}) => Promise.race([app.page.evaluate(([cmd, args]) => new Promise((done) => { const t = performance.now(); const end = (w) => done(`${w} (${Math.round(performance.now() - t)} ms)`); setTimeout(() => end("NO ANSWER"), 3000); window.__TAURI_INTERNALS__.invoke(cmd, args).then(() => end("ok"), (e) => end("error " + (e.code ?? e))); }), [cmd, args]), sleep(6000).then(() => "the page does not answer")]);
      for (const [c, args] of [["store_get", { name: "favorites" }], ["app_update_status"], ["discord_texts"], ["follows"], ["read_log", { lines: 5 }], ["game_running"], ["get_library"], ["game_status"], ["network_state"], ["steam_account_state"], ["save_vpk", { id: "x", path: "y" }]]) console.log("   probe", c, await probe(c, args));
      const lines = log.filter((l) => !/game_process\]/.test(l)); const from = lines.findIndex((l) => /no answer yet after/.test(l)); console.log(`   ${lines.length} lines; those before the first one without an answer:`); for (const l of [...lines.slice(Math.max(0, from - 150), from + 12), "-----", ...lines.slice(-3)].filter((l) => !/command error|services::http\]/.test(l))) console.log("  |", l.slice(12, 210));
      console.log("   all steps:", did.join(" > ").slice(0, 7000)); const cdb = "C:\\Program Files (x86)\\Windows Kits\\10\\Debuggers\\x64\\cdb.exe";
      if (existsSync(cdb)) { const r = spawnSync(cdb, ["-pv", "-p", String(app.child.pid), "-y", join(process.cwd(), "exe"), "-c", ".lines -e; ~*kc 70; q"], { encoding: "utf8", timeout: 240_000, maxBuffer: 1 << 28 }); const out = (r.stdout ?? "").split(/\r?\n/); writeFileSync("stacks.txt", out.join("\n")); const parts = []; for (const l of out) { if (/^ *[.#]? *\d+ +Id:/.test(l)) parts.push([l]); else parts.at(-1)?.push(l); } console.log(`   stacks: ${out.length} lines, ${parts.length} threads`); const same = new Map(); for (const part of parts) if (part.some((l) => /dcmm!/.test(l))) { const text = part.slice(1).map((l) => l.trim()).filter((l) => l && l !== "Call Site").map((l) => l.replace(/^dcmm!/, "").replaceAll("alloc::boxed::", "").replaceAll("core::ops::function::", "").slice(0, 110)).join("\n        "); same.set(text, [...(same.get(text) ?? []), (part[0].match(/\d+(?= +Id)/)?.[0] ?? "") + " " + (part[0].match(/"(.*)"/)?.[1] ?? "")]); } for (const [text, who] of same) console.log("  ??", who.join(", "), "\n        " + text); } else console.log("   no debugger");
      app.child.kill(); await sleep(1500); continue; }
    if (crashed) { console.log(`   ${crashed.slice(0, 1200)}`); await sleep(3000); inquest(dir); for (const l of app.log().split("\n").slice(-26)) console.log("  |", l.slice(0, 220)); await app.stop(); continue; } const wrong = []; const to = join(dir, "dcmm-data");
    if (before) { const lib = before.library, folder = join(to, "mods");
      if (lib.deploy && !lib.deploy.inSync) wrong.push(`the game folder waits for ${lib.deploy.pending} change(s); auto ${before.settings.autoApply}, error ${lib.applyError}`);
      if (lib.missing.length) wrong.push(`missing files: ${lib.missing}`); const known = new Set(lib.mods.map((m) => m.id)); if (!before.settings.filesFolder) for (const f of existsSync(folder) ? readdirSync(folder) : []) if (!known.has(f)) wrong.push(`a folder of no mod: ${f}`); } else wrong.push("bootstrap failed");
    const code = await app.stop(); const slow = parseFloat(app.ended) > 5;
    if (code !== 0) wrong.push(`it ended with ${code}`); if (code !== 0 || slow) { console.log(`   closing took ${app.ended}; the last steps: ${did.slice(-14).join(" > ").slice(0, 900)}`); for (const l of app.log().split("\n").slice(-14)) console.log("  |", l.slice(0, 240)); }
    await sleep(1800); if (app.cancelled) console.log(`   ${app.cancelled.trim()}`);
    app = await start(dir); const after = (await ask(app, "bootstrap")).ok;
    const flat = (v, at = "", out = {}) => { if (v && typeof v === "object") { if (Object.keys(v).length === 0) out[at] = JSON.stringify(v); for (const k of Object.keys(v)) flat(v[k], `${at}.${k}`, out); } else out[at] = JSON.stringify(v); return out; };
    for (const part of ["settings", "mods", "profiles"]) { const [x, y] = [before, after].map((b) => flat(part === "settings" ? b?.settings : b?.library[part], part)); for (const k of new Set([...Object.keys(x), ...Object.keys(y)])) if (x[k] !== y[k]) wrong.push(`after a new start ${k}: ${x[k]?.slice(0, 80)} -> ${y[k]?.slice(0, 80)}`); }
    if (after?.damaged?.length) wrong.push(`damaged: ${JSON.stringify(after.damaged)}`);
    console.log(`   ${before?.library.mods.length} mods; the disk and a new start: ${wrong.length} thing(s) differ`); for (const w of [...new Set(wrong)].slice(0, 8)) console.log("     ", w.slice(0, 260));
    await app.stop();
  }
}
process.exit(0);
