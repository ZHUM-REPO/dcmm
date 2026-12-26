// The earlier versions of a mod from another source, as the source tells
// about them. To read only: what is installed is always the newest one.

import { History } from "lucide-react";
import { useState } from "react";
import { api } from "../lib/api";
import { formatBytes, formatDate, versionLabel } from "../lib/format";
import { siteHtml } from "../lib/sites";
import type { InstalledMod, Site, SiteMod, SiteVersion } from "../lib/types";
import { useApp } from "../store/app";
import { Rich } from "./Rich";
import { Badge, Button } from "./ui";

export function SiteVersions({ site, mod, entry }: { site: Site; mod: SiteMod; entry: InstalledMod | undefined }) {
  const run = useApp((s) => s.run);
  const busy = useApp((s) => !!s.busy["site-versions"]);
  const [items, setItems] = useState<SiteVersion[] | null>(null);
  const [next, setNext] = useState<string | null>(null);
  if (!mod.history) return null;
  const more = async (mark: string | null) => {
    const found = await run("site-versions", () => api.siteVersions(site.key, mod.id, mark));
    if (!found) return;
    setItems((now) => [...(now ?? []), ...found.items.filter((v) => !now?.some((o) => o.id === v.id))]);
    // The same mark again would never end.
    setNext(found.next === mark ? null : found.next);
  };
  const held = new Set(entry?.files.flatMap((f) => (f.remote ? [f.remote.revision] : [])) ?? []);
  return (
    <section aria-label="Earlier versions">
      <h3>Earlier versions</h3>
      {items === null ? (
        <Button size="sm" icon={<History size={14} aria-hidden />} busy={busy} onClick={() => void more(null)}>
          Show them
        </Button>
      ) : items.length === 0 ? (
        <p className="muted">The site names none.</p>
      ) : (
        <>
          <ul className="site-versions">
            {items.map((v) => (
              <li key={v.id}>
                <div className="row wrap">
                  <strong>{v.version ? versionLabel(v.version) : v.id}</strong>
                  {v.revision !== null && v.revision === mod.release?.revision && <Badge tone="accent">Newest</Badge>}
                  {v.revision !== null && held.has(v.revision) && <Badge tone="info">You have this one</Badge>}
                  <span className="faint small">
                    {[v.publishedAt === null ? null : formatDate(v.publishedAt), v.size === null ? null : formatBytes(v.size)].filter(Boolean).join(" · ")}
                  </span>
                </div>
                {v.changelog && <Rich html={siteHtml(site, v.changelog, mod.markdown)} />}
              </li>
            ))}
          </ul>
          {next && (
            <Button size="sm" variant="ghost" busy={busy} onClick={() => void more(next)}>
              Show more
            </Button>
          )}
          <p className="faint small">DCMM installs the newest version. {site.name} may not have the files of older ones any more.</p>
        </>
      )}
    </section>
  );
}
