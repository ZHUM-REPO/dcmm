import { Archive, ArrowUpCircle, Bookmark, CircleCheck, Download, ExternalLink, Eye, HandCoins, Heart, Play, PlayCircle, RotateCcw } from "lucide-react";
import { stopClip } from "../lib/clips";
import { readPreviewVolume, savePreviewVolume } from "../lib/motion";
import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { countOf, formatBytes, formatDate, versionLabel } from "../lib/format";
import { buildDownloadRequest } from "../lib/install";
import { logger } from "../lib/log";
import { flipped, isMature, itemKey, veilOf } from "../lib/mature";
import { entryOfPage, fileInUse, holderOf, updatedBy } from "../lib/modFiles";
import { modNotices } from "../lib/notices";
import { scanWords } from "../lib/scans";
import { dayStart } from "../lib/storeFilter";
import type { GbDetails, GbRequirement, GbVideo, RemoteFile } from "../lib/types";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";
import { ModPageTabs } from "./ModPageTabs";
import { ReportsLine } from "./ModReports";
import { ScanLine } from "./ScanLine";
import { VideoPlayer, providerName, videoStill } from "./VideoPlayer";
import { Badge, Button, Empty, Modal, Notice, Spinner, Thumb } from "./ui";

/** Details of a GameBanana submission with its files. Nothing is downloaded
 *  until the user presses Install on a file. */
