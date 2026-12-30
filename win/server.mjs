// DCMM's own server, asked by the real program from a real Windows, as two people would. What is written there is
// about a file that GameBanana does not have, and is taken back at the end.
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { game, pc, root, sleep, start, vpk } from "./driver.mjs";
const say = (...a) => console.log(...a); const fails = []; const expect = (ok, what) => { say(ok ? "ok  " : "FAIL", what); if (!ok) fails.push(what); };
const need = (r) => { if (r.error) throw new Error(JSON.stringify(r.error)); return r.ok; };
const FILE = 3_999_000_000 + Math.floor(Date.now() / 1000) % 900_000; const about = { file: FILE, model: "Mod", itemId: FILE, modName: "A trial of DCMM", fileName: "trial.zip" };
const commons = { asked: true, reports: true, files: true }; const deadlock = game("Deadlock");
let app; const seen = async () => { for (let i = 0; i < 60; i++) { const s = await app.invoke("commons_state"); if (s.ok?.server) return s.ok.server; await sleep(1000); } return null; };
const timed = async (f) => { const t = Date.now(); const r = await f(); return [r, Date.now() - t]; };
const about_lists = () => app.log().split("\n").filter((x) => /shared lists|\]\[ERROR\]|panic/i.test(x)).map((x) => x.slice(12, 240));
try {
  const A = pc("A", { gamePath: deadlock, commons }), B = pc("B", { gamePath: deadlock, commons });
  app = await start(A); const version = need(await app.invoke("bootstrap")).version; say("version", version);
  say("server:", await seen()); await app.page.screenshot({ path: "a.png" }).catch(() => {});
  let [votes, ms] = await timed(() => app.invoke("commons_votes", { files: [FILE] })); say(`votes before (${ms} ms):`, JSON.stringify(votes));
  let told = need(await app.invoke("commons_say", { about, kind: "crash" })); say("A says it crashes:", JSON.stringify(told).slice(0, 300)); expect(told.votes.crash === 1, "one voice");
  told = need(await app.invoke("commons_say", { about, kind: "crash" })); expect(told.votes.crash === 1, "the same person twice is one voice");
  told = need(await app.invoke("commons_say", { about, kind: "looks" })); say("A changes it:", JSON.stringify(told.votes)); expect(told.votes.crash === 0 && told.votes.looks === 1, "another answer takes the place of the first");
  let shared = null; const four = !(await app.invoke("crosshairs_shared", { order: "new", page: 1 })).error?.toString().includes("not found");
  if (four) { const list = await app.invoke("crosshairs_shared", { order: "new", page: 1 }); say("crosshairs there:", list.ok?.crosshairs.length ?? JSON.stringify(list.error)); const view = need(await app.invoke("crosshair_view")); const c = { ...(view.crosshair ?? view.current ?? view.saved), gap: 13, width: 3, height: 17, red: 12, green: 200, blue: FILE % 256 };
    const r = await app.invoke("crosshair_share", { crosshair: c }); say("A shares one:", JSON.stringify(r)); shared = r.ok?.id ?? null; expect(shared !== null, "shared"); }
  say(about_lists().slice(-12).join("\n")); say("ended with", await app.stop());
  app = await start(B); await seen(); told = need(await app.invoke("commons_say", { about, kind: "looks" })); say("B says the same:", JSON.stringify(told.votes)); expect(told.votes.looks === 2, "two people are two voices");
  // A file nobody knows, under a name that says nothing.
  mkdirSync(join(root, "in"), { recursive: true }); const f = join(root, "in", "pak01_dir.vpk"); writeFileSync(f, vpk("sounds", `t${FILE}`, "vsnd_c", Buffer.from(String(FILE))));
  need(await app.invoke("add_local_mod", { request: { archive: null, parts: [{ label: "pak01_dir.vpk", path: f }], name: "From a friend", category: null, hero: null, thumbnail: null, description: null, separate: false } }));
  const known = await app.invoke("commons_recognize", { ids: need(await app.invoke("bootstrap")).library.mods.map((m) => m.id) }); say("recognize:", JSON.stringify(known));
  if (shared !== null) { say("B likes it:", JSON.stringify(await app.invoke("crosshair_like", { id: shared, on: true }))); const mine = await app.invoke("crosshair_take_back", { id: shared }); expect(!!mine.error, `B cannot take it back: ${mine.error?.message}`); }
  say("B takes back:", JSON.stringify(need(await app.invoke("commons_take_back")))); say(about_lists().slice(-10).join("\n")); await app.stop();
  app = await start(A); await seen(); if (shared !== null) { const l = need(await app.invoke("crosshairs_shared", { order: "liked", page: 1 })).crosshairs.find((c) => c.id === shared); expect(l?.likes === 1 && l.mine, "one like, and it is A's own"); need(await app.invoke("crosshair_take_back", { id: shared })); }
  need(await app.invoke("commons_take_back")); await sleep(1500);
  votes = need(await app.invoke("commons_votes", { files: [FILE] })); say("after both took it back:", JSON.stringify(votes)); const odd = about_lists().filter((x) => /ERROR|panic/i.test(x)); expect(odd.length === 0, `no error in the log ${odd.join(" ")}`);
} catch (e) { say("FAILED", String(e.stack ?? e).slice(0, 700)); fails.push("stopped"); try { say(about_lists().slice(-12).join("\n")); } catch {} }
await app?.stop(); say(fails.length ? `${fails.length} problem(s)` : "all fine"); process.exit(0);
