// "What's new": what each DCMM version added, changed and fixed. Opens by
// itself the first time a newer version starts, and from Settings > Application.

import { Plus, RefreshCw, Sparkles, Wrench } from "lucide-react";
import { useState } from "react";
import { releasesUpTo, type Release } from "../lib/changelog";
import { LOCALE } from "../lib/format";
import { useApp } from "../store/app";
import type { WhatsNewView } from "../store/state";
import { Button, Modal } from "./ui";

const GROUPS = [
  { key: "added", label: "Added", icon: <Plus size={15} aria-hidden /> },
  { key: "changed", label: "Changed", icon: <RefreshCw size={13} aria-hidden /> },
  { key: "fixed", label: "Fixed", icon: <Wrench size={13} aria-hidden /> },
] as const;

/** "2026-12-17" in words. */
function releaseDay(date: string): string {
  const day = new Date(`${date}T12:00:00`);
  return Number.isNaN(day.getTime()) ? date : day.toLocaleDateString(LOCALE, { day: "numeric", month: "long", year: "numeric" });
}

function ReleaseNotes({ release, current }: { release: Release; current: boolean }) {
  const headingId = `release-${release.version.replace(/\W/g, "-")}`;
  return (
    <section className="release" aria-labelledby={headingId} data-version={release.version}>
      <div className="release-head">
        <h3 id={headingId}>Version {release.version}</h3>
        {current && <span className="release-current">Your version</span>}
        <span className="muted small release-date">{releaseDay(release.date)}</span>
      </div>
      {GROUPS.map(
        (group) =>
          release[group.key].length > 0 && (
            <div key={group.key} className={`release-group release-${group.key}`}>
              <h4>
                {group.icon}
                {group.label}
              </h4>
              <ul>
                {release[group.key].map((line) => (
                  <li key={line}>{line}</li>
                ))}
              </ul>
            </div>
          ),
      )}
    </section>
  );
}

function intro(view: WhatsNewView, version: string, everything: boolean): string {
  if (view.reason === "all" || everything) return "What every version of DCMM added, changed and fixed, newest first.";
  const several = view.releases.length > 1;
  const start = view.updatedFrom
    ? `DCMM was updated from ${view.updatedFrom} to ${version}.`
    : `You are now on DCMM ${version}; the version you used before was ${view.from}.`;
  return several ? `${start} Here is what each version since then brought, newest first.` : `${start} Here is what's new.`;
}

function WhatsNewDialog({ view, version }: { view: WhatsNewView; version: string }) {
  const close = useApp((s) => s.closeWhatsNew);
  // "Show all versions" lists the older ones too, without leaving the window.
  const [everything, setEverything] = useState(false);
  const releases = everything ? releasesUpTo(version) : view.releases;
  const more = view.reason === "update" && !everything && releasesUpTo(version).length > view.releases.length;

  return (
    <Modal
      size="lg"
      title={
        <span className="row">
          <Sparkles size={20} aria-hidden className="whats-new-icon" /> What's new in DCMM
        </span>
      }
      onClose={close}
      footer={
        <>
          {more && (
            <Button variant="ghost" onClick={() => setEverything(true)}>
              Show all versions
            </Button>
          )}
          <Button variant="primary" autoFocus onClick={close}>
            Got it
          </Button>
        </>
      }
    >
      <div className="whats-new">
        <p className="whats-new-intro">{intro(view, version, everything)}</p>
        {releases.length === 0 ? (
          <p className="muted">No notes are known for this version.</p>
        ) : (
          releases.map((release) => <ReleaseNotes key={release.version} release={release} current={release.version === version} />)
        )}
      </div>
    </Modal>
  );
}

export function WhatsNew() {
  const view = useApp((s) => s.whatsNew);
  const version = useApp((s) => s.boot?.version);
  if (!view || !version) return null;
  // Keyed so that every opening starts with only the new versions shown.
  return <WhatsNewDialog key={`${view.reason}:${view.from ?? ""}`} view={view} version={version} />;
}
