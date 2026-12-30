// Your own choice what is NSFW, with the real program: with a right click, in a mod's window and in the store; the button that
// switches them off goes by it, and all of it is still so after a restart. Only numbers of mods are written down here.
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, root, sleep, start, vpk } from "./driver.mjs";
let bad = 0; const ok = (what, right, more = "") => { if (!right) bad++; console.log(`${right ? "ok  " : "FAIL"} ${what}${more ? `: ${more}` : ""}`); };
const need = async (promise, what) => { const r = await promise; if (r.error) throw new Error(`${what}: ${JSON.stringify(r.error).slice(0, 300)}`); return r.ok; };
const g = game("Deadlock"); const dir = pc("Mark", { gamePath: g }); let app = await start(dir); mkdirSync(join(root, "in"), { recursive: true });
const addons = join(g, "game", "citadel", "addons"); const inGame = () => (existsSync(addons) ? readdirSync(addons).filter((f) => f.endsWith("_dir.vpk")).length : 0);
const marksFile = join(dir, "dcmm-data", "store", "nsfw-marks.json"); const marks = () => (existsSync(marksFile) ? JSON.parse(readFileSync(marksFile, "utf8")) : null);
const lib = async () => (await need(app.invoke("bootstrap"), "library")).library;
const on = (l) => { const p = l.profiles.profiles.find((x) => x.id === l.profiles.active); return l.mods.filter((m) => p.entries.some((e) => e.modId === m.id && e.enabled)).map((m) => m.name).sort().join(", "); };
const open = async (label) => { await app.clickText("nav button", label); await sleep(1200); };
const button = () => app.exec("return [...document.querySelectorAll('.toolbar button')].map((b) => b.innerText.trim()).find((t) => /^(Dis|En)able NSFW/.test(t)) ?? ''");
const press = async (text) => { await app.page.locator(`.toolbar button:has-text("${text}")`).click(); await sleep(900); };
const right = async (name, item) => { await app.page.locator(`.mod-card:has(.mod-name:text-is("${name}"))`).click({ button: "right" }); await app.page.locator(`.context-menu [role=menuitem]:has-text("${item}")`).first().click(); await sleep(700); };
try {
  for (const name of ["Plain One", "Statue NSFW", "Plain Two"]) {
    const f = join(root, "in", `${name}_dir.vpk`); writeFileSync(f, vpk("sounds", name.toLowerCase().replaceAll(" ", "_"), "vsnd_c", Buffer.alloc(9000, name[0])));
    await need(app.invoke("add_local_mod", { request: { archive: null, parts: [{ label: name, path: f }], fonts: [], name, separate: false, link: null } }), `add ${name}`);
  }
  await app.page.reload(); await app.until("return !!document.querySelector('nav')", "the page"); await sleep(1500); await open("Mods Library");
  ok("one counts by its name", (await button()) === "Disable NSFW (1)", await button());
  await right("Plain One", "NSFW for me"); ok("a second one by a right click", (await button()) === "Disable NSFW (2)", await button());
  await press("Disable NSFW (2)"); let l = await lib(); ok("the button switches both off, in the game too", on(l) === "Plain Two" && inGame() === 1, `${on(l)}; ${inGame()} in the game`);
  await app.page.locator('.mod-card .mod-name:text-is("Statue NSFW")').click(); await sleep(600);
  ok("its window says so", (await app.exec("return document.querySelector('.nsfw-mark > button')?.innerText.trim()")) === "NSFW: yes");
  await app.page.locator(".nsfw-mark > button").click(); await app.page.locator('.nsfw-mark [role=menuitemradio]:has-text("Not NSFW for me")').click(); await sleep(600);
  ok("not for me", (await app.exec("return document.querySelector('.nsfw-mark > button')?.innerText.trim()")) === "NSFW for me: no"); await app.page.keyboard.press("Escape"); await sleep(400);
  const kept = marks(); ok("both are kept", kept && Object.values(kept).sort().join() === "false,true", JSON.stringify(Object.values(kept ?? {})));
  await app.stop(); console.log("     closed in", app.ended); app = await start(dir); await sleep(1500); await open("Mods Library");
  ok("after a restart the button still knows both", (await button()) === "Enable NSFW (2)", await button()); await press("Enable NSFW (2)"); l = await lib(); ok("and brings both back", on(l) === "Plain One, Plain Two, Statue NSFW" && inGame() === 3, `${on(l)}; ${inGame()} in the game`);
  ok("only yours counts now", (await button()) === "Disable NSFW (1)", await button());
  // In the store, before a mod is installed. Nothing is downloaded.
  const { records } = await need(app.invoke("gb_list", { query: { model: "Mod", page: 1, perPage: 24, sort: "newest", categoryId: null, search: null } }), "list"); const plain = records.find((m) => !m.nsfw && !m.nsfwLikely); const page = `Mod:${plain.id}`;
  await need(app.invoke("nsfw_mark", { key: page, nsfw: true }), "mark a page"); ok("a page of the store is kept under its number", marks()[page] === true && Object.keys(marks()).length === 3);
  await app.page.reload(); await app.until("return !!document.querySelector('nav')", "the page"); await sleep(1500); await open("Mods Store"); await app.until("return document.querySelectorAll('.mod-grid .mod-card').length > 5", "the store's mods"); await sleep(800);
  const veiled = await app.exec("return [...document.querySelectorAll('.mod-grid .mod-card')].filter((c) => c.querySelector('.mod-card-veil') && [...c.querySelectorAll('.flag-danger')].some((f) => f.title === 'You decided that it is')).length"); ok("its card is veiled, and says whose decision that is", veiled === 1, String(veiled));
  for (const key of ["../library", "nobody", "Mod:x"]) { const r = await app.invoke("nsfw_mark", { key, nsfw: true }); ok(`"${key}" is refused`, !!r.error, JSON.stringify(r.error ?? r.ok).slice(0, 90)); }
  await need(app.invoke("nsfw_marks_clear"), "take back"); ok("all taken back: neither the file nor its copy is left", !existsSync(marksFile) && !existsSync(marksFile.replace(".json", ".last.json")));
  await app.stop();
  console.log(readFileSync(join(dir, "dcmm-data", "logs", "dcmm.log"), "utf8").split("\n").filter((x) => /\]\[ERROR\]|NSFW/.test(x)).map((x) => `  | ${x.slice(12, 200)}`).slice(0, 24).join("\n"));
} catch (e) { bad++; console.log("FAILED", String(e.stack ?? e).slice(0, 600)); }
console.log(bad ? `${bad} problem(s)` : "all fine"); process.exit(0);
