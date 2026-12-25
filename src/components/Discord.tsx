// Settings > Discord: whether friends see what you play, and what of it.

import { useEffect, useState } from "react";
import { api, EVENTS, on } from "../lib/api";
import type { DiscordSettings, DiscordStatus } from "../lib/types";
import { useApp } from "../store/app";
import { DiscordSetupEditor } from "./DiscordSetup";
import { Button, Field, Notice, Toggle } from "./ui";

export function DiscordPart() {
  const settings = useApp((s) => s.settings.discord);
  const launch = useApp((s) => s.settings.launch);
  const saveSettings = useApp((s) => s.saveSettings);
  const [status, setStatus] = useState<DiscordStatus | null>(null);
  useEffect(() => {
    let left = false;
    void api.discordStatus().then((now) => !left && setStatus(now), () => null);
    const off = on<DiscordStatus>(EVENTS.discord, setStatus);
    return () => {
      left = true;
      void off.then((stop) => stop());
    };
  }, []);
  const save = (change: Partial<DiscordSettings>) => saveSettings((now) => ({ discord: { ...now.discord, ...change } }));

  return (
    <>
      <Field
        inline
        label="Show what you play in Discord"
        hint={'Your friends see it under your name: where you are in Deadlock, your hero, and how many mods are on. It goes to the Discord app on this PC only. In Discord, "Share your detected activities with others" has to be on.'}
      >
        <Toggle checked={settings.enabled} label="Show what you play in Discord" onChange={(enabled) => void save({ enabled })} />
      </Field>
      {settings.enabled && (
        <p className="muted small discord-state" role="status">
          {status?.state === "connected" ? (
            <>
              <span className="dot-ok" aria-hidden /> Connected{status.user ? ` as ${status.user}` : ""}.{" "}
              {status.shown?.top ? `Right now it says "${status.shown.top}".` : "Nothing is shown right now."}
            </>
          ) : (
            "Waiting for the Discord app. It has to run on this PC; the one in the browser cannot show this."
          )}
        </p>
      )}
      {settings.enabled && status?.refused && (
        <Notice tone="warning">
          Discord did not take the last change: {status.refused}. Your friends see what was there before. A picture or a button with an address that Discord does not accept is the usual reason.
        </Notice>
      )}
      {settings.enabled && !launch.consoleLog && (
        <Notice
          tone="info"
          actions={
            <Button size="sm" onClick={() => void saveSettings((now) => ({ launch: { ...now.launch, consoleLog: true } }))}>
              Switch it on
            </Button>
          }
        >
          Where you are in the game, and your hero, are read from Deadlock's console log. The launch option for it is off, so only "Playing Deadlock" can be shown.
        </Notice>
      )}
      <Field inline label="Say which hero you play">
        <Toggle checked={settings.hero} label="Say which hero you play" onChange={(hero) => void save({ hero })} />
      </Field>
      <Field inline label="Say how many mods are on">
        <Toggle checked={settings.mods} label="Say how many mods are on" onChange={(mods) => void save({ mods })} />
      </Field>
      <Field inline label="Say how large your party is" hint="In the hideout and while you look for a match.">
        <Toggle checked={settings.party} label="Say how large your party is" onChange={(party) => void save({ party })} />
      </Field>
      <Field inline label="Also while only DCMM is open" hint="Off: nothing is shown until Deadlock runs.">
        <Toggle checked={settings.manager} label="Also while only DCMM is open" onChange={(manager) => void save({ manager })} />
      </Field>
      <DiscordSetupEditor settings={settings} onSave={save} />
    </>
  );
}
