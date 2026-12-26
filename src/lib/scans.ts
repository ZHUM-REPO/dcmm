// What GameBanana's scan of the files people upload says, in words.

import type { Scan } from "./types";

export interface ScanWords {
  label: string;
  text: string;
  tone: "success" | "warning" | "danger";
}

/** `many`: about the files of a mod, not one file. */
export function scanWords(scan: Scan, many = false): ScanWords {
  const it = many ? "a file of this mod" : "this file";
  const note = scan.note?.replace(/\.$/, "") ?? "";
  switch (scan.state) {
    case "clean":
      return { label: "Scanned", text: `GameBanana's virus scan found nothing in ${many ? "the files of this mod" : it}`, tone: "success" };
    case "waiting":
      return { label: "Not scanned yet", text: `GameBanana has not finished scanning ${it}`, tone: "warning" };
    case "found":
      return { label: "Virus found", text: `GameBanana's virus scan found something in ${it} ("${note}")`, tone: "danger" };
    default:
      return { label: "Not scanned", text: `GameBanana's scan says nothing good or bad about ${it}: ${note}`, tone: "warning" };
  }
}

/** Whether it takes a question before the file is downloaded. */
export const isOpen = (scan: Scan): boolean => scan.state === "waiting" || scan.state === "unscanned";
