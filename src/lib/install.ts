// What the download queue needs to know about a file on GameBanana. Shared by
// the details dialog and the install button on a store card.

import { htmlToText } from "./sanitize";
import type { DownloadRequest, GbDetails, RemoteFile } from "./types";

export function buildDownloadRequest(details: GbDetails, file: RemoteFile, replaceModId: string | null): DownloadRequest {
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
    version: details.version,
    nsfw: details.nsfw,
    replaceModId,
    md5: file.md5,
  };
}
