// What people say about the files of mods: a line beside a file, a mark in
// the library, the window to say something, and the switch in the settings.

import { CircleCheck, MessageSquareWarning, Trash2, TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { ANSWERS, filesInUse, filesOfLibrary, inWords, saysBroken, warns } from "../lib/commons";
import { formatDate, plural } from "../lib/format";
import type { AboutFile, HowItWorks, InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button, Field, Modal, Notice, Toggle } from "./ui";

/** Whether the lists are there and wanted. */
export const useReportsOn = () => useApp((s) => !!s.commonsServer && s.settings.commons.reports);

/** Asks what is said about files that came into the library. */
export function ReportedFiles() {
  const on = useReportsOn();
  const mods = useApp((s) => s.library.mods);
  const loadVotes = useApp((s) => s.loadVotes);
  useEffect(() => {
    if (on) void loadVotes(filesOfLibrary(mods));
  }, [on, mods, loadVotes]);
  return null;
}

/** What is said about one file, and the way to say something. */
export function ReportsLine({ about, action = true }: { about: AboutFile | null; action?: boolean }) {
  const on = useReportsOn();
  const votes = useApp((s) => (about ? s.votes[about.file] : undefined));
  const mine = useApp((s) => (about ? s.said[about.file] : undefined));
  const openTelling = useApp((s) => s.openTelling);
  if (!on || !about) return null;
  const words = inWords(votes);
  if (!words && !action) return null;
  const bad = warns(votes);
  return (
    <span className={`mod-reports small${bad ? " warns" : ""}`}>
      {words && (
        <span>
          {bad ? <TriangleAlert size={12} aria-hidden /> : votes && saysBroken(votes) === 0 ? <CircleCheck size={12} aria-hidden /> : <MessageSquareWarning size={12} aria-hidden />} {words}
        </span>
      )}
      {action && (
        <button type="button" className="link" title="Tell others who use DCMM how this file works for you" onClick={() => openTelling(about)}>
          {mine ? `You said ${ANSWERS.find((a) => a.kind === mine.kind)?.says ?? "something"}` : "How does it work?"}
        </button>
      )}
    </span>
  );
}

/** "Reported" on a mod in the library whose files others call broken. */
export function ReportedMark({ mod, badge = false }: { mod: InstalledMod; badge?: boolean }) {
  const on = useReportsOn();
  const text = useApp((s) =>
    filesInUse(mod)
      .filter((f) => warns(s.votes[f.file]))
      .map((f) => inWords(s.votes[f.file]))
      .join("; "),
  );
  if (!on || !text) return null;
  const title = `${text[0].toUpperCase()}${text.slice(1)}. Open the mod to see more.`;
  const mark = (
    <>
      <MessageSquareWarning size={11} aria-hidden /> Reported
    </>
  );
  return badge ? (
    <Badge tone="warning" title={title}>
      {mark}
    </Badge>
  ) : (
    <span className="flag flag-warning" title={title}>
      {mark}
    </span>
  );
}

/** In the window of an installed mod: what others say about the files that
 *  are in use. */
export function ModReports({ mod }: { mod: InstalledMod }) {
  const on = useReportsOn();
  const votes = useApp((s) => s.votes);
  const files = filesInUse(mod);
  if (!on || files.length === 0) return null;
  const bad = files.some((f) => warns(votes[f.file]));
  return (
    <div className={`mod-reports-part${bad ? " warns" : ""}`}>
      <strong className="small">What others say</strong>
      {files.map((f) => (
        <div key={f.file} className="row wrap small">
          {files.length > 1 && <span className="faint">{f.fileName}:</span>}
          {!inWords(votes[f.file]) && <span className="faint">Nobody has said anything yet.</span>}
          <ReportsLine about={f} />
        </div>
      ))}
    </div>
  );
}

/** "Tell others" for a mod of the library that was just found to be the cause
 *  of a problem; with several files in use nobody knows which one it is. */
export function TellOthers({ modId, kind }: { modId: string; kind?: HowItWorks }) {
  const on = useReportsOn();
  const mod = useApp((s) => s.library.mods.find((m) => m.id === modId));
  const said = useApp((s) => s.said);
  const openTelling = useApp((s) => s.openTelling);
  const files = mod ? filesInUse(mod) : [];
  if (!on || files.length !== 1) return null;
  const known = said[files[0].file];
  return (
    <Button size="sm" variant="ghost" icon={<MessageSquareWarning size={13} aria-hidden />} title="Tell others who use DCMM what is wrong with it" onClick={() => openTelling(files[0], kind)}>
      {known && known.kind !== "works" ? "You told others" : "Tell others"}
    </Button>
  );
}

/** What is sent when somebody says something. */
const SENT =
  "What is sent: your answer, the numbers this mod and its file have on GameBanana, the version of Deadlock, and a scrambled number by which DCMM's server knows a second answer about this file from the same PC. No name, no account, nothing else about you or your PC.";

export function TellHowItWorks() {
  const telling = useApp((s) => s.telling);
  return telling ? <TellWindow key={telling.about.file} about={telling.about} suggested={telling.kind} /> : null;
}

function TellWindow({ about, suggested }: { about: AboutFile; suggested: HowItWorks | null }) {
  const mine = useApp((s) => s.said[about.file]);
  const busy = useApp((s) => s.busy[`tell:${about.file}`] ?? false);
  const close = useApp((s) => s.closeTelling);
  const tell = useApp((s) => s.tellHowItWorks);
  const [kind, setKind] = useState<HowItWorks | null>(suggested ?? mine?.kind ?? null);
  const send = async (answer: HowItWorks | null) => {
    if (await tell(about, answer)) close();
  };
  return (
    <Modal
      size="sm"
      title={`How does "${about.modName}" work?`}
      onClose={close}
      footer={
        <>
          {mine && (
            <Button variant="ghost" icon={<Trash2 size={14} aria-hidden />} busy={busy} onClick={() => void send(null)}>
              Take back
            </Button>
          )}
          <span className="grow" />
          <Button variant="ghost" onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!kind || kind === mine?.kind} busy={busy} onClick={() => kind && void send(kind)}>
            Tell others
          </Button>
        </>
      }
    >
      <p className="faint small truncate" title={about.fileName}>
        {about.fileName}
      </p>
      <div className="how-it-works" role="radiogroup" aria-label="How it works">
        {ANSWERS.map((answer) => (
          <label key={answer.kind} className={kind === answer.kind ? "chosen" : undefined}>
            <input type="radio" name="how-it-works" checked={kind === answer.kind} onChange={() => setKind(answer.kind)} />
            <span>
              <strong>{answer.label}</strong>
              <span className="faint small">{answer.hint}</span>
            </span>
          </label>
        ))}
      </div>
      <p className="faint small">{SENT}</p>
    </Modal>
  );
}

