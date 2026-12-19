// The gameinfo.gi tools in Settings > Game: a check of the file, the copies
// DCMM keeps (back up now, restore), opening it in an editor, and Steam's
// "Verify integrity of game files" for the original file.

import { FileText, History, RotateCcw, Save, ShieldCheck, Stethoscope } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, formatDateTime } from "../lib/format";
import { logger } from "../lib/log";
import type { GameInfoBackup, GameInfoFinding, GameInfoReport, GameStatus } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button, Notice } from "./ui";

const TONE: Record<GameInfoFinding["level"], "success" | "info" | "warning" | "danger"> = {
  ok: "success",
  info: "info",
  warning: "warning",
  problem: "danger",
};

export function GameInfoTools({ game }: { game: GameStatus }) {
  const run = useApp((s) => s.run);
  const ask = useApp((s) => s.ask);
  const toast = useApp((s) => s.toast);
  const busy = useApp((s) => s.busy);
  const [report, setReport] = useState<GameInfoReport | null>(null);
  // The file changes when mods are switched on or off: check it again then.
  const shape = JSON.stringify(game.gameinfo);

  const check = useCallback(
    async (announce: boolean) => {
      const fresh = await run("gameinfo-check", () => api.gameinfoReport());
      if (!fresh) return;
      setReport(fresh);
      if (announce) {
        const worst = fresh.findings.find((f) => f.level === "problem") ?? fresh.findings.find((f) => f.level === "warning");
        toast(worst ? "warning" : "success", worst ? "gameinfo.gi needs a look: see Game settings" : "gameinfo.gi looks right");
      }
    },
    [run, toast],
  );

  useEffect(() => {
    if (game.found) void check(false);
  }, [game.found, shape, check]);

  if (!game.found) return null;

  const backUp = async () => {
    const done = await run("gameinfo-backup", () => api.gameinfoBackUp());
    if (!done) return;
    const [name, fresh] = done;
    setReport(fresh);
    toast("success", `gameinfo.gi backed up (${name})`);
  };

  const restore = async (backup: GameInfoBackup) => {
    const ok = await ask({
      title: "Restore this gameinfo.gi?",
      message: `The copy from ${formatDateTime(backup.created)} (${backup.patched === null ? "unreadable state" : backup.patched ? "mods on" : "mods off"}) replaces the current file. The current file is kept as a backup first, so this can be undone the same way.`,
      confirmLabel: "Restore",
    });
    if (!ok) return;
    logger.info(`gameinfo: restoring ${backup.name}`);
    const done = await run("gameinfo-restore", () => api.gameinfoRestore(backup.name), "gameinfo.gi restored");
    if (!done) return;
    useApp.setState({ game: done.game });
    setReport(done.report);
  };

  const verify = async () => {
    const ok = await ask({
      title: "Verify the game files in Steam?",
      message:
        "Steam checks Deadlock's files and puts back the original gameinfo.gi, and any other game file that was changed. Your mods stay in DCMM; Launch modded switches them on again.",
      confirmLabel: "Open Steam",
    });
    if (!ok) return;
    await run("gameinfo-verify", () => api.steamVerify(), "Steam is verifying Deadlock's files");
  };

  return (
    <div className="gameinfo-tools">
      <div className="row gameinfo-actions">
        <Button size="sm" variant="ghost" icon={<Stethoscope size={14} aria-hidden />} busy={busy["gameinfo-check"]} onClick={() => void check(true)}>
          Check gameinfo.gi
        </Button>
        <Button size="sm" variant="ghost" icon={<Save size={14} aria-hidden />} busy={busy["gameinfo-backup"]} onClick={() => void backUp()}>
          Back up now
        </Button>
        <Button size="sm" variant="ghost" icon={<FileText size={14} aria-hidden />} title={report?.path} onClick={() => void run("gameinfo-open", () => api.gameinfoOpen())}>
          Open in editor
        </Button>
        <Button size="sm" variant="ghost" icon={<ShieldCheck size={14} aria-hidden />} title="Steam's Verify integrity of game files: the original gameinfo.gi comes back" onClick={() => void verify()}>
          Reset with Steam
        </Button>
      </div>
      {report && (
        <div className="gameinfo-findings">
          {report.findings.map((f) => (
            <Notice key={f.message} tone={TONE[f.level]}>
              {f.message}
            </Notice>
          ))}
        </div>
      )}
      {report && (
        <details className="details">
          <summary>
            <History size={13} aria-hidden /> Backups ({report.backups.length})
          </summary>
          {report.backups.length === 0 ? (
            <p className="faint small">
              None yet. DCMM keeps a copy every time it changes gameinfo.gi (the last 10); Back up now keeps one of the current file.
            </p>
          ) : (
            <ul className="gameinfo-backups">
              {report.backups.map((b) => (
                <li key={b.name} className="row gameinfo-backup">
                  <span className="grow">
                    {formatDateTime(b.created)} <span className="faint small mono">{b.name}</span>
                  </span>
                  <Badge tone={b.patched ? "accent" : "muted"}>{b.patched === null ? "unreadable" : b.patched ? "mods on" : "mods off"}</Badge>
                  <span className="faint small">{formatBytes(b.size)}</span>
                  <Button size="sm" variant="ghost" icon={<RotateCcw size={13} aria-hidden />} busy={busy["gameinfo-restore"]} onClick={() => void restore(b)}>
                    Restore
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </details>
      )}
    </div>
  );
}
