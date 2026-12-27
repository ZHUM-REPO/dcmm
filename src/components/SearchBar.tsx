// "Find a broken mod": choosing the mods in question, the bar that goes
// through the rounds, and the result. The rounds themselves are worked out by
// the backend (search.rs).

import { ArrowRight, Bug, Play, Undo2 } from "lucide-react";
import { useEffect, useState } from "react";
import { plural } from "../lib/format";
import { useApp } from "../store/app";
import { orderedMods } from "../store/selectors";
import { TellOthers } from "./ModReports";
import { Button, Modal, Notice } from "./ui";

/** Launches it takes when one mod of `count` is to blame: at least, at most. */
const launches = (count: number): [number, number] => (count <= 1 ? [count, count] : [Math.floor(Math.log2(count)) + 1, Math.ceil(Math.log2(count)) + 2]);

function Setup() {
  const library = useApp((s) => s.library);
  const crashCheck = useApp((s) => s.settings.crashCheck);
  const busy = useApp((s) => s.busy.search);
  const start = useApp((s) => s.startSearch);
  const close = useApp((s) => s.openSearchSetup);
  const mods = orderedMods(library)
    .filter((m) => m.enabled)
    .map((m) => m.mod);
  const [out, setOut] = useState<string[]>([]);
  const chosen = mods.filter((m) => !out.includes(m.id));
  const [least, most] = launches(chosen.length);

  return (
    <Modal
      size="md"
      title="Find a broken mod"
      onClose={() => close(false)}
      footer={
        <>
          <Button variant="ghost" onClick={() => close(false)}>
            Cancel
          </Button>
          <Button variant="primary" busy={busy} disabled={chosen.length === 0} onClick={() => void start(chosen.map((m) => m.id))}>
            Start
          </Button>
        </>
      }
    >
      <p>
        Something is wrong in the game and you don't know which mod it is? DCMM switches some of your mods off, you launch the game and say whether the problem is still there. Every answer rules out about
        half of them.
      </p>
      <p className="muted small">Nothing is deleted. At the end your mods are on again as they are now, in the same order.</p>
      {mods.length === 0 ? (
        <Notice>No mod is switched on. Switch on the mods you had when the problem was there, then try again.</Notice>
      ) : (
        <>
          <div className="row search-head">
            <h3 className="grow">
              Mods in question ({chosen.length} of {mods.length})
            </h3>
            <Button size="sm" variant="ghost" disabled={out.length === 0} onClick={() => setOut([])}>
              All
            </Button>
            <Button size="sm" variant="ghost" disabled={chosen.length === 0} onClick={() => setOut(mods.map((m) => m.id))}>
              None
            </Button>
          </div>
          <ul className="search-mods">
            {mods.map((m) => (
              <li key={m.id}>
                <label>
                  <input type="checkbox" checked={!out.includes(m.id)} onChange={() => setOut(out.includes(m.id) ? out.filter((id) => id !== m.id) : [...out, m.id])} />
                  <span className="truncate">{m.name}</span>
                </label>
              </li>
            ))}
          </ul>
          <p className="muted small">
            Untick mods you are sure about: they stay on.{" "}
            {chosen.length > 0 && (
              <strong>
                This takes {least === most ? plural(most, "launch", "launches") : `${least} to ${most} launches`}
                {chosen.length > 1 && ", a few more if two mods only break together"}.
              </strong>
            )}
          </p>
          {!crashCheck && <Notice>The crash check is off (Settings &gt; Mods), so answer yourself when the game crashes.</Notice>}
        </>
      )}
    </Modal>
  );
}

