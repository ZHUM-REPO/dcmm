// The whole server, asked the way DCMM asks it.

import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { KEPT_DAYS } from "../src/broken.js";
import { UNLIKED_KEPT, VALUES } from "../src/crosshairs.js";
import server from "../src/index.js";
import { today } from "../src/tables.js";
import { d1 } from "./d1.js";

let env;
beforeEach(() => {
  env = { DB: d1() };
});

const ask = async (method, path, sent, headers = {}) => {
  const request = new Request(`https://dcmm.example.workers.dev${path}`, { method, headers, ...(sent === undefined ? {} : { body: typeof sent === "string" ? sent : JSON.stringify(sent) }) });
  const response = await server.fetch(request, env);
  const type = response.headers.get("content-type");
  return { status: response.status, headers: response.headers, body: type.startsWith("application/json") ? await response.json() : await response.text() };
};
const get = (path) => ask("GET", path);
const post = (path, sent) => ask("POST", path, sent);
/** A scrambled number as DCMM makes them. */
const by = (n) => `${String(n).padStart(4, "0")}AAAAAAAAAAAAAAAAAA`;
const vote = (n, file, kind, build = 500) => post("/v1/broken", { model: "Mod", mod: 77, file, kind, build, by: by(n) });

test("reports are counted once for each copy of DCMM, can be changed and taken back", async () => {
  assert.deepEqual((await vote(1, 10, "crash")).body, { files: { 10: { crash: 1 } } }, "the answer is the new count");
  for (const [n, kind] of [[2, "crash"], [3, "looks"], [3, "looks"]]) assert.equal((await vote(n, 10, kind)).status, 200);
  await vote(1, 11, "sound");
  assert.deepEqual((await get("/v1/broken?files=10,11,12&build=500")).body, { files: { 10: { crash: 2, looks: 1 }, 11: { sound: 1 } } });
  await vote(2, 10, "nothing");
  await vote(1, 10, null);
  assert.deepEqual((await get("/v1/broken?files=10&build=500")).body, { files: { 10: { looks: 1, nothing: 1 } } });
});

test("\"it works\" counts for one version of the game, what is broken for all, and old votes for none", async () => {
  await vote(1, 10, "works", 500);
  await vote(2, 10, "crash", 400);
  assert.deepEqual((await get("/v1/broken?files=10&build=500")).body.files[10], { works: 1, crash: 1 });
  assert.deepEqual((await get("/v1/broken?files=10&build=501")).body.files[10], { crash: 1 });
  await env.DB.prepare("UPDATE broken SET day = ? WHERE by = ?").bind(today() - KEPT_DAYS, by(2)).run();
  assert.deepEqual((await get("/v1/broken?files=10&build=501")).body.files, {});
  await server.scheduled({}, env);
  assert.equal((await env.DB.prepare("SELECT COUNT(*) AS n FROM broken").first()).n, 1, "the old one is deleted");
});

test("a file is known by its checksum once somebody noted it, the best known mod first", async () => {
  const [a, b, c] = ["a", "b", "c"].map((letter) => letter.repeat(64));
  assert.deepEqual((await post("/v1/files", { files: [{ print: a, model: "Mod", mod: 5, file: 50 }, { print: b, model: "Sound", mod: 6, file: 60 }] })).body, { ok: true });
  for (let i = 0; i < 2; i++) await post("/v1/files", { files: [{ print: a, model: "Mod", mod: 7, file: 70 }] });
  const { found } = (await post("/v1/files/find", { prints: [a, b, c, a] })).body;
  assert.deepEqual(found, { [a]: [{ model: "Mod", mod: 7, file: 70, seen: 2 }, { model: "Mod", mod: 5, file: 50, seen: 1 }], [b]: [{ model: "Sound", mod: 6, file: 60, seen: 1 }] });
});

const values = (change = {}) => VALUES.map(([name, least, most]) => change[name] ?? (least < 0 ? 0 : Math.min(most, least + 1)));

