// "Update all": the mods with an update, what each has now and would get,
// the author's notes since the installed file, and which to update now. An
// update can be skipped until the author publishes a newer file.

import { ArrowRight, ChevronDown, ChevronRight, EyeOff, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, formatDate, plural, versionLabel } from "../lib/format";
import { logger } from "../lib/log";
import { useAsync } from "../lib/hooks";
import { pendingFiles } from "../lib/modFiles";
import { siteHtml } from "../lib/sites";
import type { GbUpdateNotes, InstalledMod } from "../lib/types";
import { useInstalledBlurs } from "../lib/useMature";
import { useApp } from "../store/app";
import { ReportsLine } from "./ModReports";
import { Rich } from "./Rich";
import { Badge, Button, Modal, Spinner } from "./ui";
import { ModThumb } from "./ModThumb";

/** What a mod's site says about the version it has now. */
function SiteNotes({ mod }: { mod: InstalledMod }) {
  const { source } = mod;
  const sites = useApp((s) => s.sites);
  const site = source.type === "site" ? sites.find((s) => s.key === source.site) : undefined;
  const listing = source.type === "site" ? source.listing : "";
  const now = useAsync(() => (site ? api.siteMod(site.key, listing) : Promise.resolve(null)), [site?.key, listing], "notes of a site");
  if (now.loading) return <Spinner label="Opening…" />;
  const text = now.data?.release?.changelog;
  if (!site || !text) return <p className="small faint">{now.error ?? "The site says nothing about what changed."}</p>;
  return <Rich className="update-notes" html={siteHtml(site, text, !!now.data?.markdown)} />;
}

/** The author's update notes posted after the installed file. */
function NotesSince({ mod }: { mod: InstalledMod }) {
  const [notes, setNotes] = useState<GbUpdateNotes | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const source = mod.source.type === "gameBanana" ? mod.source : null;
  useEffect(() => {
    if (!source) return;
    let current = true;
    api
      .gbUpdates(source.model, source.itemId)
      .then((found) => current && setNotes(found))
      .catch((e: { message?: string }) => current && setFailed(e?.message ?? String(e)));
    return () => {
      current = false;
    };
  }, [source?.model, source?.itemId]);
  if (!source) return null;
  if (failed) return <p className="small warning-text">The notes could not be loaded: {failed}</p>;
  if (!notes) return <Spinner label="Loading the author's notes…" />;
  // Notes posted after the installed file was uploaded (the oldest of the
  // files that have an update, when the mod holds several).
  const from = Math.min(...pendingFiles(mod).map((f) => f.fileAdded), source.fileAdded);
  const since = notes.records.filter((n) => n.date > from);
  if (since.length === 0) return <p className="small faint">The author has posted no notes since the file you have.</p>;
  return (
    <ol className="note-list update-notes">
      {since.map((note) => (
        <li key={note.id} className="note">
          <div className="note-head">
            <strong>{note.name}</strong>
            {note.version && <Badge>{versionLabel(note.version)}</Badge>}
            <span className="faint small">{formatDate(note.date)}</span>
          </div>
          {note.changes.length > 0 && (
            <ul className="change-list">
              {note.changes.map((change, index) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: a fixed list
                <li key={index}>
                  {change.kind && <Badge tone="info">{change.kind}</Badge>} {change.text}
                </li>
              ))}
            </ul>
          )}
          {note.textHtml.trim() && <Rich html={note.textHtml} />}
        </li>
      ))}
    </ol>
  );
}

