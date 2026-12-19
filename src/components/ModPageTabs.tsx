import { ExternalLink, MessageSquare, Pin } from "lucide-react";
import { useEffect, useMemo, useState, type MouseEvent } from "react";
import { api } from "../lib/api";
import { formatDate, plural, timeAgo, versionLabel } from "../lib/format";
import { logger } from "../lib/log";
import { sanitizeHtml } from "../lib/sanitize";
import type { GbDetails, GbPost, GbUpdateNotes } from "../lib/types";
import { Badge, Button, Spinner } from "./ui";

type Tab = "description" | "changelog" | "comments" | "license";

/** Links inside text from GameBanana must never navigate the app window. */
function openLinksOutside(event: MouseEvent<HTMLDivElement>) {
  const anchor = (event.target as HTMLElement).closest("a");
  if (!anchor) return;
  event.preventDefault();
  const href = anchor.getAttribute("href");
  if (href) void api.openExternal(href).catch((e: Error) => logger.warn("could not open link", e));
}

/** Sanitised HTML from GameBanana (see lib/sanitize.ts). */
export function Rich({ html }: { html: string }) {
  const clean = useMemo(() => sanitizeHtml(html), [html]);
  return <div className="rich" onClick={openLinksOutside} dangerouslySetInnerHTML={{ __html: clean }} />;
}

/** The lower part of a mod's page: description, the author's changelog, the
 *  comments and the licence. Changelog and comments are asked from
 *  GameBanana when their tab is first opened. */