test("crosshairs are shared once, liked once, and taken back by whoever shared them", async () => {
  const first = (await post("/v1/crosshairs", { values: values(), by: by(1) })).body;
  assert.deepEqual(first, { id: 1, new: true });
  assert.deepEqual((await post("/v1/crosshairs", { values: values(), by: by(2) })).body, { id: 1, new: false }, "the same one");
  await post("/v1/crosshairs", { values: values({ gap: 3.14159 }), by: by(2) });
  // As far as the game's own menu goes.
  assert.equal((await post("/v1/crosshairs", { values: values({ gap: -40, pipOutlineGap: 100, dotOutlineGap: 100, dotSize: 100 }), by: by(3) })).body.new, true);
  assert.equal((await post("/v1/crosshairs/3/remove", { by: by(3) })).status, 200);
  for (const n of [1, 2, 2]) await post("/v1/crosshairs/1/like", { by: by(n), on: true });
  assert.deepEqual((await post("/v1/crosshairs/1/like", { by: by(1), on: false })).body, { likes: 1 });
  const liked = (await get("/v1/crosshairs?sort=liked")).body;
  assert.deepEqual(liked.crosshairs.map((c) => [c.id, c.likes, c.values[0]]), [[1, 1, 0], [2, 0, 3.14]]);
  assert.equal(liked.more, false);
  assert.deepEqual((await get("/v1/crosshairs?sort=new")).body.crosshairs.map((c) => c.id), [2, 1]);
  assert.equal((await post("/v1/crosshairs/1/remove", { by: by(2) })).status, 404, "not theirs");
  assert.deepEqual((await post("/v1/crosshairs/1/remove", { by: by(1) })).body, { ok: true });
  assert.equal((await post("/v1/crosshairs/1/like", { by: by(1), on: true })).status, 404);
  assert.equal((await env.DB.prepare("SELECT COUNT(*) AS n FROM likes").first()).n, 0);
});

test("pages of crosshairs, and what goes when there are far too many", async () => {
  for (let i = 0; i < 35; i++) assert.equal((await post("/v1/crosshairs", { values: values({ gap: i }), by: by(i) })).status, 200);
  const [one, two, three] = await Promise.all([1, 2, 3].map(async (n) => (await get(`/v1/crosshairs?sort=new&page=${n}`)).body));
  assert.deepEqual([one.crosshairs.length, one.more, two.crosshairs.length, two.more, three.crosshairs.length], [30, true, 5, false, 0]);
  await post("/v1/crosshairs/1/like", { by: by(1), on: true });
  await env.DB.prepare("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?) INSERT INTO crosshairs (look, by, day) SELECT 'flood ' || i, 'x', 1 FROM n").bind(UNLIKED_KEPT).run();
  const { log } = console;
  console.log = () => {};
  await server.scheduled({}, env);
  console.log = log;
  const left = await env.DB.prepare("SELECT COUNT(*) AS n, MIN(id) AS first FROM crosshairs").first();
  assert.deepEqual({ ...left }, { n: UNLIKED_KEPT + 1, first: 1 }, "the liked one stays, the newest of the others too");
});

test("a hundred files at once are one statement with few values", async () => {
  const most = [];
  const { prepare } = env.DB;
  env.DB = { ...env.DB, prepare: (sql) => ({ ...prepare(sql), bind: (...v) => (most.push(v.length), prepare(sql).bind(...v)) }) };
  const prints = Array.from({ length: 100 }, (_, i) => i.toString(16).padStart(64, "0"));
  assert.equal((await post("/v1/files", { files: prints.slice(0, 50).map((print, i) => ({ print, model: "Mod", mod: 1, file: i + 1 })) })).status, 200);
  assert.equal(Object.keys((await post("/v1/files/find", { prints })).body.found).length, 50);
  assert.equal((await get(`/v1/broken?build=1&files=${prints.map((_, i) => i + 1).join(",")}`)).status, 200);
  assert.ok(Math.max(...most) <= 4, String(most));
});

