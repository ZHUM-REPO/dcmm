import { Copy, Download } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Segmented } from "../components/ui";
import { api, pickPicturePath } from "../lib/api";
import { logger } from "../lib/log";
import type { Hero, WrappedStory, WrappedYear } from "../lib/types";
import { useApp } from "../store/app";
import { drawPicture, toPng, type PictureShape } from "./picture";

/** The last chapter: the picture of the year, to save or copy. */
export function SharePicture({ story, year, hero }: { story: WrappedStory; year: WrappedYear; hero: Hero | undefined }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [shape, setShape] = useState<PictureShape>("wide");
  const [ready, setReady] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy.picture ?? false);

  useEffect(() => {
    const target = canvas.current;
    if (!target) return;
    let current = true;
    setReady(false);
    setProblem(null);
    // Drawn aside first: switching shapes quickly never mixes two pictures.
    const aside = document.createElement("canvas");
    drawPicture(aside, shape, story, year, hero)
      .then(() => {
        if (!current) return;
        target.width = aside.width;
        target.height = aside.height;
        target.getContext("2d")?.drawImage(aside, 0, 0);
        setReady(true);
      })
      .catch((e: unknown) => {
        logger.error("wrapped: the picture could not be drawn", e);
        if (current) setProblem(e instanceof Error ? e.message : String(e));
      });
    return () => {
      current = false;
    };
  }, [shape, story, year, hero]);

  const save = async () => {
    const target = canvas.current;
    if (!target) return;
    const path = await pickPicturePath(`Deadlock Wrapped ${year.year}.png`);
    if (!path) return;
    await run(
      "picture",
      async () => {
        const bytes = new Uint8Array(await (await toPng(target)).arrayBuffer());
        return api.savePicture(path, Array.from(bytes));
      },
      "Picture saved",
    );
  };
  const copy = async () => {
    const target = canvas.current;
    if (!target) return;
    await run(
      "picture",
      async () => {
        await navigator.clipboard.write([new ClipboardItem({ "image/png": toPng(target) })]);
        logger.info("wrapped: the picture was copied");
        return true;
      },
      "Picture copied: paste it anywhere",
    );
  };

  return (
    <div className="wr-picture">
      <div className={`picture-frame ${shape}`}>
        <canvas ref={canvas} role="img" aria-label={`Your ${year.year} as a picture`} className={ready ? "ready" : undefined} />
      </div>
      <div className="picture-side">
        <p className="wr-kicker">Keep it</p>
        <h2 className="wr-heading">{story.complete ? `That was your ${year.year}.` : `That is your ${year.year} so far.`}</h2>
        {problem ? <p className="wr-note">The picture could not be made: {problem}</p> : <p className="wr-note">Save it as a picture, or copy it and paste it into a chat.</p>}
        <Segmented
          label="Shape"
          value={shape}
          onChange={setShape}
          options={[
            { value: "wide", label: "Wide" },
            { value: "tall", label: "Tall" },
          ]}
        />
        <div className="picture-buttons">
          <button type="button" className="wr-button strong" disabled={!ready || busy} onClick={() => void save()}>
            <Download size={16} aria-hidden /> Save picture
          </button>
          <button type="button" className="wr-button" disabled={!ready || busy} onClick={() => void copy()}>
            <Copy size={16} aria-hidden /> Copy
          </button>
        </div>
      </div>
    </div>
  );
}
