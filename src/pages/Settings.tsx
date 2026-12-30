import { Camera, Copy, ExternalLink, FolderOpen, RefreshCw, RotateCcw, Search, Sparkles, Trash2 } from "lucide-react";
import { ExtrasPart, PausedByOnlyMods } from "../components/ExtrasPart";
import { SeasonSettings } from "../components/season/Season";
import { ShortcutSettings } from "../components/Shortcuts";
import { useState, type ReactNode } from "react";
import { Badge, Button, Field, Notice, Segmented, Spinner, Toggle } from "../components/ui";
import { GameInfoTools } from "../components/GameInfoTools";
import { LaunchOptions } from "../components/LaunchOptions";
import { About } from "../components/About";
import { DiscordPart } from "../components/Discord";
import { MatchDataPart } from "../components/MatchDataPart";
import { SharedListsPart } from "../components/ModReports";
import { ModSourcesPart } from "../components/ModSources";
import { PluginsPart } from "../components/PluginsPart";
import { NetworkPart } from "../components/Network";
import { Troubleshooting } from "../components/Troubleshooting";
import { StoragePart } from "../components/Storage";
import { api, copyText, describeError, pickFolder } from "../lib/api";
import { upToDateLine } from "../lib/appUpdate";
import { inWords } from "../lib/changelog";
import { formatBytes, formatDateTime, plural, timeAgo, versionLabel } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { changeProgress, useHintProgress } from "../lib/hints";
import { applyNsfwBlur } from "../lib/mature";
import { PLACES, readPlace, savePlace } from "../lib/messagePlace";
import { SORTS } from "../lib/storeSorts";
import type { DeployMethod, GbSort, LogLevel, NsfwMode, Snapshot, UpdateChannel } from "../lib/types";
import { PREVIEW_VOLUME, readMotion, readPreviewVolume, saveMotion, savePreviewVolume } from "../lib/motion";
import { readPref, writePref } from "../lib/prefs";
import { useApp } from "../store/app";
import type { SettingsSection } from "../store/state";

/** One part of the settings. Only the part chosen in the list on the left is drawn. */
function Section({ id, title, sub, children }: { id: SettingsSection; title: string; sub?: string; children: ReactNode }) {
  const open = useApp((s) => s.settingsSection);
  if (open !== id) return null;
  return (
    <section className="card settings-section">
      <div>
        <h2>{title}</h2>
        {sub && <p className="muted small">{sub}</p>}
      </div>
      {children}
    </section>
  );
}

/** DCMM's own updates: the switch, what is known, and the two buttons. */
const CHANNEL_HINT: Record<UpdateChannel, string> = {
  stable: "Stable: finished versions that were tried in the running game. Fewer updates, and what is new comes later.",
  experimental: "Experimental: every version as soon as it is published. You get new things first, and now and then one that does not work yet.",
};

function AppUpdates() {
  const settings = useApp((s) => s.settings);
  const saveSettings = useApp((s) => s.saveSettings);
  const status = useApp((s) => s.appUpdate);
  const busy = useApp((s) => s.busy);
  const checkAppUpdate = useApp((s) => s.checkAppUpdate);
  const installAppUpdate = useApp((s) => s.installAppUpdate);

  let line = "Not checked yet in this session.";
  if (status) {
    const checked = status.checkedAt ? ` Checked ${timeAgo(status.checkedAt)}.` : "";
    switch (status.phase) {
      case "checking":
        line = "Checking for a new version…";
        break;
      case "upToDate":
        line = `${upToDateLine(status)}.${checked}`;
        break;
      case "available":
        line = status.canInstall
          ? `DCMM ${status.version} is available. Switch automatic updates on to have it installed.`
          : `DCMM ${status.version} is available.`;
        break;
      case "downloading":
        line = `Downloading DCMM ${status.version}…`;
        break;
      case "ready":
        line = `DCMM ${status.version} is downloaded and will be installed the next time you start DCMM.`;
        break;
      case "failed":
        line = `The last check failed: ${status.error ?? "unknown error"}.${checked}`;
        break;
      default:
        break;
    }
  }

  return (
    <div className="app-updates">
      <Field
        inline
        label="Update DCMM automatically"
        hint="New versions are downloaded in the background, checked against DCMM's signature and installed the next time you start DCMM."
      >
        <Toggle checked={settings.autoUpdateApp} label="Update DCMM automatically" onChange={(autoUpdateApp) => void saveSettings({ autoUpdateApp })} />
      </Field>
      <Field label="Update channel" hint={CHANNEL_HINT[settings.updateChannel]}>
        <Segmented<UpdateChannel>
          label="Update channel"
          value={settings.updateChannel}
          options={[
            { value: "stable", label: "Stable" },
            { value: "experimental", label: "Experimental" },
          ]}
          onChange={(updateChannel) => {
            if (updateChannel !== settings.updateChannel) void saveSettings({ updateChannel });
          }}
        />
      </Field>
      <p className="muted small" role="status">
        Version {status ? `${status.current} (${inWords(status.current)})` : "…"}. {line}
      </p>
      {status?.notes && (status.phase === "ready" || status.phase === "available" || status.phase === "downloading") && (
        <p className="small app-update-notes">
          <strong>New in {status.version}:</strong> {status.notes}
        </p>
      )}
      {status && !status.canInstall && status.cannotInstallReason && <p className="faint small">{status.cannotInstallReason}</p>}
      <div className="row wrap">
        <Button
          icon={<RefreshCw size={15} aria-hidden />}
          busy={busy["app-update"] || status?.phase === "checking" || status?.phase === "downloading"}
          onClick={() => void checkAppUpdate()}
        >
          Check for a new version
        </Button>
        {status?.phase === "ready" && status.canInstall && (
          <Button variant="primary" busy={busy["app-update-install"]} onClick={() => void installAppUpdate()}>
            Restart and install now
          </Button>
        )}
      </div>
    </div>
  );
}

