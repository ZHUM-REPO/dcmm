// Settings > Match data, the second way: the player's own matches, through a
// login of DCMM's own to their Steam account.

import { QrCode } from "lucide-react";
import { useEffect, useState } from "react";
import { api, AppError, describeError, EVENTS, on } from "../lib/api";
import { formatDate, plural } from "../lib/format";
import { logger } from "../lib/log";
import type { SteamAccountState } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Field, Modal, Notice, Spinner } from "./ui";

/**
 * `offered`: match data is shared. Without that only a login that is there is
 * shown, so that it can be ended. `onSignedIn`: there is one now that can be used.
 */
export function SteamAccountPart({ offered, onSignedIn }: { offered: boolean; onSignedIn: () => void }) {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy["steam-account"]);
  const toast = useApp((s) => s.toast);
  const ask = useApp((s) => s.ask);
  const [state, setState] = useState<SteamAccountState | null>(null);
  const [asked, setAsked] = useState(false);
  useEffect(() => {
    let left = false;
    void api.steamAccountState().then((now) => !left && setState(now), () => null);
    // An event tells what changes; who is signed in stays with the answers.
    const off = on<SteamAccountState>(EVENTS.steamAccount, (now) => setState((before) => ({ ...now, account: now.account ?? before?.account ?? null, until: now.until ?? before?.until ?? null, left: before?.left ?? now.left })));
    return () => {
      left = true;
      void off.then((stop) => stop());
    };
  }, []);

  const signIn = async () => {
    logger.info("steam account: a code is asked for");
    try {
      const now = await api.steamAccountSignIn();
      setState(now);
      setAsked(false);
      toast("success", `Signed in as ${now.account}`);
      onSignedIn();
    } catch (error) {
      if (error instanceof AppError && error.code === "cancelled") return;
      logger.warn("steam account: not signed in", error);
      toast("error", describeError(error));
    }
  };
  const signOut = async () => {
    const sure = await ask({
      title: "Sign DCMM out of your Steam account?",
      message: "DCMM forgets its login, has Steam end it as well, and asks for no more matches.",
      confirmLabel: "Sign out",
    });
    if (!sure) return;
    const done = await run("steam-account", () => api.steamAccountSignOut());
    if (!done) return;
    setState(done.state);
    if (done.ended) toast("success", "Signed out, and Steam has ended the login");
    else toast("warning", "Signed out on this PC, but Steam did not confirm that the login has ended. You can end it in the Steam app on your phone: tap the shield, then Authorized Devices.");
  };

  if (!state || !(offered || state.account)) return null;
  return (
    <>
      <Field
        inline
        label="Also from your Steam account"
        hint="Your own matches, without opening each of them in Deadlock: DCMM signs in to your Steam account and asks Deadlock's servers for the keys. You allow it with the Steam app on your phone."
      >
        {state.account ? (
          <Button busy={busy} onClick={() => void signOut()}>
            Sign out
          </Button>
        ) : (
          <Button icon={<QrCode size={15} aria-hidden />} onClick={() => setAsked(true)}>
            Sign in...
          </Button>
        )}
      </Field>
      {state.account && (
        <p className="muted small steam-account" role="status">
          Signed in as {state.account}
          {state.until ? `, until ${formatDate(state.until)}` : ""}. {state.asking ? "Asking for your matches…" : `${plural(state.left, "match", "matches")} can still be asked for today.`}
        </p>
      )}
      {state.problem && <Notice tone="warning">{state.problem}</Notice>}
      {asked && <SignInDialog state={state} onSignIn={signIn} onClose={() => setAsked(false)} />}
    </>
  );
}

/** First what it means, then the code. */
function SignInDialog({ state, onSignIn, onClose }: { state: SteamAccountState; onSignIn: () => Promise<void>; onClose: () => void }) {
  const [started, setStarted] = useState(false);
  const start = async () => {
    setStarted(true);
    await onSignIn();
    setStarted(false);
  };
  const close = () => {
    if (started) void api.steamAccountCancel();
    onClose();
  };
  return (
    <Modal
      size="md"
      sticky
      title={started ? "Scan this with the Steam app" : "Sign in to your Steam account"}
      onClose={close}
      footer={
        <>
          <Button variant="ghost" onClick={close}>
            Cancel
          </Button>
          {!started && (
            <Button variant="primary" onClick={() => void start()}>
              Show the code
            </Button>
          )}
        </>
      }
    >
      {started ? (
        <div className="steam-code">
          {state.code ? <Code rows={state.code.rows} /> : <Spinner label="Connecting to Steam…" />}
          {state.code && (
            <p role="status">
              {state.code.scanned ? (
                <strong>Now allow it on your phone.</strong>
              ) : (
                'Open the Steam app on your phone, tap the shield at the bottom and then "Scan a QR code". The code changes from time to time; that is fine.'
              )}
            </p>
          )}
        </div>
      ) : (
        <>
          <p>DCMM gets a login of its own to your account, as if you signed in on a second PC. You allow it on your phone, so DCMM never sees your password.</p>
          <ul className="steam-terms small">
            <li>Such a login could do what Steam on your PC can. DCMM uses it for one thing: the list of your Deadlock matches and the keys to them, at most 40 matches a day. The keys go to deadlock-api.com, as above.</li>
            <li>While DCMM asks, for a minute or so, Steam shows you as playing Deadlock and counts the time. DCMM does not ask while you play anything.</li>
            <li>The login stays on this PC, locked with your Windows account, and is sent to nobody but Steam.</li>
            <li>Valve has no official way for this. Deadlock Mod Manager does it in the same way, but nobody can promise that Valve will always accept it.</li>
            <li>You can end it here at any time, or in the Steam app: tap the shield, then Authorized Devices.</li>
          </ul>
        </>
      )}
    </Modal>
  );
}

/** Dark on white in every theme: a phone has to read it. */
function Code({ rows }: { rows: string[] }) {
  const quiet = 4;
  const size = rows.length + quiet * 2;
  const squares = rows.flatMap((row, y) => [...row].map((c, x) => (c === "1" ? `M${x + quiet} ${y + quiet}h1v1h-1z` : ""))).join("");
  return (
    <svg className="steam-code-picture" viewBox={`0 0 ${size} ${size}`} role="img" aria-label="QR code for the Steam app" shapeRendering="crispEdges">
      <rect width={size} height={size} fill="#fff" />
      <path d={squares} fill="#000" />
    </svg>
  );
}
