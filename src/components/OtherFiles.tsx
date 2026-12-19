import { Archive, ArrowUpCircle, Download, Play, Replace } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, formatDate } from "../lib/format";
import { buildDownloadRequest, fileLabel } from "../lib/install";
import { logger } from "../lib/log";
import type { GbDetails, InstalledMod, RemoteFile } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button, Notice, Spinner } from "./ui";

/** States of a download that has not arrived yet. */
const ON_ITS_WAY = ["queued", "downloading", "paused", "waiting", "installing"];

/** The other files of a GameBanana mod, part of "Manage files": which are in
 *  the library already (each file is a library entry of its own), which are
 *  on their way, and which still need downloading. */
export function OtherFiles({ mod }: { mod: InstalledMod }) {
  const source = mod.source;
  const library = useApp((s) => s.library);
  const downloads = useApp((s) => s.downloads);
  const queueDownload = useApp((s) => s.queueDownload);
  const resumeDownload = useApp((s) => s.resumeDownload);
  const showInstalled = useApp((s) => s.showInstalled);
  const updateMods = useApp((s) => s.updateMods);
  const ask = useApp((s) => s.ask);
  const keepsBackup = useApp((s) => s.settings.backupBeforeUpdate);
  const rarSupported = useApp((s) => s.boot?.rarSupported ?? true);
  const [details, setDetails] = useState<GbDetails | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [showArchived, setShowArchived] = useState(false);

  const model = source.type === "gameBanana" ? source.model : null;
  const itemId = source.type === "gameBanana" ? source.itemId : null;
  useEffect(() => {
    if (!model || itemId === null) return;
    let cancelled = false;
    setDetails(null);
    setError(null);
    api
      .gbDetails(model, itemId)
      .then((d) => !cancelled && setDetails(d))
      .catch((e: Error) => {
        logger.warn(`could not load the files of ${model} #${itemId}`, e);
        if (!cancelled) setError(e.message);
      });
    return () => {
      cancelled = true;
    };
  }, [model, itemId, attempt]);

  if (source.type !== "gameBanana") return null;
  if (error) {
    return (
      <Notice tone="warning">
        The mod's other files could not be listed: {error}{" "}
        <Button size="sm" variant="ghost" onClick={() => setAttempt((n) => n + 1)}>
          Try again
        </Button>
      </Notice>
    );
  }
  if (!details) return <Spinner label="Asking GameBanana for the mod's files" />;

  const others = details.files.filter((f) => f.id !== source.fileId);
  const live = others.filter((f) => !f.archived);
  const archived = others.filter((f) => f.archived);
  const shown = showArchived ? [...live, ...archived] : live;
  const entryFor = (file: RemoteFile) =>
    library.mods.find((m) => m.source.type === "gameBanana" && m.source.fileId === file.id);
  const downloadFor = (file: RemoteFile) => downloads.find((d) => d.fileId === file.id && ON_ITS_WAY.includes(d.status));
  // Force update: the newest current file, even when no update was found.
  const installedFile = details.files.find((f) => f.id === source.fileId);
  const newest = [...details.files].filter((f) => !f.archived).sort((a, b) => b.dateAdded - a.dateAdded)[0];
  // A file of this mod on its way to replace the installed one.
  const replacing = downloads.some((d) => d.isUpdate && ON_ITS_WAY.includes(d.status) && details.files.some((f) => f.id === d.fileId));
  /** Downloads `file` and puts it in place of the installed one, after asking. */
  const useInstead = async (file: RemoteFile, why: "newest" | "chosen") => {
    const ok = await ask({
      title: why === "newest" ? `Update "${mod.name}" to ${file.name}?` : `Use ${file.name} instead?`,
      message: `DCMM downloads ${file.name} (${formatBytes(file.size)}, uploaded ${formatDate(file.dateAdded)}) and puts it in place of ${installedFile ? installedFile.name : "the file you have"}. The mod keeps its place in the load order and whether it is switched on. ${keepsBackup ? "The file you have now is kept as a backup." : "No backup is kept: keeping the previous version is off in Settings > Mods."}`,
      confirmLabel: why === "newest" ? "Update" : "Use this file",
    });
    if (!ok) return;
    logger.info(`force update of "${mod.name}": ${file.name} (${why})`);
    await queueDownload(buildDownloadRequest(details, file, mod.id));
  };

  return (
    <div className="other-files">
      <div className="row other-files-head">
        <strong className="small">Other files of this mod on GameBanana</strong>
        <span className="faint small">{others.length === 0 ? "none" : `${live.length} current${archived.length > 0 ? `, ${archived.length} archived` : ""}`}</span>
        <span className="grow" />
        {newest && newest.id !== source.fileId && !mod.update && (
          <Button
            size="sm"
            icon={<ArrowUpCircle size={14} aria-hidden />}
            disabled={replacing || !!downloadFor(newest)}
            title={`No update was found, but ${newest.name} is newer than the file you have: download it in place of yours`}
            onClick={() => void useInstead(newest, "newest")}
          >
            Force update
          </Button>
        )}
      </div>
      {newest && newest.id === source.fileId && <p className="faint small">You have the newest file of this mod.</p>}
      {others.length === 0 && <p className="faint small">This mod has no other files.</p>}
      {shown.length > 0 && (
        <ul className="other-file-list">
          {shown.map((file) => {
            const entry = entryFor(file);
            const active = downloadFor(file);
            // The newer file this entry is updated to is not another file.
            const isUpdate = mod.update?.fileId === file.id;
            const rar = /\.rar$/i.test(file.name) && !rarSupported;
            return (
              <li key={file.id} className={file.archived ? "archived" : undefined}>
                <div className="grow">
                  <div className="file-name truncate" title={file.name}>
                    {file.name}
                  </div>
                  <div className="faint small">
                    {formatBytes(file.size)} · {formatDate(file.dateAdded)}
                    {file.archived && " · archived"}
                    {file.description && ` · ${file.description}`}
                  </div>
                </div>
                {entry ? (
                  <>
                    <Badge tone="success">In your library</Badge>
                    <Button size="sm" variant="ghost" onClick={() => showInstalled(entry.id)}>
                      Show
                    </Button>
                  </>
                ) : isUpdate && !active ? (
                  <>
                    <Badge tone="info">Update for this mod</Badge>
                    <Button size="sm" variant="primary" icon={<ArrowUpCircle size={14} aria-hidden />} onClick={() => void updateMods(mod.id)}>
                      Update
                    </Button>
                  </>
                ) : active?.status === "paused" ? (
                  <Button size="sm" icon={<Play size={14} aria-hidden />} onClick={() => void resumeDownload(active.id)}>
                    Resume
                  </Button>
                ) : active ? (
                  <Button size="sm" busy disabled>
                    {active.status === "installing" ? "Installing" : "Downloading"}
                  </Button>
                ) : (
                  <>
                    <Badge tone="warning">needs download</Badge>
                    <Button
                      size="sm"
                      variant="ghost"
                      icon={<Replace size={14} aria-hidden />}
                      disabled={rar || replacing}
                      aria-label={`Use ${file.name} instead`}
                      title={rar ? "This build cannot open .rar files" : "Download it and put it in place of the file this mod has now"}
                      onClick={() => void useInstead(file, "chosen")}
                    >
                      Use instead
                    </Button>
                    <Button
                      size="sm"
                      variant="primary"
                      icon={<Download size={14} aria-hidden />}
                      disabled={rar}
                      title={rar ? "This build cannot open .rar files" : "Download it as a library entry of its own"}
                      // Named after its file, so it can be told apart from this entry.
                      onClick={() => void queueDownload(buildDownloadRequest(details, file, null, fileLabel(file)))}
                    >
                      Download
                    </Button>
                  </>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {archived.length > 0 && (
        <Button size="sm" variant="ghost" icon={<Archive size={14} aria-hidden />} onClick={() => setShowArchived((v) => !v)}>
          {showArchived ? "Hide archived files" : `Show ${archived.length} archived ${archived.length === 1 ? "file" : "files"}`}
        </Button>
      )}
    </div>
  );
}
