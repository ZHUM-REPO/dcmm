// DCMM's window is drawn by a web view, but it is no web page: its pictures
// and links are not dragged about, and neither a key nor a right-click offers
// to print or to save it. (F5 still loads it again, should it ever hang.)

/** Printing, saving the page, the web view's downloads, the source, and a cursor in the text. */
function isForPages(e: KeyboardEvent): boolean {
  return e.key === "F7" || ((e.ctrlKey || e.metaKey) && !e.altKey && ["p", "s", "j", "u"].includes(e.key.toLowerCase()));
}

/** Where text is written or marked, the right-click brings Copy and Paste. */
function hasText(target: EventTarget | null): boolean {
  const writes = target instanceof Element && target.closest("input, textarea, [contenteditable]");
  return Boolean(writes) || !(window.getSelection()?.isCollapsed ?? true);
}

/** What DCMM does itself with a key or a click has happened before: these come last. */
export function behaveLikeAnApp() {
  window.addEventListener("dragstart", (e) => e.preventDefault());
  window.addEventListener("contextmenu", (e) => {
    if (!hasText(e.target)) e.preventDefault();
  });
  window.addEventListener("keydown", (e) => {
    if (isForPages(e)) e.preventDefault();
  });
}
