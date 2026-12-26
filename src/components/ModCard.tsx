import { ArrowUpCircle, Bookmark, Calendar, Download, Eye, EyeOff, Heart, Loader2, MessageSquare, ShieldAlert, ShieldCheck } from "lucide-react";
import { useEffect } from "react";
import { api } from "../lib/api";
import { formatCount, formatDate } from "../lib/format";
import { flipped, isMature, veilOf } from "../lib/mature";
import { modNotices } from "../lib/notices";
import { scanWords } from "../lib/scans";
import { dayStart } from "../lib/storeFilter";
import type { GbSummary, NsfwMode } from "../lib/types";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";
import type { Facts } from "../store/state";
import { ListenButton } from "./ListenButton";
import { Button, Thumb, Toggle } from "./ui";

const ACTIVE = ["queued", "downloading", "waiting", "installing"];

interface ModCardProps {
  mod: GbSummary;
  /** In place of the setting, where a page has its own NSFW switch. */
  nsfwMode?: NsfwMode;
  /** Show the number of comments (where the list is ordered by it). */
  showComments?: boolean;
}

/** A GameBanana submission in the store grid. GameBanana's lists say neither
 *  what its virus scan found nor how often a mod was downloaded: the card asks,
 *  and the asks of one page go out together. Until the answer is there the mod
 *  is not shown, and one with a finding only when somebody wants to see it. */
export function ModCard(props: ModCardProps) {
  const { model, id } = props.mod;
  const key = `${model}:${id}`;
  const facts = useApp((s) => s.facts[key]);
  const anyway = useApp((s) => s.shownAnyway[key]);
  const { wantFacts, showAnyway } = useApp.getState();
  useEffect(() => wantFacts(model, id), [wantFacts, model, id]);
  if (!facts) return <article className="card-unknown" aria-busy="true" aria-label="Looking up what GameBanana's scan says about this mod" />;
  if (facts.scan?.state === "found" && !anyway) {
    return (
      <article className="card-unknown card-found">
        <ShieldAlert size={26} aria-hidden />
        <strong>Left out</strong>
        <p className="small muted">{scanWords(facts.scan, true).text}.</p>
        <Button size="sm" variant="ghost" onClick={() => showAnyway(key)}>
          Show it anyway
        </Button>
      </article>
    );
  }
  return <Card {...props} facts={facts} />;
}

/** The picture and the title open the details; the button in the corner
 *  installs it, or, once it is installed, switches it on and off in the active
 *  profile. */
