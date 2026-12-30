// The first start on a PC that has mods in the game's folder already: "Add all to the library" in the setup, as somebody presses it.
// takeall.mjs [sizes in MB, separated by commas] [other: DCMM keeps its mods on another drive]
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, sleep, start, vpk } from "./driver.mjs";
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const sizes = (process.argv[2] ?? "1,2,3,40,80,120,200,300").split(",").map(Number), other = process.argv[3] === "other";
const g = game("Deadlock"), addons = join(g, "game/citadel/addons"); mkdirSync(addons, { recursive: true });
const sum = (file) => createHash("sha1").update(readFileSync(file)).digest("hex").slice(0, 10);
// All of them change one file, so that the order matters; the one at 5 is no VPK.
sizes.forEach((mb, i) => writeFileSync(join(addons, `pak${String(i * 2 + 1).padStart(2, "0")}_dir.vpk`), i === 2 ? "this is no vpk" : vpk("models/heroes", "same", "vmdl_c", Buffer.alloc(Math.round(mb * 1e6), String(i)))));
const before = Object.fromEntries(readdirSync(addons).map((f) => [f, sum(join(addons, f))]));
const files = "C:\\dcmm-elsewhere"; rmSync(files, { recursive: true, force: true }); if (other) { mkdirSync(join(files, "mods"), { recursive: true }); writeFileSync(join(files, "dcmm-files.json"), "{}"); }
const app = await start(pc("First", { gamePath: g, onboarded: false, ...(other ? { filesFolder: files } : {}) })); const p = app.page, box = p.locator(".modal").first();
const text = (css) => p.evaluate(`(document.querySelector(${JSON.stringify(css)})?.innerText ?? '').replace(/\\s+/g, ' ').slice(0, 300)`);
try {
  for (let i = 0; i < 8 && !(await box.locator('button:has-text("to the library")').count()); i++) { await box.locator(".modal-foot button.btn-primary").click(); await sleep(900); }
  const all = box.locator('button:has-text("to the library")'); ok("the setup offers to take them", (await all.count()) === 1, await text(".modal .notice"));
  await p.evaluate(`(() => { window.steps = []; const listen = window.__TAURI_INTERNALS__; listen.invoke('plugin:event|listen', { event: 'library://taking', target: { kind: 'Any' }, handler: listen.transformCallback((e) => window.steps.push(e.payload)) }); })()`);
  const from = Date.now(); await all.click(); let longest = 0, asked = 0, skipped = null, said = "";
  for (let i = 0; i < 2400; i++) {
    const at = Date.now(); const mods = await p.evaluate("window.__TAURI_INTERNALS__.invoke('get_library').then((l) => l.mods.length)"); longest = Math.max(longest, Date.now() - at); asked++;
    said = (await text(".taking")) || said;
    if (skipped === null && Date.now() - from > 1500 && (await box.count())) { const s = Date.now(); await box.locator('button:has-text("Skip the setup")').click().catch(() => {}); for (let n = 0; n < 60 && (await p.locator(".modal").count()); n++) await sleep(50); skipped = Date.now() - s; }
    if (!(await p.evaluate("window.steps.length > 0 && !document.querySelector('.taking')")) || mods < sizes.length - 1) { await sleep(60); continue; } break;
  }
  const took = Date.now() - from; await sleep(800);
  const steps = await p.evaluate("window.steps"), mb = sizes.reduce((a, b) => a + b, 0);
  console.log(`     ${mb} MB${other ? " to another drive" : ""} in ${(took / 1000).toFixed(1)} s; ${steps.length} steps told, the last one shown: ${said}`);
  ok("others get the library meanwhile", longest < 1500, `${asked} questions, the slowest answer after ${longest} ms`);
  if (skipped !== null) ok("the setup can be left meanwhile", skipped < 2500, `${skipped} ms`);
  ok("the steps only go up", steps.every((s, i) => i === 0 || s.step !== steps[i - 1].step || s.bytes >= steps[i - 1].bytes && s.done >= steps[i - 1].done));
  const lib = await p.evaluate("window.__TAURI_INTERNALS__.invoke('get_library')"); const active = lib.profiles.profiles.find((x) => x.id === lib.profiles.active);
  const order = active.entries.map((e) => lib.mods.find((m) => m.id === e.modId).name); const want = sizes.map((_, i) => i).filter((i) => i !== 2).map((i) => `Imported pak${String(i * 2 + 1).padStart(2, "0")}`);
  ok("in the order the game had", JSON.stringify(order) === JSON.stringify(want), order.join(", "));
  ok("the one that is no VPK is named", (await p.evaluate("[...document.querySelectorAll('.toast')].map((t) => t.innerText).join(' | ')")).includes("pak05_dir.vpk"), await text(".toast"));
  ok("the game's folder: everything there, nothing twice", lib.deploy.inSync && lib.deploy.deployed === sizes.length - 1 && lib.deploy.unmanaged.join() === "pak05_dir.vpk", JSON.stringify(lib.deploy));
  const now = readdirSync(addons).filter((f) => f.endsWith(".vpk")).map((f) => sum(join(addons, f))).sort().join(); ok("with the same files", now === Object.values(before).sort().join(), readdirSync(addons).join(", "));
  const root = other ? join(files, "mods") : join(app.dir, "dcmm-data", "mods"); const kept = lib.mods.map((m) => sum(join(root, m.id, m.units[0].file))); ok("the library's own are the same as well", kept.every((k) => Object.values(before).includes(k)) && new Set(kept).size === kept.length);
  ok("nothing is left behind", !existsSync(join(root, "..", "tmp")) || readdirSync(join(root, "..", "tmp")).length === 0);
} catch (e) { bad++; console.log("FAILED", String(e.stack ?? e).slice(0, 600)); }
console.log(app.log().split("\n").filter((x) => /library has been busy|library was busy|bytes are there|taking \d|ERROR|import_unmanaged/.test(x)).map((x) => `  | ${x.slice(12, 230)}`).slice(-24).join("\n"));
await Promise.race([app.stop(), sleep(20000)]); rmSync(files, { recursive: true, force: true }); console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
