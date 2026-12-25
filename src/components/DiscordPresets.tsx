// Setups of the status under a name: to change between them, and to give one
// to somebody else as a code.

import { ClipboardCopy, ClipboardPaste, Pencil, Save, Trash2 } from "lucide-react";
import { type FormEvent, useState } from "react";
import { api, copyText } from "../lib/api";
import { linksOf, sameSetup, scopeName, setupOf } from "../lib/discord";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import type { DiscordPreset, DiscordSettings, DiscordSetup } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button, Modal, Notice } from "./ui";

const MAX_NAME = 48;

interface Props {
  settings: DiscordSettings;
  /** What stands in the fields right now, saved or not. */
  draft: DiscordSetup;
  usable: boolean;
  unsaved: boolean;
  onSave: (change: Partial<DiscordSettings>) => Promise<boolean>;
  /** Puts a setup into the fields and saves it, with whatever else changes. */
  onUse: (setup: DiscordSetup, more?: Partial<DiscordSettings>) => Promise<boolean>;
}

export function DiscordPresets({ settings, draft, usable, unsaved, onSave, onUse }: Props) {
  const toast = useApp((s) => s.toast);
  const run = useApp((s) => s.run);
  const ask = useApp((s) => s.ask);
  const [name, setName] = useState("");
  const [renaming, setRenaming] = useState<{ from: string; to: string } | null>(null);
  const [adding, setAdding] = useState(false);
  const { presets } = settings;
  const known = (wanted: string) => presets.some((p) => p.name === wanted.trim());

  const use = async (preset: DiscordPreset) => {
    const sure = !unsaved || (await ask({ title: `Use "${preset.name}"?`, message: "What you changed above and did not save is lost.", confirmLabel: "Use it" }));
    if (!sure) return;
    logger.info(`discord: preset "${preset.name}" in use`);
    await onUse(setupOf(preset));
  };
  const keep = async (event: FormEvent) => {
    event.preventDefault();
    const preset = { name: name.trim(), ...setupOf(draft) };
    if (!preset.name) return;
    const next = known(name) ? presets.map((p) => (p.name === preset.name ? preset : p)) : [...presets, preset];
    if (await onSave({ presets: next })) {
      toast("success", `Preset "${preset.name}" saved`);
      setName("");
    }
  };
  const rename = async (event: FormEvent) => {
    event.preventDefault();
    if (!renaming) return;
    const to = renaming.to.trim();
    if (to && (to === renaming.from || !known(to))) {
      await onSave({ presets: presets.map((p) => (p.name === renaming.from ? { ...p, name: to } : p)) });
      setRenaming(null);
    }
  };
  const copy = async (preset: DiscordPreset) => {
    const code = await run("discord-code", () => api.discordPresetCode(preset));
    if (!code) return;
    const ok = await copyText(code);
    toast(ok ? "success" : "error", ok ? `Code of "${preset.name}" copied` : "Could not copy to the clipboard");
  };
  const remove = async (preset: DiscordPreset) => {
    if (await ask({ title: `Delete the preset "${preset.name}"?`, message: "What Discord shows right now stays as it is.", confirmLabel: "Delete", danger: true })) await onSave({ presets: presets.filter((p) => p.name !== preset.name) });
  };

  return (
    <div className="field discord-texts">
      <span className="field-text">
        <span className="field-label">Presets</span>
        <span className="field-hint">Keep what is set above under a name, and change between several. With its code, a friend can use one, too.</span>
      </span>
      {presets.length > 0 && (
        <ul className="backup-list discord-presets">
          {presets.map((preset) =>
            renaming?.from === preset.name ? (
              <li key={preset.name}>
                <form className="row grow" onSubmit={(e) => void rename(e)}>
                  <input className="input grow" autoFocus aria-label="New name of the preset" value={renaming.to} maxLength={MAX_NAME} onChange={(e) => setRenaming({ ...renaming, to: e.target.value })} />
                  <Button size="sm" type="submit" variant="primary" disabled={!renaming.to.trim() || (renaming.to.trim() !== renaming.from && known(renaming.to))}>
                    Rename
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => setRenaming(null)}>
                    Cancel
                  </Button>
                </form>
              </li>
            ) : (
              <li key={preset.name}>
                <span className="grow truncate">{preset.name}</span>
                {sameSetup(preset, settings) ? (
                  <Badge tone="success">In use</Badge>
                ) : (
                  <Button size="sm" onClick={() => void use(preset)}>
                    Use
                  </Button>
                )}
                <Button size="sm" variant="ghost" icon={<ClipboardCopy size={14} aria-hidden />} aria-label={`Copy the code of "${preset.name}"`} title="Copy its code" onClick={() => void copy(preset)} />
                <Button size="sm" variant="ghost" icon={<Pencil size={14} aria-hidden />} aria-label={`Rename "${preset.name}"`} title="Rename" onClick={() => setRenaming({ from: preset.name, to: preset.name })} />
                <Button size="sm" variant="ghost" icon={<Trash2 size={14} aria-hidden />} aria-label={`Delete "${preset.name}"`} title="Delete" onClick={() => void remove(preset)} />
              </li>
            ),
          )}
        </ul>
      )}
      <form className="row wrap discord-keep" onSubmit={(e) => void keep(e)}>
        <input className="input grow" aria-label="Name of a new preset" placeholder="Name what is set above…" value={name} maxLength={MAX_NAME} onChange={(e) => setName(e.target.value)} />
        <Button type="submit" icon={<Save size={15} aria-hidden />} disabled={!name.trim() || !usable}>
          {known(name) ? "Replace it" : "Save as a preset"}
        </Button>
        <Button variant="ghost" icon={<ClipboardPaste size={15} aria-hidden />} onClick={() => setAdding(true)}>
          Add one from a code...
        </Button>
      </form>
      {adding && (
        <AddDialog
          onClose={() => setAdding(false)}
          onAdd={async (preset, now) => {
            logger.info(`discord: preset "${preset.name}" added from a code, ${linksOf(preset).length} link(s)${now ? ", in use" : ""}`);
            const added = { presets: [...presets, preset] };
            if (await (now ? onUse(setupOf(preset), added) : onSave(added))) setAdding(false);
          }}
        />
      )}
    </div>
  );
}

