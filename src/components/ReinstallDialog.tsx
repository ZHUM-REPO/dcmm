// Settings > Storage > "Reinstall your mods": the GameBanana mods of the
// library, what can be downloaded for each, and which to fetch again. DCMM
// replaces a mod only once its download has arrived, so nothing is lost.

import { RefreshCw } from "lucide-react";
import { useLayoutEffect, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, plural } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import type { InstalledMod, ReinstallRow } from "../lib/types";
import { useInstalledBlurs } from "../lib/useMature";
import { useApp } from "../store/app";
import { Button, Modal, Notice, Spinner } from "./ui";
import { ModThumb } from "./ModThumb";

/** What is said about a mod GameBanana does not simply have as it is. */
const SAID: Record<ReinstallRow["available"], string | null> = {
  again: null,
  partly: "Some of its files are gone from GameBanana. Those stay as they are.",
  newest: "The file you have is gone from GameBanana. You get the newest one instead.",
  gone: "GameBanana no longer has this mod. It stays as it is.",
  unknown: "GameBanana did not answer for this mod. Try again later.",
};

export function ReinstallDialog({ onClose }: { onClose: () => void }) {
  const mods = useApp((s) => s.library.mods);
  const blurred = useInstalledBlurs();
  const busy = useApp((s) => s.busy.reinstall);
  const run = useApp((s) => s.run);
  const navigate = useApp((s) => s.navigate);
  const plan = useAsync(() => api.reinstallPlan(), [], "reinstall-plan");
  const [picked, setPicked] = useState<Set<string>>(new Set());

  const own = mods.filter((m) => m.source.type === "local").length;
  const elsewhere = mods.filter((m) => m.source.type === "site").length;
  const rows = (plan.data ?? []).flatMap((row) => {
    const mod = mods.find((m) => m.id === row.modId);
    return mod ? [{ row, mod }] : [];
  });
  const can = rows.filter(({ row }) => row.files.length > 0);
  useLayoutEffect(() => {
    if (plan.data) setPicked(new Set(plan.data.filter((r) => r.files.length > 0).map((r) => r.modId)));
  }, [plan.data]);

  const chosen = can.filter(({ row }) => picked.has(row.modId));
  const bytes = chosen.reduce((n, { row }) => n + row.bytes, 0);
  const toggle = (id: string) => {
    const next = new Set(picked);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setPicked(next);
  };
  const start = async () => {
    if (chosen.length === 0) return;
    logger.info(`reinstalling ${plural(chosen.length, "mod")} of ${rows.length} (${formatBytes(bytes)})`);
    const downloads = await run("reinstall", () => api.reinstallMods(chosen.map(({ row }) => row.modId)), `Downloading ${plural(chosen.length, "mod")} again`);
    if (!downloads) return;
    useApp.setState({ downloads });
    onClose();
    navigate("downloads");
  };

  const line = ({ row, mod }: { row: ReinstallRow; mod: InstalledMod }) => {
    const said = SAID[row.available];
    const none = row.files.length === 0;
    return (
      <li key={mod.id} className={`update-row${none || !picked.has(mod.id) ? " off" : ""}`}>
        <label className="row update-head">
          <input type="checkbox" className="select-box" aria-label={`Reinstall ${mod.name}`} disabled={none} checked={!none && picked.has(mod.id)} onChange={() => toggle(mod.id)} />
          <ModThumb className="update-thumb" mod={mod} alt="" blur={blurred(mod)} />
          <span className="grow update-main">
            <strong className="truncate">{mod.name}</strong>
            <span className="faint small reinstall-files">{none ? said : row.files.join(", ")}</span>
            {!none && said && <span className="small warning-text reinstall-files">{said}</span>}
          </span>
          {!none && <span className="faint small">{formatBytes(row.bytes)}</span>}
        </label>
      </li>
    );
  };

  return (
    <Modal
      size="lg"
      title="Reinstall your mods"
      onClose={onClose}
      footer={
        <>
          <span className="faint small grow">
            {chosen.length > 0 && `${formatBytes(bytes)} to download. `}
            {plan.data && own > 0 && `${plural(own, "mod")} you added from your own files ${own === 1 ? "stays" : "stay"} as ${own === 1 ? "it is" : "they are"}. `}
            {plan.data && elsewhere > 0 && `${plural(elsewhere, "mod")} from other sites ${elsewhere === 1 ? "has" : "have"} "Reinstall" on ${elsewhere === 1 ? "its page" : "their pages"}.`}
          </span>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" icon={<RefreshCw size={15} aria-hidden />} disabled={chosen.length === 0} busy={busy} onClick={() => void start()}>
            {chosen.length === 1 ? "Reinstall 1 mod" : `Reinstall ${chosen.length} mods`}
          </Button>
        </>
      }
    >
      <p className="muted small">
        The ticked mods are downloaded from GameBanana again. Each one is replaced only when its download has arrived and was checked, and keeps its place in the load order, its on/off state and its variants. A snapshot of the
        addons folder is taken first.
      </p>
      {plan.error ? (
        <Notice tone="danger">{plan.error}</Notice>
      ) : !plan.data ? (
        <Spinner label={`Asking GameBanana about ${plural(mods.length - own - elsewhere, "mod")}...`} />
      ) : rows.length === 0 ? (
        <p className="faint">None of your mods come from GameBanana.</p>
      ) : (
        <>
          <div className="row reinstall-pick">
            <Button size="sm" variant="ghost" disabled={chosen.length === can.length} onClick={() => setPicked(new Set(can.map(({ row }) => row.modId)))}>
              Tick all
            </Button>
            <Button size="sm" variant="ghost" disabled={chosen.length === 0} onClick={() => setPicked(new Set())}>
              Untick all
            </Button>
          </div>
          <ul className="update-list">{rows.map(line)}</ul>
        </>
      )}
    </Modal>
  );
}
