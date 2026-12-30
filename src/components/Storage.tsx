// Settings > Storage: what DCMM keeps on this PC and how much space it takes,
// moving the mod files to another folder or drive, and placing every mod into
// the game again. Also the notice for a drive that is not connected.

import { FolderInput, FolderOpen, FolderSearch, HardDrive, PlugZap, RefreshCcw, RefreshCw, RotateCcw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api, EVENTS, on, pickFolder } from "../lib/api";
import { formatBytes, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import type { MoveCheck, StorageProgress, StorageState, StorageUsage } from "../lib/types";
import { useApp } from "../store/app";
import { ReinstallDialog } from "./ReinstallDialog";
import { Badge, Button, Modal, Notice, Progress, Spinner } from "./ui";

/** What each kind of files is, and how it can be cleared. */
const KINDS: Record<string, { label: string; hint: (state: StorageState, usage: StorageUsage) => string; clear?: { label: string; title: string; message: string; done: string } }> = {
  mods: { label: "Mods", hint: (_, u) => (u.files === 0 ? "No mod files yet." : "Every mod in your library, switched on or not.") },
  versions: {
    label: "Previous versions of mods",
    hint: () => "Kept when a mod is updated, so you can go back.",
    clear: { label: "Delete", title: "Delete the previous versions of all mods?", message: "The mods themselves stay as they are, but you can no longer go back to an older version in Settings > Backups.", done: "Previous versions of mods deleted" },
  },
  snapshots: {
    label: "Snapshots",
    hint: () => "Only what is not shared with your mods is counted.",
    clear: { label: "Delete", title: "Delete all snapshots?", message: "Your own snapshots of the addons folder and the automatic ones are deleted, also those with files of yours that are nowhere else. Your mods stay as they are.", done: "Snapshots deleted" },
  },
  downloads: { label: "Unfinished downloads", hint: () => "What paused downloads have so far. A finished one is deleted once its mod is installed." },
  cache: {
    label: "Cache",
    hint: (state) => (state.cacheWaits ? "The pictures go the next time DCMM starts." : "Pictures from GameBanana, the hero list and the like. Loaded again when needed."),
    clear: { label: "Clear", title: "Clear the cache?", message: "Pictures and lists are loaded again when they are needed. The pictures themselves are deleted the next time DCMM starts, because they are in use now.", done: "The cache is cleared; the pictures go at the next start" },
  },
  logs: {
    label: "Log files",
    hint: () => "What DCMM did, for finding problems.",
    clear: { label: "Delete old ones", title: "Delete the old log files?", message: "The log that is being written now stays.", done: "Old log files deleted" },
  },
  updates: { label: "DCMM updates", hint: () => "A downloaded version waits here until DCMM starts the next time." },
};
const ORDER = ["mods", "versions", "snapshots", "downloads", "cache", "logs", "updates"];

/** The question before a move, then its progress. */
function MoveDialog({ check, onClose }: { check: MoveCheck | "home"; onClose: (moved: boolean) => void }) {
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const setLibrary = useApp((s) => s.setLibrary);
  const [progress, setProgress] = useState<StorageProgress | "starting" | null>(null);
  const [stopping, setStopping] = useState(false);
  const home = check === "home";

  useEffect(() => {
    let gone = false;
    let stop: (() => void) | undefined;
    void on<StorageProgress>(EVENTS.storage, (next) => setProgress((now) => (now === null ? null : next))).then((off) => {
      if (gone) off();
      else stop = off;
    });
    return () => {
      gone = true;
      stop?.();
    };
  }, []);

  const start = async () => {
    logger.info(`storage: moving the mod files ${home ? "back into the data folder" : `to ${check.folder}`}`);
    setProgress("starting");
    const result = await run("storage-move", () => api.storageMove(home ? null : check.picked));
    setProgress(null);
    setStopping(false);
    if (!result) return;
    setLibrary(result.library);
    if (!result.moved) {
      toast("info", "The move was cancelled. Everything is where it was.");
      return;
    }
    toast("success", `Your mods are in ${result.moved.folder} now`);
    if (result.moved.leftBehind) toast("info", "Some old files are still in use. DCMM deletes them the next time it starts.");
    onClose(true);
  };

  const tight = !home && !check.sameDrive && check.free !== null && check.free < check.bytes * 1.02;
  const share = progress && progress !== "starting" && progress.total > 0 ? progress.done / progress.total : null;
  return (
    <Modal
      size="md"
      title={home ? "Move the files back?" : "Move your mods?"}
      onClose={() => {
        if (progress === null) onClose(false);
      }}
      footer={
        progress === null ? (
          <>
            <Button variant="ghost" onClick={() => onClose(false)}>
              Cancel
            </Button>
            <Button variant="primary" icon={<FolderInput size={15} aria-hidden />} disabled={tight} onClick={() => void start()}>
              Move
            </Button>
          </>
        ) : (
          <Button
            variant="ghost"
            disabled={stopping}
            onClick={() => {
              setStopping(true);
              void api.storageMoveCancel();
            }}
          >
            {stopping ? "Stopping..." : "Cancel"}
          </Button>
        )
      }
    >
      {progress === null ? (
        <>
          <p>
            Mods, previous versions, snapshots and unfinished downloads go to {home ? "DCMM's data folder" : <span className="mono">{check.folder}</span>}
            {!home && ` (${formatBytes(check.bytes)})`}.
          </p>
          {!home && (
            <p className="muted small">
              {check.sameDrive
                ? "The folder is on the same drive, so this takes a moment only."
                : "The folder is on another drive: DCMM copies every file, checks that it arrived, and only then deletes the old ones."}{" "}
              {check.withGame === true && "Deadlock is on that drive, too: its folder will use links to your mods, so each one is on the disk only once."}
              {check.withGame === false && "Deadlock is on another drive, so the game folder keeps copies of the mods that are on."}
            </p>
          )}
          {tight && (
            <Notice tone="danger">
              There is not enough space: {formatBytes(check.free ?? 0)} are free, and {formatBytes(check.bytes)} are needed.
            </Notice>
          )}
        </>
      ) : (
        <div className="storage-moving" role="status">
          <p>{share === null ? "Moving your mods..." : `Copied ${formatBytes((progress as StorageProgress).done)} of ${formatBytes((progress as StorageProgress).total)}`}</p>
          <Progress value={share} />
          <p className="faint small mono storage-file">{progress === "starting" ? "" : progress.file}</p>
        </div>
      )}
    </Modal>
  );
}

export function StoragePart() {
  const library = useApp((s) => s.library);
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const ask = useApp((s) => s.ask);
  const toast = useApp((s) => s.toast);
  const setLibrary = useApp((s) => s.setLibrary);
  const state = useAsync(() => api.storageState(), [], "storage");
  const [moving, setMoving] = useState<MoveCheck | "home" | null>(null);
  const [reinstalling, setReinstalling] = useState(false);
  const online = library.mods.filter((m) => m.source.type === "gameBanana").length;

  const place = state.data?.place ?? library.place;
  const choose = async () => {
    const picked = await pickFolder("Choose the folder or drive for your mods");
    if (!picked) return;
    const check = await run("storage-check", () => api.storageCheck(picked));
    if (check) setMoving({ ...check, picked } satisfies MoveCheck);
  };
  const clear = async (usage: StorageUsage) => {
    const kind = KINDS[usage.kind];
    if (!kind?.clear || !(await ask({ title: kind.clear.title, message: kind.clear.message, confirmLabel: kind.clear.label, danger: usage.kind !== "cache" }))) return;
    const next = await run("storage-clear", () => api.storageClear(usage.kind), kind.clear.done);
    if (next) state.setData(next);
  };
  const again = async () => {
    const updated = await run("redeploy", () => api.redeploy(), "Every mod that is on was placed into the game folder again");
    if (updated) setLibrary(updated);
  };
  const removeAll = async () => {
    const ok = await ask({
      title: `Remove all ${library.mods.length} mods?`,
      message: "Every installed mod is deleted from DCMM's storage and from the game's addons folder.",
      confirmLabel: "Remove everything",
      danger: true,
    });
    if (!ok) return;
    const updated = await run("bulk", () => api.removeAllMods(), "All mods removed");
    if (!updated) return;
    setLibrary(updated);
    state.reload();
  };

  // Not among the rest: they lie in the game's folder, beside the mods.
  const serverFiles = useAsync(() => api.serverFilesKept(), [], "files of community servers");
  const clearServerFiles = async () => {
    const ok = await ask({
      title: "Delete the files of community servers?",
      message: "Maps and addons that DCMM fetched for servers are taken out of the game's folder. When you join such a server again, DCMM asks and fetches them again.",
      confirmLabel: "Delete",
      danger: true,
    });
    if (!ok) return;
    const gone = await run("server-files", () => api.clearServerFiles());
    if (gone === undefined) return;
    toast("success", `${plural(gone, "file")} of community servers deleted`);
    serverFiles.reload();
  };

  const rows = [...(state.data?.usage ?? [])].filter((u) => KINDS[u.kind] && (u.kind !== "updates" || u.bytes > 0)).sort((a, b) => ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind));
  const total = rows.reduce((n, u) => n + u.bytes, 0);
  return (
    <>
      <h3>Where your mods are</h3>
      {!place.ready && <StorageNotice inSettings onChanged={() => state.reload()} />}
      <div className="row wrap storage-place">
        <span className="mono">{place.folder}</span>
        <Badge>{place.standard ? "DCMM's data folder" : "chosen by you"}</Badge>
        {state.data?.withGame === true && (
          <Badge tone="success" title="The game folder uses links to these files, so each mod is on the disk only once">
            on Deadlock's drive
          </Badge>
        )}
        {state.data?.withGame === false && <Badge title="The game folder keeps copies of the mods that are on">another drive than Deadlock</Badge>}
      </div>
      <p className="muted small">
        {state.data?.withGame === false
          ? "Deadlock is on another drive, so every mod that is on is there twice: here, and as a copy in the game folder. In a folder on Deadlock's drive, DCMM uses links instead and each mod takes its space only once."
          : "Previous versions, snapshots and unfinished downloads are next to them. Move them to save space on this drive."}
        {state.data?.free != null && ` ${formatBytes(state.data.free)} are free on this drive.`}
      </p>
      <div className="row wrap">
        <Button icon={<FolderInput size={15} aria-hidden />} busy={busy["storage-check"]} disabled={!place.ready} onClick={() => void choose()}>
          Move to another folder...
        </Button>
        {!place.standard && place.ready && (
          <Button variant="ghost" icon={<RotateCcw size={15} aria-hidden />} onClick={() => setMoving("home")}>
            Move back to the data folder
          </Button>
        )}
        <Button variant="ghost" icon={<FolderOpen size={15} aria-hidden />} disabled={!place.ready} onClick={() => void api.openFolder("mods")}>
          Mods
        </Button>
        <Button variant="ghost" icon={<FolderOpen size={15} aria-hidden />} disabled={!place.ready} onClick={() => void api.openFolder("backups")}>
          Backups
        </Button>
        <Button variant="ghost" icon={<FolderOpen size={15} aria-hidden />} onClick={() => void api.openFolder("data")}>
          Data folder
        </Button>
        <Button variant="ghost" icon={<FolderOpen size={15} aria-hidden />} disabled={!game.found} onClick={() => void api.openFolder("addons")}>
          Game addons folder
        </Button>
      </div>

      <h3>What takes up space{state.data && <span className="faint"> · {formatBytes(total)}</span>}</h3>
      {state.loading && !state.data ? (
        <Spinner />
      ) : state.error ? (
        <Notice tone="danger">{state.error}</Notice>
      ) : (
        <ul className="backup-list storage-list">
          {rows.map((usage) => {
            const kind = KINDS[usage.kind]!;
            return (
              <li key={usage.kind}>
                <div className="grow">
                  <strong>{kind.label}</strong>
                  <div className="faint small">{kind.hint(state.data!, usage)}</div>
                </div>
                <span className="storage-size">{formatBytes(usage.bytes)}</span>
                <span className="storage-act">
                  {kind.clear && (
                    <Button size="sm" busy={busy["storage-clear"]} disabled={usage.files === 0} aria-label={`${kind.clear.label}: ${kind.label}`} onClick={() => void clear(usage)}>
                      {kind.clear.label}
                    </Button>
                  )}
                </span>
              </li>
            );
          })}
        </ul>
      )}

      {serverFiles.data && serverFiles.data.files > 0 && (
        <div className="field field-inline">
          <span className="field-text">
            <span className="field-label">Files of community servers</span>
            <span className="field-hint">
              {plural(serverFiles.data.files, "map or addon", "maps and addons")} that servers you joined needed, {formatBytes(serverFiles.data.bytes)} in the game's folder.
            </span>
          </span>
          <Button icon={<Trash2 size={15} aria-hidden />} busy={busy["server-files"]} disabled={!game.found} onClick={() => void clearServerFiles()}>
            Delete them
          </Button>
        </div>
      )}

      <h3>Repair</h3>
      <div className="field field-inline">
        <span className="field-text">
          <span className="field-label">Place every mod into the game again</span>
          <span className="field-hint">Takes DCMM's files out of the addons folder and puts them back. Your mods, their order and files from elsewhere stay as they are.</span>
        </span>
        <Button icon={<RefreshCcw size={15} aria-hidden />} busy={busy.redeploy} disabled={!game.found || !place.ready} onClick={() => void again()}>
          Place again
        </Button>
      </div>
      <div className="field field-inline">
        <span className="field-text">
          <span className="field-label">Reinstall your mods</span>
          <span className="field-hint">Downloads them from GameBanana again, in case files were damaged or changed. You choose which ones.</span>
        </span>
        <Button icon={<RefreshCw size={15} aria-hidden />} disabled={online === 0 || !place.ready} onClick={() => setReinstalling(true)}>
          Reinstall...
        </Button>
      </div>
      <div className="field field-inline">
        <span className="field-text">
          <span className="field-label">Remove all mods</span>
          <span className="field-hint">
            {library.mods.length === 0 ? "There are no mods in your library." : `Deletes ${plural(library.mods.length, "mod")} from DCMM and from the game.`}
          </span>
        </span>
        <Button variant="danger" icon={<Trash2 size={15} aria-hidden />} busy={busy.bulk} disabled={library.mods.length === 0} onClick={() => void removeAll()}>
          Remove all mods
        </Button>
      </div>
      {reinstalling && <ReinstallDialog onClose={() => setReinstalling(false)} />}
      {moving && (
        <MoveDialog
          check={moving}
          onClose={(moved) => {
            setMoving(null);
            if (moved) state.reload();
          }}
        />
      )}
    </>
  );
}

