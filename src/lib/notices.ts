import { formatDate, plural } from "./format";
import { updatedAt } from "./storeFilter";
import type { GbSummary } from "./types";

type NoticeKind = "otherGame" | "withheld" | "removed" | "obsolete" | "outdated" | "recent";

interface ModNotice {
  kind: NoticeKind;
  /** Short form, for a card. */
  label: string;
  /** Full sentence, for the mod's page. */
  text: string;
  tone: "info" | "warning" | "danger";
}

/** A mod counts as updated recently for this many days. */
const RECENT_DAYS = 7;
const DAY = 86_400;

/** What a user should know about a mod before installing it, most serious
 *  first. `outdatedBefore` is the day set in Settings > Mods Store (seconds). */
export function modNotices(
  mod: GbSummary & { withheld?: boolean; removed?: boolean; otherGame?: string | null },
  outdatedBefore: number | null,
  now: number,
): ModNotice[] {
  // Nothing else matters then: the rest is about what a mod does in Deadlock.
  if (mod.otherGame) return [{ kind: "otherGame", label: "Another game", tone: "warning", text: `This is for ${mod.otherGame}, not for Deadlock. DCMM does not install it.` }];
  const notices: ModNotice[] = [];
  const updated = updatedAt(mod);
  if (mod.withheld) {
    notices.push({
      kind: "withheld",
      label: "Withheld",
      tone: "danger",
      text: "GameBanana's staff are withholding this submission until its author fixes something. Its files may not be available.",
    });
  } else if (mod.removed) {
    notices.push({ kind: "removed", label: "Removed", tone: "warning", text: "This submission was removed or hidden on GameBanana." });
  }
  if (mod.obsolete) {
    notices.push({
      kind: "obsolete",
      label: "Obsolete",
      tone: "warning",
      text: "The author marked this as obsolete: it was replaced, or it no longer works. Look for a newer one before installing it.",
    });
  }
  if (outdatedBefore !== null && updated > 0 && updated < outdatedBefore) {
    notices.push({
      kind: "outdated",
      label: "Outdated",
      tone: "warning",
      text: `Not updated since ${formatDate(updated)}, before the game's last big update (${formatDate(outdatedBefore)}). It may not work any more.`,
    });
  }
  // A new upload is not an update: the change has to come a day after it was added.
  const days = Math.floor((now - updated) / DAY);
  if (updated - mod.dateAdded > DAY && days >= 0 && days < RECENT_DAYS) {
    notices.push({
      kind: "recent",
      label: "Updated",
      tone: "info",
      text: days === 0 ? "Updated today." : `Updated ${plural(days, "day")} ago.`,
    });
  }
  return notices;
}
