// The setup DCMM starts with the first time, and again from Settings >
// Application. Every step can be passed over; what it sets is in Settings too.

import { ArrowLeft, ArrowRight, Check, CircleAlert, CircleCheck, Compass, FileSearch, FolderOpen, Import, Loader2, Package, Search, UserRound } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { api, pickFolder } from "../lib/api";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import { makeWayForTheme } from "../lib/seasons";
import { BUILT_IN_THEMES } from "../lib/themes";
import type { Finding, NsfwMode } from "../lib/types";
import { useApp } from "../store/app";
import type { PageId } from "../store/state";
import { ImportDialog } from "./ImportDialog";
import { Logo } from "./Logo";
import { troubles } from "./Network";
import { TakingProgress } from "./TakingProgress";
import { ThemeMini } from "./ThemeMini";
import { Button, Field, Modal, Notice, Segmented, Toggle } from "./ui";
import { UnmanagedReview } from "./UnmanagedReview";

const STEPS = ["Hello", "Your game", "Mods in the game", "Mods you have", "Look", "Extras", "Ready"] as const;
const GAME = 1;
const MODS = 2;
const LAST = STEPS.length - 1;

/** When Deadlock loads mods. */
type When = "always" | "here" | "off";

export function Setup() {
  const open = useApp((s) => s.welcomeOpen);
  return open ? <SetupWindow /> : null;
}

function SetupWindow() {
  const first = useApp((s) => !s.settings.onboarded);
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const fromHere = useApp((s) => s.settings.vanillaFromSteam);
  const saveSettings = useApp((s) => s.saveSettings);
  const setModsEnabled = useApp((s) => s.setModsEnabled);
  const setWelcome = useApp((s) => s.setWelcome);
  const navigate = useApp((s) => s.navigate);
  const [step, setStep] = useState(0);
  const patched = game.gameinfo?.patched ?? false;
  const now: When = fromHere ? "here" : patched ? "always" : "off";
  // Whoever sets DCMM up wants mods; seen again later, it shows what is set.
  const [when, setWhen] = useState<When>(first && now === "off" ? "always" : now);
  const connection = useConnection();

  const finish = async (page?: PageId) => {
    logger.info(`setup: ${step === LAST ? "done" : `closed at "${STEPS[step]}"`}`);
    // It is saved in a moment. Should the library be busy, nobody waits here for it.
    await Promise.race([saveSettings({ onboarded: true }), new Promise((soon) => setTimeout(soon, 1000))]);
    setWelcome(false);
    if (page) navigate(page);
  };

  /** Puts the choice about mods into the game. False when that did not work. */
  const applyWhen = async (): Promise<boolean> => {
    if (!game.found || when === now) return true;
    logger.info(`setup: mods in the game: ${when}`);
    if (fromHere !== (when === "here") && !(await saveSettings({ vanillaFromSteam: when === "here" }))) return false;
    // "Only from DCMM" leaves the game as it is until a launch.
    if (when === "here") return true;
    const on = useApp.getState().game.gameinfo?.patched ?? false;
    if (on !== (when === "always")) await setModsEnabled(when === "always");
    return (useApp.getState().game.gameinfo?.patched ?? false) === (when === "always");
  };

  const next = async () => {
    if (step === MODS && !(await applyWhen())) return;
    setStep((s) => Math.min(LAST, s + 1));
  };

  const screens: ReactNode[] = [
    <Hello key="hello" />,
    <YourGame key="game" />,
    <ModsInGame key="mods" when={when} onChange={setWhen} />,
    <ModsYouHave key="have" />,
    <Look key="look" />,
    <Extras key="extras" />,
    <Ready key="ready" connection={connection} onOpen={(page) => void finish(page)} />,
  ];

  return (
    <Modal
      size="lg"
      sticky
      title={
        <span className="row">
          <Logo size={26} /> {step === 0 ? "Welcome to DCMM" : STEPS[step]}
        </span>
      }
      onClose={() => void finish()}
      footer={
        <>
          {step > 0 && (
            <Button variant="ghost" icon={<ArrowLeft size={15} aria-hidden />} onClick={() => setStep(step - 1)}>
              Back
            </Button>
          )}
          <span className="grow" />
          {step < LAST && (
            <Button variant="ghost" onClick={() => void finish()}>
              Skip the setup
            </Button>
          )}
          {step < LAST ? (
            <Button variant="primary" busy={busy.gameinfo || busy.settings} onClick={() => void next()}>
              {step === GAME && !game.found ? "Go on without the game" : "Next"} <ArrowRight size={15} aria-hidden />
            </Button>
          ) : (
            <Button variant="primary" onClick={() => void finish()}>
              Done
            </Button>
          )}
        </>
      }
    >
      <ol className="setup-steps" aria-label="Steps">
        {STEPS.map((name, i) => (
          <li key={name} className={i < step ? "passed" : ""} aria-current={i === step ? "step" : undefined}>
            {/* Back to one that was seen; a new one comes with Next. */}
            <button type="button" disabled={i >= step} onClick={() => setStep(i)}>
              <span className="setup-dot">{i < step ? <Check size={12} aria-hidden /> : i + 1}</span>
              <span className="setup-name">{name}</span>
            </button>
          </li>
        ))}
      </ol>
      <div className="setup-screen">{screens[step]}</div>
    </Modal>
  );
}

