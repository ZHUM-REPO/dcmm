// DCMM's server: three lists that people fill together without an account.
// Reports of broken mods, which mod a file belongs to, and crosshairs.
//
// It runs as a Cloudflare Worker on the free plan. What comes in is counted
// here and answered by one object that holds the lists (`Lists`). DCMM works
// without the server: every list only adds something.

import { Refusal } from "./checks.js";
import { json, refused } from "./json.js";
import { LONGEST, Lists } from "./lists.js";
import { about } from "./page.js";

export { Lists };

/** Nobody asks more often than DCMM does. */
async function within(limit, request) {
  if (!limit) return;
  const { success } = await limit.limit({ key: request.headers.get("cf-connecting-ip") ?? "unknown" });
  if (!success) throw new Refusal(429, "Too many requests in one minute. Try again in a moment.");
}

/** What was sent, unless it says itself that it is far more than DCMM sends. */
async function body(request) {
  if (request.method === "GET") return undefined;
  if (Number(request.headers.get("content-length") ?? 0) > LONGEST) throw new Refusal(413, "that is too much at once");
  return request.text();
}

async function answer(request, env) {
  const { pathname, search } = new URL(request.url);
  const path = pathname.replace(/\/+$/, "") || "/";
  if (request.method !== "GET" && request.method !== "POST") throw new Refusal(405, "only GET and POST");
  // Asking which mod a file belongs to is a question, however long.
  await within(request.method === "GET" || path === "/v1/files/find" ? env.READS : env.WRITES, request);
  if (request.method === "GET" && path === "/") return new Response(about(), { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=3600" } });
  if (request.method === "GET" && path === "/v1") return json({ dcmm: 1 }, 200, 300);
  // In the middle between those who play in the Middle East, Europe and America.
  const lists = env.LISTS.get(env.LISTS.idFromName("lists"), { locationHint: "weur" });
  // Only what is asked goes on, not who asks.
  return lists.fetch(`https://lists${path}${search}`, { method: request.method, body: await body(request) });
}

export default {
  async fetch(request, env) {
    try {
      return await answer(request, env);
    } catch (error) {
      return refused(request, error);
    }
  },
};
