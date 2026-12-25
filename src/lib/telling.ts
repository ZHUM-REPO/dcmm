// Messages for someone who looks at another window: the system shows them, and
// what comes up during a game is told in one when it is over.

import type { ToastMessage } from "./types";

export interface Notice {
  level: ToastMessage["level"];
  text: string;
}

/** Longer ones do not fit into the first line of a notification. */
const TITLE = 90;
/** How many messages of a game are told in full. */
const TOLD = 3;

/** A message as a notification: its first sentence stands above the rest. */
export function single(text: string): { title: string; body: string } {
  if (text.length <= TITLE) return { title: text, body: "" };
  const end = text.search(/[.:!?] /) + 1;
  return end > 0 && end <= TITLE ? { title: text.slice(0, end).replace(/[.:]$/, ""), body: text.slice(end).trim() } : { title: "DCMM has something to tell you", body: text };
}

/** Several messages as one notification. */
export function gathered(notices: Notice[]): { title: string; body: string } {
  if (notices.length === 1) return single(notices[0].text);
  const bad = notices.filter((n) => n.level === "error" || n.level === "warning").length;
  // What went wrong comes first; it may need the player.
  const sorted = [...notices].sort((a, b) => rank(a) - rank(b));
  const more = notices.length - TOLD;
  return {
    title: `While you played: ${notices.length} messages${bad > 0 ? `, ${bad} of them about a problem` : ""}`,
    body: [...sorted.slice(0, TOLD).map((n) => n.text), ...(more > 0 ? [`and ${more} more`] : [])].join("\n"),
  };
}

const rank = (n: Notice) => (n.level === "error" ? 0 : n.level === "warning" ? 1 : 2);
