// Reviewing the VPKs in the game's addons folder that DCMM did not put
// there (copied in by hand or by another tool): what each one holds, where it
// is, and taking it into the library or deleting it.

import { FileSearch, FileWarning, FolderOpen, PackagePlus, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, kindLabel, plural, timeAgo } from "../lib/format";
import { logger } from "../lib/log";
import { readPref, writePref } from "../lib/prefs";
import type { UnmanagedFile } from "../lib/types";
import { useApp } from "../store/app";
import { TakingProgress } from "./TakingProgress";
import { Badge, Button, Empty, Modal, Notice, Spinner } from "./ui";

/** The files the notice was hidden for: it shows again when they change. */
const HIDDEN_PREF = "unmanaged-hidden";
const NONE: string[] = [];

/** The notice about unrecognized files in the addons folder (on the
 *  Dashboard and in the Mods Library), with Review files, Add to library and
 *  Hide. Hidden, it stays away until other files show up. */
export function UnmanagedNotice() {
  const unmanaged = useApp((s) => s.library.deploy?.unmanaged) ?? NONE;
  const busy = useApp((s) => s.busy.unmanaged);
  const takeFiles = useApp((s) => s.takeFiles);
  const toast = useApp((s) => s.toast);
  const [hidden, setHidden] = useState(() => readPref(HIDDEN_PREF) ?? "");
  const [reviewing, setReviewing] = useState(false);
  const key = unmanaged.join("|");
  const one = unmanaged.length === 1;

  const takeAll = async () => {
    const taken = await takeFiles(unmanaged);
    if (taken > 0) toast("success", `Added ${plural(taken, "file")} to the library`);
  };
  const hide = () => {
    logger.info(`unrecognized files: notice hidden for ${unmanaged.join(", ")}`);
    writePref(HIDDEN_PREF, key);
    setHidden(key);
  };

  return (
    <>
      {unmanaged.length > 0 && hidden !== key && (
        <Notice
          tone="info"
          actions={
            <>
              <Button size="sm" variant="primary" icon={<FileSearch size={14} aria-hidden />} onClick={() => setReviewing(true)}>
                Review files
              </Button>
              <Button size="sm" busy={busy} onClick={() => void takeAll()}>
                Add {one ? "it" : "all"} to the library
              </Button>
              <Button size="sm" variant="ghost" title="Hide this notice until other files show up in the addons folder" onClick={hide}>
                Hide
              </Button>
            </>
          }
        >
          {one ? "1 unrecognized file" : `${unmanaged.length} unrecognized files`} in the addons folder (
          {unmanaged.slice(0, 3).join(", ")}
          {unmanaged.length > 3 ? ", …" : ""}): DCMM did not put {one ? "it" : "them"} there. The game loads {one ? "it" : "them"}{" "}
          anyway; DCMM leaves {one ? "it" : "them"} alone and gives its own mods other numbers.
          <TakingProgress />
        </Notice>
      )}
      {reviewing && <UnmanagedReview onClose={() => setReviewing(false)} />}
    </>
  );
}

/** "Skin · Haze · 64 files", or why the file could not be read. */
function whatItHolds(file: UnmanagedFile): string {
  if (file.problem) return `Could not be read: ${file.problem}`;
  const parts = [file.kind ? kindLabel(file.kind) : null, file.hero, file.entries !== null ? plural(file.entries, "file") : null];
  return parts.filter(Boolean).join(" · ");
}

