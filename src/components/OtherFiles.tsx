import { Archive, ArrowUpCircle, Download, Play } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, formatDate } from "../lib/format";
import { buildDownloadRequest } from "../lib/install";
import { logger } from "../lib/log";
import { fileTitle, holderOf } from "../lib/modFiles";
import { scanWords } from "../lib/scans";
import type { GbDetails, InstalledMod, RemoteFile } from "../lib/types";
import { useApp } from "../store/app";
import { ReportsLine } from "./ModReports";
import { ScanLine } from "./ScanLine";
import { Badge, Button, Notice, Spinner } from "./ui";

/** States of a download that has not arrived yet. */
const ON_ITS_WAY = ["queued", "downloading", "paused", "waiting", "installing"];

/** The files of a mod's GameBanana page that the mod does not hold yet,
 *  part of "Manage files": each can be downloaded into the mod (as another
 *  of its files), and the newer upload of a file it holds is its update. */
export function OtherFiles({ mod }: { mod: InstalledMod }) {
  const source = mod.source;
  const library = useApp((s) => s.library);
  const downloads = useApp((s) => s.downloads);
  const queueDownload = useApp((s) => s.queueDownload);
  const queueAllFiles = useApp((s) => s.queueAllFiles);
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

  const others = details.files.filter((f) => !mod.files.some((held) => held.fileId === f.id));
  const live = others.filter((f) => !f.archived);
  const archived = others.filter((f) => f.archived);
  const shown = showArchived ? [...live, ...archived] : live;
  // Only where two entries of one page could not be merged does another entry hold a file.
  const entryFor = (file: RemoteFile) => holderOf(library.mods, file.id)?.mod;
  const downloadFor = (file: RemoteFile) => downloads.find((d) => d.fileId === file.id && ON_ITS_WAY.includes(d.status));
  // Force update, for a mod with one file: the newest current file, even when no update was found.
  const only = mod.files.length === 1 ? mod.files[0] : null;
  const installedFile = only ? details.files.find((f) => f.id === only.fileId) : undefined;
  const newest = [...details.files].filter((f) => !f.archived).sort((a, b) => b.dateAdded - a.dateAdded)[0];
  // A file of this mod on its way to replace one it holds.
  const replacing = downloads.some((d) => d.isUpdate && ON_ITS_WAY.includes(d.status) && details.files.some((f) => f.id === d.fileId));
  /** Downloads the newest file in place of the mod's only file, after asking. */
  const forceUpdate = async (file: RemoteFile) => {
    if (!only) return;
    const ok = await ask({
      title: `Update "${mod.name}" to ${file.name}?`,
      message: `DCMM downloads ${file.name} (${formatBytes(file.size)}, uploaded ${formatDate(file.dateAdded)}) and puts it in place of ${installedFile ? installedFile.name : "the file you have"}. The mod keeps its place in the load order and whether it is switched on. ${keepsBackup ? "The file you have now is kept as a backup." : "No backup is kept: keeping the previous version is off in Settings > Mods."}`,
      confirmLabel: "Update",
    });
    if (!ok) return;
    logger.info(`force update of "${mod.name}": ${file.name}`);
    await queueDownload(buildDownloadRequest(details, file, { modId: mod.id, fileKey: only.key }));
  };
  /** Downloads a file into this mod; with `use`, it is put in use once it is there. */
  const add = (file: RemoteFile, use: boolean) => {
    logger.info(`"${mod.name}": downloading ${file.name} into the mod${use ? " to use it" : ""}`);
    void queueDownload(buildDownloadRequest(details, file, null, use));
  };
  const unreadable = (file: RemoteFile) => /\.rar$/i.test(file.name) && !rarSupported;
  // What "Download all" fetches: every current file whose row says "Download".
  const missing = live.filter((f) => f.scan.state !== "found" && !entryFor(f) && !downloadFor(f) && !unreadable(f) && !mod.files.some((held) => held.update?.fileId === f.id));
  const missingSize = formatBytes(missing.reduce((n, f) => n + f.size, 0));
  const addAll = () => {
    logger.info(`"${mod.name}": downloading ${missing.length} files into the mod (${missingSize})`);
    void queueAllFiles(
      missing.map((f) => buildDownloadRequest(details, f)),
      mod.name,
    );
  };

  return (
    <div className="other-files">
      <div className="row other-files-head">
        <strong className="small">More files of this mod on GameBanana</strong>
        <span className="faint small">{others.length === 0 ? "none" : `${live.length} current${archived.length > 0 ? `, ${archived.length} archived` : ""}`}</span>
        <span className="grow" />
        {only && newest && newest.id !== only.fileId && !mod.update && (
          <Button
            size="sm"
            icon={<ArrowUpCircle size={14} aria-hidden />}
            disabled={replacing || !!downloadFor(newest)}
            title={`No update was found, but ${newest.name} is newer than the file you have: download it in place of yours`}
            onClick={() => void forceUpdate(newest)}
          >
            Force update
          </Button>
        )}
        {missing.length >= 2 && (
          <Button
            size="sm"
            icon={<Download size={14} aria-hidden />}
            title={`Download these ${missing.length} files (${missingSize}) into this mod. What is in use stays in use; a file that changes the same things arrives switched off.`}
            onClick={addAll}
          >
            Download all ({missingSize})
          </Button>
        )}
      </div>
      {only && newest && newest.id === only.fileId && <p className="faint small">You have the newest file of this mod.</p>}
      {others.length === 0 && <p className="faint small">{mod.files.length > 1 ? "You have every file of this mod." : "This mod has no other files."}</p>}
      {shown.length > 0 && (
        <ul className="other-file-list">
          {shown.map((file) => {
            const entry = entryFor(file);
            const active = downloadFor(file);
            // The newer upload of a file the mod holds is that file's update.
            const updates = mod.files.find((held) => held.update?.fileId === file.id);
            const rar = unreadable(file);
            return (
              <li key={file.id} className={file.archived ? "archived" : undefined}>
                <div className="grow">
                  <div className="file-name truncate" title={file.name}>
                    {file.name}
                  </div>
                  <div className="faint small">
                    {formatBytes(file.size)} · {formatDate(file.dateAdded)}
                    {file.archived && " · archived"} · <ScanLine scan={file.scan} />
                    {file.description && ` · ${file.description}`}
                  </div>
                  <ReportsLine about={{ file: file.id, model: details.model, itemId: details.id, modName: mod.name, fileName: file.name }} action={false} />
                </div>
                {entry ? (
                  <>
                    <Badge tone="success">In your library</Badge>
                    <Button size="sm" variant="ghost" onClick={() => showInstalled(entry.id)}>
                      Show
                    </Button>
                  </>
                ) : active?.status === "paused" ? (
                  <Button size="sm" icon={<Play size={14} aria-hidden />} onClick={() => void resumeDownload(active.id)}>
                    Resume
                  </Button>
                ) : active ? (
                  <Button size="sm" busy disabled>
                    {active.status === "installing" ? "Installing" : active.status === "waiting" ? "Waiting for Deadlock to close" : "Downloading"}
                  </Button>
                ) : file.scan.state === "found" ? (
                  <Badge tone="danger" title={`${scanWords(file.scan).text}. DCMM does not download it.`}>
                    Not downloaded
                  </Badge>
                ) : updates ? (
                  <>
                    <Badge tone="info">{mod.files.length > 1 ? `Update for ${fileTitle(updates)}` : "Update for this mod"}</Badge>
                    <Button size="sm" variant="primary" icon={<ArrowUpCircle size={14} aria-hidden />} onClick={() => void updateMods(mod.id, updates.key)}>
                      Update
                    </Button>
                  </>
                ) : (
                  <>
                    <Badge tone="warning">needs download</Badge>
                    <Button
                      size="sm"
                      variant="ghost"
                      icon={<Download size={14} aria-hidden />}
                      disabled={rar}
                      aria-label={`Download ${file.name} into this mod`}
                      title={rar ? "This build cannot open .rar files" : "Download it into this mod. What is in use stays in use; a file that changes the same things arrives switched off."}
                      onClick={() => add(file, false)}
                    >
                      Download
                    </Button>
                    <Button
                      size="sm"
                      variant="primary"
                      disabled={rar}
                      aria-label={`Use ${file.name}`}
                      title={rar ? "This build cannot open .rar files" : "Download it into this mod and switch to it. The file in use now stays in the mod, switched off."}
                      onClick={() => add(file, true)}
                    >
                      Use this one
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
