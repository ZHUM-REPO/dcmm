import { Check, Circle, Loader2, X } from "lucide-react";
import { useApp } from "../store/app";
import type { Launching, LaunchStep } from "../store/state";
import { ConsoleCommand, InviteFriends } from "./PlayMap";
import { Button, Modal, Notice, Progress } from "./ui";

function StepIcon({ state }: { state: LaunchStep["state"] }) {
  if (state === "done") return <Check size={16} aria-hidden className="launch-icon done" />;
  if (state === "failed") return <X size={16} aria-hidden className="launch-icon failed" />;
  if (state === "active") return <Loader2 size={16} aria-hidden className="launch-icon spin" />;
  return <Circle size={16} aria-hidden className="launch-icon pending" />;
}

const STATE_WORDS: Record<LaunchStep["state"], string> = {
  pending: "not started yet",
  active: "in progress",
  done: "done",
  failed: "failed",
};

function titleOf(launching: Launching): string {
  switch (launching.outcome) {
    case "working":
      if (launching.late || launching.asks) return "Still waiting for Deadlock";
      if (launching.map) return `Opening ${launching.map.name}`;
      return launching.modded ? "Starting Deadlock with mods" : "Starting Deadlock without mods";
    case "running":
      return launching.map?.connect ? `${launching.map.name} is open` : "Deadlock is running";
    case "already":
      return "Deadlock is already running";
    case "slow":
      return "Still waiting for Deadlock";
    case "failed":
      return "Deadlock was not started";
    case "cancelled":
      return "Launch cancelled";
  }
}

/** Shows what happens between pressing a Launch button and the game being
 *  open: the steps DCMM takes, then the wait for Deadlock's process. */
export function LaunchModal() {
  const launching = useApp((s) => s.launching);
  const hide = useApp((s) => s.hideLaunch);
  const cancel = useApp((s) => s.cancelLaunch);
  if (!launching?.open) return null;

  const { steps, outcome, message, map } = launching;
  const working = outcome === "working";
  const done = steps.filter((s) => s.state === "done").length;
  // The failed step already carries the reason: it is not said twice, whether it was written as a sentence or not.
  const plain = (text: string | null) => (text ?? "").replace(/\.$/, "").toLowerCase();
  const reasonAtStep = steps.some((s) => s.state === "failed" && s.detail !== null && plain(s.detail) === plain(message));

  return (
    <Modal
      size={launching.map ? "md" : "sm"}
      title={titleOf(launching)}
      onClose={hide}
      footer={
        working ? (
          <>
            <Button
              variant="ghost"
              busy={launching.cancelling}
              title="Stops the launch before Steam is asked. Once Steam has the request, this only stops the waiting."
              onClick={() => void cancel()}
            >
              Cancel
            </Button>
            <Button onClick={hide} title="The launch keeps going">
              Hide
            </Button>
          </>
        ) : (
          <Button variant="primary" onClick={hide}>
            Close
          </Button>
        )
      }
    >
      <div className="launch-body" aria-live="polite">
        <ol className="launch-steps" aria-label="Launch steps">
          {steps.map((step) => (
            <li key={step.id} className={`launch-step ${step.state}`} data-step={step.id} data-state={step.state}>
              <StepIcon state={step.state} />
              <span className="launch-label">
                {step.label}
                <span className="sr-only"> ({STATE_WORDS[step.state]})</span>
              </span>
              {step.detail && <span className="faint small launch-detail">{step.detail}</span>}
            </li>
          ))}
        </ol>
        <Progress value={done / steps.length} tone={outcome === "failed" ? "danger" : outcome === "running" ? "success" : "accent"} />
        {working && (launching.asks || launching.late) && <Notice tone="warning">{launching.asks ?? launching.late}</Notice>}
        {working && <p className="faint small launch-note">Hide keeps the launch going; Cancel stops it.</p>}
        {outcome === "running" && <Notice tone="success">{message}</Notice>}
        {outcome === "running" && map?.connect && <InviteFriends map={{ ...map, connect: map.connect }} />}
        {map && !map.connect && steps.some((s) => s.id === "wait" && s.state === "done") && (
          <p className="muted small">
            If Deadlock shows its menu instead of the map: press F7 for the console and type <ConsoleCommand command={`map ${map.name}`} />
          </p>
        )}
        {outcome === "already" && <Notice tone="info">{message}</Notice>}
        {outcome === "cancelled" && <Notice tone="info">{message}</Notice>}
        {outcome === "slow" && <Notice tone="warning">{message}</Notice>}
        {outcome === "failed" && (
          <Notice tone="danger">
            {reasonAtStep ? "The launch stopped at the step marked above." : `The launch stopped: ${message}`} Nothing after that step was
            done. The log file has the details (Settings &gt; Logging).
          </Notice>
        )}
      </div>
    </Modal>
  );
}