/** What the search found, and how to end it. */
function Result({ onClose }: { onClose: () => void }) {
  const search = useApp((s) => s.search);
  const busy = useApp((s) => s.busy.search);
  const undo = useApp((s) => s.undoSearch);
  const end = useApp((s) => s.endSearch);
  const showInstalled = useApp((s) => s.showInstalled);
  const found = search?.culprits;
  if (!search || !found) return null;
  const one = found.length === 1;
  return (
    <Modal
      size="md"
      title={found.length === 0 ? "Your mods are not the cause" : one ? `Found it: ${found[0].name}` : "These mods only break together"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" busy={busy} icon={<Undo2 size={14} aria-hidden />} title="Take back the last answer" onClick={() => void undo()}>
            Back
          </Button>
          <Button variant={found.length === 0 ? "primary" : "default"} busy={busy} onClick={() => void end(false)}>
            Put everything back
          </Button>
          {found.length > 0 && (
            <Button variant="primary" busy={busy} onClick={() => void end(true)}>
              Switch {one ? "it" : "them"} off, put the rest back
            </Button>
          )}
        </>
      }
    >
      <p>
        {found.length === 0
          ? `The problem was still there with ${search.mods.length === 1 ? "the mod" : `all ${search.mods.length} mods`} switched off.`
          : one
            ? "The problem is there when this mod is on, and gone without it."
            : "Each of them works without the others. With all of them on, the problem is there."}{" "}
        It took {plural(search.answers, "launch", "launches")}.
      </p>
      {found.length > 0 && (
        <ul className="crash-changes">
          {found.map((m) => (
            <li key={m.id} className="crash-row">
              <span className="grow truncate">{m.name}</span>
              {/* Mods that only break together are no fault of one file. */}
              {one && <TellOthers modId={m.id} />}
              <Button size="sm" variant="ghost" onClick={() => showInstalled(m.id)}>
                Open <ArrowRight size={13} aria-hidden />
              </Button>
            </li>
          ))}
        </ul>
      )}
      <p className="muted small">
        {found.length === 0
          ? "Look at your launch options and autoexec.cfg, or let Steam check the game's files (Settings > Game > Reset with Steam)."
          : one
            ? "Look for a newer version of it, or tell its author: mods often break when the game is updated."
            : "Keep one of them, or try another load order."}
      </p>
    </Modal>
  );
}

export function SearchBar() {
  const search = useApp((s) => s.search);
  const setup = useApp((s) => s.searchSetup);
  const running = useApp((s) => s.gameRunning);
  const launching = useApp((s) => s.launching?.outcome === "working");
  const busy = useApp((s) => s.busy.search);
  const launch = useApp((s) => s.launch);
  const answer = useApp((s) => s.answerSearch);
  const undo = useApp((s) => s.undoSearch);
  const end = useApp((s) => s.endSearch);
  const ask = useApp((s) => s.ask);
  const over = !!search?.culprits;
  const [result, setResult] = useState(true);
  useEffect(() => {
    if (over) setResult(true);
  }, [over]);

  if (!search) return setup ? <Setup /> : null;

  const stop = async () => {
    const sure = await ask({
      title: "Stop the search?",
      message: `The ${search.mods.length === 1 ? "mod" : `${search.mods.length} mods`} in question go back on, as before the search.`,
      confirmLabel: "Stop",
    });
    if (sure) await end(false);
  };
  const count = search.mods.length;
  const now = search.answers + 1;

  return (
    <>
      <div className="game-update-bar done search-bar" role="status">
        <Bug size={15} aria-hidden />
        <p className="grow">
          <strong>Looking for the broken mod.</strong>{" "}
          {over ? (
            "The search is done."
          ) : (
            <>
              Launch {now}
              {now > search.most ? ", more than one mod seems to be involved" : search.least === search.most ? ` of ${search.most}` : `, of ${search.least} to ${search.most} in all`}.{" "}
              {running
                ? "Look for the problem, close the game, then answer: is it still there?"
                : search.answers === 0
                  ? `${count === 1 ? "The mod in question is" : `All ${count} mods in question are`} off. Launch and see: is the problem still there?`
                  : `On now: ${search.on.length} of the ${count} mods in question. Launch and see: is the problem still there?`}
            </>
          )}
        </p>
        {over ? (
          <Button size="sm" variant="primary" onClick={() => setResult(true)}>
            See the result
          </Button>
        ) : (
          <>
            {!running && (
              <Button size="sm" variant="primary" icon={<Play size={13} aria-hidden />} busy={launching} disabled={busy} onClick={() => void launch(true)}>
                Launch
              </Button>
            )}
            <Button size="sm" busy={busy} disabled={running} onClick={() => void answer(true)}>
              Still broken
            </Button>
            <Button size="sm" busy={busy} disabled={running} onClick={() => void answer(false)}>
              Works now
            </Button>
            <Button size="sm" variant="ghost" busy={busy} disabled={running} title="Counts as working: the search goes on with the other mods" onClick={() => void answer(false)}>
              Not sure
            </Button>
          </>
        )}
        {search.answers > 0 && (
          <Button size="sm" variant="ghost" disabled={running || busy} icon={<Undo2 size={14} aria-hidden />} aria-label="Take back the last answer" title="Take back the last answer" onClick={() => void undo()} />
        )}
        <Button size="sm" variant="ghost" disabled={running || busy} onClick={() => void stop()}>
          Stop
        </Button>
      </div>
      {over && result && <Result onClose={() => setResult(false)} />}
    </>
  );
}
