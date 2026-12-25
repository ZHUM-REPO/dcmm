import { type MouseEvent, useMemo } from "react";
import { api } from "../lib/api";
import { sanitizeHtml } from "../lib/sanitize";

/** Links inside text from GameBanana must never navigate the app window. */
function openLinksOutside(event: MouseEvent<HTMLDivElement>) {
  const anchor = (event.target as HTMLElement).closest("a");
  if (!anchor) return;
  event.preventDefault();
  const href = anchor.getAttribute("href");
  if (href) void api.openExternal(href);
}

/** HTML from GameBanana, with everything taken out that is no text or picture
 *  (see lib/sanitize.ts). */
export function Rich({ html, className = "" }: { html: string; className?: string }) {
  const clean = useMemo(() => sanitizeHtml(html), [html]);
  if (!clean.trim()) return null;
  // biome-ignore lint/a11y/useKeyWithClickEvents: Enter on a link inside is a click as well
  // biome-ignore lint/a11y/noStaticElementInteractions: only links inside it do something
  // biome-ignore lint/security/noDangerouslySetInnerHtml: this is the one place, and it was sanitized
  return <div className={className ? `rich ${className}` : "rich"} onClick={openLinksOutside} dangerouslySetInnerHTML={{ __html: clean }} />;
}
