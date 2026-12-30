// Two PCs and the real GameBanana: one downloads the three mods that are allowed for tests and shares its profile, the
// other one opens it through the window and has to end up with the same mods, in the same order, with the same files.
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { game, pc, sleep, start } from "./driver.mjs";
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const WANT = [["Sound", 88790, 1690104], ["Mod", 599927, 1854979], ["Mod", 610813, 1915008]].slice(0, process.argv[2] === "small" ? 1 : 3), N = WANT.length;
const files = (dir) => (existsSync(dir) ? readdirSync(dir, { recursive: true }).map(String).filter((f) => statSync(join(dir, f)).isFile()).sort().map((f) => `${f.replaceAll("\\", "/")} ${createHash("sha256").update(readFileSync(join(dir, f))).digest("hex").slice(0, 10)}`) : []);
const need = async (promise, what) => { const r = await promise; if (r.error) throw new Error(`${what}: ${JSON.stringify(r.error).slice(0, 300)}`); return r.ok; };
const finished = async (app, minutes = 6) => { for (let i = 0; i < minutes * 60; i++) { const list = await need(app.invoke("list_downloads"), "list"); if (list.length && list.every((d) => /done|failed|cancelled/.test(d.status))) return list; await sleep(1000); } return need(app.invoke("list_downloads"), "list"); };
const told = (list) => list.map((d) => `${d.fileName} ${d.status}${d.error ? ` (${d.error})` : ""}${d.note ? ` [${d.note}]` : ""} ${(d.total / 1e6).toFixed(1)} MB`).join("; ");
const odd = (app) => app.log().split("\n").filter((l) => /\]\[(ERROR|WARN)\]/.test(l)).map((l) => l.slice(12, 260));
const gameA = game("DeadlockA"), gameB = game("DeadlockB"); const dirA = pc("ShareA", { gamePath: gameA }), dirB = pc("ShareB", { gamePath: gameB });
let a = await start(dirA), b; let code = "", libA;
try {
  await a.clickText("nav button", "Mods Store"); let cards = 0; for (let i = 0; i < 60 && cards < 6; i++) { await sleep(1000); cards = await a.exec("return document.querySelectorAll('.mod-card').length"); }
  ok("the store shows mods", cards >= 6, `${cards} cards; first: ${await a.exec("return [...document.querySelectorAll('.mod-card')].slice(0, 3).map((c) => c.innerText.replace(/\\s+/g, ' ').slice(0, 70)).join(' | ')")}`);
  const pictures = await a.exec("return [...document.querySelectorAll('.mod-card img')].filter((i) => i.complete && i.naturalWidth > 0).length"); console.log("     pictures loaded:", pictures);
  // The page of a mod by its address in the search field.
  const search = a.page.locator('input[type="search"], input[placeholder*="earch"]').first(); await search.fill("https://gamebanana.com/mods/599927"); await search.press("Enter"); await sleep(6000);
  console.log("     by its address:", (await a.exec("return (document.querySelector('[role=dialog]')?.innerText ?? 'no window').replace(/\\s+/g, ' ').slice(0, 160)"))); await a.page.keyboard.press("Escape");
  for (const [model, id, fileId] of WANT) {
    const d = await need(a.invoke("gb_details", { model, id }), `page ${id}`); const f = d.files.find((x) => x.id === fileId);
    if (!f) { ok(`${d.name}: its file is still there`, false, d.files.map((x) => `${x.id} ${x.name}`).join(", ").slice(0, 300)); continue; }
    await need(a.invoke("download_mod", { request: { model, itemId: id, fileId, fileName: f.name, fileSize: f.size, fileAdded: f.dateAdded, name: d.name, author: d.author, category: d.rootCategory ?? d.category, hero: d.hero, thumbnail: d.thumbnail, images: d.images.slice(0, 6), description: d.shortDescription, version: f.archived ? null : d.version, nsfw: d.nsfw, replaceModId: null, replacesFile: null, fileLabel: f.description || null, useAfter: false, md5: f.md5, scan: f.scan } }), `download ${id}`);
  }
  const list = await finished(a); ok("A has them all", list.length === N && list.every((d) => d.status === "done"), told(list));
  await need(a.invoke("set_mods_enabled", { enabled: true }), "mods on"); await sleep(2500);
  libA = (await need(a.invoke("bootstrap"), "A")).library; console.log("     A:", libA.mods.map((m) => `${m.name}: ${m.files.length} file(s)`).join("; "), "| addons:", files(join(gameA, "game/citadel/addons")).length);
  const shared = await need(a.invoke("share_profile", { id: libA.profiles.active ?? libA.profiles.find?.((p) => p.active)?.id ?? libA.activeProfile }), "share"); code = shared.code; ok("A's profile has a code", shared.mods === N && code.startsWith("DCMM1."), `${shared.mods} mods, ${code.length} characters`);
} catch (e) { bad++; console.log("FAILED at A:", String(e.stack ?? e).slice(0, 500)); if (libA) console.log(Object.keys(libA).join(" "), JSON.stringify(libA.profiles).slice(0, 300)); }
console.log("  A's log:", odd(a).slice(0, 10).join("\n    ") || "nothing odd"); await a.stop();
if (code) {
  b = await start(dirB);
  try {
    const p = b.page; await p.click(".profile-button"); await p.click('.menu button:has-text("Import a shared profile")'); const dialog = p.locator('.modal:has-text("Import a shared profile")');
    await dialog.locator("textarea").fill(code); await dialog.locator('button:has-text("Continue")').click(); await dialog.locator(".share-mods li").first().waitFor({ timeout: 15_000 });
    const rows = await dialog.locator(".share-mods li").allInnerTexts(); ok("B sees what is in it", rows.length === N && rows.every((r) => r.includes("to download")), rows.join(" | ").replace(/\s+/g, " "));
    await dialog.locator('input[aria-label="Name of the new profile"]').fill("From A"); await dialog.locator('button:has-text("Import")').click(); const done = p.locator('.modal:has-text("Profile imported")'); await done.waitFor({ timeout: 60_000 }); console.log("     B says:", (await done.innerText()).replace(/\s+/g, " ").slice(0, 300)); await done.locator('button:has-text("Done")').click();
    const list = await finished(b); ok("B has them all", list.length === N && list.every((d) => d.status === "done"), told(list)); await need(b.invoke("set_mods_enabled", { enabled: true }), "mods on"); await sleep(3000);
    const libB = (await need(b.invoke("bootstrap"), "B")).library; const names = (l) => l.mods.map((m) => m.name).sort().join("; "); ok("the same mods", names(libA) === names(libB), names(libB));
    const [fa, fb] = [files(join(gameA, "game/citadel/addons")), files(join(gameB, "game/citadel/addons"))].map((l) => l.filter((f) => !f.startsWith(".dcmm-deploy"))); ok("the same files in the game, in the same order", fa.length > 0 && JSON.stringify(fa) === JSON.stringify(fb), `${fa.length} and ${fb.length}${JSON.stringify(fa) === JSON.stringify(fb) ? "" : `\n     A ${fa.join(", ")}\n     B ${fb.join(", ")}`}`);
    const [ga, gb] = [gameA, gameB].map((g) => readFileSync(join(g, "game/citadel/gameinfo.gi"), "utf8")); ok("in the same gameinfo.gi", ga === gb, ga === gb ? "" : `\n     A ${JSON.stringify(ga)}\n     B ${JSON.stringify(gb)}`);
    const again = await need(b.invoke("check_updates"), "updates"); console.log("     updates found:", JSON.stringify(again).slice(0, 200));
  } catch (e) { bad++; console.log("FAILED at B:", String(e.stack ?? e).slice(0, 600), "\n   window:", await b.exec("return document.body.innerText.replace(/\\s+/g, ' ').slice(0, 400)").catch(() => "")); }
  console.log("  B's log:", odd(b).slice(0, 10).join("\n    ") || "nothing odd"); await b.stop();
}
console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