export function UnmanagedReview({ onClose }: { onClose: () => void }) {
  const run = useApp((s) => s.run);
  const takeFiles = useApp((s) => s.takeFiles);
  const toast = useApp((s) => s.toast);
  const ask = useApp((s) => s.ask);
  const setLibrary = useApp((s) => s.setLibrary);
  const busy = useApp((s) => s.busy);
  // The list is read again whenever the folder's unmanaged files change.
  const names = useApp((s) => (s.library.deploy?.unmanaged ?? []).join("|"));
  const [files, setFiles] = useState<UnmanagedFile[] | null>(null);

  useEffect(() => {
    let current = true;
    void (async () => {
      const list = await run("unmanaged-list", () => api.listUnmanaged());
      if (current && list) {
        logger.debug(`unrecognized files: reviewing ${plural(list.length, "file")}`);
        setFiles(list);
      }
    })();
    return () => {
      current = false;
    };
  }, [names, run]);

  const take = async (picked: UnmanagedFile[]) => {
    const taken = await takeFiles(picked.map((f) => f.name));
    if (taken > 0) toast("success", `Added ${plural(taken, "file")} to the library`);
  };
  const remove = async (picked: UnmanagedFile[]) => {
    const one = picked.length === 1;
    const parts = picked.reduce((n, f) => n + f.chunks.length, 0);
    const ok = await ask({
      title: one ? `Delete ${picked[0].name}?` : `Delete ${picked.length} files?`,
      message: `${one ? "It is" : `${picked.map((f) => f.name).join(", ")} are`} deleted from the game's addons folder${parts > 0 ? `, with ${plural(parts, "chunk file")} that belong${parts === 1 ? "s" : ""} to ${one ? "it" : "them"}` : ""}. DCMM keeps no copy, so this cannot be undone. Add ${one ? "it" : "them"} to the library instead to keep ${one ? "it" : "them"}.`,
      confirmLabel: one ? "Delete" : `Delete ${picked.length}`,
      danger: true,
    });
    if (!ok) return;
    const library = await run("unmanaged", () => api.deleteUnmanaged(picked.map((f) => f.name)), `Deleted ${plural(picked.length, "file")}`);
    if (library) setLibrary(library);
  };
  const reveal = (file: UnmanagedFile) => void run(`reveal:${file.name}`, () => api.revealUnmanaged(file.name));

  const count = files?.length ?? 0;
  // A file DCMM cannot read cannot be taken in, only deleted.
  const readable = (files ?? []).filter((f) => !f.problem);
  return (
    <Modal
      size="lg"
      title="Unrecognized files in the addons folder"
      onClose={onClose}
      footer={
        <>
          {readable.length > 1 && (
            <Button icon={<PackagePlus size={15} aria-hidden />} busy={busy.unmanaged} onClick={() => void take(readable)}>
              Add {readable.length === count ? `all ${count}` : `the ${readable.length} readable ones`} to the library
            </Button>
          )}
          {count > 1 && (
            <Button variant="danger" icon={<Trash2 size={15} aria-hidden />} busy={busy.unmanaged} onClick={() => void remove(files ?? [])}>
              Delete all {count}
            </Button>
          )}
          <span className="grow" />
          <Button onClick={onClose}>Close</Button>
        </>
      }
    >
      <p className="faint">
        DCMM did not put these VPKs in the game's addons folder: they were copied there by hand or by another tool. The game loads
        them all the same, and DCMM leaves them alone and gives its own mods other numbers. Add one to the library to manage it like
        your other mods (it can then be linked to its GameBanana page), or delete what you no longer want.
      </p>
      <TakingProgress />
      {files === null ? (
        <Spinner label="Reading the files…" />
      ) : count === 0 ? (
        <Empty title="No unrecognized files left">Every VPK in the addons folder is now managed by DCMM.</Empty>
      ) : (
        <ul className="unmanaged-list">
          {files.map((file) => (
            <li key={file.name} className="unmanaged-row">
              <div className="grow unmanaged-main">
                <div className="row wrap">
                  <span className="mono unmanaged-name">{file.name}</span>
                  {file.chunks.length > 0 && <Badge title={file.chunks.join(", ")}>+ {plural(file.chunks.length, "chunk file")}</Badge>}
                  {file.problem && (
                    <Badge tone="warning">
                      <FileWarning size={11} aria-hidden /> Unreadable
                    </Badge>
                  )}
                </div>
                <div className={`small${file.problem ? " warning-text" : " faint"}`}>{whatItHolds(file)}</div>
                <div className="small faint">
                  {formatBytes(file.size)}
                  {file.modified > 0 && ` · changed ${timeAgo(file.modified)}`}
                </div>
              </div>
              <div className="row unmanaged-actions">
                <Button size="sm" variant="ghost" icon={<FolderOpen size={14} aria-hidden />} busy={busy[`reveal:${file.name}`]} onClick={() => reveal(file)}>
                  Show in folder
                </Button>
                <Button
                  size="sm"
                  icon={<PackagePlus size={14} aria-hidden />}
                  disabled={!!file.problem}
                  title={file.problem ? "DCMM cannot read this file, so it cannot be added" : "Take it into the library. The game goes on loading it"}
                  busy={busy.unmanaged}
                  onClick={() => void take([file])}
                >
                  Add to library
                </Button>
                <Button size="sm" variant="danger" icon={<Trash2 size={14} aria-hidden />} aria-label={`Delete ${file.name}`} busy={busy.unmanaged} onClick={() => void remove([file])}>
                  Delete
                </Button>
              </div>
            </li>
          ))}
        </ul>
      )}
    </Modal>
  );
}