/** The drawn pattern behind the pages can be switched off. */
/** Where messages appear, chosen in a small picture of the window. */
function MessagePlace() {
  const [place, setPlace] = useState(readPlace());
  const toast = useApp((s) => s.toast);
  const name = PLACES.find((p) => p.id === place)?.label ?? "";
  return (
    <div className="field field-inline">
      <span className="field-text">
        <span className="field-label">Place of messages</span>
        <span className="field-hint">Where DCMM says in its window that something is done or went wrong. Now: {name.toLowerCase()}.</span>
      </span>
      <span className="message-places field-control" role="radiogroup" aria-label="Place of messages">
        {PLACES.map(({ id, label }) => (
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={id === place}
            aria-label={label}
            title={label}
            className={id === place ? "active" : ""}
            onClick={() => {
              setPlace(id);
              savePlace(id);
              toast("info", "Messages appear here now.");
            }}
          />
        ))}
      </span>
    </div>
  );
}

/** Notifications of the system, tried right when they are switched on. */
function NotificationsToggle() {
  const on = useApp((s) => s.settings.notifications);
  const saveSettings = useApp((s) => s.saveSettings);
  const [problem, setProblem] = useState<string | null>(null);
  const show = (title: string) =>
    api
      .notify(title, "DCMM tells you here when something is done or needs you while you look at another window.")
      .then((quiet) => setProblem(quiet ? "\"Do not disturb\" is on in Windows, so it only went to the notification center (Windows key + N). Windows also switches this on by itself during a game." : null))
      .catch((error) => setProblem(describeError(error)));
  return (
    <>
      <div className="field field-inline">
        <span className="field-text">
          <span className="field-label">Notifications</span>
          <span className="field-hint">What DCMM has to say while another window is in front: a finished download, an update, a problem. During a game it waits and comes in one when you close Deadlock.</span>
        </span>
        <span className="field-control row">
          {on && (
            <Button size="sm" variant="ghost" onClick={() => void show("This is a notification")}>
              Show one
            </Button>
          )}
          <Toggle
            checked={on}
            label="Notifications"
            onChange={(notifications) => {
              setProblem(null);
              void saveSettings({ notifications }).then((saved) => {
                if (saved && notifications) void show("Notifications are on");
              });
            }}
          />
        </span>
      </div>
      {on && problem && <Notice tone="warning">{problem}</Notice>}
    </>
  );
}

/** "Did you know": now and then one thing that is easy to miss. */
function HintsToggle() {
  const { on, done, ignored } = useHintProgress();
  const seen = done.length + Object.keys(ignored).length;
  return (
    <div className="field field-inline">
      <span className="field-text">
        <span className="field-label">Did you know?</span>
        <span className="field-hint">Now and then a hint at something that is easy to miss, at most one in twelve hours. What you have used is not pointed at.</span>
      </span>
      <span className="field-control row">
        {on && seen > 0 && (
          <Button size="sm" variant="ghost" onClick={() => changeProgress({ done: [], ignored: {}, last: 0 })}>
            Start over
          </Button>
        )}
        <Toggle checked={on} label="Hints now and then" onChange={(next) => changeProgress({ on: next })} />
      </span>
    </div>
  );
}

function PatternToggle() {
  const [on, setOn] = useState(readPref("pattern") !== "off");
  return (
    <Field inline label="Background pattern" hint="A faint night-sky pattern behind every page.">
      <Toggle
        checked={on}
        label="Background pattern"
        onChange={(next) => {
          setOn(next);
          writePref("pattern", next ? "on" : "off");
          document.documentElement.dataset.pattern = next ? "on" : "off";
        }}
      />
    </Field>
  );
}

/** How much the interface moves: as Windows says, less, or all of it. */
function MotionChoice() {
  const [motion, setMotion] = useState(readMotion());
  return (
    <Field label="Movement" hint="Animations and transitions, and the dashboard's banner moving on by itself. Windows has a setting of its own for this (Accessibility > Visual effects > Animation effects).">
      <Segmented
        label="Movement"
        value={motion}
        options={[
          { value: "system", label: "As in Windows" },
          { value: "reduced", label: "Reduced" },
          { value: "full", label: "Full" },
        ]}
        onChange={(next) => {
          setMotion(next);
          saveMotion(next);
        }}
      />
    </Field>
  );
}

/** How loud a sound preview on a mod's page starts. */
function PreviewVolume() {
  const [volume, setVolume] = useState(readPreviewVolume());
  return (
    <Field inline label="Volume of sound previews" hint="How loud the preview on a sound mod's page starts. Changing the volume on the player changes this, too.">
      <span className="row backdrop-slider">
        <input
          type="range"
          aria-label="Volume of sound previews"
          min={PREVIEW_VOLUME.min}
          max={PREVIEW_VOLUME.max}
          step={PREVIEW_VOLUME.step}
          value={volume}
          onChange={(e) => {
            const next = Number(e.target.value);
            setVolume(next);
            savePreviewVolume(next);
          }}
        />
        <span className="faint small">{volume} %</span>
      </span>
    </Field>
  );
}

