// Settings > Logging: reporting a problem, a bundle to look into or to send to
// someone who helps, and the crash reports Deadlock has written.

import { Bug, FolderOpen, PackageOpen } from "lucide-react";
import { useState } from "react";
import { api, pickFolder } from "../lib/api";
import { formatBytes, formatDateTime, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import type { SupportBundle } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Notice } from "./ui";

export function Troubleshooting() {
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const openReport = useApp((s) => s.openReport);
  const dumps = useAsync(() => api.crashDumps(), [game.path], "crash dumps");
  const [withDump, setWithDump] = useState(false);
  const [bundle, setBundle] = useState<SupportBundle | null>(null);

  const newest = dumps.data?.newest ?? null;
  const tooLarge = !!newest && !!dumps.data && newest.size > dumps.data.maxBytes;
  const save = async () => {
    const folder = await pickFolder("Choose where to save the bundle");
    if (!folder) return;
    const written = await run("support-bundle", () => api.supportBundle(folder, withDump && !!newest && !tooLarge), "Bundle saved");
    if (written) setBundle(written);
  };
  const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

  return (
    <>
      <h3>Report a problem</h3>
      <p className="muted small">Something went wrong? DCMM asks what you did, saves a file that shows what happened, and opens the page where its problems are collected. The same is behind "Report" on an error message.</p>
      <div className="row wrap">
        <Button icon={<Bug size={15} aria-hidden />} onClick={() => openReport()}>
          Report a problem...
        </Button>
      </div>

      <h3>Troubleshooting bundle</h3>
      <p className="muted small">
        One zip without a report, to look into or for someone who helps you: DCMM's logs, the list of your mods and profiles, and the state of the game folder. Your Steam account, the proxy, your notes and pictures are not in it, and the name of your
        user folder is replaced by "~". It is plain text, so you can look into it before you send it.
      </p>
      {newest && (
        <label className="check-line">
          <input type="checkbox" checked={withDump && !tooLarge} disabled={tooLarge} onChange={(e) => setWithDump(e.target.checked)} />
          <span>
            Also Deadlock's newest crash report ({formatBytes(newest.size)})
            <span className="faint small"> {tooLarge ? "It is too large for a bundle." : "It holds a copy of the game's memory at the crash, which can include your Steam name."}</span>
          </span>
        </label>
      )}
      <div className="row wrap">
        <Button icon={<PackageOpen size={15} aria-hidden />} busy={busy["support-bundle"]} onClick={() => void save()}>
          Save a bundle...
        </Button>
      </div>
      {bundle && (
        <Notice
          tone="success"
          actions={
            <Button size="sm" icon={<FolderOpen size={14} aria-hidden />} onClick={() => void run("show-bundle", () => api.showBundle(bundle.path))}>
              Show in folder
            </Button>
          }
        >
          <strong>{fileName(bundle.path)}</strong> ({formatBytes(bundle.bytes)}) holds {bundle.entries.map((e) => e.name).join(", ")}.{bundle.dumpNote && ` ${bundle.dumpNote}.`}
        </Notice>
      )}

      <h3>Deadlock crash reports</h3>
      <div className="row wrap">
        <span className="muted small" role="status">
          {dumps.loading && !dumps.data
            ? "Looking..."
            : !game.found
              ? "Deadlock has not been located."
              : newest
                ? `${plural(dumps.data?.count ?? 0, "crash report")} in the game's folder, the newest from ${formatDateTime(newest.modified)}.`
                : "Deadlock has written no crash reports."}
        </span>
        {newest && (
          <Button size="sm" icon={<FolderOpen size={14} aria-hidden />} onClick={() => void run("show-dump", () => api.showCrashDump())}>
            Show the newest
          </Button>
        )}
      </div>
    </>
  );
}
