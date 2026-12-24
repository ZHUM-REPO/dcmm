// Keyboard shortcuts: what can be bound, the keys each starts with, and the
// rules for a combination of keys.
//
// A combination is written "Ctrl+Shift+L": the modifiers in a fixed order,
// then the key. The key is the physical one (KeyboardEvent.code), named as
// on a US keyboard, so a shortcut works whatever language the keyboard is
// set to: with an Arabic or Russian layout Ctrl+L still is the same key.

export type ShortcutGroup = "pages" | "game" | "folders" | "window";

export interface ShortcutAction {
  id: string;
  group: ShortcutGroup;
  label: string;
  /** The keys it has until the player changes them; null: none. */
  keys: string | null;
}

export const SHORTCUT_GROUPS: { id: ShortcutGroup; label: string }[] = [
  { id: "pages", label: "Pages" },
  { id: "game", label: "Game" },
  { id: "folders", label: "Folders" },
  { id: "window", label: "Window" },
];

export const SHORTCUT_ACTIONS: ShortcutAction[] = [
  { id: "page.dashboard", group: "pages", label: "Dashboard", keys: "Ctrl+1" },
  { id: "page.downloads", group: "pages", label: "Downloads", keys: "Ctrl+2" },
  { id: "page.library", group: "pages", label: "Mods Library", keys: "Ctrl+3" },
  { id: "page.browse", group: "pages", label: "Mods Store", keys: "Ctrl+4" },
  { id: "page.skins", group: "pages", label: "Hero Skins", keys: "Ctrl+5" },
  { id: "page.crosshair", group: "pages", label: "Crosshairs", keys: "Ctrl+6" },
  { id: "page.servers", group: "pages", label: "Server Browser", keys: "Ctrl+7" },
  { id: "page.serverPicker", group: "pages", label: "Server Picker", keys: null },
  { id: "page.stats", group: "pages", label: "Stats", keys: "Ctrl+8" },
  { id: "page.performance", group: "pages", label: "Performance", keys: "Ctrl+9" },
  { id: "page.making", group: "pages", label: "Making Mods", keys: null },
  { id: "page.settings", group: "pages", label: "Settings", keys: "Ctrl+," },
  { id: "page.shortcuts", group: "pages", label: "Keyboard shortcuts", keys: "Ctrl+/" },
  { id: "game.modded", group: "game", label: "Launch modded", keys: "Ctrl+Shift+L" },
  { id: "game.vanilla", group: "game", label: "Launch without mods", keys: null },
  { id: "folder.game", group: "folders", label: "Open the game folder", keys: "Ctrl+Shift+G" },
  { id: "folder.addons", group: "folders", label: "Open the game's addons folder", keys: null },
  { id: "folder.data", group: "folders", label: "Open DCMM's data folder", keys: "Ctrl+Shift+D" },
  { id: "window.zoomIn", group: "window", label: "Zoom in", keys: "Ctrl+=" },
  { id: "window.zoomOut", group: "window", label: "Zoom out", keys: "Ctrl+-" },
  { id: "window.zoomReset", group: "window", label: "Normal size", keys: "Ctrl+0" },
  { id: "window.maximize", group: "window", label: "Maximize or restore the window", keys: "F11" },
];

/** The player's changes: an action's own keys, or null when it has none. */
export type ShortcutChanges = Record<string, string | null>;

/** Zoom, in percent of the normal size. */
export const ZOOM = { min: 70, max: 160, step: 10, normal: 100 } as const;

const PUNCTUATION: Record<string, string> = {
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  BracketLeft: "[",
  BracketRight: "]",
  Minus: "-",
  Equal: "=",
  Backquote: "`",
  Space: "Space",
  Enter: "Enter",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  NumpadAdd: "Num+",
  NumpadSubtract: "Num-",
  NumpadMultiply: "Num*",
  NumpadDivide: "Num/",
  NumpadDecimal: "Num.",
  NumpadEnter: "NumEnter",
};

/** The name of a physical key, or null for one that cannot be bound (a modifier, Tab, Escape, an unknown key). */
export function keyName(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^Numpad[0-9]$/.test(code)) return `Num${code.slice(6)}`;
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  return PUNCTUATION[code] ?? null;
}