/** How many of something are kept. A number set elsewhere is offered, too. */
function KeepSelect({ label, value, options, onChange }: { label: string; value: number; options: number[]; onChange: (value: number) => void }) {
  const all = options.includes(value) ? options : [...options, value].sort((a, b) => a - b);
  return (
    <select className="input" aria-label={label} value={value} onChange={(e) => onChange(Number(e.target.value))}>
      {all.map((n) => (
        <option key={n} value={n}>
          {n}
        </option>
      ))}
    </select>
  );
}

/** A harmless picture to show the blur strength on: colored shapes. */
/** The VPKs in a snapshot that DCMM did not make and took out of the game's folder. */
const yoursIn = (snapshot: Snapshot) => (snapshot.takenOut ?? []).filter((file) => /_dir\.vpk$/i.test(file));

function YourFiles({ files }: { files: string[] }) {
  if (files.length === 0) return null;
  return (
    <Badge tone="info" title={`Not from DCMM: ${files.join(", ")}. Restoring a snapshot took ${files.length === 1 ? "it" : "them"} out of the game's folder.`}>
      {plural(files.length, "file")} of yours
    </Badge>
  );
}

const BLUR_SAMPLE = `data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 60"><rect width="96" height="60" fill="#1d2440"/><circle cx="26" cy="24" r="14" fill="#f4b860"/><rect x="48" y="12" width="34" height="22" rx="3" fill="#7aa2f7"/><path d="M8 54 30 34 46 46 62 30 90 54Z" fill="#9ece6a"/><rect x="14" y="44" width="40" height="5" fill="#fff"/></svg>',
)}`;

