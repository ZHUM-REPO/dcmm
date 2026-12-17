import { ExternalLink, Play } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { logger } from "../lib/log";
import type { GbVideo } from "../lib/types";

/** The player's address. Only ids the core accepted (`parse_video`) get here. */
export function playerUrl(video: GbVideo): string {
  if (video.provider === "youtube") return `https://www.youtube-nocookie.com/embed/${encodeURIComponent(video.id)}?autoplay=1&rel=0`;
  const params = new URLSearchParams();
  // Vimeo wants the key of an unlisted video before anything else.
  if (video.hash) params.set("h", video.hash);
  params.set("autoplay", "1");
  params.set("dnt", "1");
  return `https://player.vimeo.com/video/${encodeURIComponent(video.id)}?${params}`;
}

/** YouTube's still picture of a video; Vimeo has none without asking its API. */
export function videoStill(video: GbVideo): string | null {
  return video.provider === "youtube" ? `https://i.ytimg.com/vi/${encodeURIComponent(video.id)}/hqdefault.jpg` : null;
}

export const providerName = (video: GbVideo) => (video.provider === "youtube" ? "YouTube" : "Vimeo");

// The player can play, go full screen and keep its own cookies, but it cannot
// open windows or take DCMM's own window somewhere else.
const SANDBOX = "allow-scripts allow-same-origin allow-presentation";
const ALLOW = "autoplay; encrypted-media; picture-in-picture; fullscreen";

/** Click to play. Until the button is pressed nothing but YouTube's still
 *  picture is loaded from YouTube or Vimeo. */
export function VideoPlayer({ video, title }: { video: GbVideo; title: string }) {
  const [playing, setPlaying] = useState(false);
  // Another video of the same gallery starts stopped.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the video is the trigger
  useEffect(() => setPlaying(false), [video.provider, video.id]);
  const still = videoStill(video);
  return (
    <div className="video-player">
      {playing ? (
        <iframe
          className="video-frame"
          src={playerUrl(video)}
          title={`${title}: video`}
          sandbox={SANDBOX}
          allow={ALLOW}
          allowFullScreen
          referrerPolicy="strict-origin-when-cross-origin"
        />
      ) : (
        <button
          type="button"
          className="video-start"
          aria-label={`Play the video of ${title}`}
          onClick={() => {
            logger.info(`playing the ${providerName(video)} video ${video.id} of "${title}"`);
            setPlaying(true);
          }}
        >
          {still ? <img src={still} alt="" /> : <span className="video-provider">{providerName(video)}</span>}
          <span className="video-play" aria-hidden>
            <Play size={26} />
          </span>
        </button>
      )}
      <button type="button" className="link video-open" onClick={() => void api.openExternal(video.url).catch((e: Error) => logger.warn("could not open the video", e))}>
        Open on {providerName(video)} <ExternalLink size={12} aria-hidden />
      </button>
    </div>
  );
}
