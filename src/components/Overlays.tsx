// Toasts, the confirm dialog and the crash screen.

import { Bug, CircleAlert, CircleCheck, Download, Info, TriangleAlert, X } from "lucide-react";
import { Component, useLayoutEffect, useState, type ErrorInfo, type ReactNode } from "react";
import { logger } from "../lib/log";
import { faultOf } from "../lib/trouble";
import { progressOf } from "../store/downloading";
import { useApp } from "../store/app";
import { ReportProblem } from "./ReportProblem";
import { Button, CloseWindowButton, Modal, Progress } from "./ui";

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
  const report = useApp((s) => s.openReport);
  return (
    <div className="toasts" aria-live="polite" data-over-windows>
      {toasts.map((toast) => (
        <div key={toast.id} className={`toast toast-${toast.level}`} role={toast.level === "error" ? "alert" : "status"}>
          {toast.files ? <Download size={16} aria-hidden /> : TOAST_ICONS[toast.level]}
          <span className="grow">
            {toast.message}
            {toast.files && <ToastProgress files={toast.files} />}
          </span>
          {toast.fault && (
            <button
              type="button"
              className="toast-action"
              title="Save a file that shows what happened, and report it"
              onClick={() => {
                dismiss(toast.id);
                report(toast.fault);
              }}
            >
              Report
            </button>
          )}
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

interface BoundaryState {
  error: Error | null;
}

/** Keeps a rendering bug from leaving a blank window, and logs it. `whole`: it
 *  is around everything, so the window for a report has to be here, too. */
export class ErrorBoundary extends Component<{ children: ReactNode; whole?: boolean }, BoundaryState> {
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
        <p className="muted">Your mods and settings are not affected. With a report, this can be repaired.</p>
        <pre className="crash-detail">{this.state.error.message}</pre>
        <div className="row center">
          <Button variant="primary" onClick={() => this.setState({ error: null })}>
            Try again
          </Button>
          <Button onClick={() => window.location.reload()}>Reload the app</Button>
          <Button icon={<Bug size={15} aria-hidden />} onClick={() => useApp.getState().openReport(faultOf(this.state.error, `The interface broke: ${this.state.error?.message}`))}>
            Report it
          </Button>
          <CloseWindowButton />
        </div>
        {this.props.whole && <ReportProblem />}
      </div>
    );
  }
}
