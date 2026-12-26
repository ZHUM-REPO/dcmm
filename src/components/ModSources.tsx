// Settings > Mod sources: the other sites whose mods the store can show.

import { ExternalLink, Globe, Plus, RefreshCw, Search, ShoppingBag, Trash2, TriangleAlert } from "lucide-react";
import { useEffect, useId, useState } from "react";
import { api } from "../lib/api";
import { plural, timeAgo } from "../lib/format";
import { hostName, siteHost } from "../lib/sites";
import type { Site } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button, Notice, Progress, Toggle } from "./ui";

/** The site's picture, or a globe when it has none or it does not load. */
export function SiteIcon({ site, size = 34 }: { site: Site; size?: number }) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [site.icon]);
  return (
    <span className="site-icon" style={{ width: size, height: size }} aria-hidden>
      {site.icon && !failed ? <img src={site.icon} alt="" referrerPolicy="no-referrer" onError={() => setFailed(true)} /> : <Globe size={Math.round(size * 0.55)} />}
    </span>
  );
}

const USES = [
  ["data", "Lists and descriptions"],
  ["files", "Files of the mods"],
  ["pictures", "Pictures"],
] as const;

/** What a site says about itself, before it is added. */
function Looked({ site, onDone }: { site: Site; onDone: (added: boolean) => void }) {
  const known = useApp((s) => s.sites.some((x) => x.key === site.key));
  const busy = useApp((s) => s.busy["site-add"]);
  const addSite = useApp((s) => s.addSite);
  return (
    <section className="site-look" aria-label="The site you looked at">
      <div className="row">
        <SiteIcon site={site} size={42} />
        <div className="grow">
          <strong className="site-name">{site.name}</strong>
          <div className="muted small">{siteHost(site)}</div>
        </div>
        {site.homepage && (
          <Button size="sm" variant="ghost" icon={<ExternalLink size={14} aria-hidden />} title={`Opens in your browser: ${site.homepage}`} onClick={() => void api.openExternal(site.homepage as string)}>
            Its website
          </Button>
        )}
      </div>
      {site.description && <p className="small">{site.description}</p>}
      <div>
        <h4>The web addresses it uses</h4>
        <dl className="site-hosts">
          {USES.filter(([use]) => site.hosts[use].length > 0).map(([use, label]) => (
            <div key={use}>
              <dt>{label}</dt>
              <dd className="mono small">{site.hosts[use].map(hostName).join(", ")}</dd>
            </div>
          ))}
        </dl>
      </div>
      <Notice tone="warning">
        Nobody checks what this site offers, neither GameBanana nor DCMM. Add it only if you trust whoever runs it. DCMM asks these addresses and no others, and asks you before it installs a mod from here.
      </Notice>
      <div className="row end">
        <Button variant="ghost" onClick={() => onDone(false)}>
          Cancel
        </Button>
        <Button
          variant="primary"
          icon={<Plus size={15} aria-hidden />}
          busy={busy}
          onClick={async () => {
            if (await addSite(site)) onDone(true);
          }}
        >
          {known ? "Take over what is new" : "Add this source"}
        </Button>
      </div>
    </section>
  );
}

