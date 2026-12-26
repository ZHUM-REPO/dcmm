// A mod of another site in the store: the same card as GameBanana's mods have,
// with what such a site knows about them.

import { Calendar, Download, Eye, EyeOff, Loader2 } from "lucide-react";
import { formatDate } from "../lib/format";
import { flipped, itemKey, veilOf } from "../lib/mature";
import { entryOfSite } from "../lib/sites";
import type { NsfwMode, Site, SiteMod } from "../lib/types";
import { useApp } from "../store/app";
import { isUnderWay } from "../store/downloading";
import { activeProfile } from "../store/selectors";
import { Thumb, Toggle } from "./ui";

/** Whether a mod's pictures are veiled. A site that does not say whether a
 *  mod is NSFW gets the careful answer: nobody has looked at its pictures. */
export function useSiteVeil(mod: SiteMod | null, mode?: NsfwMode) {
  const setting = useApp((s) => s.settings.nsfwMode);
  const key = mod ? itemKey("Site", mod.number) : "";
  const choice = useApp((s) => s.nsfwChoices[key]);
  const setNsfwChoice = useApp((s) => s.setNsfwChoice);
  const now = mode ?? setting;
  const mature = !!mod && mod.nsfw !== false;
  return {
    mature,
    hidden: mature && veilOf(now, choice) !== "shown",
    label: mod?.nsfw ? "NSFW" : "NSFW?",
    why: mod?.nsfw ? undefined : "The site does not say whether this is NSFW",
    turn: (show: boolean) => setNsfwChoice(key, flipped(now, show)),
  };
}

export function SiteCard({ site, mod, nsfwMode }: { site: Site; mod: SiteMod; nsfwMode: NsfwMode }) {
  const showSiteMod = useApp((s) => s.showSiteMod);
  const installFromSite = useApp((s) => s.installFromSite);
  const toggleMod = useApp((s) => s.toggleMod);
  const installed = useApp((s) => entryOfSite(s.library.mods, site.key, mod));
  const enabled = useApp((s) => !!installed && activeProfile(s.library).entries.some((e) => e.modId === installed.id && e.enabled));
  const working = useApp((s) => !!s.busy[`site-install:${mod.number}`] || s.downloads.some((d) => mod.fileNumbers.includes(d.fileId) && isUnderWay(d)));
  const toggling = useApp((s) => (installed ? !!s.busy[`mod:${installed.id}`] : false));
  const { mature, hidden, label, why, turn } = useSiteVeil(mod, nsfwMode);
  const open = () => showSiteMod({ key: site.key, id: mod.id });
  const tag = mod.hero ?? mod.category;
  const files = mod.release?.files ?? [];
  const when = mod.updatedAt ?? mod.release?.publishedAt ?? null;
  return (
    <article className="mod-card">
      <div className="mod-card-media">
        <button type="button" className="mod-card-open" aria-label={`Open ${mod.title}`} onClick={open}>
          <Thumb src={mod.images[0] ?? null} alt="" blur={hidden} />
        </button>
        <div className="mod-card-flags">
          {installed && <span className="flag">Installed</span>}
          {!mod.available && (
            <span className="flag flag-warning" title="The site lists it, but does not offer it at the moment">
              Not available
            </span>
          )}
          {mature && !hidden && mod.nsfw && <span className="flag flag-danger">{label}</span>}
        </div>
        {hidden && (
          <div className="mod-card-veil">
            <span className="flag flag-danger" title={why}>
              {label}
            </span>
            <button type="button" className="veil-show" onClick={() => turn(true)}>
              <Eye size={13} aria-hidden /> Show
            </button>
          </div>
        )}
        {mature && !hidden && mod.nsfw && (
          <button type="button" className="veil-hide" aria-label={`Hide the picture of ${mod.title}`} title="Hide this picture" onClick={() => turn(false)}>
            <EyeOff size={13} aria-hidden />
          </button>
        )}
        {tag && !hidden && <span className="mod-card-tag">{tag}</span>}
      </div>

      <div className="mod-card-body">
        <button type="button" className="mod-name" title={mod.title} onClick={open}>
          {mod.title}
        </button>
        <div className="mod-meta truncate">
          <span className="mod-by">{mod.author ? `By ${mod.author}` : "Unknown author"}</span>
          {tag && <span className="mod-meta-tag"> · {tag}</span>}
        </div>
        <div className="mod-card-foot">
          <div className="mod-card-facts">
            {when !== null && (
              <div className="mod-stats" title="Last change, as the site says">
                <span className="mod-date" data-time={when}>
                  <Calendar size={13} aria-hidden /> {formatDate(when)}
                </span>
              </div>
            )}
          </div>
          {installed ? (
            <Toggle checked={enabled} disabled={toggling} label={enabled ? `Disable ${mod.title}` : `Enable ${mod.title}`} onChange={(next) => void toggleMod(installed.id, next)} />
          ) : (
            <button
              type="button"
              className="card-action"
              aria-label={`Install ${mod.title}`}
              title={working ? "Working…" : files.length > 1 ? "Choose from its files" : "Install"}
              disabled={working || !mod.available}
              // With several files, or a mod whose picture is veiled, somebody looks first.
              onClick={() => (files.length === 1 && !hidden ? void installFromSite(site, mod, files) : open())}
            >
              {working ? <Loader2 size={16} className="spin" aria-hidden /> : <Download size={16} aria-hidden />}
            </button>
          )}
        </div>
      </div>
    </article>
  );
}
