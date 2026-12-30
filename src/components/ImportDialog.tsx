// "Import from other mod managers": brings in a Mod Interchange bundle (a
// folder with mod-interchange.json and the mods' VPKs), as Deadlock Mod
// Manager, Grimoire and DCMM itself export them. The mods are copied into
// DCMM's own storage; the bundle is never changed.

import { FileJson, FolderOpen, Link2, PackagePlus, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import { api, pickFolder, pickInterchangeFile } from "../lib/api";
import { formatBytes, plural } from "../lib/format";
import { logger } from "../lib/log";
import type { ImportModPreview, ImportPreview, ImportResult } from "../lib/types";
import { useApp } from "../store/app";
import { TakingProgress } from "./TakingProgress";
import { Badge, Button, Field, Modal, Notice, Toggle } from "./ui";

const STATUS_LABEL: Record<ImportModPreview["status"], string> = {
  new: "New",
  inLibrary: "In your library",
  missing: "Files missing",
};

export function ImportDialog({ onClose }: { onClose: () => void }) {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const ask = useApp((s) => s.ask);
  const setLibrary = useApp((s) => s.setLibrary);
  const importBundle = useApp((s) => s.importBundle);
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [profiles, setProfiles] = useState(true);
  const [crosshairs, setCrosshairs] = useState(true);
  const [result, setResult] = useState<ImportResult | null>(null);
  const [straysRemoved, setStraysRemoved] = useState(false);

  const importable = useMemo(() => preview?.mods.filter((m) => m.status === "new") ?? [], [preview]);
  const chosen = importable.filter((m) => picked.has(m.key));

  const open = async (path: string | null) => {
    if (!path) return;
    logger.info(`import: reading the bundle at ${path}`);
    const read = await run("import-read", () => api.previewInterchange(path));
    if (!read) return;
    logger.info(`import: ${read.mods.length} mod(s), ${read.profiles.length} profile(s), ${read.crosshairs} crosshair(s), ${read.notes.length} note(s)`);
    setPreview(read);
    setPicked(new Set(read.mods.filter((m) => m.status === "new").map((m) => m.key)));
    setProfiles(read.profiles.length > 0);
    setCrosshairs(read.crosshairs > 0);
  };

  const toggle = (key: string) =>
    setPicked((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });

  const importNow = async () => {
    if (!preview) return;
    const options = { keys: chosen.map((m) => m.key), profiles: profiles && preview.profiles.length > 0, crosshairs: crosshairs && preview.crosshairs > 0 };
    logger.info(`import: ${options.keys.length} mod(s) from ${preview.path} (profiles ${options.profiles}, crosshairs ${options.crosshairs})`);
    setResult(await importBundle(preview.path, options));
  };

  const removeStrays = async (strays: string[]) => {
    const one = strays.length === 1;
    const ok = await ask({
      title: one ? `Delete ${strays[0]}?` : `Delete ${strays.length} files?`,
      message: `${one ? "It is" : `${strays.join(", ")} are`} deleted from the game's addons folder, with any chunk files that belong to ${one ? "it" : "them"}. DCMM now has its own copy of the same mod${one ? "" : "s"}, so nothing is lost from your library, but this cannot be undone.`,
      confirmLabel: one ? "Delete" : `Delete ${strays.length}`,
      danger: true,
    });
    if (!ok) return;
    const library = await run("import-strays", () => api.deleteUnmanaged(strays), `Deleted ${plural(strays.length, "file")}`);
    if (!library) return;
    setLibrary(library);
    setStraysRemoved(true);
  };

  const canImport = preview !== null && (chosen.length > 0 || (profiles && preview.profiles.length > 0) || (crosshairs && preview.crosshairs > 0));
  const importLabel = chosen.length === 0 ? "Import" : chosen.length === 1 ? "Import 1 mod" : `Import ${chosen.length} mods`;

  return (
    <Modal
      title="Import from other mod managers"
      size="lg"
      onClose={onClose}
      footer={
        result ? (
          <>
            <span className="grow" />
            <Button variant="primary" onClick={onClose}>
              Done
            </Button>
          </>
        ) : preview ? (
          <>
            <Button variant="ghost" onClick={() => setPreview(null)}>
              Choose another bundle
            </Button>
            <span className="grow" />
            <Button variant="ghost" onClick={onClose}>
              Cancel
            </Button>
            <Button variant="primary" icon={<PackagePlus size={15} aria-hidden />} disabled={!canImport} busy={busy.import} onClick={() => void importNow()}>
              {importLabel}
            </Button>
          </>
        ) : (
          <>
            <span className="grow" />
            <Button variant="ghost" onClick={onClose}>
              Cancel
            </Button>
          </>
        )
      }
    >
      {result ? (
        <ImportSummary result={result} straysRemoved={straysRemoved} removing={busy["import-strays"]} onRemoveStrays={(strays) => void removeStrays(strays)} />
      ) : preview ? (
        <>
          <p className="faint small">
            {preview.source ? <>Exported by {preview.source}. </> : null}
            <span className="mono">{preview.path}</span>
          </p>
          <TakingProgress />
          {preview.notes.length > 0 && (
            <Notice tone="warning">
              <ul className="import-notes">
                {preview.notes.map((note) => (
                  <li key={note}>{note}</li>
                ))}
              </ul>
            </Notice>
          )}
          {preview.mods.length === 0 ? (
            <p className="faint">This bundle has no mods.</p>
          ) : (
            <>
              <div className="row import-head">
                <strong className="grow">Mods ({preview.mods.length})</strong>
                {importable.length > 1 && (
                  <>
                    <Button size="sm" variant="ghost" onClick={() => setPicked(new Set(importable.map((m) => m.key)))}>
                      Select all new
                    </Button>
                    <Button size="sm" variant="ghost" onClick={() => setPicked(new Set())}>
                      Select none
                    </Button>
                  </>
                )}
              </div>
              <ul className="import-list">
                {preview.mods.map((mod) => {
                  const can = mod.status === "new";
                  return (
                    <li key={mod.key} className={`import-row${can && picked.has(mod.key) ? "" : " off"}`}>
                      <input
                        type="checkbox"
                        className="select-box"
                        checked={can && picked.has(mod.key)}
                        disabled={!can}
                        aria-label={`Import ${mod.name}`}
                        onChange={() => toggle(mod.key)}
                      />
                      <div className="grow import-main">
                        <strong className="truncate">{mod.name}</strong>
                        <span className="small faint">
                          {mod.origin}
                          {mod.hero && ` · ${mod.hero}`} · {plural(mod.files, "file")}
                          {mod.size > 0 && `, ${formatBytes(mod.size)}`} · {mod.enabled ? "on" : "off"} in the exported profile
                        </span>
                        {mod.reason && <span className="small faint">{mod.reason}</span>}
                      </div>
                      <Badge tone={mod.status === "new" ? "accent" : mod.status === "missing" ? "danger" : "muted"}>{STATUS_LABEL[mod.status]}</Badge>
                    </li>
                  );
                })}
              </ul>
            </>
          )}
          <div className="export-options">
            {preview.profiles.length > 0 && (
              <Field
                inline
                label={`Profiles (${preview.profiles.length})`}
                hint={preview.profiles.map((p) => `${p.name} goes into ${p.into ? `your profile ${p.into}` : "a new profile"}`).join("; ") + ". Only mods of this import move in a profile you already have."}
              >
                <Toggle checked={profiles} label="Import profiles" onChange={setProfiles} />
              </Field>
            )}
            {preview.crosshairs > 0 && (
              <Field inline label={`Crosshair presets (${preview.crosshairs})`} hint="Added to your saved crosshairs on the Crosshairs page.">
                <Toggle checked={crosshairs} label="Import crosshair presets" onChange={setCrosshairs} />
              </Field>
            )}
          </div>
          <p className="faint small">New mods go after the ones you have, in the bundle's order and with its on/off state. The bundle itself is not changed.</p>
        </>
      ) : (
        <>
          <p className="faint">
            Brings in the mods, profiles and crosshair presets that another mod manager saved in the Mod Interchange format (Deadlock Mod Manager
            and Grimoire can export it). Each mod is copied into DCMM with its name, GameBanana link, on/off state and load order; mods you
            already have are left alone.
          </p>
          <div className="row import-choose">
            <Button variant="primary" icon={<FolderOpen size={15} aria-hidden />} busy={busy["import-read"]} onClick={async () => open(await pickFolder("Choose the exported folder"))}>
              Choose the exported folder
            </Button>
            <Button icon={<FileJson size={15} aria-hidden />} onClick={async () => open(await pickInterchangeFile())}>
              Choose its mod-interchange.json
            </Button>
          </div>
        </>
      )}
    </Modal>
  );
}

function ImportSummary({
  result,
  straysRemoved,
  removing,
  onRemoveStrays,
}: {
  result: ImportResult;
  straysRemoved: boolean;
  removing?: boolean;
  onRemoveStrays: (strays: string[]) => void;
}) {
  const parts: string[] = [`${plural(result.imported.length, "mod")}`];
  if (result.profilesCreated.length > 0) parts.push(`${plural(result.profilesCreated.length, "new profile")} (${result.profilesCreated.join(", ")})`);
  if (result.crosshairs.length > 0) parts.push(plural(result.crosshairs.length, "crosshair preset"));
  const listed = parts.length > 1 ? `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}` : parts[0];
  return (
    <>
      <Notice tone={result.failed.length > 0 ? "warning" : "success"}>
        Imported {listed}.
        {result.profilesUpdated.length > 0 && ` New mods were added to ${result.profilesUpdated.length === 1 ? "your profile" : "your profiles"} ${result.profilesUpdated.join(", ")}.`}
      </Notice>
      {result.imported.length > 0 && <p className="small faint">{result.imported.join(", ")}</p>}
      {result.skipped.length > 0 && <Notice tone="info">Left out: {result.skipped.join("; ")}.</Notice>}
      {result.failed.length > 0 && <Notice tone="danger">Could not import: {result.failed.join("; ")}.</Notice>}
      {result.strays.length > 0 &&
        (straysRemoved ? (
          <Notice tone="success">The leftover {result.strays.length === 1 ? "copy was" : "copies were"} deleted from the game's addons folder.</Notice>
        ) : (
          <Notice
            tone="warning"
            actions={
              <Button size="sm" variant="primary" icon={<Trash2 size={14} aria-hidden />} busy={removing} onClick={() => onRemoveStrays(result.strays)}>
                Delete {result.strays.length === 1 ? "it" : "them"}
              </Button>
            }
          >
            {result.strays.length === 1
              ? `${result.strays[0]} in the game's addons folder is the same as a file you just imported: the other mod manager left it there. The game loads it besides DCMM's copy, so switching that mod off in DCMM would not take it out of the game.`
              : `${result.strays.join(", ")} in the game's addons folder are the same as files you just imported: the other mod manager left them there. The game loads them besides DCMM's copies, so switching those mods off in DCMM would not take them out of the game.`}
          </Notice>
        ))}
      {result.local > 0 && (
        <p className="small faint">
          <Link2 size={13} aria-hidden /> {result.local === 1 ? "1 imported mod is a local file" : `${result.local} imported mods are local files`}: open{" "}
          {result.local === 1 ? "it" : "one"} in the Mods Library and choose Find on GameBanana to link it to its page, so DCMM can check it for updates.
        </p>
      )}
    </>
  );
}
