// The whole server, asked the way DCMM asks it.

import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { KEPT_DAYS } from "../src/broken.js";
import { PAGES, UNLIKED_KEPT, VALUES } from "../src/crosshairs.js";
import server, { connection } from "../src/index.js";
import { today } from "../src/tables.js";
import { lists } from "./object.js";

let env;
beforeEach((t) => {
  t.mock?.method(console, "log", () => {});
  env = { LISTS: lists() };
});

const ask = async (method, path, sent, headers = {}) => {
  const request = new Request(`https://dcmm.example.workers.dev${path}`, { method, headers: { ...(sent === undefined ? {} : { "content-type": "application/json" }), ...headers }, ...(sent === undefined ? {} : { body: typeof sent === "string" ? sent : JSON.stringify(sent) }) });
  const response = await server.fetch(request, env);
  const type = response.headers.get("content-type");
  return { status: response.status, headers: response.headers, body: type.startsWith("application/json") ? await response.json() : await response.text() };
};
const get = (path) => ask("GET", path);
const post = (path, sent) => ask("POST", path, sent);
/** What happens at the first request of a day. */
const tidied = async () => {
  env.LISTS.all("UPDATE tidied SET day = day - 1");
  env.LISTS.restart();
  assert.equal((await get("/v1/broken?files=1&build=1")).status, 200);
};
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
  env.LISTS.all("UPDATE broken SET day = ? WHERE by = ?", today() - KEPT_DAYS, by(2));
  assert.deepEqual((await get("/v1/broken?files=10&build=501")).body.files, {});
  await tidied();
  assert.equal(env.LISTS.all("SELECT COUNT(*) AS n FROM broken")[0].n, 1, "the old one is deleted");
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
  assert.equal(env.LISTS.all("SELECT COUNT(*) AS n FROM likes")[0].n, 0);
});

test("pages of crosshairs, and what goes when there are far too many", async () => {
  for (let i = 0; i < 35; i++) assert.equal((await post("/v1/crosshairs", { values: values({ gap: i }), by: by(i) })).status, 200);
  const [one, two, three] = await Promise.all([1, 2, 3].map(async (n) => (await get(`/v1/crosshairs?sort=new&page=${n}`)).body));
  assert.deepEqual([one.crosshairs.length, one.more, two.crosshairs.length, two.more, three.crosshairs.length], [30, true, 5, false, 0]);
  await post("/v1/crosshairs/1/like", { by: by(1), on: true });
  env.LISTS.all("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?) INSERT INTO crosshairs (look, by, day) SELECT '[' || i || ']', 'x', 1 FROM n", UNLIKED_KEPT);
  await tidied();
  const last = (await get(`/v1/crosshairs?sort=new&page=${PAGES}`)).body;
  assert.deepEqual([last.crosshairs.length, last.more], [30, false], "as far as it goes");
  const [left] = env.LISTS.all("SELECT COUNT(*) AS n, MIN(id) AS first FROM crosshairs");
  assert.deepEqual({ ...left }, { n: UNLIKED_KEPT + 1, first: 1 }, "the liked one stays, the newest of the others too");
});

test("a hundred files at once are one statement with few values", async () => {
  const most = [];
  const { sql } = env.LISTS.storage;
  env.LISTS.storage.sql = { exec: (text, ...values) => (most.push(values.length), sql.exec(text, ...values)) };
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
  assert.equal((await ask("POST", "/v1/files/find", "{}", { "content-length": "20000" })).status, 413, "before it is read");
  for (const path of ["/v1/broken?files=&build=1", "/v1/broken?files=1&build=x", "/v1/broken?files=1,a&build=1", "/v1/crosshairs?page=0", `/v1/crosshairs?page=${PAGES + 1}`]) assert.equal((await get(path)).status, 400, path);
  for (const path of ["/v2", "/v1/other", "/v1/crosshairs/1/steal"]) assert.equal((await get(path)).status, 404, path);
  assert.equal((await post("/v1/toString", {})).status, 404);
  assert.equal((await ask("DELETE", "/v1/broken")).status, 405);
  // The tables exist after the first good request, and are empty.
  await get("/v1/crosshairs");
  for (const table of ["broken", "files", "crosshairs", "likes"]) assert.equal(env.LISTS.all(`SELECT COUNT(*) AS n FROM ${table}`)[0].n, 0, table);
});

test("too many requests from one place are refused, and which place it was is kept nowhere", async () => {
  const asked = [];
  const limit = (most) => ({ limit: async ({ key }) => ({ success: asked.push(key) <= most }) });
  env.WRITES = limit(2);
  const send = (n) => ask("POST", "/v1/broken", { model: "Mod", mod: 1, file: 1, build: 1, kind: "crash", by: by(n) }, { "cf-connecting-ip": "203.0.113.9" });
  assert.deepEqual([(await send(1)).status, (await send(2)).status, (await send(3)).status], [200, 200, 429]);
  assert.deepEqual(asked, Array(3).fill("203.0.113.9"));
  const kept = JSON.stringify(env.LISTS.all("SELECT * FROM broken"));
  assert.ok(!kept.includes("203.0.113.9"), kept);
});

