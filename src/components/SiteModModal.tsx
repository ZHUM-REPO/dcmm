// The page of a mod from another site: what the site says about it, and its
// files. Nothing is downloaded until somebody presses Install and says yes.

import { ArrowUpCircle, CircleCheck, Download, ExternalLink, RotateCcw } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, formatDate, plural, versionLabel } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { entryOfSite, hostNames, siteHtml } from "../lib/sites";
import type { Site, SiteFile, SiteMod } from "../lib/types";
import { useApp } from "../store/app";
import { isUnderWay } from "../store/downloading";
import { Rich } from "./Rich";
import { useSiteVeil } from "./SiteCard";
import { SiteParts } from "./SiteParts";
import { SiteVersions } from "./SiteVersions";
import { Badge, Button, Empty, Modal, Notice, Spinner, Thumb } from "./ui";

function Pictures({ mod }: { mod: SiteMod }) {
  const [at, setAt] = useState(0);
  const { hidden, label, turn } = useSiteVeil(mod);
  return (
    <div className="gb-media">
      <div className="gb-main-image">
        <Thumb src={mod.images[at] ?? null} alt={mod.title} blur={hidden} />
        {hidden && mod.images.length > 0 && (
          <button type="button" className="reveal" onClick={() => turn(true)}>
            {label === "NSFW" ? "Mature content · click to show" : "The site does not say whether this is NSFW · click to show"}
          </button>
        )}
      </div>
      {mod.images.length > 1 && (
        <div className="gb-thumbs">
          {mod.images.slice(0, 12).map((src, i) => (
            <button key={src} type="button" className={i === at ? "active" : ""} aria-label={`Image ${i + 1}`} onClick={() => setAt(i)}>
              <Thumb src={src} alt="" blur={hidden} />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function FileRow({ site, mod, file, number, meant }: { site: Site; mod: SiteMod; file: SiteFile; number: number; meant: boolean }) {
  const installFromSite = useApp((s) => s.installFromSite);
  const downloads = useApp((s) => s.downloads);
  const busy = useApp((s) => s.busy[`site-install:${mod.number}`]);
  const entry = useApp((s) => entryOfSite(s.library.mods, site.key, mod));
  const rarSupported = useApp((s) => s.boot?.rarSupported ?? true);
  const mine = entry?.files.find((f) => f.remote?.id === file.id);
  const same = !!mine && mine.remote?.revision === mod.release?.revision;
  const active = downloads.find((d) => d.fileId === number && (isUnderWay(d) || d.status === "waiting" || d.status === "paused"));
  const checked = file.sha256 ? "checked against its SHA-256" : file.md5 ? "checked against its MD5" : "without a checksum";
  const install = () => void installFromSite(site, mod, [file]);
  return (
    <li className={`file-row${meant ? " meant" : ""}`} aria-current={meant || undefined} title={meant ? "The link you followed is about this file" : undefined}>
      <div className="grow">
        <div className="file-name">{file.name}</div>
        <div className="faint small">
          {file.size !== null ? `${formatBytes(file.size)} · ` : ""}
          {checked}
        </div>
        {/\.rar$/i.test(file.name) && !rarSupported && <div className="small site-problem">This build cannot open .rar files.</div>}
      </div>
      {active ? (
        <Button size="sm" busy={active.status !== "paused"} disabled>
          {active.status === "installing" ? "Installing" : active.status === "waiting" ? "Waiting for Deadlock to close" : active.status === "paused" ? "Paused" : "Downloading"}
        </Button>
      ) : same ? (
        <>
          <Badge tone="success">
            <CircleCheck size={12} aria-hidden /> Installed
          </Badge>
          <Button size="sm" variant="ghost" icon={<RotateCcw size={14} aria-hidden />} title="Download and install this file again" busy={busy} onClick={install}>
            Reinstall
          </Button>
        </>
      ) : (
        <Button size="sm" variant="primary" icon={mine ? <ArrowUpCircle size={14} aria-hidden /> : <Download size={14} aria-hidden />} disabled={!mod.available} busy={busy} onClick={install}>
          {mine ? "Update" : entry ? "Add to mod" : "Install"}
        </Button>
      )}
    </li>
  );
}

export function SiteModModal() {
  const target = useApp((s) => s.openSiteMod);
  const site = useApp((s) => s.sites.find((x) => x.key === target?.key));
  if (!target || !site) return null;
  return <SiteModPage key={`${target.key}:${target.id}`} site={site} id={target.id} meant={target.file ?? null} />;
}

function SiteModPage({ site, id, meant }: { site: Site; id: string; meant: string | null }) {
  const close = useApp((s) => s.showSiteMod);
  const showInstalled = useApp((s) => s.showInstalled);
  const loaded = useAsync<SiteMod>(() => api.siteMod(site.key, id), [site.key, id, site.readAt], "mod of a site");
  const mod = loaded.data;
  const entry = useApp((s) => (mod ? entryOfSite(s.library.mods, site.key, mod) : undefined));
  const html = useMemo(() => {
    const shown = (text: string | null | undefined) => (text ? siteHtml(site, text, !!mod?.markdown) : "");
    return { description: shown(mod?.description), changelog: shown(mod?.release?.changelog) };
  }, [mod, site]);
  useEffect(() => {
    if (loaded.error) useApp.getState().loadSites();
  }, [loaded.error]);
  const { release } = mod ?? { release: null };
  return (
    <Modal size="xl" title={mod?.title ?? (loaded.error ? "Mod of another site" : "Loading…")} onClose={() => close(null)}>
      {loaded.error ? (
        <Empty title="Could not open this mod" actions={<Button onClick={() => close(null)}>Close</Button>}>
          {loaded.error}
        </Empty>
      ) : !mod ? (
        <Spinner label="Opening…" />
      ) : (
        <div className="gb-details">
          <Pictures mod={mod} />
          <div className="gb-info">
            <div className="row wrap">
              {mod.category && <Badge>{mod.category}</Badge>}
              {mod.hero && <Badge tone="accent">{mod.hero}</Badge>}
              {release?.version && <Badge>{versionLabel(release.version)}</Badge>}
              {mod.nsfw && <Badge tone="danger">NSFW</Badge>}
              {!mod.available && <Badge tone="warning">Not available</Badge>}
            </div>
            <div className="muted">
              {mod.author ? `by ${mod.author}` : "Unknown author"} · from {site.name}
              {(release?.publishedAt ?? mod.updatedAt) !== null && ` · ${release?.publishedAt ? "released" : "updated"} ${formatDate((release?.publishedAt ?? mod.updatedAt) as number)}`}
            </div>
            <div>
              {mod.homepage && (
                <Button size="sm" variant="ghost" icon={<ExternalLink size={14} aria-hidden />} title={`Opens in your browser: ${mod.homepage}`} onClick={() => void api.openExternal(mod.homepage as string)}>
                  Open its page
                </Button>
              )}
              {entry && (
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    close(null);
                    showInstalled(entry.id);
                  }}
                >
                  In your library
                </Button>
              )}
            </div>
            <Notice tone="warning">
              Nobody checks the files of this site. {release ? `They come from ${hostNames(site.hosts.files)}.` : ""}
              {site.trusted ? " You said DCMM need not ask before it installs one." : " DCMM asks you once more before it installs one."}
            </Notice>
            <h3>{release?.choices ? "What to install" : "Files"}</h3>
            {release?.choices ? (
              <SiteParts key={release.revision} site={site} mod={mod} release={release} choices={release.choices} entry={entry} />
            ) : release ? (
              <ul className="file-list">
                {release.files.map((file, i) => (
                  <FileRow key={file.id} site={site} mod={mod} file={file} number={mod.fileNumbers[i]} meant={file.id === meant && release.files.length > 1} />
                ))}
              </ul>
            ) : (
              <p className="muted">The site does not offer this mod at the moment.</p>
            )}
            {html.description && (
              <>
                <h3>Description</h3>
                <Rich html={html.description} />
              </>
            )}
            {html.changelog && (
              <>
                <h3>What changed</h3>
                <Rich html={html.changelog} />
              </>
            )}
            <SiteVersions site={site} mod={mod} entry={entry} />
            {mod.tags.length > 0 && (
              <div className="site-tags" role="group" aria-label={plural(mod.tags.length, "tag")}>
                {mod.tags.map((tag) => (
                  <Badge key={tag}>{tag}</Badge>
                ))}
              </div>
            )}
          </div>
        </div>
      )}
    </Modal>
  );
}
