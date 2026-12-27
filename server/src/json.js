// Answers.

import { Refusal } from "./checks.js";

export const json = (body, status = 200, seconds = 0) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json; charset=utf-8", "cache-control": seconds ? `public, max-age=${seconds}` : "no-store", "x-content-type-options": "nosniff" },
  });

/** A refusal says why. A fault only says that there was one. */
export function refused(request, error) {
  if (error instanceof Refusal) return json({ error: error.message }, error.status);
  // Neither who asked nor what was sent: only what broke.
  console.error(`${request.method} ${new URL(request.url).pathname}: ${error?.stack ?? error}`);
  return json({ error: "The server had a problem. DCMM goes on without it." }, 500);
}
