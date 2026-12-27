// What a server needs its players to have, before anything of it is fetched.

import { Download, Map as MapIcon, Package, PanelTop, Puzzle } from "lucide-react";
import { useEffect, useState } from "react";
import { AppError, api, EVENTS, on } from "../../lib/api";
import { formatBytes, plural } from "../../lib/format";
import { logger } from "../../lib/log";
import type { ServerFile, ServerFileProgress, ServerNeeds } from "../../lib/types";
import { useApp } from "../../store/app";
import { Button, Modal, Notice, Progress } from "../ui";
import type { JoinTarget } from "./joining";

const KINDS = {
  map: { label: "Map", icon: MapIcon },
  addon: { label: "Addon", icon: Package },
  interface: { label: "Deadworks' additions to the game's interface", icon: PanelTop },
  mod: { label: "Small mod", icon: Puzzle },
} as const;

/** It is not here, and somebody said where to get it. */
export const canFetch = (f: ServerFile) => (f.state === "missing" || f.state === "older") && f.offered;

function about(f: ServerFile): string {
  if (f.state === "yours") return "You have another map of this name. DCMM leaves it alone.";
  if (!f.offered) return "The server does not say where to get it";
  if (f.kind === "mod") return f.state === "older" ? "The server's card has a new version" : "It came with the server's card";
  return f.state === "older" ? "You have another version" : "Not here yet";
}

interface Props {
  server: JoinTarget;
  askedAt: string;
  needs: ServerNeeds;
  /** The game loads the mods as it is now. */
  modsOn: boolean;
  onJoin: (withMods: boolean) => void;
  onClose: () => void;
}