export function GbModModal() {
  const target = useApp((s) => s.openMod);
  const close = useApp((s) => s.showMod);
  const library = useApp((s) => s.library);
  const downloads = useApp((s) => s.downloads);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);
  const outdatedDay = useApp((s) => s.settings.outdatedBefore);
  const toggleFavorite = useApp((s) => s.toggleFavorite);
  const showAuthor = useApp((s) => s.showAuthor);
  const favorite = useApp((s) => !!target && s.favorites.some((f) => f.model === target.model && f.id === target.id));
  const queueDownload = useApp((s) => s.queueDownload);
  const queueDownloads = useApp((s) => s.queueDownloads);
  const resumeDownload = useApp((s) => s.resumeDownload);
  const showInstalled = useApp((s) => s.showInstalled);
  const rarSupported = useApp((s) => s.boot?.rarSupported ?? true);

  const [loaded, setDetails] = useState<GbDetails | null>(null);
  // What was loaded last is shown only while it is the mod that was asked
  // for: without this, opening another mod showed the previous one for a
  // moment, until the request for the new one had started.
  const details = loaded && target && loaded.id === target.id && loaded.model === target.model ? loaded : null;
  const [error, setError] = useState<string | null>(null);
  // Bumped by "Try again" to run the request once more.
  const [attempt, setAttempt] = useState(0);
  const [image, setImage] = useState(0);
  const likelyOn = useApp((s) => s.settings.nsfwLikely);
  const nsfwChoices = useApp((s) => s.nsfwChoices);
  const setNsfwChoice = useApp((s) => s.setNsfwChoice);
  const [showArchived, setShowArchived] = useState(false);
  // Files ticked for "Download selected" (ids).
  const [picked, setPicked] = useState<number[]>([]);
  const loadVotes = useApp((s) => s.loadVotes);

  useEffect(() => {
    if (!target) return;
    let cancelled = false;
    setDetails(null);
    setError(null);
    setImage(0);
    setShowArchived(false);
    setPicked([]);
    api
      .gbDetails(target.model, target.id)
      .then((d) => {
        if (cancelled) return;
        setDetails(d);
        void loadVotes(d.files.map((f) => f.id));
      })
      .catch((e: Error) => {
        logger.warn(`could not load ${target.model} #${target.id}`, e);
        if (!cancelled) setError(e.message);
      });
    return () => {
      cancelled = true;
    };
  }, [target, attempt, loadVotes]);

  if (!target) return null;

  // A page is one library entry: the files downloaded from it are its files.
  const entry = details ? entryOfPage(library.mods, details.model, details.id) : undefined;
  const installedFor = (file: RemoteFile) => holderOf(library.mods, file.id);
  const updateTargetFor = (file: RemoteFile) => updatedBy(library.mods, file.id);
  const downloadFor = (file: RemoteFile) =>
    downloads.find((d) => d.fileId === file.id && ["queued", "downloading", "paused", "waiting", "installing"].includes(d.status));

  /** Downloads a file: as a new mod, into the entry the library has for this
   *  page, or (with `replace`) in place of the file it updates. */
  const install = (file: RemoteFile, replace: { modId: string; fileKey: string } | null = null) => {
    if (!details) return;
    void queueDownload(buildDownloadRequest(details, file, replace));
  };

  /** A file that can be ticked, and one of "Download all": not installed, not on its way, readable. */
  const pickable = (file: RemoteFile) => !details?.otherGame && file.scan.state !== "found" && !installedFor(file) && !downloadFor(file) && (rarSupported || !/\.rar$/i.test(file.name));

  /** Downloads the ticked files, or every file of the list when none is ticked. */
  const downloadPicked = () => {
    if (!details) return;
    const ids = pickedFiles.length > 0 ? pickedFiles.map((f) => f.id) : choices.map((f) => f.id);
    const files = details.files.filter((f) => ids.includes(f.id) && pickable(f));
    if (files.length === 0) return;
    // Several files of one mod end up in one library entry, as its files.
    const requests = files.map((file) => {
      const updates = updateTargetFor(file);
      return buildDownloadRequest(details, file, updates ? { modId: updates.mod.id, fileKey: updates.file.key } : null);
    });
    // Variants of a mod that is new here: the first one ticked is the one in
    // use, whichever file arrives first.
    if (!entry && requests.length > 1) requests[0].useAfter = true;
    setPicked([]);
    if (requests.length === 1) void queueDownload(requests[0]);
    else void queueDownloads(requests, details.name);
  };

  // Videos that do not play in the gallery (another site) open in the browser.
  const elsewhere = details ? details.videos.filter((url) => !details.embeds.some((e) => e.url === url)) : [];

  /** Whether something this mod needs is installed, and switched on in the active profile. */
  const requirementState = (need: GbRequirement): "on" | "off" | "missing" | "unknown" => {
    if (need.itemId === null) return "unknown";
    const mod = library.mods.find((m) => m.source.type === "gameBanana" && m.source.itemId === need.itemId);
    if (!mod) return "missing";
    return activeProfile(library).entries.some((e) => e.modId === mod.id && e.enabled) ? "on" : "off";
  };

  const live = details?.files.filter((f) => !f.archived) ?? [];
  const archived = details?.files.filter((f) => f.archived) ?? [];
  const matureKey = details ? itemKey(details.model, details.id) : "";
  const hidden = !!details && isMature(details, likelyOn) && veilOf(nsfwMode, nsfwChoices[matureKey]) !== "shown";
  // Tick boxes appear when at least two files could be downloaded together.
  const choices = [...live, ...(showArchived ? archived : [])].filter(pickable);
  const choosing = choices.length >= 2;
  const pickedFiles = choices.filter((f) => picked.includes(f.id));
  const pickedSize = pickedFiles.reduce((n, f) => n + f.size, 0);

  const fileRow = (file: RemoteFile) => {
    const installed = installedFor(file);
    const updates = updateTargetFor(file);
    const active = downloadFor(file);
    const isRar = /\.rar$/i.test(file.name);
    const tick = choosing && pickable(file);
    return (
      <li key={file.id} className={`file-row${file.archived ? " archived" : ""}${tick ? " pickable" : ""}`}>
        {choosing && (
          <input
            type="checkbox"
            className="file-pick"
            aria-label={`Select ${file.name}`}
            disabled={!tick}
            checked={tick && picked.includes(file.id)}
            onChange={(e) => {
              const on = e.target.checked;
              setPicked((p) => (on ? [...p, file.id] : p.filter((id) => id !== file.id)));
            }}
          />
        )}
        <div className="grow">
          <div className="file-name">{file.name}</div>
          <div className="faint small">
            {formatBytes(file.size)} · {formatDate(file.dateAdded)} · {countOf(file.downloads, "download")}
            {file.archived && " · archived"} · <ScanLine scan={file.scan} />
          </div>
          {details && <ReportsLine about={{ file: file.id, model: details.model, itemId: details.id, modName: details.name, fileName: file.name }} />}
          {file.description && <div className="muted small">{file.description}</div>}
          {isRar && !rarSupported && (
            <div className="small" style={{ color: "var(--warning)" }}>
              This build cannot open .rar files. Extract it yourself and add the .vpk in the Mods Library.
            </div>
          )}
        </div>
        {active?.status === "paused" ? (
          <Button
            size="sm"
            variant="primary"
            icon={<Play size={14} aria-hidden />}
            title="Continue the download where it stopped"
            onClick={() => void resumeDownload(active.id)}
          >
            Resume ({active.total > 0 ? Math.floor((active.received / active.total) * 100) : 0}%)
          </Button>
        ) : active ? (
          <Button size="sm" busy disabled>
            {active.status === "installing" ? "Installing" : active.status === "waiting" ? "Waiting for Deadlock to close" : "Downloading"}
          </Button>
        ) : installed ? (
          <>
            {installed.mod.files.length > 1 && !fileInUse(installed.mod, installed.file.key) ? (
              <Badge title="This file is in your mod, switched off: another of its files is in use. The mod's page in the Mods Library switches between them.">
                <CircleCheck size={12} aria-hidden /> Installed, not in use
              </Badge>
            ) : (
              <Badge tone="success">
                <CircleCheck size={12} aria-hidden /> {installed.mod.files.length > 1 ? "Installed, in use" : "Installed"}
              </Badge>
            )}
            <Button
              size="sm"
              variant="ghost"
              icon={<RotateCcw size={14} aria-hidden />}
              title="Download and install this file again"
              onClick={() => install(file, { modId: installed.mod.id, fileKey: installed.file.key })}
            >
              Reinstall
            </Button>
          </>
        ) : file.scan.state === "found" ? (
          <Badge tone="danger" title={`${scanWords(file.scan).text}. DCMM does not download it.`}>
            Not downloaded
          </Badge>
        ) : details?.otherGame ? null : updates ? (
          <Button size="sm" variant="primary" icon={<ArrowUpCircle size={14} aria-hidden />} onClick={() => install(file, { modId: updates.mod.id, fileKey: updates.file.key })}>
            Update
          </Button>
        ) : (
          <Button
            size="sm"
            variant="primary"
            icon={<Download size={14} aria-hidden />}
            title={entry ? `Adds this file to "${entry.name}" in your library` : undefined}
            onClick={() => install(file)}
          >
            {entry ? "Add to mod" : "Install"}
          </Button>
        )}
      </li>
    );
  };

  return (
    <Modal
      size="xl"
      title={details?.name ?? (error ? `${target.model} #${target.id}` : "Loading…")}
      onClose={() => close(null)}
    >
      {error ? (
        <Empty
          title="Could not load this mod"
          actions={
            <>
              <Button variant="primary" onClick={() => setAttempt((n) => n + 1)}>
                Try again
              </Button>
              <Button onClick={() => close(null)}>Close</Button>
            </>
          }
        >
          {error}
        </Empty>
      ) : !details ? (
        <Spinner label="Loading from GameBanana…" />
      ) : (
        <div className="gb-details">
          <div className="gb-media">
            {(() => {
              // Pictures first, then the videos DCMM can play here.
              const media: ({ kind: "image"; src: string } | { kind: "video"; video: GbVideo })[] = [
                ...details.images.slice(0, 8).map((src) => ({ kind: "image" as const, src })),
                ...details.embeds.slice(0, 4).map((video) => ({ kind: "video" as const, video })),
              ];
              const current = media[Math.min(image, Math.max(0, media.length - 1))];
              // A sound without a picture: only its player.
              if (!current && !details.thumbnail && details.audioUrl) return null;
              return (
                <>
                  <div className="gb-main-image">
                    {current?.kind === "video" && !hidden ? (
                      <VideoPlayer key={`${current.video.provider}:${current.video.id}`} video={current.video} title={details.name} />
                    ) : (
                      <>
                        <Thumb src={current?.kind === "image" ? current.src : current?.kind === "video" ? (videoStill(current.video) ?? details.thumbnail) : details.thumbnail} alt={details.name} blur={hidden} />
                        {hidden && (
                          <button type="button" className="reveal" onClick={() => setNsfwChoice(matureKey, flipped(nsfwMode, true))}>
                            Mature content · click to show
                          </button>
                        )}
                      </>
                    )}
                  </div>
                  {media.length > 1 && (
                    <div className="gb-thumbs">
                      {media.map((item, index) =>
                        item.kind === "image" ? (
                          <button key={item.src} type="button" className={index === image ? "active" : ""} aria-label={`Image ${index + 1}`} onClick={() => setImage(index)}>
                            <Thumb src={item.src} alt="" blur={hidden} />
                          </button>
                        ) : (
                          <button
                            key={`${item.video.provider}:${item.video.id}`}
                            type="button"
                            className={`video-tile${index === image ? " active" : ""}`}
                            aria-label={`Video on ${providerName(item.video)}`}
                            title={`Video on ${providerName(item.video)}`}
                            onClick={() => setImage(index)}
                          >
                            {videoStill(item.video) ? <Thumb src={videoStill(item.video) as string} alt="" blur={hidden} /> : <span className="video-provider">{providerName(item.video)}</span>}
                            <span className="video-tile-play" aria-hidden>
                              <PlayCircle size={20} />
                            </span>
                          </button>
                        ),
                      )}
                    </div>
                  )}
                </>
              );
            })()}
            {details.audioUrl && (
              // biome-ignore lint/a11y/useMediaCaption: sound effect preview
              <audio
                className="gb-audio"
                controls
                preload="none"
                src={details.audioUrl}
                // Previews start at the volume from Settings > Mods Store; changing it here changes the setting.
                ref={(player) => {
                  if (player) player.volume = readPreviewVolume() / 100;
                }}
                onVolumeChange={(e) => savePreviewVolume(e.currentTarget.volume * 100)}
                onPlay={() => stopClip()}
              />
            )}
          </div>

          <div className="gb-info">
            <div className="row wrap">
              {details.rootCategory && <Badge>{details.rootCategory}</Badge>}
              {details.hero ? <Badge tone="accent">{details.hero}</Badge> : details.category && <Badge>{details.category}</Badge>}
              {details.version && <Badge>{versionLabel(details.version)}</Badge>}
              {details.nsfw && <Badge tone="danger">NSFW</Badge>}
              {!details.nsfw && likelyOn && details.nsfwLikely && (
                <Badge tone="warning" title="Not marked on GameBanana, but its name says so">
                  NSFW?
                </Badge>
              )}
              {details.model === "Wip" && details.devState && (
                <Badge tone="info">
                  {details.devState}
                  {typeof details.progress === "number" && details.devState !== "Completed" ? ` · ${details.progress}%` : ""}
                </Badge>
              )}
            </div>
            <div className="muted">
              {details.author && details.authorId ? (
                <>
                  by{" "}
                  <button type="button" className="author-link" title={`Everything by ${details.author}`} onClick={() => showAuthor({ id: details.authorId as number, name: details.author as string })}>
                    {details.author}
                  </button>
                </>
              ) : details.author ? (
                `by ${details.author}`
              ) : (
                "Unknown author"
              )}{" "}
              · added {formatDate(details.dateAdded)}
              {details.dateModified > details.dateAdded && ` · updated ${formatDate(details.dateModified)}`}
            </div>
            <div className="mod-stats">
              <span>
                <Heart size={14} aria-hidden /> {countOf(details.likes, "like")}
              </span>
              <span>
                <Eye size={14} aria-hidden /> {countOf(details.views, "view")}
              </span>
              <span>
                <Download size={14} aria-hidden /> {countOf(details.downloads, "download")}
              </span>
            </div>
            <div>
              <Button
                size="sm"
                variant="ghost"
                icon={<ExternalLink size={14} aria-hidden />}
                onClick={() => void api.openExternal(details.profileUrl)}
              >
                Open on GameBanana
              </Button>
              {(favorite || !details.otherGame) && (
                <Button
                  size="sm"
                  variant="ghost"
                  aria-pressed={favorite}
                  icon={<Bookmark size={14} aria-hidden fill={favorite ? "currentColor" : "none"} />}
                  title={favorite ? "In your favorites. Click to remove." : "Save to favorites; the Mods Store can show only your favorites"}
                  onClick={() => toggleFavorite(details)}
                >
                  {favorite ? "In favorites" : "Add to favorites"}
                </Button>
              )}
            </div>

            {(elsewhere.length > 0 || details.support.length > 0) && (
              <div className="row wrap mod-page-links">
                {elsewhere.map((url, index) => (
                  <Button key={url} size="sm" icon={<PlayCircle size={14} aria-hidden />} title={`Opens in your browser: ${url}`} onClick={() => void api.openExternal(url)}>
                    {elsewhere.length > 1 ? `Video ${index + 1}` : "Watch the video"}
                  </Button>
                ))}
                {details.support.map((way) => (
                  <Button key={way.url} size="sm" icon={<HandCoins size={14} aria-hidden />} title={`Support the author. Opens in your browser: ${way.url}`} onClick={() => void api.openExternal(way.url)}>
                    Support the author: {way.description}
                  </Button>
                ))}
              </div>
            )}

            {modNotices(details, dayStart(outdatedDay), Math.floor(Date.now() / 1000)).map((n) => (
              <div key={n.kind} className="mod-notice" data-kind={n.kind}>
                <Notice tone={n.tone}>{n.text}</Notice>
              </div>
            ))}

            {details.requirements.length > 0 && (
              <>
                <h3>Requirements</h3>
                <ul className="requirement-list">
                  {details.requirements.map((need) => {
                    const state = requirementState(need);
                    return (
                      <li key={`${need.name}|${need.url ?? ""}`} className="requirement">
                        <span className="grow truncate" title={need.name}>
                          {need.name}
                        </span>
                        {state === "on" && (
                          <Badge tone="success">
                            <CircleCheck size={12} aria-hidden /> Installed and on
                          </Badge>
                        )}
                        {state === "off" && <Badge tone="warning">Installed, switched off</Badge>}
                        {state === "missing" && <Badge tone="danger">Not installed</Badge>}
                        {need.itemId !== null && need.model ? (
                          <Button size="sm" variant="ghost" onClick={() => close({ model: need.model as GbDetails["model"], id: need.itemId as number })}>
                            Show
                          </Button>
                        ) : need.url ? (
                          <Button size="sm" variant="ghost" icon={<ExternalLink size={13} aria-hidden />} title={`Opens in your browser: ${need.url}`} onClick={() => void api.openExternal(need.url as string)}>
                            Open
                          </Button>
                        ) : null}
                      </li>
                    );
                  })}
                </ul>
                <p className="faint small">
                  What the author says this needs. DCMM checks the ones that are on GameBanana against your active profile; it does not
                  install them for you.
                </p>
              </>
            )}

            <h3>Files</h3>
            {entry && live.length > 1 && (
              <p className="muted small entry-files-hint">
                You have this mod: a file you download is added to it, in the same library entry. Files that change the same
                things are variants, and{" "}
                <button
                  type="button"
                  className="link"
                  onClick={() => {
                    close(null);
                    showInstalled(entry.id);
                  }}
                >
                  the mod's page in your library
                </button>{" "}
                chooses which one is in use.
              </p>
            )}
            {choosing && (
              <div className="row wrap file-pick-bar">
                <Button size="sm" variant="ghost" onClick={() => setPicked(pickedFiles.length === choices.length ? [] : choices.map((f) => f.id))}>
                  {pickedFiles.length === choices.length ? "Select none" : "Select all"}
                </Button>
                <span className="faint small grow">
                  {pickedFiles.length === 0
                    ? `${countOf(choices.length, "file")} · ${formatBytes(choices.reduce((n, f) => n + f.size, 0))}. Tick some to download only those.`
                    : `${countOf(pickedFiles.length, "file")} selected · ${formatBytes(pickedSize)}`}
                </span>
                <Button size="sm" variant="primary" icon={<Download size={14} aria-hidden />} onClick={downloadPicked}>
                  {pickedFiles.length === 0 ? "Download all" : "Download selected"}
                </Button>
              </div>
            )}
            {live.length === 0 ? (
              <p className="muted">
                {details.model === "Wip"
                  ? "This work in progress has no file to download yet. Its page on GameBanana shows what the author has posted so far."
                  : "This submission has no downloadable files right now."}
              </p>
            ) : (
              <ul className="file-list">{live.map(fileRow)}</ul>
            )}
            {archived.length > 0 && (
              <>
                <Button size="sm" variant="ghost" icon={<Archive size={14} aria-hidden />} onClick={() => setShowArchived((v) => !v)}>
                  {showArchived ? "Hide" : "Show"} {archived.length} older file{archived.length === 1 ? "" : "s"}
                </Button>
                {showArchived && <ul className="file-list">{archived.map(fileRow)}</ul>}
              </>
            )}

            {details.externalLinks.length > 0 && (
              <>
                <h3>Other download locations</h3>
                <ul className="plain-list">
                  {details.externalLinks.map((link) => (
                    <li key={link.url}>
                      <button type="button" className="link" onClick={() => void api.openExternal(link.url)}>
                        {link.description} <ExternalLink size={12} aria-hidden />
                      </button>
                    </li>
                  ))}
                </ul>
                <p className="faint small">These open in your browser. DCMM only downloads from GameBanana itself.</p>
              </>
            )}

            <ModPageTabs key={`${details.model}:${details.id}`} details={details} />
          </div>
        </div>
      )}
    </Modal>
  );
}