test("a connection counts as one, however many addresses it has", async () => {
  assert.equal(connection("203.0.113.9"), "203.0.113.9");
  for (const same of ["2001:db8:1:2:aaaa:bbbb:cccc:dddd", "2001:DB8:1:2::1", "2001:db8:1:2::"]) assert.equal(connection(same), "2001:db8:1:2", same);
  for (const [other, key] of [["2001:db8::1", "2001:db8:0:0"], ["::1", "0:0:0:0"], ["2001:db8:1:3::1", "2001:db8:1:3"], ["unknown", "unknown"]]) assert.equal(connection(other), key);
});

test("a website cannot make the browsers of its visitors say something", async () => {
  const vote = JSON.stringify({ model: "Mod", mod: 1, file: 1, build: 1, kind: "crash", by: by(1) });
  // What a browser sends for a page without asking first.
  for (const type of ["text/plain", "application/x-www-form-urlencoded", "multipart/form-data; boundary=x", ""]) assert.equal((await ask("POST", "/v1/broken", vote, { "content-type": type })).status, 415, type);
  const asked = await ask("OPTIONS", "/v1/broken", undefined, { origin: "https://elsewhere.example", "access-control-request-method": "POST" });
  assert.deepEqual([asked.status, asked.headers.get("access-control-allow-origin")], [405, null]);
  assert.equal((await ask("POST", "/v1/broken", vote, { "content-type": "application/json; charset=utf-8" })).status, 200);
});

test("a database that is down is said without details, and the next request tries again", async (t) => {
  const { storage } = env.LISTS;
  const { sql } = storage;
  storage.sql = {
    exec: () => {
      throw new Error("the disk of secret-place is broken");
    },
  };
  const errors = t.mock.method(console, "error", () => {});
  const { status, body } = await get("/v1/crosshairs");
  assert.deepEqual([status, body.error], [500, "The server had a problem. DCMM goes on without it."]);
  assert.match(errors.mock.calls[0].arguments[0], /GET \/v1\/crosshairs: Error: the disk of secret-place/);
  storage.sql = sql;
  env.LISTS.restart();
  assert.equal((await get("/v1/crosshairs")).status, 200);
});

test("an object that does not answer is the server's problem, not DCMM's", async (t) => {
  t.mock.method(console, "error", () => {});
  env.LISTS = { idFromName: () => "x", get: () => ({ fetch: async () => { throw new Error("gone"); } }) };
  assert.deepEqual([(await get("/v1/crosshairs")).status, (await get("/v1")).status], [500, 200]);
});

test("old things are taken away once a day, however often Cloudflare starts the object", async () => {
  const old = () => env.LISTS.all("INSERT INTO broken (file, by, model, mod, kind, build, day) VALUES (1, 'x', 1, 1, 1, 1, 1)");
  const left = () => env.LISTS.all("SELECT COUNT(*) AS n FROM broken")[0].n;
  await get("/v1/broken?files=1&build=1");
  old();
  env.LISTS.restart();
  await get("/v1/broken?files=1&build=1");
  assert.equal(left(), 1, "the same day");
  await tidied();
  assert.equal(left(), 0, "the next day");
});

test("the lists survive a restart, and get neither the address nor the headers of who asks", async () => {
  await vote(1, 10, "crash");
  env.LISTS.restart();
  const { get: object } = env.LISTS;
  const seen = [];
  env.LISTS.get = (id) => ({ fetch: (url, init) => (seen.push([url, Object.keys(init)]), object(id).fetch(url, init)) });
  assert.deepEqual((await ask("GET", "/v1/broken?files=10&build=500", undefined, { "cf-connecting-ip": "203.0.113.9", "user-agent": "me" })).body, { files: { 10: { crash: 1 } } });
  assert.deepEqual(seen, [["https://lists/v1/broken?files=10&build=500", ["method", "body"]]]);
});

test("the page says what is kept; answers may be kept for a moment, votes never", async () => {
  const page = await get("/");
  assert.match(page.body, /What it does not keep/);
  assert.match(page.headers.get("content-security-policy"), /default-src 'none'/);
  assert.equal((await get("/v1")).body.dcmm, 1);
  assert.equal((await get("/v1/broken?files=1&build=1")).headers.get("cache-control"), "public, max-age=300");
  assert.equal((await vote(1, 1, "crash")).headers.get("cache-control"), "no-store");
});
