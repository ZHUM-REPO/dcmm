// Valve's latest posts about the game: a list for the dashboard, and the
// same in a window of its own for the bar after a game update.

import { ExternalLink } from "lucide-react";
import { api } from "../lib/api";
import { timeAgo } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { Button, Modal, Spinner } from "./ui";

/** The latest posts, loaded when it is shown. */
export function PatchList({ limit }: { limit: number }) {
  const patches = useAsync(() => api.getPatches(), [], "patch notes");
  if (patches.loading) return <Spinner />;
  if (patches.error) {
    return (
      <div className="row wrap">
        <p className="muted">Patch notes are unavailable right now ({patches.error})</p>
        <Button size="sm" variant="ghost" onClick={patches.reload}>
          Retry
        </Button>
      </div>
    );
  }
  return (
    <>
      <ul className="plain-list patches">
        {(patches.data ?? []).slice(0, limit).map((patch) => (
          <li key={patch.title + patch.date}>
            <div className="row">
              <strong className="grow truncate">{patch.title}</strong>
              <span className="faint small nowrap">{Number.isNaN(Date.parse(patch.date)) ? patch.date : timeAgo(Date.parse(patch.date) / 1000)}</span>
            </div>
            <p className="muted small clamp-2">{patch.excerpt}</p>
            {patch.link && (
              <button type="button" className="link small" onClick={() => void api.openExternal(patch.link)}>
                Read on the forum <ExternalLink size={11} aria-hidden />
              </button>
            )}
          </li>
        ))}
      </ul>
      <p className="faint small">Source: deadlock-api.com</p>
    </>
  );
}

export function PatchNotes({ onClose }: { onClose: () => void }) {
  return (
    <Modal
      size="md"
      title="Deadlock patch notes"
      onClose={onClose}
      footer={
        <Button variant="primary" onClick={onClose}>
          Close
        </Button>
      }
    >
      <PatchList limit={6} />
    </Modal>
  );
}
