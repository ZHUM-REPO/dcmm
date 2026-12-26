// Settings > Extras: what DCMM can do beside looking after mods, each with a
// switch, and one for all of them.

import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { EXTRAS, isAway } from "../lib/extras";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import { useApp } from "../store/app";
import { Button, Field, Toggle } from "./ui";

/** What an extra that is away still does in the game, for those that can. */
const LEFT: Record<string, () => Promise<string | null>> = {
  crosshairs: async () => ((await api.crosshairView()).wanted ? "Your crosshair is still in the game." : null),
  performance: async () => ((await api.perfState()).active ? "A performance config is still in the game." : null),
  "server-picker": async () => {
    const closed = (await api.relayPlaces(false)).places.filter((p) => p.block === "dcmm" || p.block === "outdated").length;
    return closed > 0 ? `${plural(closed, "place")} ${closed === 1 ? "is" : "are"} still closed.` : null;
  },
  "hero-skins": async () => (Object.values((await api.shuffleGet()).heroes).some((mods) => mods.length > 1) ? "Skins are still shuffled at each launch." : null),
  stats: async () => (useApp.getState().settings.liveView ? "The live view's script is still in the game." : null),
};

export function ExtrasPart() {
  const onlyMods = useApp((s) => s.settings.onlyMods);
  const extrasOff = useApp((s) => s.settings.extrasOff);
  const saveSettings = useApp((s) => s.saveSettings);
  const navigate = useApp((s) => s.navigate);
  const [left, setLeft] = useState<Record<string, string>>({});

  // Asked of those that are away only; the others are in the menu to look at.
  useEffect(() => {
    let here = true;
    const away = EXTRAS.filter((e) => isAway({ onlyMods, extrasOff }, e.id) && LEFT[e.id]);
    void Promise.all(
      away.map(async (e) => {
        const words = await LEFT[e.id]().catch((error: unknown) => {
          logger.debug(`whether "${e.name}" still does something could not be seen`, error);
          return null;
        });
        return words ? [[e.id, words] as const] : [];
      }),
    ).then((found) => here && setLeft(Object.fromEntries(found.flat())));
    return () => {
      here = false;
    };
  }, [onlyMods, extrasOff]);

  const setAll = (on: boolean) => {
    logger.info(`extras: ${on ? "only mods, everything else is put away" : "back to the ones chosen before"}`);
    void saveSettings({ onlyMods: on });
  };
  const setOne = (id: string, on: boolean) => {
    logger.info(`extras: ${id} is ${on ? "back in the menu" : "put away"}`);
    void saveSettings((now) => ({ extrasOff: on ? now.extrasOff.filter((e) => e !== id) : [...now.extrasOff.filter((e) => e !== id), id] }));
  };

  return (
    <>
      <Field inline label="Only mods" hint="Puts all of these away at once, and pauses Discord, plugins and sharing match data. Switched off again, everything is as it was.">
        <Toggle checked={onlyMods} label="Only mods" onChange={setAll} />
      </Field>
      <div role="group" aria-label="Extras">
        {EXTRAS.map((e) => (
          <div key={e.id} className="extra">
            <Field inline label={e.name} hint={e.what}>
              <Toggle checked={!isAway({ onlyMods, extrasOff }, e.id)} disabled={onlyMods} label={e.name} onChange={(on) => setOne(e.id, on)} />
            </Field>
            {left[e.id] && (
              <p className="extra-left small warning-text">
                {left[e.id]}
                <Button size="sm" variant="ghost" onClick={() => navigate(e.page)}>
                  Open the page
                </Button>
              </p>
            )}
          </div>
        ))}
      </div>
      <p className="faint small">Switching one off takes its page out of the menu. What it put into the game stays until you take it out there.</p>
    </>
  );
}

/** Where something is set up that "Only mods" pauses. */
export function PausedByOnlyMods() {
  const onlyMods = useApp((s) => s.settings.onlyMods);
  const openSettings = useApp((s) => s.openSettings);
  if (!onlyMods) return null;
  return (
    <p className="small warning-text extra-left">
      Paused: DCMM is set to "Only mods".
      <Button size="sm" variant="ghost" onClick={() => openSettings("extras")}>
        Settings &gt; Extras
      </Button>
    </p>
  );
}
