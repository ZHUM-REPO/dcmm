// "Deadlock closed unexpectedly": after a crash soon after the start, what
// changed since the game last ran well, with a way to take each change back,
// and the mod the crash report points at if it names one.

import { Bug, FileWarning, FolderOpen, Play } from "lucide-react";
import { useState, type ReactNode } from "react";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import type { CrashChange, ModMark } from "../lib/types";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";
import { ReportedMark, TellOthers } from "./ModReports";
import { Button, Modal, Notice } from "./ui";

const SHOWN = 5;

/** "40 seconds", "3 minutes". */
const lasted = (seconds: number) => (seconds < 90 ? plural(Math.max(1, seconds), "second") : plural(Math.round(seconds / 60), "minute"));

/** Mods with a button each to switch them off, and one for all of them. */
/** `named`: the crash report names a file of them. */
function ModRows({ mods, named = false, children }: { mods: ModMark[]; named?: boolean; children: ReactNode }) {
  const library = useApp((s) => s.library);
  const busy = useApp((s) => s.busy);
  const toggleMod = useApp((s) => s.toggleMod);
  const setManyEnabled = useApp((s) => s.setManyEnabled);
  const showInstalled = useApp((s) => s.showInstalled);
  const enabled = new Set(activeProfile(library).entries.filter((e) => e.enabled).map((e) => e.modId));
  const on = mods.filter((m) => enabled.has(m.id));
  return (
    <li>
      <div className="crash-row">
        <span className="grow">{children}</span>
        {on.length > 1 && (
          <Button
            size="sm"
            busy={busy.selection}
            onClick={() =>
              void setManyEnabled(
                on.map((m) => m.id),
                false,
              )
            }
          >
            Switch all {on.length} off
          </Button>
        )}
      </div>
      <ul className="crash-mods">
        {mods.slice(0, SHOWN).map((m) => {
          const there = library.mods.find((x) => x.id === m.id);
          return (
            <li key={m.id} className="crash-row">
              {there ? (
                <button type="button" className="link grow truncate" onClick={() => showInstalled(m.id)}>
                  {m.name}
                </button>
              ) : (
                <span className="grow truncate">{m.name}</span>
              )}
              {there && <ReportedMark mod={there} badge />}
              {named && <TellOthers modId={m.id} kind="crash" />}
              {on.includes(m) ? (
                <Button size="sm" variant="ghost" onClick={() => void toggleMod(m.id, false)}>
                  Switch off
                </Button>
              ) : (
                <span className="faint small">{there ? "off" : "removed"}</span>
              )}
            </li>
          );
        })}
        {mods.length > SHOWN && <li className="faint small">and {plural(mods.length - SHOWN, "more mod")}</li>}
      </ul>
    </li>
  );
}

