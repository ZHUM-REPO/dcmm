// What the download queue needs to know about a file on GameBanana. Shared by
// the details dialog and the install button on a store card.

import { htmlToText } from "./sanitize";
import type { GbDetails, RemoteFile, WantedFile } from "./types";

/** A short name for one of a mod's files: the author's description of it
 *  when that is short, otherwise its file name without the extension and the
 *  code GameBanana appends (`_a1b2c`). */
export function fileLabel(file: RemoteFile): string {
  const description = file.description?.trim();
  if (description && description.length <= 48) return description;
  const stem = file.name.replace(/\.[^.]+$/, "").replace(/_[0-9a-z]{5}$/i, "");
  return stem.replace(/_+/g, " ").trim() || file.name;
}

/** A download of `file`. A GameBanana page is one library entry, so a file
 *  of a page the library already has joins that entry (as a variant, when it
 *  changes the same things). `replace` makes it an update instead: it takes
 *  the place of the file `fileKey` of the mod `modId` (without a key, of the
 *  same download by name). `useAfter` puts the file in use once it is there. */
export function buildDownloadRequest(
  details: GbDetails,
  file: RemoteFile,
  replace: { modId: string; fileKey?: string | null } | null = null,
  useAfter = false,
): WantedFile {
  return {
    model: details.model,
    itemId: details.id,
    fileId: file.id,
    fileName: file.name,
    fileSize: file.size,
    fileAdded: file.dateAdded,
    name: details.name,
    author: details.author,
    category: details.rootCategory ?? details.category,
    hero: details.hero,
    thumbnail: details.thumbnail,
    images: details.images.slice(0, 6),
    description: details.shortDescription ?? (htmlToText(details.descriptionHtml) || null),
    // The page's version is that of its present files.
    version: file.archived ? null : details.version,
    nsfw: details.nsfw,
    replaceModId: replace?.modId ?? null,
    replacesFile: replace?.fileKey ?? null,
    fileLabel: fileLabel(file),
    useAfter,
    md5: file.md5,
    scan: file.scan,
  };
}