export function ModPageTabs({ details }: { details: GbDetails }) {
  const [tab, setTab] = useState<Tab>("description");
  const [notes, setNotes] = useState<GbUpdateNotes | null>(null);
  const [notesError, setNotesError] = useState<string | null>(null);
  const [posts, setPosts] = useState<{ records: GbPost[]; total: number; page: number; done: boolean } | null>(null);
  const [postsError, setPostsError] = useState<string | null>(null);
  const [morePosts, setMorePosts] = useState(false);
  const key = `${details.model}:${details.id}`;

  // Another mod in the same dialog starts again at the description.
  useEffect(() => {
    setTab("description");
    setNotes(null);
    setNotesError(null);
    setPosts(null);
    setPostsError(null);
  }, [key]);

  useEffect(() => {
    if (tab !== "changelog" || notes || notesError) return;
    let cancelled = false;
    api
      .gbUpdates(details.model, details.id)
      .then((result) => !cancelled && setNotes(result))
      .catch((e: Error) => {
        logger.warn(`could not load the changelog of ${key}`, e);
        if (!cancelled) setNotesError(e.message);
      });
    return () => {
      cancelled = true;
    };
  }, [tab, notes, notesError, details.model, details.id, key]);

  const loadPosts = (page: number) => {
    setMorePosts(true);
    setPostsError(null);
    api
      .gbPosts(details.model, details.id, page)
      .then((result) =>
        setPosts((before) => {
          // A comment written meanwhile moves the pages: none is listed twice.
          const known = new Set((page === 1 ? [] : (before?.records ?? [])).map((p) => p.id));
          const records = [...(page === 1 ? [] : (before?.records ?? [])), ...result.records.filter((p) => !known.has(p.id))];
          return { records, total: result.total, page, done: result.isComplete || result.records.length === 0 };
        }),
      )
      .catch((e: Error) => {
        logger.warn(`could not load the comments of ${key} (page ${page})`, e);
        setPostsError(e.message);
      })
      .finally(() => setMorePosts(false));
  };

  useEffect(() => {
    // Turned off by the author: GameBanana refuses to list them.
    if (details.commentsHidden) return;
    if (tab === "comments" && !posts && !postsError && !morePosts) loadPosts(1);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab, posts, postsError]);

  const terms = details.licenseTerms;
  const hasTerms = terms.allowed.length + terms.ask.length + terms.forbidden.length > 0;
  const tabs: { id: Tab; label: string }[] = [
    { id: "description", label: "Description" },
    { id: "changelog", label: details.updateCount > 0 ? `Changelog (${details.updateCount})` : "Changelog" },
    { id: "comments", label: !details.commentsHidden && (details.comments ?? 0) > 0 ? `Comments (${details.comments})` : "Comments" },
    { id: "license", label: "License" },
  ];

  return (
    <div className="mod-page-tabs">
      <div className="tabs" role="tablist" aria-label="About this mod">
        {tabs.map((t) => (
          <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} className={`tab${tab === t.id ? " active" : ""}`} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>

      {tab === "description" && (
        <div role="tabpanel" aria-label="Description">
          {details.descriptionHtml.trim() ? <Rich html={details.descriptionHtml} /> : <p className="muted">{details.shortDescription ?? "No description."}</p>}
          {details.credits.length > 0 && (
            <>
              <h3>Credits</h3>
              <p className="muted">{details.credits.join(" · ")}</p>
            </>
          )}
        </div>
      )}

      {tab === "changelog" && (
        <div role="tabpanel" aria-label="Changelog">
          {notesError ? (
            <p className="muted">
              The changelog could not be loaded: {notesError}{" "}
              <button type="button" className="link" onClick={() => setNotesError(null)}>
                Try again
              </button>
            </p>
          ) : !notes ? (
            <Spinner label="Loading the changelog…" />
          ) : notes.records.length === 0 ? (
            <p className="muted">The author has posted no update notes for this {details.model === "Sound" ? "sound" : "mod"}.</p>
          ) : (
            <>
              <ol className="note-list">
                {notes.records.map((note) => (
                  <li key={note.id} className="note">
                    <div className="note-head">
                      <strong>{note.name}</strong>
                      {note.version && <Badge>{versionLabel(note.version)}</Badge>}
                      <span className="faint small">{formatDate(note.date)}</span>
                    </div>
                    {note.changes.length > 0 && (
                      <ul className="change-list">
                        {note.changes.map((change, index) => (
                          // biome-ignore lint/suspicious/noArrayIndexKey: a fixed list
                          <li key={index}>
                            {change.kind && <Badge tone="info">{change.kind}</Badge>} {change.text}
                          </li>
                        ))}
                      </ul>
                    )}
                    {note.textHtml.trim() && <Rich html={note.textHtml} />}
                  </li>
                ))}
              </ol>
              {notes.total > notes.records.length && (
                <p className="faint small">
                  The newest {notes.records.length} of {notes.total} update notes.{" "}
                  <button type="button" className="link" onClick={() => void api.openExternal(details.profileUrl)}>
                    All of them on GameBanana <ExternalLink size={12} aria-hidden />
                  </button>
                </p>
              )}
            </>
          )}
        </div>
      )}

      {tab === "comments" && (
        <div role="tabpanel" aria-label="Comments">
          {details.commentsHidden ? (
            <p className="muted comments-off">The author turned comments off for this {details.model === "Sound" ? "sound" : "mod"} on GameBanana.</p>
          ) : !posts && postsError ? (
            <p className="muted">
              The comments could not be loaded: {postsError}{" "}
              <button type="button" className="link" onClick={() => loadPosts(1)}>
                Try again
              </button>
            </p>
          ) : !posts ? (
            <Spinner label="Loading the comments…" />
          ) : posts.records.length === 0 ? (
            <p className="muted">No comments yet.</p>
          ) : (
            <>
              <p className="faint small">The most popular comments first. Replies and new comments are written on GameBanana.</p>
              <ul className="post-list">
                {posts.records.map((post) => (
                  <li key={post.id} className="post">
                    <div className="post-head">
                      <strong>{post.author ?? "Someone"}</strong>
                      <span className="faint small" title={formatDate(post.date)}>
                        {timeAgo(post.date)}
                      </span>
                      {post.pinned && (
                        <Badge tone="accent">
                          <Pin size={11} aria-hidden /> Pinned
                        </Badge>
                      )}
                      {post.replies > 0 && (
                        <button type="button" className="link small post-replies" title={`Opens in your browser: ${post.profileUrl}`} onClick={() => void api.openExternal(post.profileUrl)}>
                          <MessageSquare size={12} aria-hidden /> {plural(post.replies, "reply", "replies")} on GameBanana
                        </button>
                      )}
                    </div>
                    <Rich html={post.textHtml} />
                    <button type="button" className="link small post-reply" title={`Opens in your browser: ${post.profileUrl}`} onClick={() => void api.openExternal(post.profileUrl)}>
                      Reply on GameBanana <ExternalLink size={11} aria-hidden />
                    </button>
                  </li>
                ))}
              </ul>
              <div className="row wrap">
                <span className="faint small">
                  {posts.records.length} of {plural(posts.total, "comment")} shown
                </span>
                {!posts.done && (
                  <Button size="sm" busy={morePosts} onClick={() => loadPosts(posts.page + 1)}>
                    More comments
                  </Button>
                )}
                {postsError && <span className="small" style={{ color: "var(--warning)" }}>More could not be loaded: {postsError}</span>}
              </div>
            </>
          )}
        </div>
      )}

      {tab === "license" && (
        <div role="tabpanel" aria-label="License">
          {details.license && details.license.length <= 400 && <p className="muted">{details.license}</p>}
          {hasTerms && (
            <div className="license-terms">
              {terms.allowed.length > 0 && (
                <div>
                  <h3>You may</h3>
                  <ul>
                    {terms.allowed.map((t) => (
                      <li key={t}>{t}</li>
                    ))}
                  </ul>
                </div>
              )}
              {terms.ask.length > 0 && (
                <div>
                  <h3>Ask the author first</h3>
                  <ul>
                    {terms.ask.map((t) => (
                      <li key={t}>{t}</li>
                    ))}
                  </ul>
                </div>
              )}
              {terms.forbidden.length > 0 && (
                <div>
                  <h3>You may not</h3>
                  <ul>
                    {terms.forbidden.map((t) => (
                      <li key={t}>{t}</li>
                    ))}
                  </ul>
                </div>
              )}
            </div>
          )}
          {details.license && details.license.length > 400 && (
            // A whole licence text (some authors paste one in) stays folded away.
            <details className="license-text">
              <summary>The full licence text ({Math.round(details.license.length / 1000)}k characters)</summary>
              <p className="muted">{details.license}</p>
            </details>
          )}
          {!details.license && !hasTerms && <p className="muted">The author has set no licence for this {details.model === "Sound" ? "sound" : "mod"}.</p>}
        </div>
      )}
    </div>
  );
}