/** The question whether the lists are wanted, once, on the Dashboard. */
export function SharedListsNotice() {
  const ask = useApp((s) => !!s.commonsServer && s.settings.onboarded && !s.settings.commons.asked);
  const useReports = useApp((s) => s.useReports);
  const openSettings = useApp((s) => s.openSettings);
  if (!ask) return null;
  return (
    <Notice
      actions={
        <>
          <Button size="sm" variant="primary" onClick={() => void useReports(true)}>
            Switch on
          </Button>
          <Button size="sm" variant="ghost" onClick={() => void useReports(false)}>
            No, thanks
          </Button>
        </>
      }
    >
      <strong>New: see how mods work for others.</strong> People who use DCMM can tell each other when a file of a mod crashes the game or looks wrong. Nobody
      signs in, and no name is sent.{" "}
      <button type="button" className="link" onClick={() => openSettings("shared")}>
        What is sent?
      </button>
    </Notice>
  );
}

/** Settings > Shared lists. */
export function SharedListsPart() {
  const on = useApp((s) => s.settings.commons.reports);
  const server = useApp((s) => s.commonsServer);
  const said = useApp((s) => s.said);
  const busy = useApp((s) => s.busy["tell:all"] ?? false);
  const useReports = useApp((s) => s.useReports);
  const openTelling = useApp((s) => s.openTelling);
  const takeAllBack = useApp((s) => s.takeAllBack);
  const ask = useApp((s) => s.ask);
  const mine = Object.entries(said).sort(([, a], [, b]) => b.at - a.at);
  const all = async () => {
    const ok = await ask({ title: "Take back everything you said?", message: `DCMM asks its server to delete ${plural(mine.length, "answer")}, one after the other.`, confirmLabel: "Take back" });
    if (ok) await takeAllBack();
  };
  return (
    <>
      <Field
        inline
        label="How mods work for others"
        hint={
          <>
            Shows beside a mod's files how many people say that it works, crashes the game or looks wrong, and lets you say it too. For that, DCMM asks its own server with the numbers that the
            files in your library, or on the page you open, have on GameBanana. The server does not keep who asked.
          </>
        }
      >
        <Toggle checked={on} label="How mods work for others" onChange={(next) => void useReports(next)} />
      </Field>
      <div className="shared-kept small">
        <p>{SENT}</p>
        <p>
          <strong>What the server keeps:</strong> just that, with the day, for 120 days. There are no names, accounts, Steam IDs, internet addresses or texts on it, so nothing there is about you. DCMM makes
          another scrambled number for every file, and two of them cannot be connected.{" "}
          {server && (
            <a href={server} target="_blank" rel="noreferrer">
              The server says the same about itself.
            </a>
          )}
        </p>
      </div>
      {mine.length > 0 && (
        <>
          <div className="row">
            <strong className="grow">What you said</strong>
            <Button size="sm" variant="ghost" icon={<Trash2 size={14} aria-hidden />} busy={busy} onClick={() => void all()}>
              Take back everything
            </Button>
          </div>
          <ul className="said-list">
            {mine.map(([file, s]) => (
              <li key={file}>
                <div className="grow">
                  <strong>{s.modName}</strong>: {ANSWERS.find((a) => a.kind === s.kind)?.says}
                  <div className="faint small">
                    {s.fileName} · {formatDate(s.at)}
                  </div>
                </div>
                <Button size="sm" onClick={() => openTelling({ file: Number(file), model: s.model, itemId: s.itemId, modName: s.modName, fileName: s.fileName })}>
                  Change
                </Button>
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}
