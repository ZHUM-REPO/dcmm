// Toasts, the confirm dialog, the first-run welcome and the crash screen.

import { CircleAlert, CircleCheck, Download, FolderOpen, Info, Search, TriangleAlert, Wand2, X } from "lucide-react";
import { Component, useLayoutEffect, useState, type ErrorInfo, type ReactNode } from "react";
import { api, pickFolder } from "../lib/api";
import { logger } from "../lib/log";
import { progressOf } from "../store/downloading";
import { useApp } from "../store/app";
import { Logo } from "./Logo";
import { Button, CloseWindowButton, Modal, Notice, Progress } from "./ui";

const TOAST_ICONS = {
  info: <Info size={16} aria-hidden />,
  success: <CircleCheck size={16} aria-hidden />,
  warning: <TriangleAlert size={16} aria-hidden />,
  error: <CircleAlert size={16} aria-hidden />,
};

/** How far the files of a message are. */
function ToastProgress({ files }: { files: number[] }) {
  const done = useApp((s) => progressOf(s.downloads, files));
  return (
    // Read out at every step it would be all that is heard.
    <span className="toast-progress" aria-hidden>
      <Progress value={done} />
      <span className="faint small">{done === null ? "" : `${Math.floor(done * 100)}%`}</span>
    </span>
  );
}

export function Toasts() {
  const all = useApp((s) => s.toasts);
  // The Downloads page shows how far they are itself.
  const onDownloads = useApp((s) => s.page === "downloads");
  const toasts = onDownloads ? all.filter((t) => !t.files) : all;
  const dismiss = useApp((s) => s.dismissToast);
  return (
    <div className="toasts" aria-live="polite" data-over-windows>
      {toasts.map((toast) => (
        <div key={toast.id} className={`toast toast-${toast.level}`} role={toast.level === "error" ? "alert" : "status"}>
          {toast.files ? <Download size={16} aria-hidden /> : TOAST_ICONS[toast.level]}
          <span className="grow">
            {toast.message}
            {toast.files && <ToastProgress files={toast.files} />}
          </span>
          {toast.action && (
            <button
              type="button"
              className="toast-action"
              onClick={() => {
                dismiss(toast.id);
                toast.action?.run();
              }}
            >
              {toast.action.label}
            </button>
          )}
          <button type="button" className="toast-close" aria-label="Dismiss" onClick={() => dismiss(toast.id)}>
            <X size={14} aria-hidden />
          </button>
        </div>
      ))}
    </div>
  );
}

export function ConfirmDialog() {
  const request = useApp((s) => s.confirm);
  const send = useApp((s) => s.answer);
  const [ticked, setTicked] = useState(false);
  // Every question starts without the tick.
  useLayoutEffect(() => setTicked(false), [request]);
  if (!request) return null;
  const answer = (choice: Parameters<typeof send>[0]) => {
    if (ticked && choice !== false && choice !== "cancel") request.onTick?.();
    send(choice);
  };
  return (
    <Modal
      // Three buttons side by side need the room.
      size={request.altLabel ? "md" : "sm"}
      title={request.title}
      onClose={() => answer(false)}
      footer={
        <>
          <Button variant="ghost" onClick={() => answer(false)}>
            Cancel
          </Button>
          {request.altLabel && <Button onClick={() => answer("alt")}>{request.altLabel}</Button>}
          <Button variant={request.danger ? "danger" : "primary"} autoFocus onClick={() => answer(true)}>
            {request.confirmLabel ?? "Confirm"}
          </Button>
        </>
      }
    >
      <p>{request.message}</p>
      {request.tickLabel && (
        <label className="confirm-tick">
          <input type="checkbox" checked={ticked} onChange={(e) => setTicked(e.target.checked)} />
          {request.tickLabel}
        </label>
      )}
    </Modal>
  );
}

