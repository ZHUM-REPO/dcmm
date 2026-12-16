import { Copy, Minus, Play, RefreshCw, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { isTauri, onMaximizedChange, windowAction, type WindowAction } from "../lib/api";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import { activeProfile, useApp } from "../store/app";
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

/** The strip across the top of the window: profile on the left, the two
 *  launch buttons and the window controls on the right. Empty parts of it
 *  move the window when dragged (and maximize it on a double click). */
export function TitleBar() {
  const library = useApp((s) => s.library);
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const launch = useApp((s) => s.launch);
  const applyNow = useApp((s) => s.applyNow);

  const enabled = activeProfile(library).entries.filter((e) => e.enabled).length;
  const pending = library.deploy && !library.deploy.inSync ? library.deploy.pending : 0;
  const launchHint = game.found ? undefined : "Set the game folder in Settings first";

  return (
    <header className={`titlebar${isTauri ? "" : " titlebar-web"}`} data-tauri-drag-region>
      <ProfileSwitcher />
      <div className="titlebar-space" data-tauri-drag-region />
      {game.found && pending > 0 && (
        <Button
          size="sm"
          icon={<RefreshCw size={14} aria-hidden />}
          busy={busy.apply}
          title={library.applyError ?? "Copy the active profile into the game's addons folder"}
          onClick={() => void applyNow()}
        >
          Apply {plural(pending, "change")}
        </Button>
      )}
      <Button
        size="sm"
        icon={<Play size={14} aria-hidden />}
        busy={busy["launch-vanilla"]}
        disabled={!game.found}
        title={launchHint ?? "Start Deadlock without loading any mod"}
        onClick={() => void launch(false)}
      >
        Launch without mods
      </Button>
      <Button
        size="sm"
        variant="primary"
        className="launch"
        icon={<Play size={14} aria-hidden />}
        busy={busy["launch-modded"]}
        disabled={!game.found}
        title={launchHint ?? "Apply the active profile and start Deadlock"}
        onClick={() => void launch(true)}
      >
        Launch modded{enabled > 0 && <span className="launch-count">{plural(enabled, "mod")}</span>}
      </Button>
      <WindowControls />
    </header>
  );
}
