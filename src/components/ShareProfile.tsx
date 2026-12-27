// Sharing a profile as a code or a file, and importing one: a new profile
// with the same mods, the missing ones downloaded from GameBanana.

import { ClipboardCopy, Download, FileDown, FileUp } from "lucide-react";
import { useState } from "react";
import { api, copyText, pickFolder, pickProfileFile } from "../lib/api";
import { plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { buildDownloadRequest } from "../lib/install";
import { logger } from "../lib/log";
import type { Profile, SharedMod, SharedOpened } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button, Modal, Notice, Spinner } from "./ui";

export function ShareDialog({ profile, onClose }: { profile: Profile; onClose: () => void }) {
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const shared = useAsync(() => api.shareProfile(profile.id), [profile.id], "share");
  const copy = async () => {
    if (!shared.data) return;
    const ok = await copyText(shared.data.code);
    toast(ok ? "success" : "error", ok ? "Profile code copied" : "Could not copy to the clipboard");
  };
  const save = async () => {
    const folder = await pickFolder("Choose where to save the profile");
    if (!folder) return;
    const path = await run("share-save", () => api.shareSave(profile.id, folder));
    if (path) toast("success", `Saved as ${path}`);
  };
  return (
    <Modal
      size="md"
      title={`Share "${profile.name}"`}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" icon={<FileDown size={15} aria-hidden />} disabled={!shared.data} onClick={() => void save()}>
            Save as a file...
          </Button>
          <span className="grow" />
          <Button variant="primary" icon={<ClipboardCopy size={15} aria-hidden />} disabled={!shared.data} onClick={() => void copy()}>
            Copy the code
          </Button>
        </>
      }
    >
      {shared.error ? (
        <Notice tone="warning">{shared.error}</Notice>
      ) : !shared.data ? (
        <Spinner />
      ) : (
        <>
          <p className="muted small">
            This code stands for the {plural(shared.data.mods, "mod")} that {shared.data.mods === 1 ? "is" : "are"} on in this profile, in their order. Whoever pastes it into DCMM (profile menu, "Import a shared profile") gets a
            profile with the same mods; the ones they lack are downloaded from GameBanana.
          </p>
          <textarea className="input share-code" readOnly aria-label="Profile code" value={shared.data.code} onFocus={(e) => e.currentTarget.select()} />
          {shared.data.leftOut > 0 && (
            <p className="small warning-text">
              {plural(shared.data.leftOut, "mod")} {shared.data.leftOut === 1 ? "is" : "are"} left out, as {shared.data.leftOut === 1 ? "it does" : "they do"} not come from GameBanana: others could not download {shared.data.leftOut === 1 ? "it" : "them"} by this code.
            </p>
          )}
        </>
      )}
    </Modal>
  );
}

interface Outcome {
  profile: string;
  had: number;
  queued: number;
  /** Mods that need a look on their own page. */
  open: SharedMod[];
}