function SiteRow({ site, onLook }: { site: Site; onLook: () => void }) {
  const reading = useApp((s) => s.siteReading[site.key]);
  const busy = useApp((s) => s.busy[`site:${site.key}`]);
  const changing = useApp((s) => s.busy[`site-set:${site.key}`]);
  const { readSite, setSite, removeSite, openSite } = useApp.getState();
  return (
    <li className="site-row">
      <div className="row">
        <SiteIcon site={site} />
        <div className="grow site-what">
          <div className="row wrap">
            <strong className="truncate">{site.name}</strong>
            {!site.enabled && <Badge>Off</Badge>}
          </div>
          <div className="muted small">
            {siteHost(site)}
            {site.readAt !== null && ` · ${plural(site.mods, "mod")} · list read ${timeAgo(site.readAt)}`}
          </div>
        </div>
        <Toggle checked={site.enabled} label={site.enabled ? `Switch ${site.name} off` : `Switch ${site.name} on`} disabled={changing} onChange={(enabled) => void setSite(site.key, { enabled })} />
      </div>
      {busy && (
        <div className="site-reading small muted" role="status">
          <span>{reading ? `Reading its list: ${reading.read} of ${reading.of}` : "Reading its list…"}</span>
          <Progress value={reading ? reading.read / Math.max(1, reading.of) : null} />
        </div>
      )}
      {!busy && site.problem && (
        <div className="row">
          <p className="small site-problem grow">
            <TriangleAlert size={13} aria-hidden /> The last look at its list failed: {site.problem}
            {site.readAt !== null && " The list from before is still there."}
          </p>
          <Button size="sm" icon={<Search size={14} aria-hidden />} title="What the site says about itself now, and the addresses it uses" onClick={onLook}>
            Look at it again
          </Button>
        </div>
      )}
      <div className="row wrap site-acts">
        <label className="row grow small">
          <Toggle checked={!site.trusted} label={`Ask before installing from ${site.name}`} disabled={changing} onChange={(ask) => void setSite(site.key, { trusted: !ask })} />
          <span aria-hidden>Ask before installing a mod from it</span>
        </label>
        <Button size="sm" icon={<ShoppingBag size={14} aria-hidden />} disabled={!site.enabled} onClick={() => openSite(site.key)}>
          Open in the store
        </Button>
        <Button size="sm" icon={<RefreshCw size={14} aria-hidden />} busy={busy} disabled={!site.enabled} title="Read its list again" onClick={() => void readSite(site.key)}>
          Read again
        </Button>
        <Button size="sm" variant="danger" icon={<Trash2 size={14} aria-hidden />} busy={changing} onClick={() => void removeSite(site)}>
          Remove
        </Button>
      </div>
    </li>
  );
}

export function ModSourcesPart() {
  const sites = useApp((s) => s.sites);
  const run = useApp((s) => s.run);
  const looking = useApp((s) => s.busy["site-look"]);
  const [address, setAddress] = useState("");
  const [looked, setLooked] = useState<Site | null>(null);
  const field = useId();
  const link = useApp((s) => s.siteLink);
  const look = async (text: string) => {
    const url = text.trim();
    if (!url || looking) return;
    setAddress(url);
    setLooked(null);
    const site = await run("site-look", () => api.siteLook(/^https?:\/\//i.test(url) ? url : `https://${url}`));
    if (site) setLooked(site);
  };
  // A link of a website leads to a source that is not added yet.
  useEffect(() => {
    if (link) void look(link.url);
  }, [link]);
  return (
    <>
      <form
        className="site-add"
        onSubmit={(e) => {
          e.preventDefault();
          void look(address);
        }}
      >
        <label htmlFor={field} className="field-label">
          Add a source
        </label>
        <p className="field-hint">The address of the file a site describes itself with, usually on its page for mod managers. Sites made for Deadlock Mod Manager (the "dmm-source" format) work here too.</p>
        <div className="row">
          <input id={field} className="input grow mono" type="text" inputMode="url" spellCheck={false} placeholder="https://mods.example.org/source.json" value={address} onChange={(e) => setAddress(e.target.value)} />
          <Button type="submit" variant="primary" icon={<Search size={15} aria-hidden />} busy={looking} disabled={address.trim() === ""}>
            Look at it
          </Button>
        </div>
      </form>
      {looked && (
        <Looked
          site={looked}
          onDone={(added) => {
            setLooked(null);
            setAddress("");
            const { followedSite } = useApp.getState();
            if (added) followedSite(looked);
            else useApp.setState({ siteLink: null });
          }}
        />
      )}
      {sites.length > 0 ? (
        <ul className="site-list" aria-label="Your mod sources">
          {sites.map((site) => (
            <SiteRow key={site.key} site={site} onLook={() => void look(site.url)} />
          ))}
        </ul>
      ) : (
        !looked && <p className="muted small">You have not added any. The Mods Store shows GameBanana, as always.</p>
      )}
    </>
  );
}
