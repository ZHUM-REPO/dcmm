// "Export for other mod managers": the library as a Mod Interchange bundle
// (a folder with mod-interchange.json and the mods' VPKs), which Deadlock
// Mod Manager and Grimoire can import.

import { FolderOpen, PackageOpen } from "lucide-react";
import { useEffect, useState } from "react";
import { api, pickFolder } from "../lib/api";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import type { ExportSummary } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Field, Modal, Notice, Toggle } from "./ui";

export function ExportDialog({ onClose }: { onClose: () => void }) {
  const library = useApp((s) => s.library);
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const [profiles, setProfiles] = useState(true);
  const [crosshairs, setCrosshairs] = useState(true);
  const [presets, setPresets] = useState<number | null>(null);
  const [summary, setSummary] = useState<ExportSummary | null>(null);
  const missing = library.missing?.length ?? 0;
  const mods = library.mods.length - missing;

  useEffect(() => {
    api
      .storeGet<unknown[]>("crosshairs")
      .then((saved) => setPresets(Array.isArray(saved) ? saved.length : 0))
      .catch(() => setPresets(0));
  }, []);

  const exportNow = async () => {
    const folder = await pickFolder("Choose where to save the export");
    if (!folder) return;
    logger.info(`export: to ${folder} (profiles ${profiles}, crosshairs ${crosshairs})`);
    const done = await run("export", () => api.exportInterchange(folder, profiles, crosshairs), "Export saved");
    if (done) setSummary(done);
  };

  return (
    <Modal
      title="Export for other mod managers"
      onClose={onClose}
      footer={
        summary ? (
          <>
            <span className="grow" />
            <Button icon={<FolderOpen size={15} aria-hidden />} onClick={() => void run("export-open", () => api.openExportFolder(summary.folder))}>
              Open folder
            </Button>
            <Button variant="primary" onClick={onClose}>
              Close
            </Button>
          </>
        ) : (
          <>
            <span className="grow" />
            <Button variant="ghost" onClick={onClose}>
              Cancel
            </Button>
            <Button variant="primary" icon={<PackageOpen size={15} aria-hidden />} disabled={mods === 0} busy={busy.export} onClick={() => void exportNow()}>
              Choose a folder and export
            </Button>
          </>
        )
      }
    >
      {summary ? (
        <>
          <Notice tone="success">
            Exported {plural(summary.mods, "mod")}, {plural(summary.profiles, "profile")} and {plural(summary.crosshairs, "crosshair")} to{" "}
            <span className="mono">{summary.folder}</span>.
          </Notice>
          {summary.skipped.length > 0 && (
            <Notice tone="warning">
              Left out: {summary.skipped.join("; ")}.
            </Notice>
          )}
          <p className="faint small">Open the folder's mod-interchange.json in the other mod manager's import.</p>
        </>
      ) : (
        <>
          <p className="faint">
            Saves your mods with their files, names, GameBanana links, on/off state and load order in the Mod Interchange format, which
            Deadlock Mod Manager and Grimoire can import. A new folder is made inside the one you choose; nothing in DCMM changes.
          </p>
          <div className="export-options">
            <Field inline label={`Mods (${mods})`} hint="Always included, with every VPK (the ones switched off as unused variants).">
              <Toggle checked label="Mods" disabled onChange={() => undefined} />
            </Field>
            <Field inline label={`Profiles (${library.profiles.profiles.length})`} hint="Each profile with its mods, on/off state and order.">
              <Toggle checked={profiles} label="Include profiles" onChange={setProfiles} />
            </Field>
            <Field inline label={`Crosshair presets (${presets ?? "…"})`} hint="Your saved crosshairs, as the game's crosshair settings.">
              <Toggle checked={crosshairs} label="Include crosshair presets" onChange={setCrosshairs} />
            </Field>
          </div>
          {missing > 0 && <p className="small warning-text">{plural(missing, "mod")} with files missing {missing === 1 ? "is" : "are"} left out.</p>}
        </>
      )}
    </Modal>
  );
}
