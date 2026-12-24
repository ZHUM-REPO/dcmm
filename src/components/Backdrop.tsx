// A picture of the player's own behind the app: the layer itself, and its
// part of Settings > Themes.

import { ImagePlus, Link2, Trash2 } from "lucide-react";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { api } from "../lib/api";
import { BLUR, markBackdrop, scalePicture, STRENGTH, type BackdropOptions } from "../lib/backdrop";
import { useApp } from "../store/app";
import { Button, Field, Toggle } from "./ui";

/**
 * The picture as it is drawn inside a box that clips it. `scale` is the
 * box's size compared with the window, so the small preview blurs as much
 * as the real thing.
 */
function pictureStyle(picture: string, options: BackdropOptions, scale = 1): CSSProperties {
  const blur = options.blur * scale;
  return {
    backgroundImage: `url("${picture}")`,
    opacity: options.strength / 100,
    filter: blur > 0 ? `blur(${blur}px)` : undefined,
    // A blurred picture fades at its edges: it reaches beyond the box.
    inset: `${-2 * blur}px`,
  };
}

/** The picture layer behind everything in the window. */
export function Backdrop() {
  const picture = useApp((s) => s.backdrop);
  const options = useApp((s) => s.backdropOptions);
  useEffect(() => markBackdrop(picture, options), [picture, options]);
  if (!picture) return null;
  return (
    <div className="app-backdrop" aria-hidden>
      <span className="backdrop-picture" style={pictureStyle(picture, options)} />
    </div>
  );
}

/** Settings > Themes > Background picture. */
export function BackdropSettings() {
  const picture = useApp((s) => s.backdrop);
  const options = useApp((s) => s.backdropOptions);
  const setBackdrop = useApp((s) => s.setBackdrop);
  const setOptions = useApp((s) => s.setBackdropOptions);
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const fileInput = useRef<HTMLInputElement>(null);
  const [linking, setLinking] = useState(false);
  const [link, setLink] = useState("");

  const takeFile = async (file: File | undefined) => {
    if (fileInput.current) fileInput.current.value = "";
    if (!file) return;
    await run("backdrop-set", async () => setBackdrop(await scalePicture(file)), "Background picture set");
  };
  const takeLink = async () => {
    const done = await run(
      "backdrop-fetch",
      async () => {
        await setBackdrop(await scalePicture(await api.backgroundFetch(link.trim())));
        return true;
      },
      "Background picture set",
    );
    if (done) {
      setLinking(false);
      setLink("");
    }
  };

  return (
    <section className="backdrop-settings" aria-label="Background picture">
      <h2>Background picture</h2>
      <p className="muted">
        A picture of your own behind the pages, with any theme. DCMM keeps its own copy in its data folder.
      </p>
      <div className="backdrop-row">
        <div className="backdrop-preview" aria-label={picture ? "Your background picture" : "No background picture"} role="img">
          {picture ? <span className="backdrop-picture" style={pictureStyle(picture, options, 0.18)} /> : <span className="faint small">No picture</span>}
        </div>
        <div className="backdrop-actions">
          <div className="row">
            <Button icon={<ImagePlus size={15} aria-hidden />} busy={busy["backdrop-set"]} onClick={() => fileInput.current?.click()}>
              {picture ? "Choose another picture..." : "Choose a picture..."}
            </Button>
            <Button variant="ghost" icon={<Link2 size={15} aria-hidden />} aria-expanded={linking} onClick={() => setLinking(!linking)}>
              From a link
            </Button>
            {picture && (
              <Button variant="ghost" icon={<Trash2 size={15} aria-hidden />} busy={busy["backdrop-clear"]} onClick={() => void run("backdrop-clear", () => setBackdrop(null), "Background picture removed")}>
                Remove
              </Button>
            )}
          </div>
          <input ref={fileInput} type="file" accept="image/*" hidden aria-label="Background picture file" onChange={(e) => void takeFile(e.target.files?.[0])} />
          {linking && (
            <form
              className="backdrop-link"
              onSubmit={(e) => {
                e.preventDefault();
                if (link.trim()) void takeLink();
              }}
            >
              <input className="input" type="url" aria-label="Link to a picture" placeholder="https://..." value={link} onChange={(e) => setLink(e.target.value)} autoFocus />
              <Button type="submit" variant="primary" busy={busy["backdrop-fetch"]} disabled={!link.trim()}>
                Fetch
              </Button>
              <p className="faint small">The link has to lead to the picture itself. DCMM fetches it once and keeps its copy; the site is not asked again.</p>
            </form>
          )}
          <p className="faint small">JPEG, PNG, WebP, GIF, AVIF or BMP. Large pictures are made smaller (2560 pixels at most).</p>
        </div>
      </div>
      {picture && (
        <>
          <Field inline label="Strength" hint="How much of the picture comes through the theme's background.">
            <span className="row backdrop-slider">
              <input
                type="range"
                aria-label="Strength of the background picture"
                min={STRENGTH.min}
                max={STRENGTH.max}
                step={STRENGTH.step}
                value={options.strength}
                onChange={(e) => setOptions({ ...options, strength: Number(e.target.value) })}
              />
              <span className="faint small">{options.strength} %</span>
            </span>
          </Field>
          <Field inline label="Blur" hint="A blurred picture keeps the text in front of it easy to read.">
            <span className="row backdrop-slider">
              <input type="range" aria-label="Blur of the background picture" min={BLUR.min} max={BLUR.max} step={BLUR.step} value={options.blur} onChange={(e) => setOptions({ ...options, blur: Number(e.target.value) })} />
              <span className="faint small">{options.blur} px</span>
            </span>
          </Field>
          <Field inline label="Also behind the sidebar and the bars" hint="The sidebar, the title bar and the status bar let the picture show through.">
            <Toggle checked={options.bars} label="Show the picture behind the sidebar and the bars too" onChange={(bars) => setOptions({ ...options, bars })} />
          </Field>
          <p className="faint small">While a picture is shown, the drawn night-sky pattern is hidden.</p>
        </>
      )}
    </section>
  );
}
