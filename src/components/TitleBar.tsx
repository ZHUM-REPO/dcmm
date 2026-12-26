import { Copy, Hourglass, Loader2, Minus, OctagonX, Play, RefreshCw, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { isTauri, onMaximizedChange, windowAction, type WindowAction } from "../lib/api";
import { inMenu } from "../lib/extras";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";
import { PlayerButton } from "./PlayerButton";
import { ProfileSwitcher } from "./ProfileSwitcher";
import { Button } from "./ui";

/** Minimize, maximize/restore and close. The window has no native frame, so
 *  these are ordinary buttons. Outside the desktop shell there is no window
 *  to control and they are not shown. */
function WindowControls() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    let stop: (() => void) | undefined;
    let cancelled = false;
    onMaximizedChange(setMaximized)
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch((e: unknown) => logger.warn("the window state cannot be observed", e));
    return () => {
      cancelled = true;
      stop?.();
    };
  }, []);

  if (!isTauri) return null;

  const act = (action: WindowAction) => () => {
    windowAction(action).catch((e: unknown) => logger.error(`window action "${action}" failed`, e));
  };

  return (
    <div className="window-controls">
      <button type="button" className="window-button" aria-label="Minimize" title="Minimize" onClick={act("minimize")}>
        <Minus size={15} aria-hidden />
      </button>
      <button
        type="button"
        className="window-button"
        aria-label={maximized ? "Restore" : "Maximize"}
        title={maximized ? "Restore" : "Maximize"}
        onClick={act("toggleMaximize")}
      >
        {maximized ? <Copy size={12} aria-hidden /> : <Square size={12} aria-hidden />}
      </button>
      <button type="button" className="window-button window-close" aria-label="Close" title="Close" onClick={act("close")}>
        <X size={16} aria-hidden />
      </button>
    </div>
  );
}

/** The strip across the top of the window: mod profile on the left, the two
 *  launch buttons, the player's Steam account and the window controls on the right. Empty parts of it
 *  move the window when dragged (and maximize it on a double click). */
export function TitleBar() {
  const profileShown = useApp((s) => inMenu(s.settings, "player"));
  const library = useApp((s) => s.library);
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const launch = useApp((s) => s.launch);
  // A launch that is under way; its button shows it and opens its dialog again.
  const launching = useApp((s) => (s.launching?.outcome === "working" ? s.launching : null));
  const applyNow = useApp((s) => s.applyNow);
  const gameRunning = useApp((s) => s.gameRunning);
  const stopGame = useApp((s) => s.stopGame);

  const enabled = activeProfile(library).entries.filter((e) => e.enabled).length;
  const pending = library.deploy && !library.deploy.inSync ? library.deploy.pending : 0;
  const launchHint = game.found ? undefined : "Set the game folder in Settings first";
  // The button of a launch that is under way stays clickable: it brings the
  // launch dialog back after it was hidden.
  const launchIcon = (modded: boolean) =>
    launching?.modded === modded ? <Loader2 size={14} className="spin" aria-hidden /> : <Play size={14} aria-hidden />;
  const underWay = "Deadlock is being started. Click to see the steps.";

  return (
    <header className={`titlebar${isTauri ? "" : " titlebar-web"}`} data-tauri-drag-region data-over-windows>
      <ProfileSwitcher />
      <div className="titlebar-space" data-tauri-drag-region />
      {game.found && pending > 0 && (
        <Button
          size="sm"
          icon={library.waitingForGame ? <Hourglass size={14} aria-hidden /> : <RefreshCw size={14} aria-hidden />}
          busy={busy.apply}
          title={
            library.applyError ??
            (library.waitingForGame
              ? "Waiting for Deadlock to close: the changes go into the game then. Click to apply them now anyway."
              : "Copy the active profile into the game's addons folder")
          }
          onClick={() => void applyNow()}
        >
          Apply {plural(pending, "change")}
        </Button>
      )}
      {gameRunning && !launching ? (
        // While the game runs there is nothing to launch; DMM's toolbar turns
        // its launch button into Stop Game the same way.
        <Button
          size="sm"
          variant="danger"
          className="launch stop-game"
          icon={<OctagonX size={14} aria-hidden />}
          busy={busy["stop-game"]}
          title="Close Deadlock at once (asks first)"
          onClick={() => void stopGame()}
        >
          Stop game
        </Button>
      ) : (
        <>
          <Button
            size="sm"
            icon={launchIcon(false)}
            aria-busy={launching?.modded === false}
            disabled={!game.found || launching?.modded === true}
            title={launchHint ?? (launching?.modded === false ? underWay : "Start Deadlock without loading any mod")}
            onClick={() => void launch(false)}
          >
            Launch without mods
          </Button>
          <Button
            size="sm"
            variant="primary"
            className="launch"
            icon={launchIcon(true)}
            aria-busy={launching?.modded === true}
            disabled={!game.found || launching?.modded === false}
            title={launchHint ?? (launching?.modded === true ? underWay : "Apply the active profile and start Deadlock")}
            onClick={() => void launch(true)}
          >
            Launch modded{enabled > 0 && <span className="launch-count">{plural(enabled, "mod")}</span>}
          </Button>
        </>
      )}
      {profileShown && <PlayerButton />}
      <WindowControls />
    </header>
  );
}
