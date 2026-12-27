// What a report of a problem says about the window: what happened in it
// lately, the error, and what the window is like.

import { describeError } from "./api";
import type { Fault } from "./types";

// ---- the last steps ----

const KEPT = 120;
const LONGEST = 300;
const steps: string[] = [];

/** Notes a line of the window's log, also one that is not important enough to
 *  be written into the file. */
export function noteStep(level: string, line: string) {
  const time = new Date().toLocaleTimeString("en-GB");
  const loud = level === "error" || level === "warn" ? `${level.toUpperCase()} ` : "";
  steps.push(`${time} ${loud}${(line.split("\n", 1)[0] ?? "").slice(0, LONGEST)}`);
  if (steps.length > KEPT) steps.shift();
}

export const lastSteps = (): string[] => [...steps];

// ---- the error ----

/** What the backend calls it when something of DCMM's own went wrong. */
const FAULTS = new Set(["io", "internal", "bad_data", "gameinfo"]);
/** A file DCMM could not read: the file may be broken, or DCMM's way to read it. */
const DOUBTFUL = new Set(["archive", "invalid_vpk"]);

const codeOf = (error: unknown): string | null => {
  const code = (error as { code?: unknown } | null)?.code;
  return typeof code === "string" ? code : null;
};

/** A fault, not a refusal with a reason (no connection, a wrong entry, the game runs). */
export const isFault = (error: unknown): boolean => {
  const code = codeOf(error);
  return code === null || FAULTS.has(code);
};

/** Whether a message about it gets a button to report it. */
export const canReport = (error: unknown): boolean => isFault(error) || DOUBTFUL.has(codeOf(error) ?? "");

/** Where in DCMM somebody is, as they see it: the page, and the window over it. */
function whereabouts(): string {
  const page = document.querySelector(".page h1")?.textContent?.trim();
  const windows = document.querySelectorAll("[role=dialog] h2");
  const top = windows[windows.length - 1]?.textContent?.trim();
  return [page, top && `window "${top.slice(0, 80)}"`].filter(Boolean).join(", ");
}

export function faultOf(error: unknown, message = describeError(error)): Fault {
  const stack = codeOf(error) === null && error instanceof Error ? (error.stack ?? "") : "";
  return { message, code: codeOf(error) ?? "window", at: Math.floor(Date.now() / 1000), page: whereabouts(), detail: stack.slice(0, 6000) };
}

// ---- the window ----

/** Many problems with pictures and the 3D preview are those of one graphics card. */
function graphics(): string {
  try {
    const gl = document.createElement("canvas").getContext("webgl2");
    if (!gl) return "none for 3D";
    const about = gl.getExtension("WEBGL_debug_renderer_info");
    const name = String(gl.getParameter(about ? about.UNMASKED_RENDERER_WEBGL : gl.RENDERER));
    gl.getExtension("WEBGL_lose_context")?.loseContext();
    return name;
  } catch (e) {
    return `unknown (${describeError(e)})`;
  }
}

/** What the window is like, a line each. */
export function windowFacts(zoom: number, theme: string): string[] {
  return [
    `Window: ${window.innerWidth}x${window.innerHeight} at ${Math.round(window.devicePixelRatio * 100)} %, zoom ${zoom} %, theme ${theme}, language ${navigator.language}`,
    `Graphics: ${graphics()}`,
    `Open for: ${Math.max(1, Math.round(performance.now() / 60_000))} min`,
  ];
}
