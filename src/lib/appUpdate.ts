import { newerOf } from "./changelog";
import type { AppUpdateStatus } from "./types";

/** What a check says that found nothing to fetch, without a full stop. */
export function upToDateLine({ current, version, channel }: AppUpdateStatus): string {
  if (channel !== "stable") return `DCMM ${current} is the newest version`;
  if (!version) return `No version is Stable yet: the first one will be DCMM 1.0. Until then DCMM ${current} stays as it is, and new versions come to Experimental only`;
  if (version !== current && newerOf(version, current) === current) return `DCMM ${current} is newer than the newest Stable version (${version}) and stays until a newer one is Stable`;
  return `DCMM ${current} is the newest Stable version`;
}
