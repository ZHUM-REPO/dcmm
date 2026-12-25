// Settings > Match data: whether deadlock-api.com, where the Stats pages get
// their numbers from, is helped to read matches, and with what.

import { Search } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { plural, timeAgo } from "../lib/format";
import { logger } from "../lib/log";
import type { MatchData } from "../lib/types";
import { useApp } from "../store/app";
import { SteamAccountPart } from "./SteamAccountPart";
import { Button, Field, Toggle } from "./ui";

function summary(state: MatchData): string {
  if (state.total > 0) return `${plural(state.total, "match", "matches")} shared so far${state.sent ? `, the last ${timeAgo(state.sent)}` : ""}.`;
  if (!state.cache) return "Steam has not kept anything of the game on this PC yet.";
  return state.looked ? "Nothing found yet. Steam keeps something when you open a match or a replay in Deadlock." : "Not looked yet.";
}

export function MatchDataPart() {
  const on = useApp((s) => s.settings.shareMatches);
  const saveSettings = useApp((s) => s.saveSettings);
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy["match-data"]);
  const [state, setState] = useState<MatchData | null>(null);
  useEffect(() => {
    let left = false;
    void api.matchDataState().then((now) => !left && setState(now), () => null);
    return () => {
      left = true;
    };
  }, []);

  const look = async () => {
    const now = await run("match-data", () => api.matchDataLook());
    if (now) setState(now);
  };
  const change = async (shareMatches: boolean) => {
    logger.info(`match data: sharing switched ${shareMatches ? "on" : "off"}`);
    if ((await saveSettings({ shareMatches })) && shareMatches) await look();
  };

  return (
    <>
      <Field
        inline
        label="Share match data"
        hint={
          <>
            The numbers on the Stats pages come from deadlock-api.com, a free service by players. It can read a match only when somebody gives it the key, and with yours your own matches get complete details here. When you open a match or a
            replay in Deadlock, Steam keeps such a key in its download cache: DCMM looks for it when DCMM opens and when Deadlock closes. It sends the number of the match and the key, and after a match it asks the service to look for it.
            Nothing about you, your account or your PC is sent, and nothing else in the cache is used.
          </>
        }
      >
        <Toggle checked={on} label="Share match data" onChange={(next) => void change(next)} />
      </Field>
      {on && state && (
        <div className="row wrap">
          <span className="muted small grow" role="status">
            {summary(state)}
          </span>
          <Button size="sm" icon={<Search size={14} aria-hidden />} busy={busy} onClick={() => void look()}>
            Look now
          </Button>
        </div>
      )}
      <SteamAccountPart offered={on} onSignedIn={() => void look()} />
    </>
  );
}
