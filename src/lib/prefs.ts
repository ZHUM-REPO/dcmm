// Small interface preferences that belong to this window only (sidebar
// collapsed, library view). They live in the web view's local storage: losing
// them costs one click, so every access is allowed to fail.

import { logger } from "./log";

const PREFIX = "dcmm.";

export function readPref(name: string): string | null {
  try {
    return window.localStorage.getItem(PREFIX + name);
  } catch (error) {
    logger.debug(`interface preference "${name}" could not be read`, error);
    return null;
  }
}

export function writePref(name: string, value: string): void {
  try {
    window.localStorage.setItem(PREFIX + name, value);
  } catch (error) {
    logger.debug(`interface preference "${name}" could not be saved`, error);
  }
}