function Hello() {
  return (
    <>
      <p>
        DCMM finds Deadlock mods on GameBanana, keeps them in profiles with a load order, and puts the ones that are switched on into the
        game for you. This takes a minute, and you can change everything later in Settings.
      </p>
      <Notice tone="info">
        DCMM is made by players and has nothing to do with Valve, and neither have the mods. Mods change what you see and hear on your own
        PC. Valve gives no help with them, and an update of the game can break one until its author fixes it.
      </Notice>
      <p className="muted">
        "Launch without mods" at the top gives you the game as Valve made it at any time: DCMM keeps a backup of the one game file it
        changes, and never touches the game's own archives.
      </p>
    </>
  );
}

function YourGame() {
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const saveSettings = useApp((s) => s.saveSettings);
  const alterSettings = useApp((s) => s.alterSettings);
  const choose = async () => {
    const folder = await pickFolder("Select your Deadlock folder");
    if (folder) await saveSettings({ gamePath: folder });
  };
  return (
    <>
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
      <div className="row wrap">
        <Button icon={<FolderOpen size={15} aria-hidden />} busy={busy.settings} onClick={() => void choose()}>
          Choose folder…
        </Button>
        <Button variant="ghost" icon={<Search size={15} aria-hidden />} busy={busy.detect} onClick={() => void alterSettings(() => run("detect", () => api.detectGame()))}>
          Search Steam again
        </Button>
      </div>
      {!game.found && <p className="muted">Without it you can look around and download mods; they go into the game once its folder is set.</p>}
    </>
  );
}

function ModsInGame({ when, onChange }: { when: When; onChange: (when: When) => void }) {
  const found = useApp((s) => s.game.found);
  const choices: { value: When; name: string; what: string }[] = [
    { value: "always", name: "Always", what: "Deadlock has your mods, whether you start it from DCMM or from Steam." },
    { value: "here", name: "Only when I launch it from DCMM", what: "Started from Steam, Deadlock is as Valve made it." },
    { value: "off", name: "Not now", what: "The launch buttons and Settings > Game switch mods on later." },
  ];
  if (!found) {
    return <Notice tone="info">This is about the game's folder, which DCMM does not know yet. Settings &gt; Game has the same choice once it does.</Notice>;
  }
  return (
    <>
      <p>
        Deadlock only reads mods when one of its files, <span className="mono">gameinfo.gi</span>, lists the folder they are in. DCMM adds
        that line, marked as its own, and keeps a backup of the original. When do you want your mods in the game?
      </p>
      <div className="setup-choices" role="radiogroup" aria-label="When Deadlock has your mods">
        {choices.map((c) => (
          <button key={c.value} type="button" role="radio" aria-checked={when === c.value} className={when === c.value ? "active" : ""} onClick={() => onChange(c.value)}>
            <strong>{c.name}</strong>
            <span className="muted">{c.what}</span>
          </button>
        ))}
      </div>
    </>
  );
}

const NONE: string[] = [];

