// The other mods a mod needs, by what its author lists on GameBanana, on the
// mod's page in the library.

import { CircleCheck, Puzzle } from "lucide-react";
import { lackingOf } from "../lib/requirements";
import type { InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button } from "./ui";

export function NeedsList({ mod }: { mod: InstalledMod }) {
  const library = useApp((s) => s.library);
  const busy = useApp((s) => s.busy);
  const toggleMod = useApp((s) => s.toggleMod);
  const showMod = useApp((s) => s.showMod);
  const showInstalled = useApp((s) => s.showInstalled);
  if (!mod.requires?.length) return null;
  const lacking = lackingOf(library, [mod]);
  return (
    <section className="game-version" aria-label="Other mods it needs">
      <h3>
        <Puzzle size={15} aria-hidden /> Other mods it needs
      </h3>
      <ul className="requirement-list">
        {mod.requires.map((need) => {
          const lack = lacking.find((l) => l.need.itemId === need.itemId && l.need.model === need.model);
          const held = lack?.mod;
          return (
            <li key={`${need.model}-${need.itemId}`} className="requirement">
              <span className="grow truncate" title={need.name}>
                {need.name}
              </span>
              {!lack ? (
                <Badge tone="success">
                  <CircleCheck size={12} aria-hidden /> On
                </Badge>
              ) : held ? (
                <>
                  <Badge tone="warning">Switched off</Badge>
                  <Button size="sm" busy={busy[`mod:${held.id}`]} aria-label={`Enable ${need.name}`} onClick={() => void toggleMod(held.id, true)}>
                    Enable
                  </Button>
                </>
              ) : (
                <>
                  <Badge tone="danger">Not in your library</Badge>
                  <Button
                    size="sm"
                    aria-label={`Look at ${need.name}`}
                    onClick={() => {
                      showInstalled(null);
                      showMod({ model: need.model, id: need.itemId });
                    }}
                  >
                    Look at it
                  </Button>
                </>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
