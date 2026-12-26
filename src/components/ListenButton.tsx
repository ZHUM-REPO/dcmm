// Plays the sound clip a mod's page has, right where the mod is listed.

import { Loader2, Pause, Play } from "lucide-react";
import { type CSSProperties, useEffect } from "react";
import { api } from "../lib/api";
import { clipTime, stopClip, toggleClip, useClip } from "../lib/clips";
import type { InstalledMod } from "../lib/types";
import { useApp } from "../store/app";

interface Props {
  /** Which mod it is ("Sound:123"). */
  id: string;
  name: string;
  /** Where the clip is, or null when the page has none. */
  find: () => Promise<string | null>;
  /** With the word beside it while nothing plays. */
  worded?: boolean;
}

export function ListenButton({ id, name, find, worded }: Props) {
  // Only the card whose clip plays is drawn again as it goes on.
  const clip = useClip((c) => (c.key === id ? c : null));
  const toast = useApp((s) => s.toast);
  // A card that goes away takes its sound with it.
  useEffect(() => () => stopClip(id), [id]);
  const playing = clip?.state === "playing";
  const play = () =>
    toggleClip(id, find).catch((error: unknown) => {
      const why = error instanceof Error ? error.message : ((error as { message?: string })?.message ?? String(error));
      toast("error", `The sound of "${name}" cannot be played: ${why}`);
    });
  return (
    <button
      type="button"
      className={`listen${clip ? " on" : ""}`}
      aria-label={playing ? `Pause ${name}` : `Listen to ${name}`}
      title={playing ? "Pause" : "Listen"}
      disabled={clip?.state === "loading"}
      style={{ "--played": clip && clip.length > 0 ? `${Math.min(100, (clip.at / clip.length) * 100)}%` : "0%" } as CSSProperties}
      onClick={() => void play()}
    >
      {clip?.state === "loading" ? <Loader2 size={15} className="spin" aria-hidden /> : playing ? <Pause size={15} aria-hidden /> : <Play size={15} aria-hidden />}
      {clip && clip.length > 0 ? (
        <span className="listen-time">
          {clipTime(clip.at)} / {clipTime(clip.length)}
        </span>
      ) : (
        worded && <span>Listen</span>
      )}
    </button>
  );
}

/** For a sound mod of the library: the clip on its GameBanana page. */
export function LibraryClip({ mod }: { mod: InstalledMod }) {
  const { source } = mod;
  if (mod.kind !== "sound" || source.type !== "gameBanana") return null;
  return <ListenButton id={mod.id} name={mod.name} find={async () => (await api.gbDetails(source.model, source.itemId)).audioUrl} />;
}
