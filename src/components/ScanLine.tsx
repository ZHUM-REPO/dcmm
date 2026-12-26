import { ShieldAlert, ShieldCheck, ShieldQuestionMark } from "lucide-react";
import { scanWords } from "../lib/scans";
import type { Scan } from "../lib/types";

/** What GameBanana's scan says about a file, in a word; the rest when pointed at. */
export function ScanLine({ scan }: { scan: Scan }) {
  const { label, text, tone } = scanWords(scan);
  const Icon = tone === "success" ? ShieldCheck : tone === "danger" ? ShieldAlert : ShieldQuestionMark;
  return (
    <span className={`scan scan-${tone}`} title={text}>
      <Icon size={12} aria-hidden /> {label}
    </span>
  );
}