interface KeyPress {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

/** The combination a key press makes, or null when its key cannot be bound. */
export function comboOf(event: KeyPress): string | null {
  const key = keyName(event.code);
  if (!key) return null;
  return [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", event.metaKey && "Win", key].filter(Boolean).join("+");
}

/** What the window, the web view or text fields use themselves. */
const RESERVED: Record<string, string> = {
  "Ctrl+C": "copying",
  "Ctrl+V": "pasting",
  "Ctrl+X": "cutting",
  "Ctrl+A": "selecting everything",
  "Ctrl+Z": "undoing",
  "Ctrl+Y": "redoing",
  "Ctrl+Shift+Z": "redoing",
  "Ctrl+S": "saving in the autoexec editor",
  "Ctrl+F": "searching",
  "Ctrl+G": "searching",
  "Ctrl+P": "printing",
  "Ctrl+R": "loading the window again",
  "Ctrl+Shift+R": "loading the window again",
  F5: "loading the window again",
  "Ctrl+F5": "loading the window again",
  F3: "searching",
  F7: "the text cursor in pages",
  F12: "the developer tools",
  "Ctrl+Shift+I": "the developer tools",
  "Ctrl+Shift+J": "the developer tools",
  "Ctrl+Shift+C": "the developer tools",
  "Ctrl+U": "the page source",
  "Ctrl+J": "the downloads of the web view",
  "Ctrl+H": "the history of the web view",
  "Alt+F4": "closing the window",
  "Alt+Space": "the window menu",
  "Alt+Left": "going back",
  "Alt+Right": "going forward",
  "Ctrl+W": "closing the window",
};

/**
 * Why a combination cannot be a shortcut, or null when it can. A shortcut
 * needs Ctrl, Alt or the Windows key, or is a function key; otherwise it
 * would fire while typing.
 */
export function refusal(combo: string): string | null {
  const parts = combo.split("+");
  // "Ctrl+Num+" ends with an empty part: the key is the rest after the modifiers.
  const modifiers = parts.filter((p) => p === "Ctrl" || p === "Alt" || p === "Shift" || p === "Win");
  const key = combo.slice(modifiers.join("+").length + (modifiers.length ? 1 : 0));
  if (!key) return "Press a key together with Ctrl or Alt.";
  const functionKey = /^F([1-9]|1[0-9]|2[0-4])$/.test(key);
  const strong = modifiers.some((m) => m !== "Shift");
  if (!strong && !functionKey) return "Use Ctrl or Alt together with a key, or a function key. A key alone would fire while you type.";
  if (RESERVED[combo]) return `${combo} is kept for ${RESERVED[combo]}.`;
  return null;
}

/** The keys every action has now: the defaults, changed by the player's choices. */
export function currentKeys(changes: ShortcutChanges): Map<string, string | null> {
  const keys = new Map<string, string | null>();
  for (const action of SHORTCUT_ACTIONS) keys.set(action.id, action.id in changes ? changes[action.id] : action.keys);
  return keys;
}

/** The action a combination belongs to, if any. */
export function actionFor(combo: string, changes: ShortcutChanges): ShortcutAction | null {
  const keys = currentKeys(changes);
  return SHORTCUT_ACTIONS.find((action) => keys.get(action.id) === combo) ?? null;
}

/**
 * Gives an action new keys (or none, with null). If another action had
 * them, it loses them: `taken` names it. A choice that equals the default
 * is not kept as a change.
 */
export function assign(changes: ShortcutChanges, id: string, combo: string | null): { changes: ShortcutChanges; taken: ShortcutAction | null } {
  const next: ShortcutChanges = { ...changes };
  let taken: ShortcutAction | null = null;
  if (combo) {
    const holder = actionFor(combo, changes);
    if (holder && holder.id !== id) {
      taken = holder;
      next[holder.id] = null;
    }
  }
  const action = SHORTCUT_ACTIONS.find((a) => a.id === id);
  if (!action) return { changes, taken: null };
  if (combo === action.keys) delete next[id];
  else next[id] = combo;
  return { changes: next, taken };
}

/** Back to the keys an action started with; whoever holds them now loses them. */
export function reset(changes: ShortcutChanges, id: string): { changes: ShortcutChanges; taken: ShortcutAction | null } {
  const action = SHORTCUT_ACTIONS.find((a) => a.id === id);
  if (!action) return { changes, taken: null };
  return assign(changes, id, action.keys);
}

/** What was stored, cleaned: known actions, combinations that are allowed, each combination once. */
export function parseChanges(raw: unknown): ShortcutChanges {
  const changes: ShortcutChanges = {};
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return changes;
  const used = new Set<string>();
  for (const action of SHORTCUT_ACTIONS) {
    const value = (raw as Record<string, unknown>)[action.id];
    if (value === null) changes[action.id] = null;
    else if (typeof value === "string" && value.length <= 40 && refusal(value) === null && !used.has(value)) {
      changes[action.id] = value;
      used.add(value);
    }
  }
  // A default that a stored choice now uses belongs to the choice.
  for (const action of SHORTCUT_ACTIONS) {
    if (!(action.id in changes) && action.keys && used.has(action.keys)) changes[action.id] = null;
  }
  return changes;
}

/** The next zoom step up or down, inside the limits. */
export function zoomStep(percent: number, direction: 1 | -1): number {
  const snapped = Math.round(percent / ZOOM.step) * ZOOM.step;
  return Math.min(ZOOM.max, Math.max(ZOOM.min, snapped + direction * ZOOM.step));
}