export function UpdateDialog({ onClose }: { onClose: () => void }) {
  const mods = useApp((s) => s.library.mods);
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const updateSelected = useApp((s) => s.updateSelected);
  const keepsBackup = useApp((s) => s.settings.backupBeforeUpdate);
  const autoSnapshot = useApp((s) => s.settings.autoSnapshot);
  const blurred = useInstalledBlurs();
  const pending = mods.filter((m) => m.update);
  const [picked, setPicked] = useState<Set<string>>(() => new Set(pending.map((m) => m.id)));
  const [opened, setOpened] = useState<string | null>(null);

  const chosen = pending.filter((m) => picked.has(m.id));
  const snapshotFirst = autoSnapshot === "always" || (autoSnapshot === "several" && chosen.length > 1);
  const toggle = (id: string) => {
    const next = new Set(picked);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setPicked(next);
  };
  const skip = async (mod: InstalledMod) => {
    const library = await run(`skip:${mod.id}`, () => api.skipUpdate(mod.id), `The update of "${mod.name}" is skipped until a newer file comes out`);
    if (library) setLibrary(library);
  };
  const updateNow = async () => {
    if (chosen.length === 0) return;
    logger.info(`update dialog: updating ${plural(chosen.length, "mod")} of ${pending.length}`);
    await updateSelected(chosen.map((m) => m.id));
    onClose();
  };

  return (
    <Modal
      size="lg"
      title="Update mods"
      onClose={onClose}
      footer={
        <>
          <span className="faint small grow">
            {snapshotFirst && "A snapshot of the addons folder is taken first. "}
            {keepsBackup
              ? "The installed versions are kept as backups (Settings > Backups)."
              : `${snapshotFirst ? "The previous versions are not kept: that" : "No backup is kept: keeping the previous version"} is off in Settings > Mods.`}
          </span>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" icon={<RefreshCw size={15} aria-hidden />} disabled={chosen.length === 0} busy={busy.selection} onClick={() => void updateNow()}>
            {chosen.length === 1 ? "Update 1 mod" : `Update ${chosen.length} mods`}
          </Button>
        </>
      }
    >
      {pending.length === 0 ? (
        <p className="faint">Every mod is up to date.</p>
      ) : (
        <>
          <p className="faint small">{pending.length === 1 ? "This mod has" : `These ${pending.length} mods have`} a newer file. Untick a mod to leave it for now.</p>
          <ul className="update-list">
            {pending.map((mod) => {
              const update = mod.update;
              const source = mod.source.type === "gameBanana" ? mod.source : null;
              if (!update) return null;
              const showing = opened === mod.id;
              return (
                <li key={mod.id} className={`update-row${picked.has(mod.id) ? "" : " off"}`}>
                  <div className="row update-head">
                    <input type="checkbox" className="select-box" checked={picked.has(mod.id)} aria-label={`Update ${mod.name}`} onChange={() => toggle(mod.id)} />
                    <ModThumb mod={mod} alt="" blur={blurred(mod)} className="update-thumb" />
                    <div className="grow update-main">
                      <strong className="truncate">{mod.name}</strong>
                      {/* One line per file of the mod that has a newer upload. */}
                      {pendingFiles(mod).map((file) => (
                        <div key={file.key} className="small faint update-files">
                          <span title="The file you have">
                            {file.fileName || source?.fileName || "installed file"}
                            {mod.version && ` · ${versionLabel(mod.version)}`}
                            {file.fileAdded > 0 && ` · ${formatDate(file.fileAdded)}`}
                          </span>
                          <ArrowRight size={12} aria-hidden />
                          <span title="The newer file">
                            {file.update?.fileName}
                            {file.update?.version && ` · ${versionLabel(file.update.version)}`}
                            {file.update && file.update.fileAdded > 0 && ` · ${formatDate(file.update.fileAdded)}`}
                            {file.update && file.update.fileSize > 0 && ` · ${formatBytes(file.update.fileSize)}`}
                          </span>
                          {file.update && source && (
                            <ReportsLine about={{ file: file.update.fileId, model: source.model, itemId: source.itemId, modName: mod.name, fileName: file.update.fileName }} action={false} />
                          )}
                        </div>
                      ))}
                    </div>
                    <Button
                      size="sm"
                      variant="ghost"
                      icon={showing ? <ChevronDown size={14} aria-hidden /> : <ChevronRight size={14} aria-hidden />}
                      aria-expanded={showing}
                      onClick={() => setOpened(showing ? null : mod.id)}
                    >
                      What's new
                    </Button>
                    <Button size="sm" variant="ghost" icon={<EyeOff size={14} aria-hidden />} title="Hide this update until the author publishes a newer file" busy={busy[`skip:${mod.id}`]} onClick={() => void skip(mod)}>
                      Skip
                    </Button>
                  </div>
                  {showing && (mod.source.type === "site" ? <SiteNotes mod={mod} /> : <NotesSince mod={mod} />)}
                </li>
              );
            })}
          </ul>
        </>
      )}
    </Modal>
  );
}