export function FilesDialog({ server, askedAt, needs, modsOn, onJoin, onClose }: Props) {
  const choose = useApp((s) => s.choose);
  const toast = useApp((s) => s.toast);
  const running = useApp((s) => s.gameRunning);
  const [withMods, setWithMods] = useState(modsOn);
  const [progress, setProgress] = useState<ServerFileProgress | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    void on<ServerFileProgress>(EVENTS.serverFiles, (p) => p.address === askedAt && setProgress(p)).then((off) => {
      if (gone) off();
      else stop = off;
    });
    return () => {
      gone = true;
      stop?.();
    };
  }, [askedAt]);

  // The game's own maps are nothing to fetch: another one means another game.
  const otherVersion = needs.files.some((f) => f.state === "otherGame");
  const lacking = needs.files.filter((f) => f.state !== "here" && f.state !== "otherGame");
  const wanted = lacking.filter(canFetch);
  const size = wanted.reduce((sum, f) => sum + (f.size ?? 0), 0);
  const fromHost = wanted.some((f) => f.kind === "map" || f.kind === "addon");
  const small = wanted.filter((f) => f.kind === "mod").length;
  const here = needs.files.filter((f) => f.state === "here").length;

  const fetchAll = async () => {
    setBusy(true);
    const anyway: string[] = [];
    try {
      for (;;) {
        try {
          await api.fetchServerFiles(askedAt, anyway);
          break;
        } catch (e) {
          // The host's file is not the one the server uses: that is for the player to say.
          const name = e instanceof AppError && e.code === "mismatch" ? wanted.find((f) => !anyway.includes(f.name) && e.message.toLowerCase().startsWith(`${f.name.toLowerCase()} `))?.name : undefined;
          if (!name) throw e;
          const answer = await choose({
            title: `Another build of ${name}`,
            message: `The file on ${needs.host ?? "the host's computer"} is not the one this server uses. Whoever runs the server may not have put the new one there yet. With another build things can be missing or look wrong.`,
            confirmLabel: "Take it anyway",
            altLabel: "Join without it",
          });
          logger.info(`server "${server.name}": ${name} is another build: ${answer}`);
          if (answer === "cancel") return;
          if (answer === "alt") break;
          anyway.push(name);
        }
      }
      onJoin(withMods);
    } catch (e) {
      const error = e instanceof AppError ? e : new AppError("unknown", String(e));
      if (error.code !== "cancelled") toast("error", error.message);
    } finally {
      setBusy(false);
      setProgress(null);
    }
  };

  const close = () => {
    if (busy) void api.cancelServerFiles().catch((e: unknown) => logger.warn("the download could not be stopped", e));
    onClose();
  };

  return (
    <Modal
      size="md"
      sticky
      title={lacking.length > 0 ? `Files for "${server.name}"` : `Join "${server.name}"?`}
      onClose={close}
      footer={
        <>
          <Button variant="ghost" onClick={close}>
            Cancel
          </Button>
          <Button disabled={busy} onClick={() => onJoin(withMods)}>
            {wanted.length > 0 ? "Join without them" : "Join anyway"}
          </Button>
          {wanted.length > 0 && (
            <Button variant="primary" icon={<Download size={15} aria-hidden />} busy={busy} disabled={running} onClick={() => void fetchAll()}>
              {small === wanted.length ? "Add and join" : "Download and join"}{size > 0 ? ` (${formatBytes(size)})` : ""}
            </Button>
          )}
        </>
      }
    >
      {otherVersion && (
        <Notice tone="warning">
          <strong>This server runs another version of Deadlock than you do.</strong> One of the game's own maps is another one there. Most likely the game connects, is turned away, and opens the
          hideout, until both have the same version. Look for an update of Deadlock in Steam; if there is none, the server has not been updated yet.
        </Notice>
      )}
      {lacking.length > 0 && (
        <>
          <p>
            {fromHost || small > 0 ? "This server uses files of its own." : wanted.length > 0 ? "This server shows more in the game's interface than Deadlock itself does." : "Some files of this server are not here."} They lie in folders beside your
            mods, and the game looks there only while you play on such servers.
          </p>
          <ul className="server-files">
            {lacking.map((f) => {
              const { label, icon: Icon } = KINDS[f.kind];
              return (
                <li key={`${f.kind}-${f.name}`} className={canFetch(f) ? "" : "faint"}>
                  <Icon size={15} aria-hidden />
                  <span className="grow">
                    <strong>{f.kind === "interface" ? label : f.name}</strong>
                    <span className="muted small">
                      {f.kind === "interface" ? "From Deadworks" : label}
                      {" · "}
                      {about(f)}
                    </span>
                  </span>
                  {f.size !== null && <span className="muted small">{formatBytes(f.size)}</span>}
                </li>
              );
            })}
          </ul>
          {here > 0 && <p className="muted small">{plural(here, "file")} more of this server {here === 1 ? "is" : "are"} here already.</p>}
        </>
      )}
      {needs.incomplete && <p className="muted small">The server uses more than it can name, so something can still be missing.</p>}
      {fromHost && (
        <Notice tone="warning">
          The files come from <strong>{needs.host}</strong>, an address that whoever runs the server chose. Nobody has looked at them. DCMM only makes sure that each is the one
          this server uses. Take them only from people you trust.
        </Notice>
      )}
      {small > 0 && (
        <Notice tone="warning">
          {small === 1 ? "The small mod comes" : `${small} small mods come`} from whoever runs the server, inside the server's card. Nobody has looked at {small === 1 ? "it" : "them"}. The game has{" "}
          {small === 1 ? "it" : "them"} only on this server; take {small === 1 ? "it" : "them"} only from people you trust.
        </Notice>
      )}
      {needs.leftOut.length > 0 && <p className="muted small">Left out, because something is wrong with it: {needs.leftOut.join("; ")}. Tell whoever runs the server.</p>}
      {running && wanted.length > 0 && <Notice tone="warning">Deadlock is running. It looks for such files when it starts, so close it before you download them and join.</Notice>}
      {busy && progress ? (
        <div className="server-fetch" role="status">
          <span className="small">
            {progress.step === "unpack" ? "Unpacking" : "Downloading"} {progress.name}
            {progress.count > 1 && ` (${progress.index + 1} of ${progress.count})`}
            {progress.step === "download" && progress.received > 0 && `: ${formatBytes(progress.received)}${progress.total ? ` of ${formatBytes(progress.total)}` : ""}`}
          </span>
          <Progress value={progress.step === "download" && progress.total ? progress.received / progress.total : null} />
        </div>
      ) : (
        <label className="confirm-tick">
          <input type="checkbox" checked={withMods} disabled={busy} onChange={(e) => setWithMods(e.target.checked)} />
          Load my mods as well
        </label>
      )}
    </Modal>
  );
}