function ChangeRow({ change, leave }: { change: CrashChange; leave: (then: () => void) => void }) {
  const navigate = useApp((s) => s.navigate);
  const openSettings = useApp((s) => s.openSettings);
  const run = useApp((s) => s.run);
  const row = (text: ReactNode, action?: string, act?: () => void) => (
    <li className="crash-row">
      <span className="grow">{text}</span>
      {action && act && (
        <Button size="sm" variant="ghost" onClick={() => leave(act)}>
          {action}
        </Button>
      )}
    </li>
  );
  switch (change.type) {
    case "modsAdded":
      return <ModRows mods={change.mods}>{change.mods.length === 1 ? "A mod was switched on" : `${change.mods.length} mods were switched on`}</ModRows>;
    case "modsUpdated":
      return <ModRows mods={change.mods}>{change.mods.length === 1 ? "A mod has other files than before" : `${change.mods.length} mods have other files than before`}</ModRows>;
    case "modOrder":
      return row("The load order of your mods is different", "Open", () => navigate("library"));
    case "autoexec":
      return row("autoexec.cfg is different", "Open", () => navigate("autoexec"));
    case "performance":
      return row(
        <>
          The performance config <strong>{change.name}</strong> is new or was changed
        </>,
        "Turn it off",
        () => void run("perf:none", () => api.perfUse(null), "The performance config is off"),
      );
    case "launchOptions":
      return row(
        <>
          Launch options: {change.added.length > 0 && <>added <code>{change.added.join(" ")}</code></>}
          {change.added.length > 0 && change.removed.length > 0 && ", "}
          {change.removed.length > 0 && <>without <code>{change.removed.join(" ")}</code></>}
        </>,
        "Open",
        () => openSettings("launch"),
      );
    case "otherFiles":
      return row(<>Files in the addons folder that are not DCMM's: {change.names.join(", ")}</>, "Review", () => navigate("library"));
    case "gameUpdated":
      return row("Deadlock itself was updated");
  }
}

export function CrashDialog() {
  const crash = useApp((s) => s.crash);
  // The first-run and What's new windows come first.
  const wait = useApp((s) => s.welcomeOpen || s.whatsNew !== null);
  const answer = useApp((s) => s.answerCrash);
  const launch = useApp((s) => s.launch);
  const saveSettings = useApp((s) => s.saveSettings);
  const run = useApp((s) => s.run);
  const openSearchSetup = useApp((s) => s.openSearchSetup);
  const [never, setNever] = useState(false);
  if (!crash || wait) return null;

  const close = async (closedIt: boolean) => {
    if (never) await saveSettings({ crashCheck: false });
    setNever(false);
    await answer(closedIt);
  };
  const leave = (then: () => void) => void close(false).then(then);

  return (
    <Modal
      size="md"
      title="Deadlock closed unexpectedly"
      onClose={() => void close(false)}
      footer={
        <>
          <Button variant="ghost" onClick={() => void close(true)}>
            I closed it myself
          </Button>
          {crash.modded && (
            <Button icon={<Bug size={14} aria-hidden />} title="Launch a few times with fewer mods to find the one" onClick={() => leave(() => openSearchSetup(true))}>
              Find the mod
            </Button>
          )}
          <Button variant="primary" icon={<Play size={14} aria-hidden />} onClick={() => leave(() => void launch(crash.modded))}>
            Launch again
          </Button>
        </>
      }
    >
      <p>
        The game closed {lasted(crash.seconds)} after it started{crash.dump ? " and left a crash report." : "."}
      </p>
      {crash.suspects.length > 0 && (
        <Notice tone="warning">
          <strong>
            <FileWarning size={14} aria-hidden /> The crash report names a file of {crash.suspects.length === 1 ? "this mod" : "these mods"}, so {crash.suspects.length === 1 ? "it" : "one of them"} may be the cause.
          </strong>
          <ul className="crash-changes">
            <ModRows named mods={crash.suspects}>Try without {crash.suspects.length === 1 ? "it" : "them"} first.</ModRows>
          </ul>
        </Notice>
      )}
      {!crash.modded && <p className="muted">No mods were loaded this time, so they are not the cause.</p>}
      {crash.changes.length > 0 ? (
        <>
          <h3>Different from when it last ran well</h3>
          <ul className="crash-changes">
            {crash.changes.map((change) => (
              <ChangeRow key={change.type} change={change} leave={leave} />
            ))}
          </ul>
          <p className="muted small">Take back one change at a time, then launch again.</p>
        </>
      ) : (
        <p className="muted">{crash.compared ? "Nothing DCMM knows of is different from when it last ran well." : "DCMM has not seen the game run well yet, so there is nothing to compare with. From now on it remembers."}</p>
      )}
      <div className="crash-foot">
        <label className="confirm-tick">
          <input type="checkbox" checked={never} onChange={(e) => setNever(e.target.checked)} />
          Don't check for crashes again
        </label>
        {crash.dump && (
          <Button size="sm" variant="ghost" icon={<FolderOpen size={14} aria-hidden />} onClick={() => void run("crash-dump", () => api.crashShow())}>
            Show crash report
          </Button>
        )}
      </div>
    </Modal>
  );
}