test("what DCMM would not send is refused, and nothing is kept of it", async () => {
  const wrong = [
    ["/v1/broken", { model: "Mod", mod: 1, file: 1, build: 1, kind: "crash", by: "me" }],
    ["/v1/broken", { model: "Mod", mod: 1, file: 1, build: 1, kind: "constructor", by: by(1) }],
    ["/v1/broken", { model: "Skin", mod: 1, file: 1, build: 1, kind: "crash", by: by(1) }],
    ["/v1/broken", { model: "Mod", mod: "1; DROP TABLE broken", file: 1, build: 1, kind: "crash", by: by(1) }],
    ["/v1/broken", { model: "Mod", mod: 1, file: 1.5, build: 1, kind: "crash", by: by(1) }],
    ["/v1/broken", []],
    ["/v1/broken", "{"],
    ["/v1/files", { files: [] }],
    ["/v1/files", { files: [{ print: "A".repeat(64), model: "Mod", mod: 1, file: 1 }] }],
    ["/v1/files", { files: Array(51).fill({ print: "a".repeat(64), model: "Mod", mod: 1, file: 1 }) }],
    ["/v1/files/find", { prints: "a".repeat(64) }],
    ["/v1/crosshairs", { values: values().slice(1), by: by(1) }],
    ["/v1/crosshairs", { values: values({ red: 300 }), by: by(1) }],
    ["/v1/crosshairs", { values: values({ red: 1.5 }), by: by(1) }],
    ["/v1/crosshairs", { values: values({ gap: "1" }), by: by(1) }],
    ["/v1/crosshairs", { values: values({ gap: null }).map((v, i) => (i === 0 ? null : v)), by: by(1) }],
    ["/v1/crosshairs/1/like", { by: by(1), on: 1 }],
  ];
  for (const [path, sent] of wrong) {
    const { status, body } = await post(path, sent);
    assert.equal(status, 400, `${path} ${JSON.stringify(sent).slice(0, 80)}`);
    assert.ok(body.error.length > 5);
  }
  assert.equal((await post("/v1/files/find", `{"prints":["${"a".repeat(20_000)}"]}`)).status, 413);
  for (const path of ["/v1/broken?files=&build=1", "/v1/broken?files=1&build=x", "/v1/broken?files=1,a&build=1", "/v1/crosshairs?page=0", "/v1/crosshairs?page=5000"]) assert.equal((await get(path)).status, 400, path);
  for (const path of ["/v2", "/v1/other", "/v1/crosshairs/1/steal"]) assert.equal((await get(path)).status, 404, path);
  assert.equal((await post("/v1/toString", {})).status, 404);
  assert.equal((await ask("DELETE", "/v1/broken")).status, 405);
  // The tables exist after the first good request, and are empty.
  await get("/v1/crosshairs");
  for (const table of ["broken", "files", "crosshairs", "likes"]) assert.equal((await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table}`).first()).n, 0, table);
});

test("too many requests from one place are refused, and which place it was is kept nowhere", async () => {
  const asked = [];
  const limit = (most) => ({ limit: async ({ key }) => ({ success: asked.push(key) <= most }) });
  env.WRITES = limit(2);
  const send = (n) => ask("POST", "/v1/broken", { model: "Mod", mod: 1, file: 1, build: 1, kind: "crash", by: by(n) }, { "cf-connecting-ip": "203.0.113.9" });
  assert.deepEqual([(await send(1)).status, (await send(2)).status, (await send(3)).status], [200, 200, 429]);
  assert.deepEqual(asked, Array(3).fill("203.0.113.9"));
  const kept = JSON.stringify((await env.DB.prepare("SELECT * FROM broken").all()).results);
  assert.ok(!kept.includes("203.0.113.9"), kept);
});

test("a database that is down is said without details, and the next request tries again", async (t) => {
  const good = env.DB;
  let down = true;
  env.DB = { prepare: good.prepare, batch: (all) => (down ? Promise.reject(new Error("D1 is down at secret-place")) : good.batch(all)) };
  const errors = t.mock.method(console, "error", () => {});
  const { status, body } = await get("/v1/crosshairs");
  assert.deepEqual([status, body.error], [500, "The server had a problem. DCMM goes on without it."]);
  assert.match(errors.mock.calls[0].arguments[0], /GET \/v1\/crosshairs: Error: D1 is down/);
  down = false;
  assert.equal((await get("/v1/crosshairs")).status, 200);
});

test("the page says what is kept; answers may be kept for a moment, votes never", async () => {
  const page = await get("/");
  assert.match(page.body, /What it does not keep/);
  assert.equal((await get("/v1")).body.dcmm, 1);
  assert.equal((await get("/v1/broken?files=1&build=1")).headers.get("cache-control"), "public, max-age=300");
  assert.equal((await vote(1, 1, "crash")).headers.get("cache-control"), "no-store");
});
