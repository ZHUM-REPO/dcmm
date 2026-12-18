// After a download: a mod whose archive held several VPKs asks which of them
// to use. Every file stays in DCMM's storage, so the choice can be changed
// later on the mod's page in the Mods Library.

import { Files } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, plural } from "../lib/format";
import { logger } from "../lib/log";
import type { InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Modal, Notice } from "./ui";

export function FilePick() {
  const queue = useApp((s) => s.filePicks);
  const library = useApp((s) => s.library);
  const done = useApp((s) => s.donePicking);
  const modId = queue[0];
  const mod = modId ? library.mods.find((m) => m.id === modId) : undefined;
  const single = !!mod && mod.units.length < 2;

  // A mod with one VPK has nothing to choose. (Until the library has the new
  // mod, nothing is decided: it arrives right after the download's event.)
  useEffect(() => {
    if (modId && single) done(modId);
  }, [modId, single, done]);

  if (!mod || single) return null;
  return <FilePickDialog key={mod.id} mod={mod} />;
}

function FilePickDialog({ mod }: { mod: InstalledMod }) {
  const done = useApp((s) => s.donePicking);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const busy = useApp((s) => s.busy[`units:${mod.id}`] ?? false);
  const [chosen, setChosen] = useState<boolean[]>(() => mod.units.map((u) => u.enabled));
  const count = chosen.filter(Boolean).length;
  const size = mod.units.reduce((n, u, i) => n + (chosen[i] ? u.size : 0), 0);
  const all = count === mod.units.length;
  const changed = chosen.some((on, i) => on !== mod.units[i].enabled);

  const keep = () => {
    logger.info(`file pick for "${mod.name}": kept as installed`);
    done(mod.id);
  };
  const apply = async () => {
    if (!changed) return keep();
    const library = await run(`units:${mod.id}`, () => api.setUnitSelection(mod.id, chosen));
    if (library) {
      logger.info(`file pick for "${mod.name}": ${count} of ${mod.units.length} file(s) in use`);
      setLibrary(library);
      done(mod.id);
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
          <Button variant="primary" autoFocus busy={busy} disabled={count === 0} onClick={() => void apply()}>
            Use selected ({count})
          </Button>
        </>
      }
    >
      <p>
        <strong>{mod.name}</strong> came with {mod.units.length} VPK files.
      </p>
      {mod.hasVariants ? (
        <Notice tone="warning">
          They replace the same game files, so they are variants of each other: usually one is enough. DCMM switched on the first.
        </Notice>
      ) : (
        <p className="muted small">All of them are switched on. Untick the ones you do not want.</p>
      )}
      <div className="row pick-head">
        <Button size="sm" variant="ghost" onClick={() => setChosen(mod.units.map(() => !all))}>
          {all ? "Select none" : "Select all"}
        </Button>
        <span className="faint small">
          {count} of {mod.units.length} selected · {formatBytes(size)}
        </span>
      </div>
      <ul className="pick-list">
        {mod.units.map((unit, index) => (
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
