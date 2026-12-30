// The mods go to another real drive and back, and every way of packing an archive, on a real Windows.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join, sep } from "node:path";
import { game, pc, root, sleep, start, vpk } from "./driver.mjs";
const say = (...a) => console.log(...a); const fails = []; const expect = (ok, what) => { say(ok ? "ok  " : "FAIL", what); if (!ok) fails.push(what); };
const need = (r) => { if (r.error) throw new Error(JSON.stringify(r.error)); return r.ok; };
const short = (s) => String(s).replaceAll(root, "~").replaceAll("\\", "/");
const other = "C:\\dcmm other drive"; rmSync(other, { recursive: true, force: true }); mkdirSync(other, { recursive: true });
const deadlock = game("Deadlock"), dir = pc("A", { gamePath: deadlock }), data = join(dir, "dcmm-data"), addons = join(deadlock, "game/citadel/addons"), inn = join(root, "in"); mkdirSync(inn, { recursive: true });
const files = (d) => existsSync(d) ? readdirSync(d, { recursive: true, withFileTypes: true }).filter((f) => f.isFile()).map((f) => join(f.parentPath, f.name)) : [];
const sums = (d) => files(d).filter((f) => f.endsWith(".vpk")).map((f) => `${f.split(sep).pop()} ${createHash("sha256").update(readFileSync(f)).digest("hex").slice(0, 8)}`).sort();
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const add = (name, archive, parts = []) => app.invoke("add_local_mod", { request: { archive, parts, name, category: null, hero: null, thumbnail: null, description: null, separate: false } });
let app;
try {
  say("drives:", root.slice(0, 2), "and", other.slice(0, 2)); expect(statSync(root).dev !== statSync(other).dev, "they are two drives");
  app = await start(dir);
  for (const n of ["One", "Two"]) { const f = join(inn, `${n}_dir.vpk`); writeFileSync(f, vpk("sounds", n.toLowerCase(), "vsnd_c", Buffer.alloc(3_000_000, n))); need(await add(n, null, [{ label: `${n}_dir.vpk`, path: f }])); }
  need(await app.invoke("apply_mods", { force: true })); const before = sums(join(data, "mods")), ingame = sums(addons); say("links of a file in the game:", statSync(join(addons, "pak01_dir.vpk")).nlink);
  say("moved:", short(JSON.stringify(need(await app.invoke("storage_move", { folder: other })))));
  expect(same(sums(other), before) && sums(join(data, "mods")).length === 0, "both mods are on the other drive, unchanged, and no longer here");
  need(await app.invoke("apply_mods", { force: true })); expect(same(sums(addons), ingame), "the game has the same files"); say("links now:", statSync(join(addons, "pak01_dir.vpk")).nlink);
  let lib = need(await app.invoke("bootstrap")).library; need(await app.invoke("remove_mod", { id: lib.mods[0].id })); need(await app.invoke("apply_mods", { force: true })); expect(sums(addons).length === 1 && sums(other).length === 1, "removing one works from there");
  say("ended with", await app.stop()); app = await start(dir); lib = need(await app.invoke("bootstrap")).library; expect(lib.mods.length === 1 && lib.missing.length === 0 && lib.deploy.inSync, "a new start finds the other");
  say("moved back:", short(JSON.stringify(need(await app.invoke("storage_move", { folder: null }))))); expect(sums(join(data, "mods")).length === 1 && sums(other).length === 0, "back again, and nothing left there");
  // Archives.
  const src = join(root, "src"); rmSync(src, { recursive: true, force: true }); mkdirSync(join(src, "sub"), { recursive: true });
  writeFileSync(join(src, "haze_dir.vpk"), vpk("models", "a", "vmdl_c", Buffer.from("the same words again and again. ".repeat(400)))); writeFileSync(join(src, "sub", "abráms ñ 日本_dir.vpk"), vpk("models", "b", "vmdl_c", Buffer.alloc(9000, "b"))); writeFileSync(join(src, "readme.txt"), "hi");
  const seven = (out, ...a) => { rmSync(out, { force: true }); execFileSync("7z", ["a", ...a, out, "."], { cwd: src, stdio: "ignore" }); return out; };
  const packs = [["zip", "Copy"], ["zip", "Deflate"], ["zip", "Deflate64"], ["zip", "BZip2"], ["zip", "LZMA"], ["zip", "PPMd"], ["7z", "Copy"], ["7z", "LZMA"], ["7z", "LZMA2"], ["7z", "PPMd"], ["7z", "BZip2"], ["7z", "Deflate"], ["7z", "Deflate64"]].map(([k, m]) => [`${k} ${m}`, seven(join(inn, `${k}-${m}.${k}`), `-t${k}`, k === "zip" ? `-mm=${m}` : `-m0=${m}`)]);
  packs.push(["zip with a password", seven(join(inn, "locked.zip"), "-tzip", "-psecret", "-mem=AES256")], ["7z with a password", seven(join(inn, "locked.7z"), "-t7z", "-psecret", "-mhe=on")]);
  const half = join(inn, "half.zip"); writeFileSync(half, readFileSync(packs[1][1]).subarray(0, 900)); packs.push(["half a zip", half]);
  const outer = join(root, "outer"); rmSync(outer, { recursive: true, force: true }); mkdirSync(outer); for (const n of ["Red", "Blue v1.2"]) writeFileSync(join(outer, `${n}.zip`), readFileSync(packs[1][1])); const nest = join(inn, "nested.zip"); rmSync(nest, { force: true }); execFileSync("7z", ["a", nest, "."], { cwd: outer, stdio: "ignore" }); packs.push(["zips in a zip", nest]);
  for (const [what, file] of packs) { const r = await add(what, file); const l = need(await app.invoke("bootstrap")).library; const m = l.mods.find((x) => x.name === what);
    say(`  ${what}: ${r.error ? `ERROR ${short(r.error.message)}` : r.ok.errors.length ? short(r.ok.errors[0]) : m.units.map((u) => `${u.label}${u.enabled ? "" : " (off)"}`).join(", ")}`); }
  const odd = app.log().split("\n").filter((x) => /\]\[ERROR\]|panic/i.test(x)); expect(odd.length === 0, `no error in the log ${odd.slice(0, 3).map(short).join(" ")}`);
} catch (e) { say("FAILED", short(e.stack ?? e).slice(0, 700)); fails.push("stopped"); }
await app?.stop(); say(fails.length ? `${fails.length} problem(s)` : "all fine"); process.exit(0);
