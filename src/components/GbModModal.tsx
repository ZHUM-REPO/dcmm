import { Archive, ArrowUpCircle, Bookmark, CircleCheck, Download, ExternalLink, Eye, Heart, RotateCcw } from "lucide-react";
import { useEffect, useMemo, useState, type MouseEvent } from "react";
import { api } from "../lib/api";
import { countOf, formatBytes, formatDate, versionLabel } from "../lib/format";
import { buildDownloadRequest } from "../lib/install";
import { logger } from "../lib/log";
import { sanitizeHtml } from "../lib/sanitize";
import type { GbDetails, RemoteFile } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button, Empty, Modal, Notice, Spinner, Thumb } from "./ui";

/** Details of a GameBanana submission with its files. Nothing is downloaded
 *  until the user presses Install on a file. */
export function GbModModal() {
  const target = useApp((s) => s.openMod);
  const close = useApp((s) => s.showMod);
  const library = useApp((s) => s.library);
  const downloads = useApp((s) => s.downloads);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);
  const toggleFavorite = useApp((s) => s.toggleFavorite);
  const favorite = useApp((s) => !!target && s.favorites.some((f) => f.model === target.model && f.id === target.id));
  const queueDownload = useApp((s) => s.queueDownload);
  const rarSupported = useApp((s) => s.boot?.rarSupported ?? true);

  const [details, setDetails] = useState<GbDetails | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Bumped by "Try again" to run the request once more.
  const [attempt, setAttempt] = useState(0);
  const [image, setImage] = useState(0);
  const [revealed, setRevealed] = useState(false);
  const [showArchived, setShowArchived] = useState(false);

  useEffect(() => {
    if (!target) return;
    let cancelled = false;
    setDetails(null);
    setError(null);
    setImage(0);
    setRevealed(false);
    setShowArchived(false);
    api
      .gbDetails(target.model, target.id)
      .then((d) => !cancelled && setDetails(d))
      .catch((e: Error) => {
        logger.warn(`could not load ${target.model} #${target.id}`, e);
        if (!cancelled) setError(e.message);
      });
    return () => {
      cancelled = true;
    };
  }, [target, attempt]);

  const description = useMemo(() => (details ? sanitizeHtml(details.descriptionHtml) : ""), [details]);

  if (!target) return null;

  const installedFor = (file: RemoteFile) =>
    library.mods.find((m) => m.source.type === "gameBanana" && m.source.fileId === file.id);
  const updateTargetFor = (file: RemoteFile) => library.mods.find((m) => m.update?.fileId === file.id);
  const downloadFor = (file: RemoteFile) =>
    downloads.find((d) => d.fileId === file.id && ["queued", "downloading", "waiting", "installing"].includes(d.status));

  const install = (file: RemoteFile, replaceModId: string | null) => {
    if (!details) return;
    const request = buildDownloadRequest(details, file, replaceModId);
    void queueDownload(request);
  };

  // Links inside the description must never navigate the app window.
  const onDescriptionClick = (event: MouseEvent<HTMLDivElement>) => {
    const anchor = (event.target as HTMLElement).closest("a");
    if (!anchor) return;
    event.preventDefault();
    const href = anchor.getAttribute("href");
    if (href) void api.openExternal(href).catch((e: Error) => logger.warn("could not open link", e));
  };

  const live = details?.files.filter((f) => !f.archived) ?? [];
  const archived = details?.files.filter((f) => f.archived) ?? [];
  const hidden = !!details?.nsfw && nsfwMode !== "show" && !revealed;

  const fileRow = (file: RemoteFile) => {
    const installed = installedFor(file);
    const updates = updateTargetFor(file);
    const active = downloadFor(file);
    const isRar = /\.rar$/i.test(file.name);
    return (
      <li key={file.id} className={`file-row${file.archived ? " archived" : ""}`}>
        <div className="grow">
          <div className="file-name">{file.name}</div>
          <div className="faint small">
            {formatBytes(file.size)} · {formatDate(file.dateAdded)} · {countOf(file.downloads, "download")}
            {file.archived && " · archived"}
          </div>
          {file.description && <div className="muted small">{file.description}</div>}
          {isRar && !rarSupported && (
            <div className="small" style={{ color: "var(--warning)" }}>
              This build cannot open .rar files. Extract it yourself and add the .vpk in the Mods Library.
            </div>
          )}
        </div>
        {active ? (
          <Button size="sm" busy disabled>
            {active.status === "installing" ? "Installing" : active.status === "waiting" ? "Waiting for Deadlock to close" : "Downloading"}
          </Button>
        ) : installed ? (
          <>
            <Badge tone="success">
              <CircleCheck size={12} aria-hidden /> Installed
            </Badge>
            <Button
              size="sm"
              variant="ghost"
              icon={<RotateCcw size={14} aria-hidden />}
              title="Download and install this file again"
              onClick={() => install(file, installed.id)}
            >
              Reinstall
            </Button>
          </>
        ) : updates ? (
          <Button size="sm" variant="primary" icon={<ArrowUpCircle size={14} aria-hidden />} onClick={() => install(file, updates.id)}>
            Update
          </Button>
        ) : (
          <Button size="sm" variant="primary" icon={<Download size={14} aria-hidden />} onClick={() => install(file, null)}>
            Install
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
            <div className="gb-main-image">
              <Thumb src={details.images[image] ?? details.thumbnail} alt={details.name} blur={hidden} />
              {hidden && (
                <button type="button" className="reveal" onClick={() => setRevealed(true)}>
                  Mature content · click to show
                </button>
              )}
            </div>
            {details.images.length > 1 && (
              <div className="gb-thumbs">
                {details.images.slice(0, 8).map((src, index) => (
                  <button
                    key={src}
                    type="button"
                    className={index === image ? "active" : ""}
                    aria-label={`Image ${index + 1}`}
                    onClick={() => setImage(index)}
                  >
                    <Thumb src={src} alt="" blur={hidden} />
                  </button>
                ))}
              </div>
            )}
            {details.audioUrl && (
              // biome-ignore lint/a11y/useMediaCaption: sound effect preview
              <audio className="gb-audio" controls preload="none" src={details.audioUrl} />
            )}
          </div>

          <div className="gb-info">
            <div className="row wrap">
              {details.rootCategory && <Badge>{details.rootCategory}</Badge>}
              {details.hero ? <Badge tone="accent">{details.hero}</Badge> : details.category && <Badge>{details.category}</Badge>}
              {details.version && <Badge>{versionLabel(details.version)}</Badge>}
              {details.nsfw && <Badge tone="danger">NSFW</Badge>}
              {details.model === "Wip" && details.devState && (
                <Badge tone="info">
                  {details.devState}
                  {typeof details.progress === "number" && details.devState !== "Completed" ? ` · ${details.progress}%` : ""}
                </Badge>
              )}
            </div>
            <div className="muted">
              {details.author ? `by ${details.author}` : "Unknown author"} · added {formatDate(details.dateAdded)}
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
            </div>

            {details.removed && <Notice tone="warning">This submission was removed or hidden on GameBanana.</Notice>}

            <h3>Files</h3>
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

            <h3>Description</h3>
            {description ? (
              // The HTML was sanitised above (see lib/sanitize.ts).
              <div className="rich" onClick={onDescriptionClick} dangerouslySetInnerHTML={{ __html: description }} />
            ) : (
              <p className="muted">{details.shortDescription ?? "No description."}</p>
            )}

            {details.credits.length > 0 && (
              <>
                <h3>Credits</h3>
                <p className="muted">{details.credits.join(" · ")}</p>
              </>
            )}
            {details.license && <p className="faint small">License: {details.license}</p>}
          </div>
        </div>
      )}
    </Modal>
  );
}
