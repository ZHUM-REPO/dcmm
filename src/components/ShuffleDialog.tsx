// Which heroes get another skin at every modded launch, all in one place.

import { Shuffle } from "lucide-react";
import { useState } from "react";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { OWN_LOOK } from "../lib/shuffle";
import type { InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { Button, Modal, Toggle } from "./ui";

/** The skins that take turns, by hero. */
export type Shuffles = Record<string, string[]>;

interface Props {
  /** Every hero with a skin, with the skins there are. */
  heroes: { key: string; name: string; skins: InstalledMod[] }[];
  shuffles: Shuffles;
  onChange: (shuffles: Shuffles) => void;
  onClose: () => void;
}

export function ShuffleDialog({ heroes, shuffles, onChange, onClose }: Props) {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy.shuffle);
  const [ownLook, setOwnLook] = useState(() => {
    const all = Object.values(shuffles);
    return all.length > 0 && all.every((ids) => ids.includes(OWN_LOOK));
  });
  const save = async (change: Promise<{ heroes: Shuffles }>) => {
    const saved = await run("shuffle", () => change);
    if (saved) onChange(saved.heroes);
  };
  const possible = heroes.filter((h) => h.skins.length + (ownLook ? 1 : 0) >= 2);
  const on = heroes.filter((h) => shuffles[h.key]).length;
  /** The own look comes in, or goes, for the heroes that take part now. */
  const switchOwnLook = async (wanted: boolean) => {
    setOwnLook(wanted);
    let latest = shuffles;
    for (const h of heroes) {
      const ids = latest[h.key];
      if (!ids) continue;
      const next = wanted ? [...ids.filter((id) => id !== OWN_LOOK), OWN_LOOK] : ids.filter((id) => id !== OWN_LOOK);
      const saved = await run("shuffle", () => api.shuffleSet(h.name, next));
      if (!saved) return;
      latest = saved.heroes;
    }
    onChange(latest);
  };
  return (
    <Modal
      size="md"
      title={
        <span className="row">
          <Shuffle size={18} aria-hidden /> Shuffle skins
        </span>
      }
      onClose={onClose}
      footer={
        <>
          <Button disabled={busy || possible.length === 0} onClick={() => void save(api.shuffleAll(true, ownLook))}>
            All heroes
          </Button>
          <Button variant="ghost" disabled={busy || on === 0} onClick={() => void save(api.shuffleAll(false, false))}>
            None
          </Button>
          <span className="grow" />
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </>
      }
    >
      <p>"Launch modded" puts another skin on for each of these heroes, never the same twice in a row. In a hero's window you choose which skins take part.</p>
      <label className="confirm-tick">
        <input type="checkbox" checked={ownLook} disabled={busy} onChange={(e) => void switchOwnLook(e.target.checked)} />
        Deadlock's own look takes its turn as well
      </label>
      <ul className="shuffle-heroes">
        {heroes.map((h) => {
          const ids = shuffles[h.key] ?? [];
          const can = h.skins.length + (ownLook ? 1 : 0) >= 2;
          const skins = ids.filter((id) => id !== OWN_LOOK).length;
          return (
            <li key={h.key}>
              <span className="grow">
                <strong>{h.name}</strong>
                <span className="muted small">
                  {ids.length > 0
                    ? `${skins < h.skins.length ? `${skins} of ` : ""}${plural(h.skins.length, "skin")}${ids.includes(OWN_LOOK) ? " and the own look" : ""} take turns`
                    : can
                      ? plural(h.skins.length, "skin")
                      : "One skin alone has nothing to take turns with"}
                </span>
              </span>
              <Toggle
                checked={ids.length > 0}
                disabled={busy || (!can && ids.length === 0)}
                label={`Shuffle the skins of ${h.name}`}
                onChange={(wanted) => void save(api.shuffleSet(h.name, wanted ? [...h.skins.map((s) => s.id), ...(ownLook ? [OWN_LOOK] : [])] : []))}
              />
            </li>
          );
        })}
      </ul>
    </Modal>
  );
}
