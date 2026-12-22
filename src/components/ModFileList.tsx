import { ArrowUpCircle, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import { formatBytes, formatDate, plural } from "../lib/format";
import { logger } from "../lib/log";
import { fileInUse, fileTitle, unitsOfFile } from "../lib/modFiles";
import type { InstalledMod, LibraryState, ModFile } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button } from "./ui";

/** The files a mod holds from its GameBanana page, part of "Manage files":
 *  which are in use, with "Use this one" to switch between variants, an
 *  update per file, and removing a file. Shown when there is more than one. */
export function ModFileList({ mod }: { mod: InstalledMod }) {
  const key = `mod:${mod.id}`;
  const busy = useApp((s) => s.busy[key] ?? false);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const updateMods = useApp((s) => s.updateMods);
  const ask = useApp((s) => s.ask);
  const inUse = mod.files.filter((f) => fileInUse(mod, f.key));

  const change = async (what: string, call: () => Promise<LibraryState>, done?: string) => {
    logger.info(`"${mod.name}": ${what}`);
    const updated = await run(key, call, done);
    if (updated) setLibrary(updated);
  };
  const remove = async (file: ModFile, title: string) => {
    const vpks = unitsOfFile(mod, file.key).length;
    const ok = await ask({
      title: `Remove "${title}" from this mod?`,
      message: `${file.fileName || title} and its ${plural(vpks, "VPK")} are deleted from DCMM's storage. The mod's other files stay${fileInUse(mod, file.key) && inUse.length === 1 ? ", and the first of them is put in use" : ""}. You can download the file again from the list below.`,
      confirmLabel: "Remove file",
      danger: true,
    });
    if (ok) await change(`removing file ${file.fileName}`, () => api.removeModFile(mod.id, file.key), `Removed "${title}"`);
  };

  return (
    <>
      <div className="row manage-files-head">
        <strong className="small">Files of this mod</strong>
        <span className="faint small">
          {inUse.length} of {mod.files.length} in use
        </span>
      </div>
      <ul className="mod-file-list">
        {mod.files.map((file) => {
          const units = unitsOfFile(mod, file.key);
          const used = fileInUse(mod, file.key);
          const size = units.reduce((n, i) => n + mod.units[i].size, 0);
          const title = fileTitle(file);
          return (
            <li key={file.key} className={used ? "in-use" : undefined}>
              <div className="grow mod-file-text">
                <div className="row wrap">
                  <strong className="truncate" title={title}>
                    {title}
                  </strong>
                  {used ? <Badge tone="success">In use</Badge> : <Badge>Off</Badge>}
                  {file.update && (
                    <Badge tone="info" title={`New file: ${file.update.fileName}`}>
                      Update available
                    </Badge>
                  )}
                </div>
                <div className="faint small truncate" title={file.fileName}>
                  {file.fileName || "file not known yet"}
                  {file.fileAdded > 0 && ` · ${formatDate(file.fileAdded)}`} · {plural(units.length, "VPK")} · {formatBytes(size)}
                </div>
              </div>
              {file.update && (
                <Button
                  size="sm"
                  variant="primary"
                  icon={<ArrowUpCircle size={14} aria-hidden />}
                  disabled={busy}
                  aria-label={`Update ${title}`}
                  title={`Download ${file.update.fileName} in place of this file`}
                  onClick={() => void updateMods(mod.id, file.key)}
                >
                  Update
                </Button>
              )}
              {!used ? (
                <Button
                  size="sm"
                  disabled={busy}
                  aria-label={`Use ${title}`}
                  title="Switch this file on and switch off the files that change the same things"
                  onClick={() => void change(`using file ${file.fileName}`, () => api.useModFile(mod.id, file.key), `"${title}" is in use now`)}
                >
                  Use this one
                </Button>
              ) : inUse.length > 1 ? (
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={busy}
                  aria-label={`Take ${title} out of use`}
                  title="Switch this file off; it stays in the mod"
                  onClick={() => void change(`taking file ${file.fileName} out of use`, () => api.restModFile(mod.id, file.key))}
                >
                  Take out of use
                </Button>
              ) : null}
              <button
                type="button"
                className="mini"
                aria-label={`Remove ${title} from this mod`}
                title="Remove this file from the mod"
                disabled={busy || mod.files.length < 2}
                onClick={() => void remove(file, title)}
              >
                <Trash2 size={14} aria-hidden />
              </button>
            </li>
          );
        })}
      </ul>
      <p className="faint small">
        "Use this one" switches a file on and switches off the files that change the same things, so the game shows the one you
        chose. Files that change other things can be in use together.
      </p>
    </>
  );
}
