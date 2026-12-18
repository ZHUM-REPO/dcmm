// What the download queue needs to know about a file on GameBanana. Shared by
// the details dialog and the install button on a store card.

import { htmlToText } from "./sanitize";
import type { DownloadRequest, GbDetails, RemoteFile } from "./types";

/** A short name for one of a mod's files: the author's description of it
 *  when that is short, otherwise its file name without the extension and the
 *  code GameBanana appends (`_a1b2c`). */
export function fileLabel(file: RemoteFile): string {
  const description = file.description?.trim();
  if (description && description.length <= 48) return description;
  const stem = file.name.replace(/\.[^.]+$/, "").replace(/_[0-9a-z]{5}$/i, "");
  return stem.replace(/_+/g, " ").trim() || file.name;
}

/** With `label`, the library entry is called "Mod name (label)": used when
 *  more than one file of a mod ends up in the library, where they would
 *  otherwise carry the same name. */
export function buildDownloadRequest(details: GbDetails, file: RemoteFile, replaceModId: string | null, label?: string): DownloadRequest {
  return {
    model: details.model,
    itemId: details.id,
    fileId: file.id,
    fileName: file.name,
    fileSize: file.size,
    fileAdded: file.dateAdded,
    name: label ? `${details.name} (${label})` : details.name,
    author: details.author,
    category: details.rootCategory ?? details.category,
    hero: details.hero,
    thumbnail: details.thumbnail,
    images: details.images.slice(0, 6),
    description: details.shortDescription ?? (htmlToText(details.descriptionHtml) || null),
    version: details.version,
    nsfw: details.nsfw,
    replaceModId,
    md5: file.md5,
  };
}
