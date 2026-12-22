// After a download: an archive that held several VPKs asks which of them to
// use (only its own VPKs, also when the download joined a mod that has other
// files). Every file stays in DCMM's storage, so the choice can be changed
// later on the mod's page in the Mods Library.

import { Files } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, plural } from "../lib/format";
import { logger } from "../lib/log";
import { fileTitle, unitsOfFile } from "../lib/modFiles";
import type { InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Modal, Notice } from "./ui";

export function FilePick() {
  const queue = useApp((s) => s.filePicks);
  const library = useApp((s) => s.library);
  const done = useApp((s) => s.donePicking);
  const pick = queue[0];
  const mod = pick ? library.mods.find((m) => m.id === pick.modId) : undefined;
  // The VPKs the download brought: those of its file, or the whole mod's
  // when it is not a file the mod keeps apart (a mod from disk).
  const file = mod?.files.find((f) => f.fileId === pick?.fileId && f.fileId !== 0);
  const units = !mod ? [] : file ? unitsOfFile(mod, file.key) : mod.files.length > 1 ? [] : mod.units.map((_, i) => i);
  const nothing = !!mod && units.length < 2;

  // A download with one VPK has nothing to choose. (Until the library has
  // the new mod, nothing is decided: it arrives right after the download's event.)
  useEffect(() => {
    if (pick && nothing) done(pick.modId, pick.fileId);
  }, [pick, nothing, done]);

  if (!mod || !pick || nothing) return null;
  // Opened anew when what is in use changes meanwhile (another file of the mod arrived).
  const used = units.map((i) => (mod.units[i].enabled ? 1 : 0)).join("");
  return <FilePickDialog key={`${mod.id}:${pick.fileId}:${used}`} mod={mod} units={units} fileId={pick.fileId} fileName={file && mod.files.length > 1 ? fileTitle(file) : null} />;
}

function FilePickDialog({ mod, units, fileId, fileName }: { mod: InstalledMod; units: number[]; fileId: number; fileName: string | null }) {
  const done = useApp((s) => s.donePicking);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const busy = useApp((s) => s.busy[`units:${mod.id}`] ?? false);
  // One entry per VPK of the download, in the mod's order.
  const [chosen, setChosen] = useState<boolean[]>(() => units.map((i) => mod.units[i].enabled));
  const count = chosen.filter(Boolean).length;
  const size = units.reduce((n, unit, i) => n + (chosen[i] ? mod.units[unit].size : 0), 0);
  const all = count === units.length;
  const changed = chosen.some((on, i) => on !== mod.units[units[i]].enabled);
  // Whether any VPK of the download is in use: one that joined its mod as a
  // variant arrives switched off, and choosing here puts it in use.
  const inUse = units.some((i) => mod.units[i].enabled);
  // The rest of the mod stays as it is; one VPK of the mod has to stay on.
  const selection = mod.units.map((u, i) => (units.includes(i) ? chosen[units.indexOf(i)] : u.enabled));
  const valid = selection.some(Boolean);

  const keep = () => {
    logger.info(`file pick for "${mod.name}": kept as installed`);
    done(mod.id, fileId);
  };
  const apply = async () => {
    if (!changed) return keep();
    const library = await run(`units:${mod.id}`, () => api.setUnitSelection(mod.id, selection));
    if (library) {
      logger.info(`file pick for "${mod.name}": ${count} of ${units.length} file(s) in use`);
      // First, so the dialog does not open anew for the changed files.
      done(mod.id, fileId);
      setLibrary(library);
    }
  };

  return (
    <Modal
      size="md"
      title={
        <span className="row">
          <Files size={20} aria-hidden /> Choose which files to use
        </span>
      }
      onClose={keep}
      footer={
        <>
          <Button variant="ghost" onClick={keep}>
            Keep as it is
          </Button>
          <Button variant="primary" autoFocus busy={busy} disabled={!valid} onClick={() => void apply()}>
            Use selected ({count})
          </Button>
        </>
      }
    >
      <p>
        {fileName ? (
          <>
            <strong>{fileName}</strong>, the file you added to <strong>{mod.name}</strong>, came with {units.length} VPK files.
          </>
        ) : (
          <>
            <strong>{mod.name}</strong> came with {units.length} VPK files.
          </>
        )}
      </p>
      {!inUse ? (
        <Notice tone="info">
          None of them is in use yet: the file changes the same things as the one the mod uses now. Tick what you want to use, or keep
          it as it is and switch later on the mod's page.
        </Notice>
      ) : mod.hasVariants ? (
        <Notice tone="warning">
          They replace the same game files, so they are variants of each other: usually one is enough. DCMM switched on the first.
        </Notice>
      ) : (
        <p className="muted small">All of them are switched on. Untick the ones you do not want.</p>
      )}
      <div className="row pick-head">
        <Button size="sm" variant="ghost" onClick={() => setChosen(units.map(() => !all))}>
          {all ? "Select none" : "Select all"}
        </Button>
        <span className="faint small">
          {count} of {units.length} selected · {formatBytes(size)}
        </span>
      </div>
      <ul className="pick-list">
        {units.map((position, index) => ({ unit: mod.units[position], index })).map(({ unit, index }) => (
          <li key={unit.file}>
            <label className="pick-row">
              <input
                type="checkbox"
                checked={chosen[index]}
                onChange={(e) => {
                  const on = e.target.checked;
                  setChosen((c) => c.map((v, i) => (i === index ? on : v)));
                }}
              />
              <span className="grow truncate" title={unit.label}>
                {unit.label}
              </span>
              <span className="faint small nowrap">
                {formatBytes(unit.size)} · {plural(unit.entryCount, "file")}
              </span>
            </label>
          </li>
        ))}
      </ul>
      <p className="faint small">
        Every file stays in DCMM's storage: the mod's page in the Mods Library can switch them on and off later.
      </p>
    </Modal>
  );
}
