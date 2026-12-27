// DCMM's server: three lists that people fill together without an account.
// Reports of broken mods, which mod a file belongs to, and crosshairs.
//
// It runs as a Cloudflare Worker with a D1 database, on the free plan. DCMM
// works without it: every list only adds something. Lists of numbers go into
// the database as one JSON text: a statement can hold 100 values at most.

import * as broken from "./broken.js";
import { Refusal } from "./checks.js";
import * as crosshairs from "./crosshairs.js";
import * as files from "./files.js";
import { about } from "./page.js";
import { tables, today } from "./tables.js";

const LONGEST = 16 * 1024;

const json = (body, status = 200, seconds = 0) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json; charset=utf-8", "cache-control": seconds ? `public, max-age=${seconds}` : "no-store", "x-content-type-options": "nosniff" },
  });

/** What was sent, if it is a small JSON object. */
async function body(request) {
  if (Number(request.headers.get("content-length") ?? 0) > LONGEST) throw new Refusal(413, "that is too much at once");
  const text = await request.text();
  if (text.length > LONGEST) throw new Refusal(413, "that is too much at once");
  let sent;
  try {
    sent = JSON.parse(text);
  } catch {
    throw new Refusal(400, "that is no JSON"); // quiet: the one who asked hears it
  }
  if (sent === null || typeof sent !== "object" || Array.isArray(sent)) throw new Refusal(400, "that is not what DCMM sends");
  return sent;
}

/** Nobody asks more often than DCMM does. */
async function within(limit, request) {
  if (!limit) return;
  const { success } = await limit.limit({ key: request.headers.get("cf-connecting-ip") ?? "unknown" });
  if (!success) throw new Refusal(429, "Too many requests in one minute. Try again in a moment.");
}

async function answer(request, env) {
  const { pathname, searchParams } = new URL(request.url);
  const path = pathname.replace(/\/+$/, "") || "/";
  const way = `${request.method} ${path.replace(/^\/v1\/crosshairs\/\d+\//, "/v1/crosshairs/:id/")}`;
  if (request.method === "GET") {
    await within(env.READS, request);
    if (path === "/") return new Response(about(), { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=3600" } });
    if (path === "/v1") return json({ dcmm: 1 }, 200, 300);
    if (way === "GET /v1/broken") return json(await broken.count(await tables(env.DB), searchParams), 200, 300);
    if (way === "GET /v1/crosshairs") return json(await crosshairs.page(await tables(env.DB), searchParams), 200, 60);
    throw new Refusal(404, "there is nothing here");
  }
  if (request.method !== "POST") throw new Refusal(405, "only GET and POST");
  // Asking which mod a file belongs to is a question, however long.
  await within(way === "POST /v1/files/find" ? env.READS : env.WRITES, request);
  const sent = await body(request);
  const id = Number(path.split("/")[3]);
  const ways = {
    "POST /v1/broken": (db) => broken.vote(db, sent),
    "POST /v1/files/find": (db) => files.find(db, sent),
    "POST /v1/files": (db) => files.note(db, sent),
    "POST /v1/crosshairs": (db) => crosshairs.add(db, sent),
    "POST /v1/crosshairs/:id/like": (db) => crosshairs.like(db, id, sent),
    "POST /v1/crosshairs/:id/remove": (db) => crosshairs.remove(db, id, sent),
  };
  if (!Object.hasOwn(ways, way)) throw new Refusal(404, "there is nothing here");
  return json(await ways[way](await tables(env.DB)));
}

export default {
  async fetch(request, env) {
    try {
      return await answer(request, env);
    } catch (error) {
      if (error instanceof Refusal) return json({ error: error.message }, error.status);
      // Neither who asked nor what was sent: only what broke.
      console.error(`${request.method} ${new URL(request.url).pathname}: ${error?.stack ?? error}`);
      return json({ error: "The server had a problem. DCMM goes on without it." }, 500);
    }
  },

  /** Once a day. */
  async scheduled(_event, env) {
    const db = await tables(env.DB);
    const { meta } = await db.prepare("DELETE FROM broken WHERE day <= ?").bind(today() - broken.KEPT_DAYS).run();
    console.log(`tidied: ${meta.changes} old report(s) of broken mods, ${await crosshairs.tidy(db)} crosshair(s) nobody liked`);
  },
};
