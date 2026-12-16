// Frontend logging. In the desktop app everything goes to the same log file
// as the Rust side (Settings > Logs), so a bug report shows both halves.

import { isTauri } from "./api";

type Level = "error" | "warn" | "info" | "debug";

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
    return ` | ${String(detail)}`;
  }
}

async function write(level: Level, message: string, detail?: unknown) {
  const line = `${message}${describe(detail)}`;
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
};

/** Catches everything that would otherwise only show up in a devtools console. */
export function installGlobalErrorLogging() {
  window.addEventListener("error", (event) => {
    logger.error(
      `uncaught error: ${event.message} (${event.filename}:${event.lineno}:${event.colno})`,
      event.error,
    );
  });
  window.addEventListener("unhandledrejection", (event) => {
    logger.error("unhandled promise rejection", event.reason);
  });
}