function ModsYouHave() {
  const unmanaged = useApp((s) => s.library.deploy?.unmanaged) ?? NONE;
  const busy = useApp((s) => s.busy.unmanaged);
  const takeFiles = useApp((s) => s.takeFiles);
  const [reviewing, setReviewing] = useState(false);
  const [importing, setImporting] = useState(false);
  const [added, setAdded] = useState(0);
  const takeAll = async () => {
    logger.info(`setup: ${plural(unmanaged.length, "file")} of the addons folder go into the library`);
    const taken = await takeFiles(unmanaged);
    setAdded((before) => before + taken);
  };
  return (
    <>
      {unmanaged.length > 0 ? (
        <Notice
          tone="info"
          actions={
            <>
              <Button size="sm" variant="primary" busy={busy} onClick={() => void takeAll()}>
                Add {unmanaged.length === 1 ? "it" : "all"} to the library
              </Button>
              <Button size="sm" icon={<FileSearch size={14} aria-hidden />} onClick={() => setReviewing(true)}>
                Look at {unmanaged.length === 1 ? "it" : "them"}
              </Button>
            </>
          }
        >
          {plural(unmanaged.length, "mod file")} {unmanaged.length === 1 ? "is" : "are"} already in the game's folder. In DCMM's library you can
          switch {unmanaged.length === 1 ? "it" : "them"} on and off, and put {unmanaged.length === 1 ? "it" : "them"} in order.
          <TakingProgress />
        </Notice>
      ) : (
        <Notice tone="success">{added > 0 ? `${plural(added, "mod file")} went into your library.` : "The game's folder has no mod files that DCMM does not know."}</Notice>
      )}
      <p>
        {added > 0 && "Open one in the Mods Library and choose Find on GameBanana, and DCMM looks for its page, so that it gets updates. "}
        Mods you have elsewhere can be dropped into the window at any time: VPKs, archives or folders.
      </p>
      <div className="row wrap">
        <Button icon={<Import size={15} aria-hidden />} onClick={() => setImporting(true)}>
          Bring mods from another mod manager…
        </Button>
      </div>
      {reviewing && <UnmanagedReview onClose={() => setReviewing(false)} />}
      {importing && <ImportDialog onClose={() => setImporting(false)} />}
    </>
  );
}

function Look() {
  const theme = useApp((s) => s.settings.theme);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);
  const saveSettings = useApp((s) => s.saveSettings);
  const pick = (id: string) => {
    makeWayForTheme();
    void saveSettings({ theme: id });
  };
  return (
    <>
      <div className="setup-themes" role="radiogroup" aria-label="Theme">
        {BUILT_IN_THEMES.map((t) => (
          <button key={t.id} type="button" role="radio" aria-checked={t.id === theme} aria-label={t.name} className={t.id === theme ? "active" : ""} onClick={() => pick(t.id)}>
            <ThemeMini theme={t} />
            <span>{t.name}</span>
          </button>
        ))}
      </div>
      <p className="muted small">On the Themes page you can also make one of your own.</p>
      <Field label="NSFW mods" hint="What the store shows of mods that GameBanana marks as 18+.">
        <Segmented<NsfwMode>
          label="NSFW mods"
          value={nsfwMode}
          options={[
            { value: "hide", label: "Hidden" },
            { value: "blur", label: "Blurred" },
            { value: "show", label: "Shown" },
          ]}
          onChange={(value) => void saveSettings({ nsfwMode: value })}
        />
      </Field>
    </>
  );
}

