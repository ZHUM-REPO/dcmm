// "Play this map" on a map mod's page, and what friends need to join it.

import { Copy, Map as MapIcon, Play } from "lucide-react";
import { useState } from "react";
import { api, copyText } from "../lib/api";
import { useAsync } from "../lib/hooks";
import type { InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";
import type { LaunchMap } from "../store/state";
import { Button, Field, Notice } from "./ui";

/** What the console's `map` command takes; the shell checks it again. */
const MAP_NAME = /^[A-Za-z0-9_-]{1,64}$/;

/** A command for the game's console, with a button that copies it. */
export function ConsoleCommand({ command, label = "Copy command" }: { command: string; label?: string }) {
  const toast = useApp((s) => s.toast);
  return (
    <span className="console-command">
      <code>{command}</code>
      <Button
        size="sm"
        variant="ghost"
        icon={<Copy size={14} aria-hidden />}
        aria-label={label}
        title={label}
        onClick={() =>
          void copyText(command).then((ok) => toast(ok ? "success" : "error", ok ? "Copied. Paste it into the console with Ctrl+V." : "Could not copy to the clipboard"))
        }
      />
    </span>
  );
}

/** The page of the mod a map comes from, for friends who need it too. */
const pageOf = (mod: InstalledMod): string | null => (mod.source.type === "gameBanana" ? mod.source.profileUrl : null);

export function PlayMap({ mod }: { mod: InstalledMod }) {
  const launch = useApp((s) => s.launch);
  const toggleMod = useApp((s) => s.toggleMod);
  const running = useApp((s) => s.gameRunning);
  const enabled = useApp((s) => activeProfile(s.library).entries.some((e) => e.modId === mod.id && e.enabled));
  // Which VPKs are switched on decides which maps there are.
  const maps = useAsync(() => api.modMaps(mod.id), [mod.id, mod.units.map((u) => u.enabled).join()], "maps of a mod");
  const [typed, setTyped] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  if (!maps.data) return maps.error ? <Notice tone="warning">The maps of this mod could not be read: {maps.error}</Notice> : null;

  const known = maps.data;
  const name = known.length > 0 ? (picked && known.includes(picked) ? picked : known[0]) : typed.trim();
  const valid = MAP_NAME.test(name);
  const play = async () => {
    if (!enabled) {
      await toggleMod(mod.id, true);
      if (!activeProfile(useApp.getState().library).entries.some((e) => e.modId === mod.id && e.enabled)) return;
    }
    await launch(true, { name, page: pageOf(mod) });
  };

  return (
    <section className="play-map" aria-label="Play this map">
      <h3>
        <MapIcon size={15} aria-hidden /> Play this map
      </h3>
      <div className="row wrap play-map-line">
        {known.length === 1 ? (
          <strong className="mono">{known[0]}</strong>
        ) : known.length > 1 ? (
          <select className="input" aria-label="Map" value={name} onChange={(e) => setPicked(e.target.value)}>
            {known.map((m) => (
              <option key={m} value={m}>
                {m}
              </option>
            ))}
          </select>
        ) : (
          <Field label="Name of the map" hint="No map file was found in this mod. Its author's description may name the map.">
            <input className="input mono" value={typed} maxLength={64} placeholder="street_test" spellCheck={false} onChange={(e) => setTyped(e.target.value)} />
          </Field>
        )}
        <Button
          variant="primary"
          icon={<Play size={14} aria-hidden />}
          disabled={!valid || running}
          title={running ? "Close Deadlock first, or open the map from its console" : undefined}
          onClick={() => void play()}
        >
          {enabled ? "Launch map" : "Enable and launch map"}
        </Button>
      </div>
      {known.length === 0 && typed.trim() !== "" && !valid && <p className="bad small">Use letters, numbers, - and _ only.</p>}
      <p className="muted small">
        Deadlock starts with your mods and opens the map; then DCMM shows what friends type to join you. In a game that is already open, press F7 for the console
        {valid ? (
          <>
            {" "}
            and type <ConsoleCommand command={`map ${name}`} />
          </>
        ) : (
          " and use the map command."
        )}
      </p>
    </section>
  );
}

/** In the launch dialog, once the game's server has an address. */
export function InviteFriends({ map }: { map: LaunchMap & { connect: string } }) {
  const toast = useApp((s) => s.toast);
  const message = [
    `Join me on the Deadlock map ${map.name}:`,
    map.page ? `1. Get the map and switch it on: ${map.page}` : "1. You need the same map mod, switched on.",
    "2. Open Deadlock and press F7 for the console (Deadlock's settings have a switch for it).",
    `3. Paste this and press Enter: ${map.connect}`,
  ].join("\n");
  return (
    <div className="invite-friends">
      <strong>Invite friends</strong>
      <p className="muted small">They need the same map, then press F7 in Deadlock and paste this into the console:</p>
      <ConsoleCommand command={map.connect} />
      <Button
        size="sm"
        icon={<Copy size={14} aria-hidden />}
        onClick={() => void copyText(message).then((ok) => toast(ok ? "success" : "error", ok ? "Invitation copied: paste it into a chat." : "Could not copy to the clipboard"))}
      >
        Copy invitation
      </Button>
    </div>
  );
}
