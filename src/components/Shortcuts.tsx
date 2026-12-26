// Keyboard shortcuts: the listener that runs them everywhere in the app,
// and the part of Settings where their keys are changed. Zoom lives here
// too, because the keys are how most people use it.

import { Minus, Plus, RotateCcw, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api, windowAction } from "../lib/api";
import { inMenu } from "../lib/extras";
import { logger } from "../lib/log";
import { actionFor, assign, comboOf, currentKeys, refusal, reset, SHORTCUT_ACTIONS, SHORTCUT_GROUPS, ZOOM, zoomStep, type ShortcutAction } from "../lib/shortcuts";
import { useApp } from "../store/app";
import type { PageId } from "../store/state";
import { Button } from "./ui";

/** True while the settings page waits for the keys of a new shortcut. */
let recording = false;

const PAGES: Record<string, PageId> = {
  "page.dashboard": "dashboard",
  "page.downloads": "downloads",
  "page.library": "library",
  "page.browse": "browse",
  "page.skins": "skins",
  "page.crosshair": "crosshair",
  "page.servers": "servers",
  "page.serverPicker": "serverPicker",
  "page.stats": "stats",
  "page.performance": "performance",
  "page.making": "making",
  "page.settings": "settings",
};

/** Does what a shortcut stands for. */
function perform(action: ShortcutAction): void {
  const app = useApp.getState();
  logger.info(`shortcut: ${action.label}`);
  const page = PAGES[action.id];
  if (page) {
    app.navigate(page);
    return;
  }
  switch (action.id) {
    case "page.shortcuts":
      app.openSettings("shortcuts");
      break;
    case "game.modded":
    case "game.vanilla": {
      // The same rules as the buttons in the title bar.
      if (!app.game.found) app.toast("warning", "The game folder is not set yet: Settings > Game.");
      else if (app.gameRunning) app.toast("info", "Deadlock is running already.");
      else if (app.launching?.outcome === "working") app.toast("info", "Deadlock is being started already.");
      else void app.launch(action.id === "game.modded");
      break;
    }
    case "folder.game":
      void app.run("open-game", () => api.openFolder("game"));
      break;
    case "folder.addons":
      void app.run("open-addons", () => api.openFolder("addons"));
      break;
    case "folder.data":
      void app.run("open-data", () => api.openFolder("data"));
      break;
    case "window.zoomIn":
      void app.saveSettings((now) => ({ zoom: zoomStep(now.zoom, 1) }));
      break;
    case "window.zoomOut":
      void app.saveSettings((now) => ({ zoom: zoomStep(now.zoom, -1) }));
      break;
    case "window.zoomReset":
      void app.saveSettings({ zoom: ZOOM.normal });
      break;
    case "window.maximize":
      void windowAction("toggleMaximize");
      break;
    default:
      logger.warn(`shortcut: nothing is known for ${action.id}`);
  }
}

/** The page a shortcut opens; for one that opens none, a page that is always there. */
const pageOf = (action: ShortcutAction): PageId => PAGES[action.id] ?? "dashboard";

/**
 * Listens for the shortcuts in the whole window. While a dialog is open only
 * the window's own (zoom, maximize) run: a dialog asked something first.
 */
export function useShortcuts(): void {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (recording || event.isComposing) return;
      // AltGr types characters on many keyboards and reports Ctrl+Alt.
      if (event.getModifierState("AltGraph")) return;
      const combo = comboOf(event);
      if (!combo) return;
      const app = useApp.getState();
      if (app.phase !== "ready") return;
      const action = actionFor(combo, app.shortcutChanges);
      if (!action) return;
      // A page that is put away has no shortcut either.
      if (!inMenu(app.settings, pageOf(action))) return;
      if (action.group !== "window") {
        if (event.repeat) return;
        if (document.querySelector(".modal, .wrapped")) return;
      }
      event.preventDefault();
      event.stopPropagation();
      perform(action);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);
}