function Card({ mod, nsfwMode: nsfwOverride, showComments = false, facts }: ModCardProps & { facts: Facts }) {
  const showMod = useApp((s) => s.showMod);
  const showAuthor = useApp((s) => s.showAuthor);
  const countsOn = useApp((s) => s.settings.storeDownloadCounts);
  const count = facts.n;
  const scan = facts.scan && scanWords(facts.scan, true);
  const quickInstall = useApp((s) => s.quickInstall);
  const toggleMod = useApp((s) => s.toggleMod);
  const nsfwSetting = useApp((s) => s.settings.nsfwMode);
  const nsfwMode = nsfwOverride ?? nsfwSetting;
  const key = `${mod.model}:${mod.id}`;
  const installed = useApp((s) => s.library.mods.find((m) => m.source.type === "gameBanana" && m.source.itemId === mod.id));
  const enabled = useApp((s) =>
    installed ? activeProfile(s.library).entries.some((e) => e.modId === installed.id && e.enabled) : false,
  );
  const fetching = useApp((s) => !!s.busy[`quick:${key}`]);
  const toggling = useApp((s) => (installed ? !!s.busy[`mod:${installed.id}`] : false));
  const downloading = useApp((s) => {
    const fileId = s.quickQueued[key];
    return fileId !== undefined && s.downloads.some((d) => d.fileId === fileId && ACTIVE.includes(d.status));
  });
  const marked = useApp((s) => s.settings.updateBadges);
  const likelyOn = useApp((s) => s.settings.nsfwLikely);
  const choice = useApp((s) => s.nsfwChoices[key]);
  const setNsfwChoice = useApp((s) => s.setNsfwChoice);
  const favorite = useApp((s) => s.favorites.some((f) => f.model === mod.model && f.id === mod.id));
  const toggleFavorite = useApp((s) => s.toggleFavorite);

  // Marked on GameBanana, or only NSFW by its name.
  const mature = isMature(mod, likelyOn);
  const hidden = mature && veilOf(nsfwMode, choice) !== "shown";
  const label = mod.nsfw ? "NSFW" : "NSFW?";
  const why = mod.nsfw ? undefined : "Not marked on GameBanana, but its name says so";
  const open = () => showMod({ model: mod.model, id: mod.id });
  const working = fetching || downloading;
  const tag = mod.hero ?? mod.category ?? mod.rootCategory;
  const dated = (mod.dateModified || mod.dateAdded) > 0;
  const outdatedDay = useApp((s) => s.settings.outdatedBefore);
  // On a card only what warns: obsolete and outdated. The rest is on the mod's page.
  const warnings = modNotices(mod, dayStart(outdatedDay), Math.floor(Date.now() / 1000)).filter((n) => n.kind === "obsolete" || n.kind === "outdated");

  return (
    <article className="mod-card">
      <div className="mod-card-media">
        <button type="button" className="mod-card-open" aria-label={`Open ${mod.name}`} onClick={open}>
          <Thumb src={mod.thumbnail} alt="" blur={hidden} />
        </button>
        <div className="mod-card-flags">
          {installed && <span className="flag">Installed</span>}
          {scan && scan.tone !== "success" && (
            <span className={`flag flag-${scan.tone}`} title={scan.text}>
              {scan.label}
            </span>
          )}
          {mature && !hidden && (
            <span className="flag flag-danger" title={why}>
              {label}
            </span>
          )}
          {mod.model === "Wip" && mod.devState && (
            <span className="flag" title="How far along the author says this work in progress is">
              {mod.devState}
              {typeof mod.progress === "number" && mod.devState !== "Completed" ? ` · ${mod.progress}%` : ""}
            </span>
          )}
          {warnings.map((n) => (
            <span key={n.kind} className="flag flag-warning" title={n.text}>
              {n.label}
            </span>
          ))}
          {marked && installed?.update && (
            <span className="flag flag-accent">
              <ArrowUpCircle size={12} aria-hidden /> Update available
            </span>
          )}
        </div>
        {/* The top lists say that something is a sound, but not where its clip is. */}
        {!hidden && (mod.audioUrl || (mod.model === "Sound" && !dated)) && (
          <ListenButton id={key} name={mod.name} find={async () => mod.audioUrl ?? (await api.gbDetails(mod.model, mod.id)).audioUrl} />
        )}
        {hidden && (
          <div className="mod-card-veil">
            <span className="flag flag-danger" title={why}>
              {label}
            </span>
            <button type="button" className="veil-show" onClick={() => setNsfwChoice(key, flipped(nsfwMode, true))}>
              <Eye size={13} aria-hidden /> Show
            </button>
          </div>
        )}
        {mature && !hidden && (
          <button type="button" className="veil-hide" aria-label={`Hide the picture of ${mod.name}`} title="Hide this picture" onClick={() => setNsfwChoice(key, flipped(nsfwMode, false))}>
            <EyeOff size={13} aria-hidden />
          </button>
        )}
        {tag && !hidden && <span className="mod-card-tag">{tag}</span>}
        <button
          type="button"
          className={`fav-button${favorite ? " on" : ""}`}
          aria-pressed={favorite}
          aria-label={favorite ? `Remove ${mod.name} from favorites` : `Add ${mod.name} to favorites`}
          title={favorite ? "In your favorites. Click to remove." : "Save to favorites"}
          onClick={() => toggleFavorite(mod)}
        >
          <Bookmark size={14} aria-hidden fill={favorite ? "currentColor" : "none"} />
        </button>
      </div>

      <div className="mod-card-body">
        <button type="button" className="mod-name" title={mod.name} onClick={open}>
          {mod.name}
        </button>
        <div className="mod-meta truncate">
          {mod.author && mod.authorId ? (
            <button type="button" className="mod-by author-link" title={`Everything by ${mod.author}`} onClick={() => showAuthor({ id: mod.authorId as number, name: mod.author as string })}>
              By {mod.author}
            </button>
          ) : (
            <span className="mod-by">{mod.author ? `By ${mod.author}` : "Unknown author"}</span>
          )}
          {tag && <span className="mod-meta-tag"> · {tag}</span>}
        </div>
        <div className="mod-card-foot">
          <div className="mod-card-facts">
            <div className="mod-stats">
              <span title="Likes">
                <Heart size={13} aria-hidden /> {formatCount(mod.likes)}
              </span>
              {/* GameBanana's top lists carry neither views nor dates: nothing is shown in their place. */}
              {(mod.views > 0 || dated) && (
                <span title="Views">
                  <Eye size={13} aria-hidden /> {formatCount(mod.views)}
                </span>
              )}
              {countsOn && count >= 0 && (
                <span className="mod-downloads" title="Downloads">
                  <Download size={13} aria-hidden /> {formatCount(count)}
                </span>
              )}
              {scan?.tone === "success" && (
                <span className="mod-scanned" title={scan.text}>
                  <ShieldCheck size={13} role="img" aria-label={scan.text} />
                </span>
              )}
              {showComments && (
                <span title="Comments">
                  <MessageSquare size={13} aria-hidden /> {formatCount(mod.comments ?? 0)}
                </span>
              )}
            </div>
            {dated && (
              <div className="mod-stats" title="Last change on GameBanana">
                <span className="mod-date" data-time={mod.dateUpdated || mod.dateModified || mod.dateAdded} data-added={mod.dateAdded}>
                  <Calendar size={13} aria-hidden /> {formatDate(mod.dateModified || mod.dateAdded)}
                </span>
              </div>
            )}
          </div>
          {installed ? (
            <Toggle
              checked={enabled}
              disabled={toggling}
              label={enabled ? `Disable ${mod.name}` : `Enable ${mod.name}`}
              onChange={(next) => void toggleMod(installed.id, next)}
            />
          ) : (
            <button
              type="button"
              className="card-action"
              aria-label={`Install ${mod.name}`}
              title={working ? "Working…" : "Install"}
              disabled={working || !mod.hasFiles || facts.scan?.state === "found"}
              onClick={() => void quickInstall(mod)}
            >
              {working ? <Loader2 size={16} className="spin" aria-hidden /> : <Download size={16} aria-hidden />}
            </button>
          )}
        </div>
      </div>
    </article>
  );
}
