// Mod descriptions come from GameBanana as HTML written by strangers. They are
// reduced to plain formatting before being shown: no scripts, styles, forms,
// frames or event handlers, and only https links and images.

import DOMPurify from "dompurify";

const ALLOWED_TAGS = [
  "a", "b", "strong", "i", "em", "u", "s", "del", "br", "p", "div", "span",
  "ul", "ol", "li", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "code",
  "pre", "hr", "img", "table", "thead", "tbody", "tr", "th", "td", "small", "sub", "sup",
];

let hooked = false;

function installHooks() {
  if (hooked) return;
  hooked = true;
  DOMPurify.addHook("afterSanitizeAttributes", (node) => {
    if (!(node instanceof Element)) return;
    for (const attribute of ["href", "src"]) {
      const value = node.getAttribute(attribute);
      if (value !== null && !/^https:\/\//i.test(value.trim())) {
        node.removeAttribute(attribute);
      }
    }
    if (node.tagName === "A") {
      node.setAttribute("rel", "noopener noreferrer nofollow");
      node.setAttribute("target", "_blank");
    }
    if (node.tagName === "IMG") {
      if (!node.getAttribute("src")) node.remove();
      else {
        node.setAttribute("loading", "lazy");
        node.setAttribute("referrerpolicy", "no-referrer");
      }
    }
  });
}

export function sanitizeHtml(html: string): string {
  installHooks();
  return DOMPurify.sanitize(html, {
    ALLOWED_TAGS,
    ALLOWED_ATTR: ["href", "src", "alt", "title"],
    ALLOW_DATA_ATTR: false,
    ALLOW_ARIA_ATTR: false,
  });
}

/** Plain text of an HTML fragment (for short previews). */
export function htmlToText(html: string, max = 240): string {
  const clean = DOMPurify.sanitize(html, { ALLOWED_TAGS: [], ALLOWED_ATTR: [] });
  const text = clean.replace(/\s+/g, " ").trim();
  return text.length > max ? `${text.slice(0, max - 1)}…` : text;
}