/** The folder with the mod files is not there: usually a drive that is not
 *  connected, or one with another letter than before. */
export function StorageNotice({ inSettings = false, onChanged }: { inSettings?: boolean; onChanged?: () => void }) {
  const place = useApp((s) => s.library.place);
  const mods = useApp((s) => s.library.mods.length);
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const ask = useApp((s) => s.ask);
  const toast = useApp((s) => s.toast);
  const setLibrary = useApp((s) => s.setLibrary);
  const openSettings = useApp((s) => s.openSettings);
  if (place.ready) return null;

  const retry = async () => {
    const library = await run("storage-find", () => api.storageFind(null));
    if (!library) return;
    setLibrary(library);
    if (library.place.ready) toast("success", "Your mods are back");
    else toast("warning", "The folder is still not there");
    onChanged?.();
  };
  const find = async () => {
    const picked = await pickFolder('Choose the folder "DCMM files", or the one it is in');
    if (!picked) return;
    const library = await run("storage-find", () => api.storageFind(picked), "Your mods are back");
    if (!library) return;
    setLibrary(library);
    onChanged?.();
  };
  const giveUp = async () => {
    const ok = await ask({
      title: "Go on without that folder?",
      message: `Use this when the drive is gone for good. DCMM keeps its files in its data folder again. Your library stays, and ${plural(mods, "mod")} will be marked "Files missing" until you download them again.`,
      confirmLabel: "Go on without it",
      danger: true,
    });
    if (!ok) return;
    const library = await run("storage-find", () => api.storageForget());
    if (!library) return;
    setLibrary(library);
    onChanged?.();
  };
  return (
    <Notice tone="danger">
      <p>
        <strong>DCMM cannot reach your mods.</strong> They are in <span className="mono">{place.folder}</span>. Is that drive connected? Until it is, nothing in the game folder changes, and the mods that are in the game
        keep working.
      </p>
      <div className="row wrap">
        <Button size="sm" variant="primary" icon={<PlugZap size={14} aria-hidden />} busy={busy["storage-find"]} onClick={() => void retry()}>
          Try again
        </Button>
        <Button size="sm" icon={<FolderSearch size={14} aria-hidden />} onClick={() => void find()}>
          It is somewhere else...
        </Button>
        {inSettings ? (
          <Button size="sm" variant="ghost" onClick={() => void giveUp()}>
            The drive is gone
          </Button>
        ) : (
          <Button size="sm" variant="ghost" icon={<HardDrive size={14} aria-hidden />} onClick={() => openSettings("storage")}>
            Storage settings
          </Button>
        )}
      </div>
    </Notice>
  );
}
