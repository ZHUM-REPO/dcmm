// "Report a problem": asks what somebody did, saves a file that shows what
// happened, and opens the page where DCMM's problems are collected, filled in.
// Nothing is sent by DCMM: the person drags the file in and sends it.

import { Bug, Check, Copy, ExternalLink, FolderOpen, Save } from "lucide-react";
import { useState } from "react";
import { api, copyText, describeError } from "../lib/api";
import { formatBytes, formatDateTime } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { logger } from "../lib/log";
import { lastSteps, windowFacts } from "../lib/trouble";
import type { Fault, Problem, SupportBundle } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Modal, Notice } from "./ui";

/** GitHub takes no larger file. */
const GITHUB_TAKES = 25 * 1024 * 1024;

/** What is in the file, in words. What starts with a name is shown with its size. */
const PARTS: [string, string][] = [
  ["problem.txt", "what you write here, the error, and the last steps before it"],
  ["summary.txt", "DCMM's version, Windows, the state of the game folder, your settings"],
  ["library.json", "the list of your mods"],
  ["profiles.json", "your profiles and what is on in them"],
  ["addons.txt", "what is in the game's addons folder"],
  ["gameinfo.gi", "the game's file as it is now"],
  ["logs/", "DCMM's log"],
  ["state/", "DCMM's notes on the last games and on the game's version"],
  ["crash/", "Deadlock's newest crash report"],
];

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
const folderName = (path: string) => path.split(/[\\/]/).at(-2) ?? "";

/** When the backend cannot make the file, the text is better than nothing. */
const plainText = (problem: Problem) =>
  [problem.wrote || "(nothing written)", problem.error && `${problem.error.message} (${problem.error.code}, ${problem.error.page})`, ...problem.window, ...problem.steps.slice(-40)].filter(Boolean).join("\n");

function WhatIsInIt() {
  return (
    <details className="report-parts">
      <summary>What is in the file</summary>
      <ul>
        {PARTS.filter(([name]) => name !== "crash/").map(([name, what]) => (
          <li key={name}>
            <code>{name}</code> {what}
          </li>
        ))}
      </ul>
      <p className="muted small">Not in it: your Steam account, passwords, your notes, pictures. The names of your Windows folder, your PC and your Steam profile are replaced. It is plain text, so you can look into it before you send it.</p>
    </details>
  );
}