/** Settings > Shortcuts. */
export function ShortcutSettings() {
  const changes = useApp((s) => s.shortcutChanges);
  const setChanges = useApp((s) => s.setShortcutChanges);
  const settings = useApp((s) => s.settings);
  const toast = useApp((s) => s.toast);
  const zoom = useApp((s) => s.settings.zoom);
  const saveSettings = useApp((s) => s.saveSettings);
  const [editing, setEditing] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const keys = currentKeys(changes);

  // While one shortcut waits for its keys, every key press belongs to it.
  useEffect(() => {
    if (!editing) return;
    recording = true;
    const onKey = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.code === "Escape") {
        setEditing(null);
        setProblem(null);
        return;
      }
      const combo = comboOf(event);
      // Only modifiers so far, or a key that cannot be bound (Tab).
      if (!combo) {
        if (!/^(Control|Alt|Shift|Meta|OS)/.test(event.code)) setProblem("That key cannot be part of a shortcut.");
        return;
      }
      const why = refusal(combo);
      if (why) {
        setProblem(why);
        return;
      }
      const result = assign(changes, editing, combo);
      setChanges(result.changes);
      if (result.taken) toast("info", `${combo} was the shortcut for "${result.taken.label}", which has none now.`);
      setEditing(null);
      setProblem(null);
    };
    window.addEventListener("keydown", onKey, true);
    return () => {
      recording = false;
      window.removeEventListener("keydown", onKey, true);
    };
  }, [editing, changes, setChanges, toast]);

  const changed = Object.keys(changes).length;
  return (
    <div className="shortcut-settings">
      <div className="zoom-row">
        <div>
          <div className="field-label">Size</div>
          <div className="field-hint">Everything in the window larger or smaller: text, pictures and spacing together.</div>
        </div>
        <div className="row">
          <Button size="sm" icon={<Minus size={14} aria-hidden />} aria-label="Smaller" title="Smaller" disabled={zoom <= ZOOM.min} onClick={() => void saveSettings((now) => ({ zoom: zoomStep(now.zoom, -1) }))} />
          <span className="zoom-value" role="status" aria-label="Size in percent">
            {zoom} %
          </span>
          <Button size="sm" icon={<Plus size={14} aria-hidden />} aria-label="Larger" title="Larger" disabled={zoom >= ZOOM.max} onClick={() => void saveSettings((now) => ({ zoom: zoomStep(now.zoom, 1) }))} />
          <Button size="sm" variant="ghost" disabled={zoom === ZOOM.normal} onClick={() => void saveSettings({ zoom: ZOOM.normal })}>
            Normal size
          </Button>
        </div>
      </div>

      <div className="shortcut-head">
        <p className="muted small">
          Press a shortcut's keys to change them: Ctrl or Alt together with a key, or a function key. Esc leaves them as they are. The keys are meant as on a US keyboard, so a shortcut stays on the same key in every
          keyboard language.
        </p>
        <Button size="sm" variant="ghost" icon={<RotateCcw size={14} aria-hidden />} disabled={changed === 0} onClick={() => setChanges({})}>
          Reset all
        </Button>
      </div>

      {SHORTCUT_GROUPS.map((group) => (
        <div key={group.id} className="shortcut-group">
          <h3>{group.label}</h3>
          <ul className="shortcut-list">
            {SHORTCUT_ACTIONS.filter((a) => a.group === group.id && inMenu(settings, pageOf(a))).map((action) => {
              const mine = keys.get(action.id) ?? null;
              const isEditing = editing === action.id;
              return (
                <li key={action.id} className={`shortcut-row${isEditing ? " editing" : ""}`} data-shortcut={action.id}>
                  <span className="shortcut-label">{action.label}</span>
                  {isEditing && problem && (
                    <span className="small warning-text" role="alert">
                      {problem}
                    </span>
                  )}
                  <button
                    type="button"
                    className={`shortcut-keys${mine ? "" : " none"}`}
                    aria-label={isEditing ? `Press the new keys for ${action.label}` : `Change the shortcut for ${action.label}${mine ? `, now ${mine}` : ""}`}
                    onClick={() => {
                      setProblem(null);
                      setEditing(isEditing ? null : action.id);
                    }}
                  >
                    {isEditing ? "Press keys..." : (mine ?? "None")}
                  </button>
                  <Button
                    size="sm"
                    variant="ghost"
                    icon={<RotateCcw size={14} aria-hidden />}
                    aria-label={`Give ${action.label} its original keys again`}
                    title={action.keys ? `Back to ${action.keys}` : "Back to none"}
                    disabled={!(action.id in changes)}
                    onClick={() => {
                      const result = reset(changes, action.id);
                      setChanges(result.changes);
                      if (result.taken) toast("info", `${action.keys} was the shortcut for "${result.taken.label}", which has none now.`);
                    }}
                  />
                  <Button
                    size="sm"
                    variant="ghost"
                    icon={<X size={14} aria-hidden />}
                    aria-label={`Remove the shortcut for ${action.label}`}
                    title="No shortcut"
                    disabled={!mine}
                    onClick={() => setChanges(assign(changes, action.id, null).changes)}
                  />
                </li>
              );
            })}
          </ul>
        </div>
      ))}
    </div>
  );
}
