// Which mods are NSFW: does the page of a mod, from which the library takes its mark, say the same as the store's list? And
// the list in the Mods Library, with the real program. Only numbers of mods are written down here, nothing is downloaded.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, root, sleep, start, vpk } from "./driver.mjs";
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const need = async (promise, what) => { const r = await promise; if (r.error) throw new Error(`${what}: ${JSON.stringify(r.error).slice(0, 300)}`); return r.ok; };
const g = game("Deadlock"); const dir = pc("Nsfw", { gamePath: g }); const app = await start(dir); mkdirSync(join(root, "in"), { recursive: true });
try {
  const marked = [], plain = [];
  for (let page = 1; page <= 4; page++) {
    const { records } = await need(app.invoke("gb_list", { query: { model: "Mod", page, perPage: 50, sort: "newest", categoryId: null, search: null } }), "list");
    for (const m of records) (m.nsfw ? marked : plain).push(m.id);
  }
  ok("the store's list has both kinds", marked.length > 0 && plain.length > 0, `${marked.length} marked, ${plain.length} not`);
  for (const id of marked.slice(0, 8)) ok(`${id}: marked on its page as well`, (await need(app.invoke("gb_details", { model: "Mod", id }), `page ${id}`)).nsfw === true);
  for (const id of plain.slice(0, 5)) ok(`${id}: not marked there either`, (await need(app.invoke("gb_details", { model: "Mod", id }), `page ${id}`)).nsfw === false);
  // Three mods from files: nobody marks those, so only a name can say it.
  for (const name of ["Plain One", "Statue NSFW", "Plain Two"]) {
    const f = join(root, "in", `${name}_dir.vpk`); writeFileSync(f, vpk("sounds", name.toLowerCase().replaceAll(" ", "_"), "vsnd_c", Buffer.alloc(9000, name[0])));
    await need(app.invoke("add_local_mod", { request: { archive: null, parts: [{ label: name, path: f }], fonts: [], name, separate: false, link: null } }), `add ${name}`);
  }
  const { library } = await need(app.invoke("bootstrap"), "library"); const said = library.mods.filter((m) => library.nsfwByName.includes(m.id)).map((m) => m.name);
  ok("the core names the one", said.join() === "Statue NSFW", said.join());
  await app.page.reload(); await app.until("return !!document.querySelector('nav')", "the page"); await sleep(1500);
  await app.clickText("nav button", "Mods Library"); await sleep(1200); const cards = () => app.exec("return [...document.querySelectorAll('.mod-card .mod-name')].map((e) => e.innerText.trim())");
  ok("all three are listed", (await cards()).length === 3, (await cards()).join(", "));
  const choose = async (label) => { await app.page.locator(".toolbar .nsfw-list > button").click(); await app.page.locator(`.nsfw-list [role=menuitemradio]:has-text("${label}")`).click(); await sleep(400); return (await cards()).join(", "); };
  const only = await choose("NSFW Only"); ok("alone", only === "Statue NSFW", only);
  const hidden = await choose("NSFW Hidden"); ok("left out", hidden === "Plain One, Plain Two" || hidden === "Plain Two, Plain One", hidden);
  const after = (await need(app.invoke("bootstrap"), "library")).library; ok("every mod is still installed, and in the game", after.mods.length === 3 && after.deploy.deployed === library.deploy.deployed && after.deploy.inSync, JSON.stringify(after.deploy));
  await app.stop(); console.log("     closed in", app.ended);
  // As if they had come from pages of the store, and without the mark, like the ones that were installed so far.
  const file = join(dir, "dcmm-data", "library.json"); const lib = JSON.parse(readFileSync(file, "utf8")); const list = lib.mods ?? lib; const ids = [marked[0], marked.at(-1), plain[0]];
  list.forEach((m, i) => { m.nsfw = false; m.name = `Mod ${i}`; m.source = { type: "gameBanana", model: "Mod", itemId: ids[i], fileId: 1, fileName: "a.zip", fileAdded: 1, profileUrl: `https://gamebanana.com/mods/${ids[i]}` }; }); writeFileSync(file, JSON.stringify(lib));
  const again = await start(dir); const found = await need(again.invoke("check_updates"), "updates"); ok("the search for updates marks the installed ones", found.library.mods.map((m) => m.nsfw).join() === "true,true,false", `${found.library.mods.map((m) => m.nsfw).join()}; ${found.checked} looked at, ${found.failed} failed`);
  console.log(again.log().split("\n").filter((x) => /NSFW mark|marked as NSFW|refused/.test(x)).map((x) => `  | ${x.slice(12, 220)}`).slice(-8).join("\n")); await again.stop();
  console.log(readFileSync(join(dir, "dcmm-data", "logs", "dcmm.log"), "utf8").split("\n").filter((x) => /\]\[ERROR\]|NSFW/.test(x)).map((x) => `  | ${x.slice(12, 220)}`).slice(0, 12).join("\n"));
} catch (e) { bad++; console.log("FAILED", String(e.stack ?? e).slice(0, 600)); }
console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
