// A skin is switched on while its hero has another one on: what both change,
// which of them the game is to show there, and whether to use both.

import { AlertTriangle, Check } from "lucide-react";
import { useState } from "react";
import { plural } from "../lib/format";
import type { InstalledMod, SkinOverlap } from "../lib/types";
import { useInstalledBlurs } from "../lib/useMature";
import { useApp } from "../store/app";
import type { SkinQuestion } from "../store/state";
import { ModThumb } from "./ModThumb";
import { Button, Modal, Notice } from "./ui";

export function SkinsTogether() {
  const question = useApp((s) => s.skinQuestion);
  return question && <Question key={question.mod.id} question={question} />;
}

const quoted = (mod: InstalledMod) => `"${mod.name}"`;

function Question({ question }: { question: SkinQuestion }) {
  const { mod, hero, others, resolve } = question;
  const blurred = useInstalledBlurs();
  const [onTop, setOnTop] = useState(true);
  const clashes = others.filter((o) => o.overlap === null || o.overlap.files > 0);
  const known = others.flatMap((o) => (o.overlap ? [{ mod: o.mod, overlap: o.overlap }] : []));
  // Everything a skin changes is in the one that counts: it would not be seen.
  const covered = onTop
    ? known.filter((o) => o.overlap.files > 0 && o.overlap.theirs === 0).map((o) => ({ hidden: o.mod, by: mod }))
    : known.filter((o) => o.overlap.files > 0 && o.overlap.own === 0).map((o) => ({ hidden: mod, by: o.mod }));
  const row = (label: string, about: string, mods: InstalledMod[], top: boolean) => (
    <li>
      <button type="button" role="radio" aria-checked={onTop === top} className={onTop === top ? "active" : ""} onClick={() => setOnTop(top)}>
        <ModThumb mod={mods[0]!} alt="" blur={blurred(mods[0]!)} className="skin-thumb" />
        <span className="grow">
          <strong>{label}</strong>
          <span className="muted small">{about}</span>
        </span>
        {onTop === top && <Check size={18} aria-hidden />}
      </button>
    </li>
  );
  return (
    <Modal
      size="md"
      title={others.length === 1 ? `Two skins for ${hero}` : `${others.length + 1} skins for ${hero}`}
      onClose={() => resolve({ what: "cancel" })}
      footer={
        <>
          <Button variant="ghost" onClick={() => resolve({ what: "cancel" })}>
            Cancel
          </Button>
          <span className="grow" />
          <Button title={`Switches ${others.map((o) => quoted(o.mod)).join(", ")} off`} onClick={() => resolve({ what: "only" })}>
            Only the new one
          </Button>
          <Button variant="primary" autoFocus onClick={() => resolve({ what: "both", onTop: clashes.length > 0 ? onTop : null })}>
            {others.length === 1 ? "Use both" : "Use all of them"}
          </Button>
        </>
      }
    >
      {clashes.length === 0 ? (
        <Notice tone="info">
          {quoted(mod)} and {others.map((o) => quoted(o.mod)).join(", ")} change different files, so nothing should get lost. Both are made for {hero} all the same: have a look in the game.
        </Notice>
      ) : (
        <>
          {clashes.map((o) => (
            <Notice key={o.mod.id} tone="warning">
              <AlertTriangle size={14} aria-hidden /> <Clash one={mod} other={o.mod} overlap={o.overlap} />
            </Notice>
          ))}
          <p className="skin-ask">Where both change the same file, the game should show</p>
          <div role="radiogroup" aria-label="Which skin counts where both change the same file">
            <ul className="skin-options">
              {row(mod.name, "The one you are switching on", [mod], true)}
              {row(others.length === 1 ? others[0]!.mod.name : others.map((o) => o.mod.name).join(", "), others.length === 1 ? "On right now" : "The ones that are on right now", others.map((o) => o.mod), false)}
            </ul>
          </div>
          {covered.map(({ hidden, by }) => (
            <p key={`${hidden.id} ${by.id}`} className="small skin-covered">
              Nothing of {quoted(hidden)} would be left to see then: {quoted(by)} changes everything it changes.
            </p>
          ))}
        </>
      )}
      <p className="faint small">Settings &gt; Mods can turn this question off.</p>
    </Modal>
  );
}

/** What two skins both change, in one sentence, with the files to unfold. */
function Clash({ one, other, overlap }: { one: InstalledMod; other: InstalledMod; overlap: SkinOverlap | null }) {
  if (!overlap) return <>{`${quoted(one)} and ${quoted(other)} are both skins of one hero and may get in each other's way.`}</>;
  const model = overlap.models[0];
  const more = overlap.files - overlap.examples.length;
  return (
    <>
      {quoted(one)} and {quoted(other)} can get in each other's way: both change {plural(overlap.files, "file")}
      {model ? `, among them the 3D model "${model}"` : ""}, and the game takes each of them from one skin only.
      <details>
        <summary>Which files</summary>
        <ul className="mono small">
          {overlap.examples.map((path) => (
            <li key={path}>{path}</li>
          ))}
          {more > 0 && <li>and {more} more</li>}
        </ul>
      </details>
    </>
  );
}
