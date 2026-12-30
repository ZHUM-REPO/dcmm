// Mods while another program holds their files, on a real Windows.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, root, sleep, start, vpk } from "./driver.mjs";
const say = (...a) => console.log(...a);
const short = (s) => String(s).replaceAll(root, "~").replaceAll("\\", "/");
/** Holds a file or a folder open as a program would; `share` as in .NET. */
const hold = async (path, share) => {
  const js = share === "folder" ? null : `$f=[IO.File]::Open('${path}','Open','Read','${share}'); Write-Output held; Start-Sleep 600`;
  const p = share === "folder" ? spawn("powershell", ["-NoProfile", "-Command", "Write-Output held; Start-Sleep 600"], { cwd: path }) : spawn("powershell", ["-NoProfile", "-Command", js]);
  await new Promise((ok, no) => { p.stdout.on("data", (d) => /held/.test(d) && ok()); p.stderr.on("data", (d) => no(new Error(String(d)))); setTimeout(() => no(new Error("not held")), 20000); });
  return async () => { p.kill(); await new Promise((r) => (p.exitCode !== null ? r() : p.on("exit", r))); await sleep(300); };
};
const deadlock = game("Deadlock"), dir = pc("A", { gamePath: deadlock }); const addons = join(deadlock, "game/citadel/addons"), mods = join(dir, "dcmm-data/mods");
mkdirSync(join(root, "in"), { recursive: true });
let app = await start(dir);
const lib = async () => (await app.invoke("bootstrap")).ok.library;
const look = async (what) => { const l = await lib(); say(`${what}: ${l.mods.map((m) => m.name).join(", ") || "no mods"} | missing ${l.missing.length} | in the game ${existsSync(addons) ? readdirSync(addons).filter((f) => f.endsWith(".vpk")).join(" ") : "nothing"} | in step ${l.deploy?.inSync} | folders ${readdirSync(mods).length}${readdirSync(mods).filter((f) => f.startsWith(".")).map((f) => ` (${f.replace(/[0-9a-f]{8,}.*/, "…")})`).join("")}`); return l; };
const answer = (r) => (r.error ? `REFUSED ${short(r.error.message)}` : `done${r.ok?.applyError ? `, not applied: ${short(r.ok.applyError)}` : ""}`);
try {
  for (const n of ["One", "Two", "Three", "Four"]) { const file = join(root, "in", `${n}_dir.vpk`); writeFileSync(file, vpk("sounds", n.toLowerCase(), "vsnd_c", Buffer.alloc(200000, n)));
    const r = await app.invoke("add_local_mod", { request: { archive: null, parts: [{ label: `${n}_dir.vpk`, path: file }], name: n, category: null, hero: null, thumbnail: null, description: null, separate: false } }); if (r.error || r.ok.errors.length) say("adding", n, JSON.stringify(r).slice(0, 300)); }
  let l = await look("start"); const id = (n) => l.mods.find((m) => m.name === n)?.id;
  say("links per file:", statSync(join(mods, id("One"), l.mods.find((m) => m.name === "One").units[0].file)).nlink);
  // 1. As the game does: it has the VPK in its folder open and lets nobody delete it.
  let free = await hold(join(addons, "pak01_dir.vpk"), "Read"); const first = l.mods.find((m) => readdirSync(join(mods, m.id)).some((f) => statSync(join(mods, m.id, f)).ino === statSync(join(addons, "pak01_dir.vpk")).ino)).name;
  say(`\n1. the game holds pak01_dir.vpk, which is "${first}"`); say("   remove it:", answer(await app.invoke("remove_mod", { id: id(first) }))); l = await look("   then"); await free();
  say("   free again, apply:", answer(await app.invoke("apply_mods"))); l = await look("   then");
  // 2. A program has the mod's own file open.
  const second = l.mods[0]; const file = join(mods, second.id, second.units[0].file);
  free = await hold(file, "Read"); say(`\n2. a program holds ${second.name}'s own file`); say("   remove it:", answer(await app.invoke("remove_mod", { id: second.id }))); l = await look("   then"); await free();
  say("   free again, remove it:", answer(await app.invoke("remove_mod", { id: second.id }))); l = await look("   then");
  // 3. A window or a console is in the mod's folder.
  const third = l.mods[0]; free = await hold(join(mods, third.id), "folder"); say(`\n3. a program works in ${third.name}'s folder`); say("   switch it off:", answer(await app.invoke("set_mod_enabled", { id: third.id, enabled: false })));
  say("   remove it:", answer(await app.invoke("remove_mod", { id: third.id }))); l = await look("   then"); await free();
  say("\nended with", await app.stop()); app = await start(dir); l = await look("a new start");
  const odd = app.log().split("\n").filter((x) => /\]\[(WARN|ERROR)\]|panic/i.test(x) && !/network|WebView2/.test(x)); say(`log: ${odd.length} warnings and errors`); for (const x of [...new Set(odd.map((x) => short(x.slice(12))))].slice(0, 14)) say("  ", x.slice(0, 260));
} catch (e) { say("FAILED", short(e.stack ?? e).slice(0, 700)); }
await app.stop(); process.exit(0);
