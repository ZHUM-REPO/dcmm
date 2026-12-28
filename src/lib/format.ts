// Small display helpers.

/** The country in the language of the PC. Not everything that a system calls
 *  its language is one: Linux without any says "c". */
function country(): string {
  try {
    return new Intl.Locale(navigator.language).maximize().region ?? "US";
  } catch {
    // quiet: this runs before the log, and a date in the American order is no fault.
    return "US";
  }
}

/** DCMM speaks English, so its dates do, too, in the calendar and the digits
 *  that go with it. Their order and the clock are as usual where the PC is. */
export const LOCALE = `en-${country()}-u-ca-gregory-nu-latn`;

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const value = bytes / 1024 ** index;
  return `${value >= 100 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

export function formatCount(value: number): string {
  if (value >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`;
  if (value >= 10_000) return `${Math.round(value / 1000)}k`;
  if (value >= 1000) return `${(value / 1000).toFixed(1)}k`;
  return String(value);
}

export function formatDate(unixSeconds: number): string {
  if (!unixSeconds) return "unknown";
  return new Date(unixSeconds * 1000).toLocaleDateString(LOCALE, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

/** "2026-10-13", a day of the calendar: Oct 13, 2026. */
export const dayInWords = (day: string): string => formatDate(Date.parse(`${day}T12:00:00`) / 1000);

export function formatDateTime(unixSeconds: number): string {
  if (!unixSeconds) return "unknown";
  return new Date(unixSeconds * 1000).toLocaleString(LOCALE, {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** `today at 16:20`, `yesterday at 9:05`, `on 24 Dec at 16:20`. */
export function dayAndTime(unixSeconds: number): string {
  const then = new Date(unixSeconds * 1000);
  const time = then.toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });
  const day = (daysBack: number) => {
    const date = new Date();
    date.setDate(date.getDate() - daysBack);
    return date.toDateString();
  };
  if (then.toDateString() === day(0)) return `today at ${time}`;
  if (then.toDateString() === day(1)) return `yesterday at ${time}`;
  return `on ${then.toLocaleDateString(LOCALE, { day: "numeric", month: "short" })} at ${time}`;
}

export function timeAgo(unixSeconds: number): string {
  if (!unixSeconds) return "unknown";
  const seconds = Math.max(0, Date.now() / 1000 - unixSeconds);
  const steps: [number, string][] = [
    [60, "second"],
    [60, "minute"],
    [24, "hour"],
    [30, "day"],
    [12, "month"],
    [Number.POSITIVE_INFINITY, "year"],
  ];
  let value = seconds;
  for (const [size, unit] of steps) {
    if (value < size) {
      const rounded = Math.floor(value);
      if (unit === "second" && rounded < 45) return "just now";
      return `${rounded} ${unit}${rounded === 1 ? "" : "s"} ago`;
    }
    value /= size;
  }
  return "long ago";
}

export function percent(fraction: number, digits = 1): string {
  return `${(fraction * 100).toFixed(digits)}%`;
}

/** "Haze", "Abrams and Haze", "Abrams, Haze, Ivy and 3 more". */
export function listed(names: string[], most = 3): string {
  if (names.length <= 1) return names.join("");
  const shown = names.length > most ? [...names.slice(0, most), `${names.length - most} more`] : names;
  return `${shown.slice(0, -1).join(", ")} and ${shown[shown.length - 1]}`;
}

export function plural(count: number, noun: string, pluralForm = `${noun}s`): string {
  return `${count} ${count === 1 ? noun : pluralForm}`;
}

/** Like `plural`, with the number shortened for display: "1 like", "1.7k views". */
export function countOf(count: number, noun: string, pluralForm = `${noun}s`): string {
  return `${formatCount(count)} ${count === 1 ? noun : pluralForm}`;
}

const KIND_LABELS: Record<string, string> = {
  skin: "Skin",
  sound: "Sound",
  hud: "HUD",
  map: "Map",
  effects: "Effects",
  gameplay: "Gameplay",
  other: "Other",
};

export function kindLabel(kind: string): string {
  return KIND_LABELS[kind] ?? "Other";
}

/** Same normalisation as `hero_key` on the Rust side. */
export function heroKey(name: string): string {
  return name
    .trim()
    .toLowerCase()
    .replace(/^the /, "")
    .replace(/[^\p{L}\p{N}]/gu, "");
}

/** A version as a label: "1.2" becomes "v1.2"; "v1.2", "V2" or "Version 3"
 *  are left as the author wrote them. */
export function versionLabel(version: string): string {
  const text = version.trim();
  return /^v/i.test(text) ? text : `v${text}`;
}

/** The length of a match: "50:26". */
export function matchLength(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** Time played: "42 min" below two hours, then whole hours ("1,204 h"). */
export function playTime(seconds: number): string {
  return seconds < 7200 ? `${Math.round(seconds / 60)} min` : `${Math.round(seconds / 3600).toLocaleString("en-US")} h`;
}
