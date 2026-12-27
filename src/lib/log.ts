// Frontend logging. In the desktop app everything goes to the same log file
// as the Rust side (Settings > Logs), so a bug report shows both halves.

import { AppError, isTauri, watchCommands } from "./api";
import { isFault, noteStep } from "./trouble";
import type { LogLevel } from "./types";

const LEVELS = ["error", "warn", "info", "debug"] as const;
type Level = (typeof LEVELS)[number];

/** The least important lines that are written. */
let least: Level = "debug";
/** Also what is asked every few seconds. */
let everything = false;

/**
 * Settings > Logs. "Errors only" and "Warnings" leave out what is below them,
 * here as in the Rust half. From "Normal" on, all lines of the interface are
 * written: they show what was done, one step after the other.
 */
export function setLogLevel(level: LogLevel) {
  least = level === "error" || level === "warn" ? level : "debug";
  everything = level === "debug" || level === "trace";
}

function describe(detail: unknown): string {
  if (detail === undefined) return "";
  if (detail instanceof Error) {
    // Failures the backend reported (they carry a code) are expected ones such
    // as "no connection"; the Rust side already logged the details, and a
    // minified stack adds nothing. Anything else keeps its stack.
    const code = (detail as { code?: unknown }).code;
    if (typeof code === "string") return ` | ${code}: ${detail.message}`;
    return ` | ${detail.name}: ${detail.message}${detail.stack ? `\n${detail.stack}` : ""}`;
  }
  if (typeof detail === "string") return ` | ${detail}`;
  try {
    return ` | ${JSON.stringify(detail)}`;
  } catch {
    // quiet: it is written the plain way.
    return ` | ${String(detail)}`;
  }
}

async function write(level: Level, message: string, detail?: unknown) {
  const line = `${message}${describe(detail)}`;
  noteStep(level, line);
  if (LEVELS.indexOf(level) > LEVELS.indexOf(least)) return;
  if (!isTauri) {
    console[level](`[ui] ${line}`);
    return;
  }
  // The log file tags these lines `[ui]` itself (see the format in main.rs).
  try {
    const log = await import("@tauri-apps/plugin-log");
    await log[level](line);
  } catch (e) {
    console.error("could not write to the log file", e, line);
  }
}

export const logger = {
  error: (message: string, detail?: unknown) => void write("error", message, detail),
  warn: (message: string, detail?: unknown) => void write("warn", message, detail),
  info: (message: string, detail?: unknown) => void write("info", message, detail),
  debug: (message: string, detail?: unknown) => void write("debug", message, detail),
  /** Something did not work: an error if it is a fault, a warning if it was
   *  refused with a reason (no connection, a wrong entry, the game runs). Who looks
   *  for errors in the log finds only what has to be repaired. */
  failed: (message: string, error: unknown) => void write(isFault(error) ? "error" : "warn", message, error),
};

/** Asked every few seconds while the window is open: a line only if one is slow or fails. */
const REGULAR = new Set(["game_running", "game_update"]);
const SLOW_MS = 1000;
/** So many of the same in a row have a line each. A slider that is dragged sends a hundred. */
const IN_A_ROW = 5;
let row = { command: "", times: 0, ends: 0 };

function endRow() {
  window.clearTimeout(row.ends);
  if (row.times > IN_A_ROW) logger.debug(`command ${row.command} ok, and ${row.times - IN_A_ROW} more like it`);
  row = { command: "", times: 0, ends: 0 };
}

/** Whether this one, which went well, gets a line of its own. */
function standsOut(command: string): boolean {
  if (row.command !== command) endRow();
  window.clearTimeout(row.ends);
  row = { command, times: row.times + 1, ends: window.setTimeout(endRow, SLOW_MS) };
  return row.times <= IN_A_ROW;
}

/**
 * Every command the interface sends gets a line: that it worked and how long
 * it took, or why not, or that it has not answered. So the log shows what was
 * done, in which order, and where it stopped. What a command was given is not
 * written.
 */
export function logCommands() {
  watchCommands(({ command, ms, waiting, error, entries }) => {
    if (waiting) logger.info(`command ${command}: no answer yet after ${ms} ms`);
    else if (error) logger[error.code === "cancelled" ? "info" : "warn"](`command ${command} failed after ${ms} ms: ${error.code}`);
    else if (everything || ms >= SLOW_MS || (!REGULAR.has(command) && standsOut(command))) logger.debug(`command ${command} ok (${ms} ms${entries === undefined ? "" : `, entries: ${entries}`})`);
  });
}

/** Browsers call this an error; nothing is wrong. */
const HARMLESS = /ResizeObserver loop/;
/** A fault that repeats is not told again and again. */
const TELL_AGAIN_MS = 60_000;

/**
 * Catches everything that would otherwise only show up in a devtools console.
 * `tell` gets what the backend refused and nobody waited for, such as a page
 * or a folder that could not be opened: a click that does nothing says why.
 * `broke` gets a fault of the window's own.
 */
export function installGlobalErrorLogging(tell: (refused: Error) => void, broke: (error: unknown) => void) {
  let told = Number.NEGATIVE_INFINITY;
  const fault = (error: unknown) => {
    if (performance.now() - told < TELL_AGAIN_MS) return;
    told = performance.now();
    broke(error);
  };
  window.addEventListener("error", (event) => {
    if (HARMLESS.test(event.message)) return;
    logger.error(
      `uncaught error: ${event.message} (${event.filename}:${event.lineno}:${event.colno})`,
      event.error,
    );
    fault(event.error ?? new Error(event.message));
  });
  window.addEventListener("unhandledrejection", (event) => {
    const reason: unknown = event.reason;
    if (reason instanceof AppError) {
      event.preventDefault();
      logger.warn("a request failed", reason);
      tell(reason);
      return;
    }
    logger.error("unhandled promise rejection", reason);
    fault(reason);
  });
}