/** What somebody else's preset holds is seen before it is added; its pictures
 *  are not loaded until then. */
function AddDialog({ onClose, onAdd }: { onClose: () => void; onAdd: (preset: DiscordPreset, now: boolean) => Promise<void> }) {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy["discord-read"]);
  const [text, setText] = useState("");
  const [preset, setPreset] = useState<DiscordPreset | null>(null);
  const read = async () => {
    const found = await run("discord-read", () => api.discordPresetRead(text));
    if (found) setPreset(found);
  };
  const links = preset ? linksOf(preset) : [];
  const scopes = preset ? Object.entries(preset.texts) : [];
  return (
    <Modal
      size="md"
      sticky
      title={preset ? `Preset "${preset.name}"` : "Add a preset from a code"}
      onClose={onClose}
      footer={
        preset ? (
          <>
            <Button variant="ghost" onClick={() => setPreset(null)}>
              Back
            </Button>
            <span className="grow" />
            <Button onClick={() => void onAdd(preset, false)}>Add</Button>
            <Button variant="primary" onClick={() => void onAdd(preset, true)}>
              Add and use
            </Button>
          </>
        ) : (
          <>
            <Button variant="ghost" onClick={onClose}>
              Cancel
            </Button>
            <Button variant="primary" busy={busy} disabled={!text.trim()} onClick={() => void read()}>
              Look at it
            </Button>
          </>
        )
      }
    >
      {preset ? (
        <>
          {links.length > 0 && (
            <>
              <Notice tone="warning">
                Your friends see its pictures and can press its buttons under your name. Add it only if you know who made it, and where {links.length === 1 ? "this address leads" : `these ${links.length} addresses lead`}.
              </Notice>
              <dl className="discord-links small">
                {links.map((l) => (
                  <div key={l.what + l.link}>
                    <dt className="muted">{l.what}</dt>
                    <dd className="mono">{l.link}</dd>
                  </div>
                ))}
              </dl>
            </>
          )}
          <p className="muted small">{scopes.length > 0 ? `It changes ${plural(scopes.length, "part")} of the status:` : "It changes no texts."}</p>
          {scopes.length > 0 && (
            <dl className="discord-links small">
              {scopes.map(([scope, own]) => (
                <div key={scope}>
                  <dt className="muted">{scopeName(scope)}</dt>
                  <dd>{[own.top, own.bottom, own.largeText, own.smallText].filter(Boolean).join(" · ") || "Pictures only"}</dd>
                </div>
              ))}
            </dl>
          )}
        </>
      ) : (
        <>
          <p className="muted small">Paste the code somebody gave you. You see what is in it before anything changes.</p>
          <textarea className="input share-code" autoFocus aria-label="Code of the preset" placeholder="DCMMD1.…" value={text} onChange={(e) => setText(e.target.value)} />
        </>
      )}
    </Modal>
  );
}