function Extras() {
  const onlyMods = useApp((s) => s.settings.onlyMods);
  const discord = useApp((s) => s.settings.discord.enabled);
  const notifications = useApp((s) => s.settings.notifications);
  const shareMatches = useApp((s) => s.settings.shareMatches);
  const server = useApp((s) => s.commonsServer);
  const reports = useApp((s) => s.settings.commons.reports);
  const useReports = useApp((s) => s.useReports);
  const saveSettings = useApp((s) => s.saveSettings);
  return (
    <>
      <Field
        label="What is in the menu"
        hint="Beside mods, DCMM has crosshairs, hero skins, community servers, statistics, performance settings and tools for making mods. Settings > Extras can put away each one."
      >
        <Segmented<"all" | "mods">
          label="What is in the menu"
          value={onlyMods ? "mods" : "all"}
          options={[
            { value: "all", label: "Everything" },
            { value: "mods", label: "Only mods" },
          ]}
          onChange={(value) => void saveSettings({ onlyMods: value === "mods" })}
        />
      </Field>
      <Field inline label="Show what you play in Discord" hint="Your friends there see it beside your name. Settings > Discord says what exactly, and lets you change it.">
        <Toggle checked={discord && !onlyMods} disabled={onlyMods} label="Show what you play in Discord" onChange={(enabled) => void saveSettings((now) => ({ discord: { ...now.discord, enabled } }))} />
      </Field>
      <Field inline label="Notifications" hint="Downloads and updates are announced while another window is in front. During a game they wait.">
        <Toggle checked={notifications} label="Notifications" onChange={(on) => void saveSettings({ notifications: on })} />
      </Field>
      <Field
        inline
        label="Share match data"
        hint="The statistics come from deadlock-api.com, a free service by players. It can read a match only when somebody gives it the key. DCMM can pass on the keys Steam keeps when you open a match in Deadlock, so that your own matches get all their details. Nothing about you is sent."
      >
        <Toggle checked={shareMatches && !onlyMods} disabled={onlyMods} label="Share match data" onChange={(on) => void saveSettings({ shareMatches: on })} />
      </Field>
      {server && (
        <Field
          inline
          label="How mods work for others"
          hint="People who use DCMM can tell each other when a file of a mod crashes the game or looks wrong. Nobody signs in, and no name is sent; Settings > Shared lists says what is."
        >
          <Toggle checked={reports} label="How mods work for others" onChange={(on) => void useReports(on)} />
        </Field>
      )}
      {onlyMods && <p className="faint small">Discord and match data pause while the menu has only mods.</p>}
    </>
  );
}

/** Asks once, while the first steps are read, whether what DCMM needs answers. */
function useConnection(): Finding[] | null {
  const [found, setFound] = useState<Finding[] | null>(null);
  useEffect(() => {
    let here = true;
    api
      .networkCheck()
      .then((all) => here && setFound(all))
      .catch((error: unknown) => logger.warn("setup: the connection could not be checked", error));
    return () => {
      here = false;
    };
  }, []);
  return found;
}

function Ready({ connection, onOpen }: { connection: Finding[] | null; onOpen: (page: PageId) => void }) {
  const game = useApp((s) => s.game);
  const fromHere = useApp((s) => s.settings.vanillaFromSteam);
  const proxy = useApp((s) => s.settings.proxy.mode === "own");
  const onlyMods = useApp((s) => s.settings.onlyMods);
  const extrasOff = useApp((s) => s.settings.extrasOff);
  const connected = useApp((s) => s.player !== null);
  const inTheWay = connection ? troubles(connection, proxy) : [];
  const mods = fromHere ? "Deadlock has your mods when you launch it from DCMM" : game.gameinfo?.patched ? "Deadlock has your mods" : "Mods are switched off in the game";
  return (
    <>
      <ul className="setup-summary">
        <Line ok={game.found}>{game.found ? "Deadlock was found" : "Deadlock was not found. Settings > Game is the place for its folder"}</Line>
        {game.found && <Line ok={fromHere || !!game.gameinfo?.patched}>{mods}</Line>}
        {connection === null ? (
          <li>
            <Loader2 size={16} className="spin" aria-hidden /> Looking whether GameBanana answers…
          </li>
        ) : inTheWay.length === 0 ? (
          <Line ok>GameBanana and the other services answer</Line>
        ) : (
          inTheWay.map((line) => (
            <Line key={line} ok={false}>
              {line}
            </Line>
          ))
        )}
      </ul>
      <p>Where do you want to begin?</p>
      <div className="setup-places">
        <button type="button" onClick={() => onOpen("browse")}>
          <Compass size={20} aria-hidden />
          <strong>Mods Store</strong>
          <span className="muted small">Find mods on GameBanana</span>
        </button>
        <button type="button" onClick={() => onOpen("library")}>
          <Package size={20} aria-hidden />
          <strong>Mods Library</strong>
          <span className="muted small">The mods you have</span>
        </button>
        {!onlyMods && !extrasOff.includes("profile") && (
          <button type="button" onClick={() => onOpen("player")}>
            <UserRound size={20} aria-hidden />
            <strong>Your profile</strong>
            <span className="muted small">{connected ? "Your matches, heroes and Wrapped" : "Connect it to Steam for your statistics"}</span>
          </button>
        )}
      </div>
    </>
  );
}

function Line({ ok, children }: { ok: boolean; children: ReactNode }) {
  return (
    <li>
      {ok ? <CircleCheck size={16} className="ok" aria-hidden /> : <CircleAlert size={16} className="warning-text" aria-hidden />}
      <span>{children}</span>
    </li>
  );
}
