import { ArrowUpCircle, Bug, CircleAlert, CircleCheck, Download, Gamepad2, Layers, RefreshCw, ShieldOff, Swords } from "lucide-react";
import type { ReactNode } from "react";
import { plural } from "../lib/format";
import { isResolved } from "../lib/tables";
import { useApp } from "../store/app";
import { activeProfile, updateCount } from "../store/selectors";
import { SeasonStatus } from "./season/Season";

type Tone = "ok" | "warn" | "bad" | "plain";

interface ItemProps {
  tone: Tone;
  icon: ReactNode;
  label: string;
  title: string;
  onClick?: () => void;
  disabled?: boolean;
  /** Always show the label. */
  wordy?: boolean;
}

function Item({ tone, icon, label, title, onClick, disabled, wordy }: ItemProps) {
  // Like a row of indicator lamps: only states that need attention are spelled out.
  const compact = !wordy && (tone === "ok" || tone === "plain");
  const content = (
    <>
      <span className="status-icon" aria-hidden>
        {icon}
      </span>
      <span className={compact ? "sr-only" : undefined}>{label}</span>
    </>
  );
  return onClick ? (
    <button type="button" className={`status-item status-${tone}`} title={compact ? `${label}: ${title}` : title} disabled={disabled} onClick={onClick}>
      {content}
    </button>
  ) : (
    <span className={`status-item status-${tone}`} title={compact ? `${label}: ${title}` : title}>
      {content}
    </span>
  );
}

/** The strip along the bottom of the window with the things you always want
 *  to know: is the game found, are mods switched on, is the game folder up to
 *  date, do mods collide, are there updates. */
export function StatusBar() {
  const game = useApp((s) => s.game);
  const library = useApp((s) => s.library);
  const busy = useApp((s) => s.busy);
  const navigate = useApp((s) => s.navigate);
  const openLibrary = useApp((s) => s.openLibrary);
  const openSettings = useApp((s) => s.openSettings);
  const openReport = useApp((s) => s.openReport);
  const appUpdate = useApp((s) => s.appUpdate);
  const setModsEnabled = useApp((s) => s.setModsEnabled);
  const checkUpdates = useApp((s) => s.checkUpdates);

  const enabled = activeProfile(library).entries.filter((e) => e.enabled).length;
  const patched = game.gameinfo?.patched ?? false;
  const fromHere = useApp((s) => s.settings.vanillaFromSteam);
  const pending = library.deploy && !library.deploy.inSync ? library.deploy.pending : 0;
  const conflicts = library.conflicts.filter((c) => !isResolved(c)).length;
  const updates = updateCount(library);

  return (
    <footer className="statusbar">
      <span className="status-label">Status:</span>
      {!game.found ? (
        <Item
          tone="bad"
          icon={<CircleAlert size={13} />}
          label="Deadlock not found"
          title="Open Settings to choose the game folder"
          onClick={() => openSettings("game")}
        />
      ) : (
        <>
          <Item tone="ok" icon={<Gamepad2 size={13} />} label="Game ready" title={`Deadlock found at ${game.path ?? "the chosen folder"}`} />
          {patched ? (
            <Item tone="ok" icon={<CircleCheck size={13} />} label="Mods on" title="gameinfo.gi loads the addons folder" />
          ) : fromHere ? (
            <Item tone="ok" icon={<CircleCheck size={13} />} label="Mods on when launched from DCMM" title="Started from Steam, Deadlock has no mods (Settings > Game)" onClick={() => openSettings("game")} />
          ) : (
            <Item
              tone="warn"
              icon={<ShieldOff size={13} />}
              label="Mods off (vanilla) · switch on"
              title="gameinfo.gi does not load the addons folder. Click to switch mods on."
              disabled={busy.gameinfo}
              onClick={() => void setModsEnabled(true)}
            />
          )}
        </>
      )}
      <Item
        tone="plain"
        icon={<Layers size={13} />}
        label={`${enabled} enabled`}
        title={`${plural(enabled, "mod")} enabled in the active profile, ${library.mods.length} installed`}
        onClick={() => navigate("library")}
      />
      {game.found && pending > 0 && (
        <Item
          tone="warn"
          icon={<RefreshCw size={13} />}
          label={`${plural(pending, "change")} not applied`}
          title={library.applyError ?? "The game folder does not match the active profile yet. Use Apply in the title bar."}
        />
      )}
      {conflicts > 0 && (
        <Item
          tone="warn"
          icon={<Swords size={13} />}
          label={plural(conflicts, "conflict")}
          title="Mods that replace the same game files. The library shows them, and which one wins."
          onClick={() => openLibrary("conflicts")}
        />
      )}
      <span className="grow" />
      {appUpdate?.phase === "ready" && (
        <Item
          wordy
          tone="ok"
          icon={<Download size={13} />}
          label={`DCMM ${appUpdate.version} installs at next start`}
          title="A new version of DCMM is downloaded. It is installed the next time you start DCMM; Settings > Application has a button to do it now."
          onClick={() => openSettings("application")}
        />
      )}
      {appUpdate?.phase === "available" && (
        <Item
          wordy
          tone="plain"
          icon={<Download size={13} />}
          label={`DCMM ${appUpdate.version} is available`}
          title="A newer version of DCMM exists. Open Settings > Application for details."
          onClick={() => openSettings("application")}
        />
      )}
      {updates > 0 && (
        <Item
          tone="warn"
          icon={<ArrowUpCircle size={13} />}
          label={plural(updates, "update")}
          title="Newer files are available on GameBanana. The library shows for which mods."
          onClick={() => openLibrary("updates")}
        />
      )}
      <SeasonStatus />
      <Item
        tone="plain"
        icon={<Bug size={13} />}
        wordy
        label="Report a problem"
        title="Something went wrong? DCMM saves a file that shows what happened, and opens the page to report it"
        onClick={() => openReport()}
      />
      <Item
        tone="plain"
        icon={<RefreshCw size={13} className={busy.updates ? "spin" : undefined} />}
        wordy
        label="Check for Updates"
        title="Ask GameBanana whether installed mods have newer files"
        disabled={busy.updates}
        onClick={() => void checkUpdates()}
      />
    </footer>
  );
}
