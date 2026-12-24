/**
 * Windows of the app that lie over the page, bottom to top. Only the one on
 * top can be reached: the page and the windows under it are made `inert`.
 *
 * Without that the Tab key walks into things that cannot be seen, and programs
 * that read the screen aloud or work it for someone find several windows that
 * each claim to be the only one.
 *
 * What is marked with `data-over-windows` stays in reach: the title bar, so
 * that the app can always be closed, and the messages in the corner.
 */
const KEEP = "[data-over-windows]";

const windows: HTMLElement[] = [];
const covered = new Set<HTMLElement>();

function cover(node: Element) {
  if (!(node instanceof HTMLElement) || node.inert || node.matches(KEEP)) return;
  if (node.querySelector(KEEP)) {
    for (const child of node.children) cover(child);
    return;
  }
  node.inert = true;
  covered.add(node);
}

function settle() {
  for (const node of covered) node.inert = false;
  covered.clear();
  // Everything beside the window on top, and beside each thing it lies in.
  let node = windows[windows.length - 1] as HTMLElement | null | undefined;
  while (node && node !== document.body && node.parentElement) {
    for (const other of node.parentElement.children) if (other !== node) cover(other);
    node = node.parentElement;
  }
}

/** Puts a window on top. Call `close` when it goes, before the focus is given back. */
export function openWindow(node: HTMLElement): { isTop: () => boolean; close: () => void } {
  windows.push(node);
  settle();
  return {
    isTop: () => windows[windows.length - 1] === node,
    close: () => {
      const at = windows.lastIndexOf(node);
      if (at >= 0) windows.splice(at, 1);
      settle();
    },
  };
}