/** First-run dialog: find the game and ask before touching gameinfo.gi. */
export function Welcome() {
  const open = useApp((s) => s.welcomeOpen);
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const saveSettings = useApp((s) => s.saveSettings);
  const alterSettings = useApp((s) => s.alterSettings);
  const setModsEnabled = useApp((s) => s.setModsEnabled);
  const setWelcome = useApp((s) => s.setWelcome);
  const run = useApp((s) => s.run);
  if (!open) return null;

  const finish = async () => {
    await saveSettings({ onboarded: true });
    setWelcome(false);
  };
  const choose = async () => {
    const folder = await pickFolder("Select your Deadlock folder");
    if (folder) await saveSettings({ gamePath: folder });
  };
  const detect = async () => {
    await alterSettings(() => run("detect", () => api.detectGame()));
  };
  const patched = game.gameinfo?.patched ?? false;

  return (
    <Modal
      size="md"
      sticky
      title={
        <span className="row">
          <Logo size={26} /> Welcome to DCMM
        </span>
      }
      onClose={() => void finish()}
      footer={
        <>
          <Button variant="ghost" onClick={() => void finish()}>
            {patched ? "Close" : "Skip for now"}
          </Button>
          {game.found && !patched && (
            <Button
              variant="primary"
              icon={<Wand2 size={16} aria-hidden />}
              busy={busy.gameinfo}
              onClick={async () => {
                await setModsEnabled(true);
                await finish();
              }}
            >
              Set up Deadlock for mods
            </Button>
          )}
          {patched && (
            <Button variant="primary" onClick={() => void finish()}>
              Start modding
            </Button>
          )}
        </>
      }
    >
      <p>
        DCMM installs Deadlock mods from GameBanana, keeps them in profiles with a load order, and puts the enabled ones
        into the game for you.
      </p>

      <h3 className="step-title">1. Your game</h3>
      {game.found ? (
        <Notice tone="success">
          Deadlock found at <span className="mono">{game.path}</span>
        </Notice>
      ) : (
        <Notice tone="warning">
          {game.problem ?? "Deadlock was not found."} Install it through Steam, or point DCMM at the folder that contains{" "}
          <span className="mono">game</span>.
        </Notice>
      )}
      <div className="row wrap" style={{ marginTop: 10 }}>
        <Button icon={<FolderOpen size={15} aria-hidden />} busy={busy.settings} onClick={() => void choose()}>
          Choose folder…
        </Button>
        <Button variant="ghost" icon={<Search size={15} aria-hidden />} busy={busy.detect} onClick={() => void detect()}>
          Search Steam again
        </Button>
      </div>

      <h3 className="step-title">2. Let the game load mods</h3>
      <p className="muted">
        Deadlock only reads mods after one file, <span className="mono">game/citadel/gameinfo.gi</span>, lists the{" "}
        <span className="mono">citadel/addons</span> folder. DCMM adds three clearly marked lines for that and keeps a
        backup of the original. "Launch without mods" removes them again whenever you want to play without mods.
      </p>
      {patched && <Notice tone="success">Already set up. Deadlock will load your mods.</Notice>}
    </Modal>
  );
}

interface BoundaryState {
  error: Error | null;
}

/** Keeps a rendering bug from leaving a blank window, and logs it. */
export class ErrorBoundary extends Component<{ children: ReactNode }, BoundaryState> {
  state: BoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): BoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    logger.error("the interface crashed while rendering", `${error.stack ?? error.message}\n${info.componentStack ?? ""}`);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="crash" data-tauri-drag-region>
        <CircleAlert size={34} aria-hidden />
        <h2>Something went wrong in the interface</h2>
        <p className="muted">
          The details were written to the log file (Settings &gt; Logs). Your mods and settings are not affected.
        </p>
        <pre className="crash-detail">{this.state.error.message}</pre>
        <div className="row center">
          <Button variant="primary" onClick={() => this.setState({ error: null })}>
            Try again
          </Button>
          <Button onClick={() => window.location.reload()}>Reload the app</Button>
          <CloseWindowButton />
        </div>
      </div>
    );
  }
}
