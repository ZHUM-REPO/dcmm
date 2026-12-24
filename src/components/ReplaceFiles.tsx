// "Replace files" on a mod added from files: newer VPKs (or an archive) go in
// place of the mod's own, and the mod keeps its name, details, place in the
// load order and on/off state.

import { ArrowDown, ArrowUp, FileWarning, FolderOpen, Package, Replace, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api, pickFolder, pickModFiles } from "../lib/api";
import { formatBytes, plural } from "../lib/format";
import { logger } from "../lib/log";
import type { InstalledMod, LocalPart, LocalPreview } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button } from "./ui";

export function ReplaceFiles({ mod }: { mod: InstalledMod }) {
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const busy = useApp((s) => s.busy);
  const keepsBackup = useApp((s) => s.settings.backupBeforeUpdate);
  const [preview, setPreview] = useState<LocalPreview | null>(null);
  const [parts, setParts] = useState<LocalPart[]>([]);

  // Another mod opened in the same dialog starts over.
  useEffect(() => {
    setPreview(null);
    setParts([]);
  }, [mod.id]);

  const choose = async (paths: string[]) => {
    if (paths.length === 0) return;
    const found = await run(`replace-preview:${mod.id}`, () => api.previewLocalMod(paths));
    if (!found) return;
    logger.info(`replace files of "${mod.name}": ${found.archive ? "an archive" : plural(found.parts.length, "VPK")} chosen`);
    setPreview(found);
    setParts(found.parts);
  };
  const reset = () => {
    setPreview(null);
    setParts([]);
  };
  const move = (index: number, by: -1 | 1) => {
    const next = [...parts];
    const [part] = next.splice(index, 1);
    next.splice(index + by, 0, part);
    setParts(next);
  };

  const readable = parts.filter((p) => !p.problem);
  const ready = !!preview && (!!preview.archive || readable.length > 0);
  const replace = async () => {
    if (!preview || !ready) return;
    const library = await run(
      `replace:${mod.id}`,
      () => api.replaceLocalMod({ id: mod.id, archive: preview.archive, parts: preview.archive ? [] : readable.map((p) => ({ label: p.label, path: p.path })), fonts: preview.fonts }),
      `The files of "${mod.name}" were replaced`,
    );
    if (library) {
      setLibrary(library);
      reset();
    }
  };

  return (
    <section className="replace-files">
      <h3>
        <Replace size={15} aria-hidden /> Replace files
      </h3>
      {!preview ? (
        <>
          <p className="faint small">
            Put other files in place of this mod's VPKs, such as a newer version you downloaded yourself. The mod keeps its name, details,
            place in the load order and whether it is switched on.
          </p>
          <div className="row wrap">
            <Button size="sm" icon={<Package size={14} aria-hidden />} busy={busy[`replace-preview:${mod.id}`]} onClick={async () => choose(await pickModFiles())}>
              Choose files…
            </Button>
            <Button
              size="sm"
              icon={<FolderOpen size={14} aria-hidden />}
              busy={busy[`replace-preview:${mod.id}`]}
              onClick={async () => {
                const folder = await pickFolder("Choose a folder with the new .vpk files");
                if (folder) await choose([folder]);
              }}
            >
              Choose a folder…
            </Button>
          </div>
        </>
      ) : (
        <>
          <div className="replace-compare">
            <div>
              <strong className="small">Now</strong>
              <ul className="replace-list">
                {mod.units.map((unit) => (
                  <li key={unit.file} className="mono small truncate">
                    {unit.label}
                  </li>
                ))}
              </ul>
            </div>
            <div>
              <strong className="small">New</strong>
              {preview.archive ? (
                <p className="small">Archive: {preview.archive.split(/[\\/]/).pop()} (its VPKs are read when it is put in)</p>
              ) : (
                <ul className="replace-list">
                  {parts.map((part, index) => (
                    <li key={part.path} className="row replace-new">
                      <span className={`mono small truncate grow${part.problem ? " warning-text" : ""}`} title={part.problem ?? `${formatBytes(part.size)}`}>
                        {part.label}
                      </span>
                      {part.problem && (
                        <Badge tone="warning">
                          <FileWarning size={11} aria-hidden /> Unreadable
                        </Badge>
                      )}
                      {parts.length > 1 && (
                        <>
                          <button type="button" className="mini" aria-label={`Move ${part.label} up`} disabled={index === 0} onClick={() => move(index, -1)}>
                            <ArrowUp size={13} aria-hidden />
                          </button>
                          <button type="button" className="mini" aria-label={`Move ${part.label} down`} disabled={index === parts.length - 1} onClick={() => move(index, 1)}>
                            <ArrowDown size={13} aria-hidden />
                          </button>
                          <button type="button" className="mini danger" aria-label={`Leave out ${part.label}`} onClick={() => setParts(parts.filter((p) => p !== part))}>
                            <X size={13} aria-hidden />
                          </button>
                        </>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </div>
          {parts.length > readable.length && (
            <p className="small warning-text">{plural(parts.length - readable.length, "file")} cannot be read and will be left out.</p>
          )}
          <p className="small faint">
            {keepsBackup
              ? "The current files are kept as a backup, so this can be undone in Settings > Backups."
              : "The current files are deleted: keeping the previous version when updating a mod is off in Settings > Mods."}
          </p>
          <div className="row wrap">
            <Button size="sm" variant="danger" icon={<Replace size={14} aria-hidden />} disabled={!ready} busy={busy[`replace:${mod.id}`]} onClick={() => void replace()}>
              Replace the files
            </Button>
            <Button size="sm" variant="ghost" onClick={reset}>
              Cancel
            </Button>
          </div>
        </>
      )}
    </section>
  );
}
