// Files somebody put into the game's folder by hand, and snapshots: whatever is restored, and however often, none of them is lost.
import { mkdirSync, readFileSync, readdirSync, existsSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, root, start, vpk } from "./driver.mjs";
const say = (...a) => console.log(...a); let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; say(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const other = process.argv[2] === "other" ? { filesFolder: "C:\\dcmm snapshots elsewhere\\DCMM files" } : {};
const deadlock = game("Deadlock"); const addons = join(deadlock, "game/citadel/addons");
if (other.filesFolder) { mkdirSync(join(other.filesFolder, "mods"), { recursive: true }); writeFileSync(join(other.filesFolder, "dcmm-files.json"), "{}"); }
const dir = pc("A", { gamePath: deadlock, ...other }); const files = other.filesFolder ?? join(dir, "dcmm-data");
mkdirSync(join(root, "in"), { recursive: true }); mkdirSync(addons, { recursive: true });
const below = (d) => (existsSync(d) ? readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? below(join(d, e.name)) : [join(d, e.name)])) : []);
const holds = (text) => [...below(addons), ...below(join(files, "backups/snapshots")), ...below(join(files, "mods"))].filter((f) => f.endsWith(".vpk") && statSync(f).size > 1000 && readFileSync(f).includes(text));
let app = await start(dir);
try {
  for (const n of ["One", "Two"]) { const file = join(root, "in", `${n}_dir.vpk`); writeFileSync(file, vpk("sounds", n.toLowerCase(), "vsnd_c", Buffer.alloc(200000, n)));
    const r = await app.invoke("add_local_mod", { request: { archive: null, parts: [{ label: `${n}_dir.vpk`, path: file }], name: n, category: null, hero: null, thumbnail: null, description: null, separate: false } }); if (r.error) say("add:", r.error.message); }
  await app.invoke("apply_mods"); const first = (await app.invoke("create_snapshot", { label: "first" })).ok.snapshots.find((s) => s.label === "first"); ok("a snapshot of two mods", !!first && first.files.length >= 2);
  const mine = (n) => `made by hand number ${n}.`; const autos = async () => (await app.invoke("list_backups")).ok.snapshots.filter((s) => s.auto);
  for (let n = 1; n <= 8; n++) {
    writeFileSync(join(addons, `pak${40 + (n % 3)}_dir.vpk`), vpk("models", `own${n}`, "vmdl_c", Buffer.alloc(300000 + n, mine(n)))); const r = await app.invoke("restore_snapshot", { id: first.id });
    if (r.error) ok(`restore ${n}`, false, r.error.message); if (existsSync(join(addons, `pak${40 + (n % 3)}_dir.vpk`))) ok("it is out of the folder", false, String(n));
  }
  const kept = await autos(); say(`     8 times a file by hand, then the snapshot of before: ${kept.length} automatic snapshots, ${kept.filter((s) => s.takenOut?.length).length} say that they have one`);
  const lost = [1, 2, 3, 4, 5, 6, 7, 8].filter((n) => holds(mine(n)).length === 0); ok("all eight files are still there", lost.length === 0, lost.length ? `lost: ${lost}` : "");
  // One of them comes back and becomes a mod: its snapshot may go now.
  const oldest = kept.at(-1); await app.invoke("restore_snapshot", { id: oldest.id }); const lib = (await app.invoke("get_library")).ok; ok("the oldest brings its file back", lib.deploy.unmanaged.length === 1, JSON.stringify(lib.deploy.unmanaged));
  const taken = await app.invoke("import_unmanaged", { files: lib.deploy.unmanaged }); ok("it becomes a mod", !taken.error && taken.ok.failed.length === 0, taken.error?.message ?? ""); await app.invoke("restore_snapshot", { id: first.id });
  writeFileSync(join(addons, "pak50_dir.vpk"), vpk("models", "own9", "vmdl_c", Buffer.alloc(300009, mine(9)))); await app.invoke("restore_snapshot", { id: first.id });
  const now = await autos(); ok("the snapshot whose file is a mod now went with age", !now.some((s) => s.id === oldest.id), `${now.length} automatic ones`); const gone = [1, 2, 3, 4, 5, 6, 7, 8, 9].filter((n) => holds(mine(n)).length === 0); ok("all nine files are there", gone.length === 0, gone.length ? `lost: ${gone}` : "");
  await app.stop(); app = await start(dir); const again = await autos(); ok("the same after a new start", again.map((s) => s.id).join() === now.map((s) => s.id).join());
  const odd = app.log().split("\n").filter((x) => /\]\[(WARN|ERROR)\]|panic/i.test(x) && !/network|WebView2|crash|no end/.test(x)); say(`log: ${odd.length} warnings and errors`); for (const x of odd.slice(0, 6)) say("  ", x.slice(12, 260));
} catch (e) { bad++; say("FAILED", String(e.stack ?? e).slice(0, 600)); }
await app.stop(); say(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