export function SettingsPage() {
  const settings = useApp((s) => s.settings);
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const saveSettings = useApp((s) => s.saveSettings);
  const setModsEnabled = useApp((s) => s.setModsEnabled);
  const setWelcome = useApp((s) => s.setWelcome);
  const openWhatsNew = useApp((s) => s.openWhatsNew);
  const run = useApp((s) => s.run);
  const ask = useApp((s) => s.ask);
  const toast = useApp((s) => s.toast);
  const alterSettings = useApp((s) => s.alterSettings);
  const setLibrary = useApp((s) => s.setLibrary);

  const [snapshotLabel, setSnapshotLabel] = useState("");
  const choiceCount = useApp((s) => Object.keys(s.nsfwChoices).length);
  const clearNsfwChoices = useApp((s) => s.clearNsfwChoices);
  const [blur, setBlur] = useState(settings.nsfwBlur);
  const [log, setLog] = useState<string | null>(null);

  const backups = useAsync(() => api.listBackups(), [], "backups");
  const patched = game.gameinfo?.patched ?? false;

  const chooseFolder = async () => {
    const folder = await pickFolder("Select your Deadlock folder");
    if (folder && (await saveSettings({ gamePath: folder }))) toast("success", "Game folder saved");
  };
  const chooseSteam = async () => {
    const folder = await pickFolder("Select the folder Steam is installed in");
    if (folder && (await saveSettings({ steamPath: folder }))) toast("success", "Steam folder saved: the game is looked for there first");
  };
  const autoSteam = async () => {
    if (await saveSettings({ steamPath: null })) toast("success", "Steam is found automatically again");
  };
  const detect = async () => {
    if (!(await alterSettings(() => run("detect", () => api.detectGame())))) return;
    const { found, path } = useApp.getState().game;
    toast(found ? "success" : "warning", found ? `Found Deadlock at ${path}` : "Deadlock was not found in any Steam library");
  };

  const createSnapshot = async () => {
    const result = await run("snapshot", () => api.createSnapshot(snapshotLabel), "Snapshot created");
    if (result) {
      backups.setData(result);
      setSnapshotLabel("");
    }
  };
  const restoreSnapshot = async (id: string, label: string) => {
    const ok = await ask({
      title: "Restore this snapshot?",
      message: `The addons folder is replaced by the snapshot "${label || id}". If you put VPKs there by hand, DCMM keeps them in a snapshot first. Your library and profiles are not changed, so DCMM may show pending changes afterwards.`,
      confirmLabel: "Restore",
    });
    if (!ok) return;
    const updated = await run("snapshot", () => api.restoreSnapshot(id), "Snapshot restored");
    if (updated) setLibrary(updated);
    backups.reload();
  };
  const deleteSnapshot = async (snapshot: Snapshot) => {
    const yours = yoursIn(snapshot);
    if (yours.length > 0) {
      const ok = await ask({
        title: "Delete this snapshot?",
        message: `${yours.join(", ")} in it ${yours.length === 1 ? "is" : "are"} not from DCMM. Restoring a snapshot took ${yours.length === 1 ? "it" : "them"} out of the game's folder, and there may be no other copy.`,
        confirmLabel: "Delete",
        danger: true,
      });
      if (!ok) return;
    }
    const result = await run("snapshot", () => api.deleteSnapshot(snapshot.id));
    if (result) backups.setData(result);
  };
  const restoreModBackup = async (id: string, name: string) => {
    const ok = await ask({
      title: `Restore the previous version of "${name}"?`,
      message: "The version installed now is kept as a backup, so you can switch back.",
      confirmLabel: "Restore",
    });
    if (!ok) return;
    const updated = await run("mod-backup", () => api.restoreModBackup(id), `Restored "${name}"`);
    if (updated) {
      setLibrary(updated);
      backups.reload();
    }
  };
  const deleteModBackup = async (id: string) => {
    const result = await run("mod-backup", () => api.deleteModBackup(id));
    if (result) backups.setData(result);
  };

  const loadLog = async () => {
    const text = await run("log", () => api.readLog(500));
    if (text !== undefined) setLog(text || "(the log is empty)");
  };

  return (
    <div className="settings">

      <Section id="game" title="Game" sub="Where Deadlock is installed and how it is started. Changes are saved as you make them.">
        {game.found ? (
          <Notice tone="success">
            Deadlock: <span className="mono">{game.path}</span> {game.manual ? <Badge>chosen by hand</Badge> : <Badge>found through Steam</Badge>}
          </Notice>
        ) : (
          <Notice tone="danger">{game.problem ?? "Deadlock was not found."}</Notice>
        )}
        <div className="row wrap">
          <Button icon={<FolderOpen size={15} aria-hidden />} busy={busy.settings} onClick={() => void chooseFolder()}>
            Choose folder…
          </Button>
          <Button variant="ghost" icon={<Search size={15} aria-hidden />} busy={busy.detect} onClick={() => void detect()}>
            Detect through Steam
          </Button>
          <Button variant="ghost" icon={<ExternalLink size={15} aria-hidden />} disabled={!game.found} onClick={() => void api.openFolder("game")}>
            Open game folder
          </Button>
        </div>

        <Field
          label="Steam folder"
          hint="Where Steam is installed. DCMM finds it by itself; choose it by hand if Steam lives somewhere unusual (another drive, a copied install), and the game is looked for in its libraries first."
        >
          <div className="row wrap steam-folder">
            <span className="mono grow">{game.steamPath ?? "Steam was not found"}</span>
            <Badge>{game.steamManual ? "chosen by hand" : game.steamPath ? "found automatically" : "not found"}</Badge>
            <Button size="sm" icon={<FolderOpen size={14} aria-hidden />} busy={busy.settings} onClick={() => void chooseSteam()}>
              Choose Steam folder…
            </Button>
            {game.steamManual && (
              <Button size="sm" variant="ghost" onClick={() => void autoSteam()}>
                Find it automatically
              </Button>
            )}
          </div>
        </Field>

        <Field
          inline
          label="Load mods (gameinfo.gi)"
          hint={
            settings.vanillaFromSteam
              ? "On while you play from DCMM, off while Deadlock is closed."
              : patched
              ? game.gameinfo?.manual
                ? "The addons search path is present (added by hand or another tool)."
                : "DCMM's lines are in place. Switch off to restore the stock search paths."
              : "Off: Deadlock ignores the addons folder. Game updates can reset this."
          }
        >
          <Toggle checked={patched} disabled={!game.found || busy.gameinfo || settings.vanillaFromSteam} label="Load mods" onChange={(on) => void setModsEnabled(on)} />
        </Field>
        <Field
          inline
          label="Mods only when launched from DCMM"
          hint="DCMM gives Deadlock its own gameinfo.gi back whenever the game closes, so starting it from Steam gives you the game without mods. If DCMM is closed by then, it does so the next time it opens."
        >
          <Toggle checked={settings.vanillaFromSteam} label="Mods only when launched from DCMM" onChange={(vanillaFromSteam) => void saveSettings({ vanillaFromSteam })} />
        </Field>
        {game.gameinfo && (
          <details className="details">
            <summary>Current search paths</summary>
            <pre>{game.gameinfo.searchPaths.map((p) => `${p.key.padEnd(8)} ${p.value}`).join("\n")}</pre>
          </details>
        )}
        <GameInfoTools game={game} />
      </Section>

      <Section id="launch" title="Launch options" sub="What Deadlock is started with when you launch it from DCMM.">
        <LaunchOptions />
      </Section>

      <Section id="mods" title="Mods" sub="How mods are applied, updated and shown.">
        <Field inline label="Apply changes automatically" hint="Update the game's addons folder right after you enable, disable, reorder or install a mod.">
          <Toggle checked={settings.autoApply} label="Apply changes automatically" onChange={(autoApply) => void saveSettings({ autoApply })} />
        </Field>
        <Field
          inline
          label="Keep new mods out of a running game"
          hint="While Deadlock is open, a mod you download or add is installed switched off, and an update waits until you close the game. Nothing in the game folder changes in the meantime."
        >
          <Toggle checked={settings.holdWhileGameRuns} label="Keep new mods out of a running game" onChange={(holdWhileGameRuns) => void saveSettings({ holdWhileGameRuns })} />
        </Field>
        <Field
          inline
          label="Switch new mods on"
          hint="Off: a mod you download or add stays switched off in the Mods Library until you switch it on, the way Deadlock Mod Manager does it. An update keeps a mod on or off as it was either way."
        >
          <Toggle checked={settings.enableNewMods} label="Switch new mods on" onChange={(enableNewMods) => void saveSettings({ enableNewMods })} />
        </Field>
        <Field
          inline
          label="Make pictures of skins that have none"
          hint="Skins you added from a file often come without a picture. DCMM draws their 3D model, one skin after another, while Deadlock is closed. Your mods are not changed."
        >
          <Toggle checked={settings.makeCovers} label="Make pictures of skins that have none" onChange={(makeCovers) => void saveSettings({ makeCovers })} />
        </Field>
        <Field
          inline
          label="Switch held mods on when Deadlock closes"
          hint="A mod that was added switched off because the game was running is switched on, and applied, a few seconds after you close Deadlock. Switching the mod yourself first cancels that."
        >
          <Toggle
            checked={settings.releaseHeldMods}
            disabled={!settings.holdWhileGameRuns || !settings.enableNewMods}
            label="Switch held mods on when Deadlock closes"
            onChange={(releaseHeldMods) => void saveSettings({ releaseHeldMods })}
          />
        </Field>
        <Field
          inline
          label="Wait for Deadlock to close before changing its files"
          hint="While the game is open, switching, ordering or removing mods is saved in DCMM and goes into the game folder when you close Deadlock: the game keeps its mod files open, and a change that fails halfway can leave your mods half applied. Apply asks first if you want it done at once."
        >
          <Toggle checked={settings.waitWhileGameRuns} label="Wait for Deadlock to close before changing its files" onChange={(waitWhileGameRuns) => void saveSettings({ waitWhileGameRuns })} />
        </Field>
        <Field
          inline
          label="Warn when a second skin for a hero is switched on"
          hint="DCMM compares the two, says which files both change, and asks whether to use both or only the new one, and which one the game should show where they clash."
        >
          <Toggle
            checked={settings.heroConflictWarning}
            label="Warn when a second skin for a hero is switched on"
            onChange={(heroConflictWarning) => void saveSettings({ heroConflictWarning })}
          />
        </Field>
        <Field
          inline
          label="Allow several skins per hero"
          hint="On the Hero Skins page each skin is switched on or off by itself, for example a new outfit and a separate weapon. With this off, picking a skin there switches the hero's other skins off. Where two skins change the same files, the one higher in the load order wins."
        >
          <Toggle checked={settings.skinsTogether} label="Allow several skins per hero" onChange={(skinsTogether) => void saveSettings({ skinsTogether })} />
        </Field>
        <Field
          inline
          label="Say when a mod needs another one"
          hint="Some authors list other mods on GameBanana that theirs does not work without. DCMM asks when you switch such a mod on and the other one is off or not in your library."
        >
          <Toggle checked={settings.needsWarning} label="Say when a mod needs another one" onChange={(needsWarning) => void saveSettings({ needsWarning })} />
        </Field>
        <Field
          inline
          label="Ask before launching with map mods on"
          hint="Launch modded asks first when a mod that changes or adds a map is switched on: such mods can cause trouble in normal matches."
        >
          <Toggle checked={settings.mapModWarning} label="Ask before launching with map mods on" onChange={(mapModWarning) => void saveSettings({ mapModWarning })} />
        </Field>
        <Field
          inline
          label="Check for crashes after a launch"
          hint="When Deadlock crashes within ten minutes of its start, DCMM says what is different from when it last ran well, and names a mod if the game's crash report does. Everything stays on this PC."
        >
          <Toggle checked={settings.crashCheck} label="Check for crashes after a launch" onChange={(crashCheck) => void saveSettings({ crashCheck })} />
        </Field>
        <Field inline label="Check for mod updates on start">
          <Toggle checked={settings.checkUpdatesOnStart} label="Check for updates on start" onChange={(checkUpdatesOnStart) => void saveSettings({ checkUpdatesOnStart })} />
        </Field>
        <Field inline label="Mark mods that have an update" hint="On their cards and in the list, also for mods that are switched off. The status bar and the Updates filter show them either way.">
          <Toggle checked={settings.updateBadges} label="Mark mods that have an update" onChange={(updateBadges) => void saveSettings({ updateBadges })} />
        </Field>
        <Field inline label="Keep the previous version when updating a mod" hint="Lets you roll back in Settings > Backups. Settings > Backups says how many are kept.">
          <Toggle checked={settings.backupBeforeUpdate} label="Back up before update" onChange={(backupBeforeUpdate) => void saveSettings({ backupBeforeUpdate })} />
        </Field>
        <Field
          inline
          label="Fix outdated mods automatically"
          hint="When a mod was made for an older version of Deadlock (text the game added since is missing, its list of heroes or items is old, or a skin has no footstep sounds or old camera points), DCMM fixes it without asking. Mods set to use their original files are left alone, and the mod files are never changed."
        >
          <Toggle checked={settings.autoFixMods} label="Fix outdated mods automatically" onChange={(autoFixMods) => void saveSettings({ autoFixMods })} />
        </Field>
        <Field
          inline
          label="Put changes to the same list together"
          hint="Mods that change a hero or an item bring the game's whole list of heroes or items along, and the game reads only one of them. With this on, DCMM makes one list with the changes of all your mods; where two change the same value, the mod higher up in the load order counts. The mod files are never changed."
        >
          <Toggle checked={settings.combineTables} label="Put changes to the same list together" onChange={(combineTables) => void saveSettings({ combineTables })} />
        </Field>
        <Field inline label="How mods are placed in the game folder" hint="Hard links are instant and use no extra disk space; DCMM falls back to copying when the drives differ.">
          <select className="input" value={settings.deployMethod} onChange={(e) => void saveSettings({ deployMethod: e.target.value as DeployMethod })}>
            <option value="auto">Hard link when possible</option>
            <option value="copy">Always copy</option>
          </select>
        </Field>
        <Field
          inline
          label="Faster downloads"
          hint="Files of 8 MB or more come in up to 4 parts at once, each over a connection of its own to the same GameBanana server. Helps most when GameBanana's servers are far away. A server that cannot send parts gets an ordinary download."
        >
          <Toggle checked={settings.fasterDownloads} label="Faster downloads" onChange={(fasterDownloads) => void saveSettings({ fasterDownloads })} />
        </Field>
        <Field inline label="Simultaneous downloads">
          <select className="input" value={settings.concurrentDownloads} onChange={(e) => void saveSettings({ concurrentDownloads: Number(e.target.value) })}>
            {[1, 2, 3, 4].map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </Field>
      </Section>

      <Section id="store" title="Mods Store" sub="What the store shows.">
        <Field
          inline
          label="Maps tab"
          hint={'Adds a "Maps" tab to the Mods Store that lists custom maps (GameBanana\'s Maps category). Maps are also listed under Mods either way.'}
        >
          <Toggle checked={settings.storeMapsTab} label="Maps tab in the Mods Store" onChange={(storeMapsTab) => void saveSettings({ storeMapsTab })} />
        </Field>
        <Field
          inline
          label="Outdated means not updated since"
          hint={'Used by "Hide outdated" in the store\'s Filters panel. The default is 16 October 2026, the day of the game\'s last big update ("Paint the Town"); set a later day after the next one.'}
        >
          <input
            type="date"
            className="input"
            aria-label="Outdated means not updated since"
            value={settings.outdatedBefore}
            onChange={(e) => {
              // An emptied field would make every mod count as up to date.
              if (/^\d{4}-\d{2}-\d{2}$/.test(e.target.value)) void saveSettings({ outdatedBefore: e.target.value });
            }}
          />
        </Field>
        <Field
          inline
          label="Default order"
          hint="The order the store lists in until you choose another one there, and the one its Reset button goes back to."
        >
          <select
            className="input"
            aria-label="Default order"
            value={settings.storeDefaultSort}
            onChange={(e) => void saveSettings({ storeDefaultSort: e.target.value as GbSort })}
          >
            {SORTS.map((s) => (
              <option key={s.value} value={s.value}>
                {s.label}
              </option>
            ))}
          </select>
        </Field>
        <Field
          inline
          label="Continuous scrolling"
          hint="The store adds the next mods when you reach the end of the list, in place of page numbers."
        >
          <Toggle checked={settings.storeScrolling} label="Continuous scrolling in the Mods Store" onChange={(storeScrolling) => void saveSettings({ storeScrolling })} />
        </Field>
        <Field
          inline
          label="Download counts on cards"
          hint="GameBanana's lists do not say how often a mod was downloaded. DCMM asks for the counts of the mods it shows, one request per page, and remembers them for a day."
        >
          <Toggle checked={settings.storeDownloadCounts} label="Download counts on cards" onChange={(storeDownloadCounts) => void saveSettings({ storeDownloadCounts })} />
        </Field>
        <PreviewVolume />
        <p className="muted small">
          The store always has tabs for Mods, Sounds and Works in progress. Favorites, the NSFW button and the filters are in the
          store's own toolbar.
        </p>
      </Section>

      <Section id="content" title="Privacy & Content" sub="What DCMM shows of NSFW mods, and what goes out to whom.">
        <Field
          label="NSFW mods"
          hint="What DCMM does by default with mods GameBanana marks as NSFW (18+): in the Mods Store, on the dashboard, on the hero pages and for the pictures of mods you installed."
        >
          <Segmented<NsfwMode>
            label="NSFW mods"
            value={settings.nsfwMode}
            options={[
              { value: "hide", label: "Hidden" },
              { value: "blur", label: "Blurred" },
              { value: "show", label: "Shown" },
            ]}
            onChange={(nsfwMode) => void saveSettings({ nsfwMode })}
          />
        </Field>
        <p className="muted small nsfw-explained">
          {settings.nsfwMode === "hide" && <>Hidden: NSFW mods are left out of lists and search results.</>}
          {settings.nsfwMode === "blur" && <>Blurred: NSFW mods are listed with their pictures blurred; "Show" on a picture reveals that one.</>}
          {settings.nsfwMode === "show" && <>Shown: NSFW mods are listed like any other, with an NSFW label.</>} The NSFW button in the Mods
          Store hides or brings them back there until you close DCMM.
        </p>
        <Field inline label="Also when only the name says so" hint='A mod that GameBanana has not marked, but whose name says "NSFW", "nude", "18+" or the like, is treated the same way and labelled "NSFW?".'>
          <Toggle checked={settings.nsfwLikely} label="Treat mods that are NSFW by their name the same way" onChange={(nsfwLikely) => void saveSettings({ nsfwLikely })} />
        </Field>
        <Field inline label="Blur strength" hint="How much of a hidden picture can still be made out.">
          <span className="row blur-strength">
            <input
              type="range"
              min={4}
              max={32}
              step={2}
              aria-label="Blur strength"
              value={blur}
              onChange={(e) => {
                const px = Number(e.target.value);
                setBlur(px);
                applyNsfwBlur(px);
              }}
              onPointerUp={() => void saveSettings({ nsfwBlur: blur })}
              onKeyUp={() => void saveSettings({ nsfwBlur: blur })}
            />
            <span className="faint small blur-value">{blur} px</span>
            <span className="blur-sample thumb thumb-blur" aria-hidden>
              <img src={BLUR_SAMPLE} alt="" />
            </span>
          </span>
        </Field>
        <Field inline label="Remember what I show or hide" hint={'"Show" on a blurred picture and "Hide" on a shown one are kept for that mod, here and on its page. Off: they last until you close DCMM.'}>
          <Toggle checked={settings.nsfwRemember} label="Remember what I show or hide" onChange={(nsfwRemember) => void saveSettings({ nsfwRemember })} />
        </Field>
        <div className="row wrap">
          <span className="muted small" role="status">
            {choiceCount === 0 ? "No choices for single mods." : `${plural(choiceCount, "mod")} with a choice of ${choiceCount === 1 ? "its" : "their"} own.`}
          </span>
          <Button size="sm" disabled={choiceCount === 0} onClick={clearNsfwChoices}>
            Clear
          </Button>
        </div>
        <h3>Privacy</h3>
        <p className="muted small">DCMM has no accounts of its own and collects no usage data. It talks to these, and once to the site of a background picture that you give as a link:</p>
        <dl className="privacy small">
          <dt>GameBanana</dt>
          <dd>for what you search, look at and download. A mod's description can show pictures from another site, which are fetched when you open that mod's page. A video is loaded when you press play.</dd>
          <dt>deadlock-api.com</dt>
          <dd>for heroes, patch notes and statistics. With a player profile connected it is asked for the matches of that Steam account.</dd>
          <dt>Steam</dt>
          <dd>when you connect your profile through its page, and for the list of places in the Server Picker, which are pinged while that page is open.</dd>
          <dt>GitHub</dt>
          <dd>for new versions of DCMM.</dd>
          <dt>Deadworks</dt>
          <dd>for the public list of community servers, when you open the Server Browser.</dd>
          <dt>Game servers</dt>
          <dd>in the Server Browser, for their ping and who is playing on them. Whoever runs one can see your IP address, as when you join. "Ping: on" there switches it off for the public list. Files that a server needs come from an address its host chose, after you said yes to them.</dd>
          <dt>Only when you switch it on</dt>
          <dd>your status goes to the Discord app on this PC (Settings &gt; Discord), keys to matches go to deadlock-api.com, and DCMM signs in to your Steam account for more of them (Settings &gt; Match data).</dd>
        </dl>
      </Section>

      <Section id="backups" title="Backups">
        <h3>Addons folder snapshots</h3>
        <p className="muted small">A snapshot is a copy of everything that is in the game's addons folder now. Restore puts it back.</p>
        <div className="field field-inline">
          <span className="field-text">
            <span className="field-label">Take one before updating</span>
            <span className="field-hint">If the snapshot cannot be taken, nothing is updated.</span>
          </span>
          <Segmented
            label="Take a snapshot before updating"
            value={settings.autoSnapshot}
            options={[
              { value: "never", label: "Never" },
              { value: "several", label: "Several mods at once" },
              { value: "always", label: "Every update" },
            ]}
            onChange={(autoSnapshot) => void saveSettings({ autoSnapshot })}
          />
        </div>
        <Field inline label="Snapshots kept" hint="Yours and the automatic ones are counted apart. The oldest goes first, unless it has a file of yours that is nowhere else.">
          <KeepSelect label="Snapshots kept" value={settings.maxSnapshots} options={[3, 5, 10, 20, 50]} onChange={(maxSnapshots) => void saveSettings({ maxSnapshots })} />
        </Field>
        <form
          className="row"
          onSubmit={(e) => {
            e.preventDefault();
            void createSnapshot();
          }}
        >
          <input className="input grow" placeholder="Label (optional), e.g. before tournament" maxLength={40} value={snapshotLabel} onChange={(e) => setSnapshotLabel(e.target.value)} />
          <Button type="submit" icon={<Camera size={15} aria-hidden />} busy={busy.snapshot} disabled={!game.found}>
            Create snapshot
          </Button>
        </form>
        {backups.loading && !backups.data ? (
          <Spinner />
        ) : backups.error ? (
          <Notice tone="danger">{backups.error}</Notice>
        ) : (
          <>
            {(backups.data?.snapshots.length ?? 0) === 0 ? (
              <p className="faint small">No snapshots yet.</p>
            ) : (
              <ul className="backup-list">
                {backups.data?.snapshots.map((s) => (
                  <li key={s.id}>
                    <div className="grow">
                      <strong>{s.label || "Snapshot"}</strong> {s.auto && <Badge title="Taken by DCMM before it changed the folder">automatic</Badge>} <YourFiles files={yoursIn(s)} />
                      <div className="faint small">
                        {formatDateTime(s.createdAt)} · profile "{s.profile}" · {plural(s.files.filter((f) => f.toLowerCase().endsWith(".vpk")).length, "VPK file")} · {formatBytes(s.size)}
                      </div>
                    </div>
                    <Button size="sm" icon={<RotateCcw size={14} aria-hidden />} busy={busy.snapshot} onClick={() => void restoreSnapshot(s.id, s.label)}>
                      Restore
                    </Button>
                    <button type="button" className="mini danger" aria-label="Delete snapshot" title="Delete" onClick={() => void deleteSnapshot(s)}>
                      <Trash2 size={14} aria-hidden />
                    </button>
                  </li>
                ))}
              </ul>
            )}

            <h3>Previous mod versions</h3>
            <Field inline label="Versions kept of each mod" hint="Kept when a mod is updated, if Settings > Mods says so.">
              <KeepSelect label="Versions kept of each mod" value={settings.keptVersions} options={[1, 2, 3, 5, 10]} onChange={(keptVersions) => void saveSettings({ keptVersions })} />
            </Field>
            {(backups.data?.modBackups.length ?? 0) === 0 ? (
              <p className="faint small">Nothing yet. A copy is kept here whenever a mod is updated.</p>
            ) : (
              <ul className="backup-list">
                {backups.data?.modBackups.map((b) => (
                  <li key={b.id}>
                    <div className="grow">
                      <strong>{b.name}</strong> {b.version && <Badge>{versionLabel(b.version)}</Badge>} {!b.installed && <Badge tone="warning">mod removed</Badge>}
                      <div className="faint small">
                        {b.fileName ?? "local file"} · kept {formatDateTime(b.createdAt)} · {formatBytes(b.size)}
                      </div>
                    </div>
                    <Button size="sm" icon={<RotateCcw size={14} aria-hidden />} busy={busy["mod-backup"]} onClick={() => void restoreModBackup(b.id, b.name)}>
                      Restore
                    </Button>
                    <button type="button" className="mini danger" aria-label="Delete backup" title="Delete" onClick={() => void deleteModBackup(b.id)}>
                      <Trash2 size={14} aria-hidden />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </>
        )}
      </Section>

      <Section id="application" title="Application" sub="Updates and appearance.">
        <AppUpdates />
        <PatternToggle />
        <MotionChoice />
        <SeasonSettings />
        <MessagePlace />
        <NotificationsToggle />
        <HintsToggle />
        <div className="row wrap">
          <Button onClick={() => setWelcome(true)}>Go through the setup again</Button>
          <Button icon={<Sparkles size={15} aria-hidden />} onClick={openWhatsNew}>
            What's new
          </Button>
        </div>
      </Section>

      <Section id="discord" title="Discord" sub="Shows your friends in Discord what you are playing.">
        <PausedByOnlyMods />
        <DiscordPart />
      </Section>

      <Section id="sources" title="Mod sources" sub="Other sites than GameBanana whose mods the Mods Store can show.">
        <ModSourcesPart />
      </Section>

      <Section id="plugins" title="Plugins" sub="Small programs by other people that add a page to DCMM.">
        <PausedByOnlyMods />
        <PluginsPart />
      </Section>

      <Section id="matches" title="Match data" sub="Helps the service behind the Stats pages to know more matches, yours among them.">
        <PausedByOnlyMods />
        <MatchDataPart />
      </Section>

      <Section id="shared" title="Shared lists" sub="What people who use DCMM tell each other. Nobody signs in.">
        <SharedListsPart />
      </Section>

      <Section id="extras" title="Extras" sub="DCMM can do more than look after your mods. Put away what you do not need.">
        <ExtrasPart />
      </Section>

      <Section id="network" title="Network" sub="How DCMM reaches GameBanana and the other services it uses.">
        <NetworkPart />
      </Section>

      <Section id="shortcuts" title="Shortcuts" sub="Keys for the pages, the game, folders and the window, and the size everything is drawn at.">
        <ShortcutSettings />
      </Section>

      <Section id="storage" title="Storage" sub="What DCMM keeps on this PC, and where.">
        <StoragePart />
      </Section>

      <Section id="logging" title="Logging">
        <p className="muted small">
          DCMM writes what it does, and every error, to a log file. Attach it when you report a problem.
        </p>
        <Field inline label="Detail level" hint="Normal has a line for everything you do in DCMM and how it went. Debug adds the small steps in between.">
          <select className="input" value={settings.logLevel} onChange={(e) => void saveSettings({ logLevel: e.target.value as LogLevel })}>
            <option value="error">Errors only</option>
            <option value="warn">Warnings</option>
            <option value="info">Normal</option>
            <option value="debug">Debug</option>
            <option value="trace">Everything</option>
          </select>
        </Field>
        <div className="row wrap">
          <Button icon={<RefreshCw size={15} aria-hidden />} busy={busy.log} onClick={() => void loadLog()}>
            {log === null ? "Show the log" : "Refresh"}
          </Button>
          <Button variant="ghost" icon={<FolderOpen size={15} aria-hidden />} onClick={() => void api.openFolder("logs")}>
            Open log folder
          </Button>
          {log !== null && (
            <Button
              variant="ghost"
              icon={<Copy size={15} aria-hidden />}
              onClick={async () => {
                const ok = await copyText(log);
                toast(ok ? "success" : "error", ok ? "Log copied" : "Could not copy to the clipboard");
              }}
            >
              Copy
            </Button>
          )}
        </div>
        {log !== null && <pre className="log-view">{log}</pre>}
        <Troubleshooting />
      </Section>

      <Section id="information" title="About">
        <About />
      </Section>
    </div>
  );
}
