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

/** Whose requests are counted together. A connection with IPv6 has not one
 *  address but as many as somebody wants, which differ behind the fourth of
 *  their eight groups only. */
export function connection(address) {
  if (!address.includes(":")) return address;
  const [before, behind] = address.toLowerCase().split("::");
  const [first, last] = [before, behind].map((part) => (part ? part.split(":") : []));
  const between = behind === undefined ? [] : Array(Math.max(0, 8 - first.length - last.length)).fill("0");
  return [...first, ...between, ...last].slice(0, 4).join(":");
}

/** Nobody asks more often than DCMM does. */
async function within(limit, request) {
  if (!limit) return;
  const { success } = await limit.limit({ key: connection(request.headers.get("cf-connecting-ip") ?? "unknown") });
  if (!success) throw new Refusal(429, "Too many requests in one minute. Try again in a moment.");
}

/** What was sent, unless it says itself that it is far more than DCMM sends. */
async function body(request) {
  if (request.method === "GET") return undefined;
  // A website can make the browser of a visitor send something here, but not
  // as JSON: for that the browser asks the server first, and gets a no.
  if (!/^application\/json\b/i.test(request.headers.get("content-type") ?? "")) throw new Refusal(415, "only JSON");
  if (Number(request.headers.get("content-length") ?? 0) > LONGEST) throw new Refusal(413, "that is too much at once");
  return request.text();
}

/** The page is text with a style of its own, and nothing else. */
const PAGE = {
  "content-type": "text/html; charset=utf-8",
  "cache-control": "public, max-age=3600",
  "content-security-policy": "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
  "referrer-policy": "no-referrer",
  "x-content-type-options": "nosniff",
};

async function answer(request, env) {
  const { pathname, search } = new URL(request.url);
  const path = pathname.replace(/\/+$/, "") || "/";
  if (request.method !== "GET" && request.method !== "POST") throw new Refusal(405, "only GET and POST");
  // Asking which mod a file belongs to is a question, however long.
  await within(request.method === "GET" || path === "/v1/files/find" ? env.READS : env.WRITES, request);
  if (request.method === "GET" && path === "/") return new Response(about(), { headers: PAGE });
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
