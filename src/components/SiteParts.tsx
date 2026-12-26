// What to install of a mod whose author offers parts to choose from.

import { ArrowUpCircle, CircleCheck, Download } from "lucide-react";
import { useId, useState } from "react";
import { formatBytes, listed } from "../lib/format";
import { filesOf, missingOf, partsInUse, rule, turned, unfinished } from "../lib/siteParts";
import type { InstalledMod, Site, SiteChoices, SiteMod, SiteRelease } from "../lib/types";
import { useApp } from "../store/app";
import { isUnderWay } from "../store/downloading";
import { Badge, Button } from "./ui";

export function SiteParts({ site, mod, release, choices, entry }: { site: Site; mod: SiteMod; release: SiteRelease; choices: SiteChoices; entry: InstalledMod | undefined }) {
  const before = entry ? partsInUse(choices, entry) : null;
  // What was clicked here holds while files arrive one after the other.
  const [clicked, setClicked] = useState<string[] | null>(null);
  const chosen = clicked ?? before ?? choices.groups.flatMap((g) => g.usual);
  const installFromSite = useApp((s) => s.installFromSite);
  const busy = useApp((s) => s.busy[`site-install:${mod.number}`]);
  const coming = useApp((s) => s.downloads.some((d) => mod.fileNumbers.includes(d.fileId) && (isUnderWay(d) || d.status === "waiting" || d.status === "paused")));
  const field = useId();
  const nameOf = (id: string) => choices.parts.find((p) => p.id === id)?.label ?? id;
  const files = filesOf(release, chosen);
  const missing = missingOf(files, release, entry);
  const open = unfinished(choices, chosen);
  const same = !!before && missing.length === 0 && before.length === chosen.length && before.every((id) => chosen.includes(id));
  const newer = !!entry?.files.some((f) => f.remote && f.remote.revision !== release.revision);
  const size = missing.every((f) => f.size !== null) ? missing.reduce((n, f) => n + (f.size ?? 0), 0) : null;
  const label = !entry ? "Install" : newer ? "Update" : missing.length > 0 ? "Download and use" : "Use these parts";
  return (
    <div className="site-parts">
      {choices.always.length > 0 && <p className="small muted">Always with it: {listed(choices.always.map(nameOf), 12)}</p>}
      {choices.groups.map((group) => {
        const single = group.least === 1 && group.most === 1;
        return (
          <fieldset key={group.id}>
            <legend>
              {group.label} <span className="faint small">{rule(group)}</span>
            </legend>
            {group.parts.map((id) => (
              <label key={id} className="row small">
                <input type={single ? "radio" : "checkbox"} name={`${field}-${group.id}`} checked={chosen.includes(id)} onChange={() => setClicked(turned(group, chosen, id))} />
                {nameOf(id)}
              </label>
            ))}
          </fieldset>
        );
      })}
      <div className="row">
        <span className="small muted grow">
          {open
            ? `"${open.label}": ${rule(open)}.`
            : files.length === 0
              ? "Choose at least one part."
            : missing.length > 0
              ? `${listed(missing.map((f) => f.name), 4)}${size === null ? "" : ` · ${formatBytes(size)}`}`
              : entry
                ? "All files for it are in your library."
                : ""}
        </span>
        {same && !newer ? (
          <Badge tone="success">
            <CircleCheck size={12} aria-hidden /> In use
          </Badge>
        ) : (
          <Button
            size="sm"
            variant="primary"
            icon={newer ? <ArrowUpCircle size={14} aria-hidden /> : <Download size={14} aria-hidden />}
            busy={busy || coming}
            disabled={!!open || files.length === 0 || !mod.available}
            onClick={() => void installFromSite(site, mod, missing, chosen)}
          >
            {coming ? "Downloading" : label}
          </Button>
        )}
      </div>
    </div>
  );
}