export function ImportShareDialog({ onClose }: { onClose: () => void }) {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const setLibrary = useApp((s) => s.setLibrary);
  const showMod = useApp((s) => s.showMod);
  const [text, setText] = useState("");
  const [opened, setOpened] = useState<SharedOpened | null>(null);
  const [name, setName] = useState("");
  const [progress, setProgress] = useState<string | null>(null);
  const [outcome, setOutcome] = useState<Outcome | null>(null);

  const open = async (code: string | null, path: string | null) => {
    const result = await run("share-open", () => api.shareOpen(code, path));
    if (!result) return;
    setOpened(result);
    setName(result.preview.name);
  };
  const openFile = async () => {
    const path = await pickProfileFile();
    if (path) await open(null, path);
  };
  const importNow = async () => {
    if (!opened) return;
    const done = await run("share-import", () => api.shareImport(opened.text, name.trim()));
    if (!done) return;
    setLibrary(done.library);
    const missing = done.imported.missing;
    const result: Outcome = { profile: done.imported.profileName, had: opened.preview.mods.length - missing.length, queued: 0, open: [] };
    // The files the profile names; a page that no longer has them is left
    // for the player to look at, unless it has exactly one file.
    for (const [index, mod] of missing.entries()) {
      setProgress(`Looking up ${index + 1} of ${missing.length}: ${mod.name}`);
      try {
        const details = await api.gbDetails(mod.model as "Mod", mod.item);
        const live = details.files.filter((f) => !f.archived);
        const wanted = details.files.filter((f) => mod.files.includes(f.id));
        const files = wanted.length > 0 ? wanted : live.length === 1 ? live : [];
        if (details.removed || details.otherGame || files.length === 0) {
          result.open.push(mod);
          continue;
        }
        let downloads = null;
        for (const file of files) downloads = await api.downloadMod(buildDownloadRequest(details, file));
        if (downloads) useApp.setState({ downloads });
        result.queued += 1;
      } catch (error) {
        logger.warn(`shared profile: "${mod.name}" could not be looked up`, error);
        result.open.push(mod);
      }
    }
    logger.info(`shared profile "${result.profile}": ${result.had} in the library, ${result.queued} downloading, ${result.open.length} to look at`);
    setProgress(null);
    setOutcome(result);
  };

  const missing = opened?.preview.mods.filter((m) => !m.installed).length ?? 0;
  return (
    <Modal
      size="md"
      sticky
      title={outcome ? "Profile imported" : "Import a shared profile"}
      onClose={() => {
        if (progress === null) onClose();
      }}
      footer={
        outcome ? (
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        ) : opened ? (
          <>
            <Button variant="ghost" disabled={progress !== null} onClick={() => setOpened(null)}>
              Back
            </Button>
            <Button variant="primary" icon={<Download size={15} aria-hidden />} busy={busy["share-import"] || progress !== null} disabled={!name.trim()} onClick={() => void importNow()}>
              Import
            </Button>
          </>
        ) : (
          <>
            <Button variant="ghost" icon={<FileUp size={15} aria-hidden />} onClick={() => void openFile()}>
              Open a file...
            </Button>
            <span className="grow" />
            <Button variant="primary" busy={busy["share-open"]} disabled={!text.trim()} onClick={() => void open(text, null)}>
              Continue
            </Button>
          </>
        )
      }
    >
      {outcome ? (
        <>
          <p>
            You are now on the profile <strong>{outcome.profile}</strong>. {outcome.had > 0 && `${plural(outcome.had, "mod")} ${outcome.had === 1 ? "was" : "were"} in your library already. `}
            {outcome.queued > 0 && `${plural(outcome.queued, "mod")} ${outcome.queued === 1 ? "is" : "are"} downloading and ${outcome.queued === 1 ? "takes its" : "take their"} place in the profile as ${outcome.queued === 1 ? "it arrives" : "they arrive"}.`}
          </p>
          {outcome.open.length > 0 && (
            <>
              <p className="small warning-text">
                {outcome.open.length === 1 ? "One mod needs" : `${outcome.open.length} mods need`} a look: GameBanana no longer has the shared file, or the page is gone. Open {outcome.open.length === 1 ? "it" : "each"} to choose a
                file.
              </p>
              <ul className="backup-list">
                {outcome.open.map((m) => (
                  <li key={`${m.model}:${m.item}`}>
                    <span className="grow">{m.name}</span>
                    <Button size="sm" onClick={() => showMod({ model: m.model as "Mod", id: m.item })}>
                      Open
                    </Button>
                  </li>
                ))}
              </ul>
            </>
          )}
        </>
      ) : opened ? (
        <>
          <label className="field">
            <span className="field-label">Name of the new profile</span>
            <input className="input" aria-label="Name of the new profile" value={name} maxLength={48} onChange={(e) => setName(e.target.value)} />
          </label>
          {opened.preview.about && <p className="muted small">{opened.preview.about}</p>}
          <p className="muted small">
            {plural(opened.preview.mods.length, "mod")}, {missing === 0 ? "all in your library already" : `${missing} to download from GameBanana`}. Your other profiles stay as they are.
          </p>
          <ul className="backup-list share-mods">
            {opened.preview.mods.map((m, index) => (
              <li key={`${m.model}:${m.item}`}>
                <span className="faint small share-rank">{index + 1}</span>
                <span className="grow truncate">{m.name}</span>
                {m.installed ? <Badge tone="success">in your library</Badge> : <Badge>to download</Badge>}
              </li>
            ))}
          </ul>
          {progress && (
            <p className="small" role="status">
              {progress}
            </p>
          )}
        </>
      ) : (
        <>
          <p className="muted small">Paste the code a friend copied in DCMM (profile menu, "Share"). It starts with DCMM1.</p>
          <textarea className="input share-code" aria-label="Profile code" placeholder="DCMM1..." value={text} autoFocus onChange={(e) => setText(e.target.value)} />
        </>
      )}
    </Modal>
  );
}