function Made({ made, toGitHub, onClose }: { made: SupportBundle; toGitHub: boolean; onClose: () => void }) {
  const run = useApp((s) => s.run);
  const [copied, setCopied] = useState<boolean | null>(null);
  const [opened, setOpened] = useState(toGitHub);
  const tooLarge = made.bytes > GITHUB_TAKES;
  const openPage = () => {
    setOpened(true);
    void run("report-page", () => api.openExternal(made.short?.link ?? ""));
  };
  return (
    <Modal
      title="The report is ready"
      onClose={onClose}
      footer={
        <>
          <Button icon={copied ? <Check size={15} aria-hidden /> : <Copy size={15} aria-hidden />} onClick={() => void copyText(made.short?.text ?? "").then(setCopied)}>
            {copied ? "Copied" : "Copy the text for a chat"}
          </Button>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </>
      }
    >
      <Notice
        tone="success"
        actions={
          <Button size="sm" icon={<FolderOpen size={14} aria-hidden />} onClick={() => void run("show-bundle", () => api.showBundle(made.path))}>
            Show the file
          </Button>
        }
      >
        <strong>{fileName(made.path)}</strong> ({formatBytes(made.bytes)}) is in your {folderName(made.path)} folder.
      </Notice>
      {tooLarge && <Notice tone="warning">GitHub takes files of up to 25 MB. Send this one another way, or make the report again without Deadlock's crash report.</Notice>}
      {opened ? (
        <ol className="report-steps">
          <li>GitHub is open in your browser, with your words and the error filled in. You need an account there; it is free.</li>
          <li>
            Drag <strong>{fileName(made.path)}</strong> into the text there. Without it, only what happened is known, not why.
          </li>
          <li>Press the green button below it ("Create"). Everybody can read the page and open the file.</li>
        </ol>
      ) : (
        <p>Send the file to whoever helps you, for example on Discord. "Copy the text for a chat" has what goes with it.</p>
      )}
      <p>
        <Button size="sm" variant="ghost" icon={<ExternalLink size={14} aria-hidden />} onClick={openPage}>
          {opened ? "Open GitHub again" : "Report it on GitHub instead"}
        </Button>
      </p>
      {copied === false && <Notice tone="danger">The text could not be copied.</Notice>}
    </Modal>
  );
}

function Report({ about, asked }: { about: Fault | null; asked: boolean }) {
  const close = useApp((s) => s.closeReport);
  const settings = useApp((s) => s.settings);
  const answerEnding = useApp((s) => s.answerEnding);
  const [wrote, setWrote] = useState("");
  const [isAbout, setIsAbout] = useState(true);
  const [withDump, setWithDump] = useState(false);
  const [busy, setBusy] = useState<"file" | "github" | null>(null);
  const [trouble, setTrouble] = useState<{ why: string; text: string; copied: boolean } | null>(null);
  const [made, setMade] = useState<{ bundle: SupportBundle; toGitHub: boolean } | null>(null);
  // Written down when the window opens: what is done in it is not part of the problem.
  const [facts] = useState(() => ({ steps: lastSteps(), window: windowFacts(settings.zoom, settings.theme) }));
  const dumps = useAsync(() => api.crashDumps(), [], "crash dumps");
  const newest = dumps.data?.newest ?? null;
  const canHaveDump = !!newest && !!dumps.data && newest.size <= dumps.data.maxBytes;

  const save = async (toGitHub: boolean) => {
    const problem: Problem = { wrote: wrote.trim(), error: about && isAbout ? about : null, ...facts };
    setBusy(toGitHub ? "github" : "file");
    setTrouble(null);
    try {
      const bundle = await api.reportProblem(problem, null, withDump && canHaveDump);
      logger.info(`a report was made${toGitHub ? ", and its page opened" : ""}`);
      setMade({ bundle, toGitHub });
      void answerEnding();
      if (toGitHub) {
        await api.showBundle(bundle.path).catch((e: unknown) => logger.warn("the report could not be shown in its folder", e));
        await api.openExternal(bundle.short?.link ?? "");
      }
    } catch (error) {
      logger.failed("the report could not be made", error);
      setTrouble({ why: describeError(error), text: plainText(problem), copied: false });
    } finally {
      setBusy(null);
    }
  };

  if (made) return <Made made={made.bundle} toGitHub={made.toGitHub} onClose={close} />;
  return (
    <Modal
      sticky={wrote.trim() !== ""}
      title="Report a problem"
      onClose={close}
      footer={
        <>
          <Button variant="ghost" onClick={close}>
            Cancel
          </Button>
          <Button icon={<Save size={15} aria-hidden />} busy={busy === "file"} disabled={busy !== null} onClick={() => void save(false)}>
            Only save the file
          </Button>
          <Button variant="primary" icon={<Bug size={15} aria-hidden />} busy={busy === "github"} disabled={busy !== null} onClick={() => void save(true)}>
            Save the file and open GitHub
          </Button>
        </>
      }
    >
      {about && asked && (
        <blockquote className="report-error">
          <p>{about.message}</p>
          <p className="faint small">
            {formatDateTime(about.at)}
            {about.page && `, ${about.page}`}
          </p>
        </blockquote>
      )}
      <label className="report-words">
        <span>What did you do, and what happened?</span>
        <textarea className="input" rows={4} autoFocus maxLength={5000} value={wrote} placeholder="For example: I clicked Update all. Two mods were updated, then this message came." onChange={(e) => setWrote(e.target.value)} />
      </label>
      {about && !asked && (
        <label className="check-line">
          <input type="checkbox" checked={isAbout} onChange={(e) => setIsAbout(e.target.checked)} />
          <span>
            It is about the last error
            <span className="faint small"> {about.message}</span>
          </span>
        </label>
      )}
      {newest && (
        <label className="check-line">
          <input type="checkbox" checked={withDump && canHaveDump} disabled={!canHaveDump} onChange={(e) => setWithDump(e.target.checked)} />
          <span>
            Deadlock crashed: also its newest crash report ({formatBytes(newest.size)}, {formatDateTime(newest.modified)})
            <span className="faint small"> {canHaveDump ? "It holds a copy of the game's memory, which can include your Steam name." : "It is too large."}</span>
          </span>
        </label>
      )}
      <p className="muted small">DCMM saves a file that shows what happened, and opens the page where its problems are collected. Everybody can read that page. Nothing is sent until you send it there yourself.</p>
      <WhatIsInIt />
      {trouble && (
        <Notice
          tone="danger"
          actions={
            <Button size="sm" icon={<Copy size={14} aria-hidden />} onClick={() => void copyText(trouble.text).then((copied) => setTrouble({ ...trouble, copied }))}>
              {trouble.copied ? "Copied" : "Copy it as text"}
            </Button>
          }
        >
          {trouble.why} You can copy what is known as text instead.
        </Notice>
      )}
    </Modal>
  );
}

export function ReportProblem() {
  const reporting = useApp((s) => s.reporting);
  return reporting && <Report key={reporting.id} about={reporting.about} asked={reporting.asked} />;
}
