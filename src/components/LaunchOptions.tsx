// Settings > Launch options: what Deadlock is started with, as switches, and
// the user's own options with a name and a switch each.

import { Pencil, Plus, Trash2 } from "lucide-react";
import { useState, type FormEvent } from "react";
import { LAUNCH_SWITCHES, RENDERERS, WINDOWS, launchLine } from "../lib/launchOptions";
import { logger } from "../lib/log";
import type { LaunchOptions as Options, OwnLaunchOption } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Field, Segmented, Toggle } from "./ui";
import { useUnknownOptions } from "./UnknownCommands";

/** One entry is known by its name and options; the same twice is one. */
const same = (a: OwnLaunchOption, b: OwnLaunchOption) => a.name === b.name && a.args === b.args;

/** Name and options of one entry; used for a new one and to change one. */
function OwnForm({ start, submit, onSave, onCancel }: { start: OwnLaunchOption; submit: string; onSave: (own: OwnLaunchOption) => Promise<void>; onCancel: () => void }) {
  const [name, setName] = useState(start.name);
  const [args, setArgs] = useState(start.args);
  const send = (e: FormEvent) => {
    e.preventDefault();
    if (args.trim()) void onSave({ ...start, name: name.trim(), args: args.trim() });
  };
  return (
    <form className="own-option-form" onSubmit={send}>
      <input className="input" value={name} maxLength={60} placeholder="Name (optional)" aria-label="Name of the option" onChange={(e) => setName(e.target.value)} />
      <input
        className="input mono grow"
        value={args}
        maxLength={500}
        placeholder="+fps_max 240"
        aria-label="Options"
        autoFocus
        spellCheck={false}
        onChange={(e) => setArgs(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && onCancel()}
      />
      <Button size="sm" variant="primary" type="submit" disabled={!args.trim()}>
        {submit}
      </Button>
      <Button size="sm" variant="ghost" onClick={onCancel}>
        Cancel
      </Button>
    </form>
  );
}

export function LaunchOptions() {
  const launch = useApp((s) => s.settings.launch);
  const saveSettings = useApp((s) => s.saveSettings);
  const toast = useApp((s) => s.toast);
  // Which own option is being written: its place, a new one, or none.
  const [writing, setWriting] = useState<number | "new" | null>(null);

  // A change starts from what the save before it left, not from what is drawn:
  // two quick clicks would overwrite each other otherwise.
  const save = async (change: (now: Options) => Partial<Options>): Promise<Options | null> => {
    let before = launch;
    const saved = await saveSettings((now) => {
      before = now.launch;
      return { launch: { ...before, ...change(before) } };
    });
    if (!saved) return null;
    logger.info(`launch options: ${launchLine(useApp.getState().settings.launch) || "none"}`);
    return before;
  };

  /** Changes the own options; what turned out to have a switch here is said. */
  const saveOwn = async (change: (own: OwnLaunchOption[]) => OwnLaunchOption[]) => {
    const before = await save((now) => ({ own: change(now.own) }));
    if (!before) return;
    setWriting(null);
    const after = useApp.getState().settings.launch;
    const found = LAUNCH_SWITCHES.filter((s) => after[s.id] && !before[s.id]).map((s) => s.name);
    if (after.renderer !== before.renderer) found.push("Graphics");
    if (after.window !== before.window) found.push("Window");
    if (found.length > 0) toast("info", `There is a switch for that: ${found.join(", ")}`);
  };

  const line = launchLine(launch);
  const unknown = useUnknownOptions(launch.own.map((o) => o.args));

  return (
    <div className="launch-options">
      {LAUNCH_SWITCHES.map((s) => (
        <Field key={s.id} inline label={s.name} hint={s.hint}>
          <code className="launch-flag">{s.flag}</code>
          <Toggle checked={launch[s.id]} label={s.name} onChange={(on) => void save(() => ({ [s.id]: on }))} />
        </Field>
      ))}
      <div className="field field-inline">
        <span className="field-text">
          <span className="field-label">Graphics</span>
          <span className="field-hint">Try the other one when the game crashes, flickers or stutters.</span>
        </span>
        <Segmented label="Graphics" value={launch.renderer} options={RENDERERS} onChange={(renderer) => void save(() => ({ renderer }))} />
      </div>
      <div className="field field-inline">
        <span className="field-text">
          <span className="field-label">Window</span>
          <span className="field-hint">How the game opens, whatever its own video settings say.</span>
        </span>
        <Segmented label="Window" value={launch.window} options={WINDOWS} onChange={(window) => void save(() => ({ window }))} />
      </div>

      <h3>Your own options</h3>
      <p className="muted small">Anything else Deadlock understands, each with its own switch.</p>
      <ul className="own-options">
        {launch.own.map((own, i) =>
          writing === i ? (
            // biome-ignore lint/suspicious/noArrayIndexKey: options are known by their place
            <li key={i}>
              <OwnForm start={own} submit="Save" onCancel={() => setWriting(null)} onSave={(changed) => saveOwn((all) => all.map((o) => (same(o, own) ? changed : o)))} />
            </li>
          ) : (
            // biome-ignore lint/suspicious/noArrayIndexKey: options are known by their place
            <li key={i} className={own.on ? undefined : "off"}>
              <Toggle checked={own.on} label={own.name || own.args} onChange={(on) => void saveOwn((all) => all.map((o) => (same(o, own) ? { ...o, on } : o)))} />
              <span className="own-option-text grow">
                {own.name && <strong>{own.name}</strong>}
                <code className="launch-flag">{own.args}</code>
                {unknown(own.args) && <span className="small warning-text">{unknown(own.args)}</span>}
              </span>
              <Button size="sm" variant="ghost" icon={<Pencil size={14} aria-hidden />} aria-label={`Change ${own.name || own.args}`} title="Change" onClick={() => setWriting(i)} />
              <Button
                size="sm"
                variant="ghost"
                icon={<Trash2 size={14} aria-hidden />}
                aria-label={`Remove ${own.name || own.args}`}
                title="Remove"
                onClick={() => void saveOwn((all) => all.filter((o) => !same(o, own)))}
              />
            </li>
          ),
        )}
        {writing === "new" && (
          <li>
            <OwnForm start={{ name: "", args: "", on: true }} submit="Add" onCancel={() => setWriting(null)} onSave={(own) => saveOwn((all) => [...all.filter((o) => !same(o, own)), own])} />
          </li>
        )}
      </ul>
      {writing !== "new" && (
        <Button size="sm" icon={<Plus size={14} aria-hidden />} onClick={() => setWriting("new")}>
          Add an option
        </Button>
      )}

      <Field inline label="Use them without mods, too" hint="Off: Launch without mods starts the game with none of these.">
        <Toggle checked={launch.withoutMods} label="Use them without mods, too" onChange={(withoutMods) => void save(() => ({ withoutMods }))} />
      </Field>

      <p className="launch-line" role="status">
        <span className="muted small">Deadlock starts with</span>
        <code>{line || "no extra options"}</code>
      </p>
      <p className="faint small">Used when you launch from DCMM. The launch options in Steam's own settings for Deadlock are not changed.</p>
    </div>
  );
}
