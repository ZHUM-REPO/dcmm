// The bar under the title bar: Steam is updating Deadlock (or has an update
// waiting), and afterwards that the game was updated. An update can put
// gameinfo.gi back, and then no mod loads.

import { Download, Loader2, PauseCircle, RefreshCcwDot, X } from "lucide-react";
import { useState } from "react";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";
import { PatchNotes } from "./PatchNotes";
import { Button } from "./ui";

export function GameUpdateBar() {
  const update = useApp((s) => s.gameUpdate);
  const patched = useApp((s) => s.game.gameinfo?.patched ?? true);
  const on = useApp((s) => activeProfile(s.library).entries.filter((e) => e.enabled).length);
  const busy = useApp((s) => s.busy.gameinfo);
  const run = useApp((s) => s.run);
  const setModsEnabled = useApp((s) => s.setModsEnabled);
  const dismiss = useApp((s) => s.dismissGameUpdate);
  const [notes, setNotes] = useState(false);

  const working = update.state !== "none";
  const far = update.percent === null ? "" : ` (${update.percent}%)`;
  // With mods only for a launch from DCMM, being off now means nothing.
  const fromHere = useApp((s) => s.settings.vanillaFromSteam);
  const modsOff = !patched && !fromHere && on > 0;

  const bar = !working && !update.updated ? null : (
    <div className={`game-update-bar${working ? "" : " done"}`} role="status">
      {update.state === "running" ? (
        <Loader2 size={15} className="spin" aria-hidden />
      ) : update.state === "paused" ? (
        <PauseCircle size={15} aria-hidden />
      ) : update.state === "waiting" ? (
        <Download size={15} aria-hidden />
      ) : (
        <RefreshCcwDot size={15} aria-hidden />
      )}
      <p className="grow">
        {update.state === "running" && (
          <>
            <strong>Steam is updating Deadlock{far}.</strong> Launch when it is done: an update can switch your mods off.
          </>
        )}
        {update.state === "paused" && (
          <>
            <strong>An update for Deadlock is paused in Steam{far}.</strong> Let it finish before you launch with mods.
          </>
        )}
        {update.state === "waiting" && (
          <>
            <strong>Steam has an update for Deadlock.</strong> Let it install before you launch: an update can switch your mods off.
          </>
        )}
        {!working && (
          <>
            <strong>Deadlock was updated.</strong>{" "}
            {modsOff ? `Your ${plural(on, "mod")} will not load until you switch mods on again.` : "Mods can stop working after an update: look for newer versions if something is off."}
          </>
        )}
      </p>
      {!working && modsOff && (
        <Button
          size="sm"
          variant="primary"
          busy={busy}
          onClick={async () => {
            await setModsEnabled(true);
            if (useApp.getState().game.gameinfo?.patched) await dismiss();
          }}
        >
          Switch mods on
        </Button>
      )}
      {working && (
        <Button size="sm" onClick={() => void run("steam-downloads", () => api.openSteamDownloads())}>
          Steam's downloads
        </Button>
      )}
      <Button size="sm" variant="ghost" onClick={() => setNotes(true)}>
        Patch notes
      </Button>
      {!working && <Button size="sm" variant="ghost" icon={<X size={15} aria-hidden />} aria-label="Dismiss" title="Dismiss" onClick={() => void dismiss()} />}
      {update.percent !== null && working && <span className="game-update-far" style={{ width: `${update.percent}%` }} />}
    </div>
  );

  return (
    <>
      {bar}
      {notes && <PatchNotes onClose={() => setNotes(false)} />}
    </>
  );
}
