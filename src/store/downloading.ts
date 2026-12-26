// Downloads, and what is said when they are done.

import { api, describeError } from "../lib/api";
import { listed } from "../lib/format";
import { buildDownloadRequest } from "../lib/install";
import { logger } from "../lib/log";
import { isMature, itemKey, veilOf } from "../lib/mature";
import { isOpen, scanWords } from "../lib/scans";
import type { DownloadItem, DownloadRequest, GbSummary, WantedFile } from "../lib/types";
import type { AppStore, CollectionDownload, GetApp, SetApp, Toast } from "./state";

/** Whether a file is still on its way: a paused one is not, and one that waits
 *  for the end of a game says so itself. */
export const isUnderWay = (item: DownloadItem): boolean => item.status === "queued" || item.status === "downloading" || item.status === "installing";

/** How far these files are together, from 0 to 1; null: not known yet. */
export function progressOf(downloads: DownloadItem[], files: number[]): number | null {
  const mine = files.map((f) => downloads.find((d) => d.fileId === f)).filter((d) => d !== undefined);
  const total = mine.reduce((sum, d) => sum + d.total, 0);
  if (total === 0) return null;
  return mine.reduce((sum, d) => sum + (d.finishedAt ? d.total : d.received), 0) / total;
}

/** The one message after "Download all". */
export function batchDone(batch: Batch, show: (modId: string) => void): [Toast["level"], string, Toast["action"]] {
  const { modName, size, arrived, off, modId } = batch;
  logger.info(`"${modName}": ${arrived} of ${size} files arrived, ${off} switched off`);
  const there = arrived === size ? `All ${size} files of "${modName}" are there.` : `${arrived} of ${size} files of "${modName}" are there.`;
  const rest = off === 0 ? "" : ` ${off === 1 ? "One changes" : `${off} change`} the same things as what is in use and ${off === 1 ? "is" : "are"} switched off.`;
  return [arrived === 0 ? "warning" : "success", there + rest, modId ? { label: "Choose", run: () => show(modId) } : undefined];
}

/** Files asked for together with "Download all", by their GameBanana number. */
interface Batch {
  modName: string;
  /** Still on their way. */
  left: Set<number>;
  size: number;
  arrived: number;
  /** Arrived switched off, because they change what is in use. */
  off: number;
  modId: string | null;
}

export const batches = new Map<number, Batch>();

/** A request that passed: one without a scan result is there because somebody wants it. */
const asked = ({ scan, ...request }: WantedFile): DownloadRequest => ({ ...request, unscanned: isOpen(scan) });

export const downloadingActions = (set: SetApp, get: GetApp) =>
  ({
    downloadCollection: async (mods, progress) => {
      const result: CollectionDownload = { queued: 0, needChoice: [], failed: [] };
      const rarSupported = get().boot?.rarSupported ?? true;
      const veiled = (mod: GbSummary) => isMature(mod, get().settings.nsfwLikely) && veilOf(get().settings.nsfwMode, get().nsfwChoices[itemKey(mod.model, mod.id)]) !== "shown";
      let done = 0;
      for (const mod of mods) {
        try {
          const details = await api.gbDetails(mod.model, mod.id);
          const files = details.files.filter((f) => !f.archived);
          const only = files.length === 1 ? files[0] : null;
          if (only?.scan.state !== "clean" || details.removed || veiled(mod) || (/\.rar$/i.test(only.name) && !rarSupported)) {
            logger.info(`collection download: "${mod.name}" is left for its own page (${files.length} file(s))`);
            result.needChoice.push(mod);
          } else {
            set({ downloads: await api.downloadMod(buildDownloadRequest(details, only)) });
            result.queued += 1;
          }
        } catch (error) {
          logger.warn(`collection download: "${mod.name}" failed`, error);
          result.failed.push(mod);
        }
        done += 1;
        progress(done);
      }
      logger.info(`collection download: ${result.queued} queued, ${result.needChoice.length} need a choice, ${result.failed.length} failed`);
      return result;
    },
    importPaths: async (paths) => {
      if (paths.length === 0) return;
      // Results arrive as toasts and a library event from the backend.
      await get().run("import", () => api.importFiles(paths));
    },
    passScan: async (files) => {
      const names = (some: typeof files) => listed(some.map((f) => `"${f.fileName}"`), 5);
      const found = files.filter((f) => f.scan.state === "found");
      if (found.length > 0) {
        logger.warn(`left out for what the scan found: ${names(found)}`);
        get().toast("error", `GameBanana's virus scan found something in ${names(found)}. DCMM does not download ${found.length === 1 ? "it" : "them"}.`);
      }
      const open = files.filter((f) => isOpen(f.scan));
      const clean = files.filter((f) => f.scan.state === "clean");
      if (open.length === 0) return clean;
      const one = open.length === 1;
      const only = scanWords(open[0].scan);
      const answer = await get().choose({
        title: one ? "Download a file that was not scanned?" : `Download ${open.length} files that were not scanned?`,
        message: `${one ? `${only.text}: ${names(open)}` : `GameBanana's virus scan has no result for ${names(open)}`}. ${open.some((f) => f.scan.state === "waiting") ? "It is usually done within minutes. " : ""}DCMM never runs anything from a mod, but look at who made it before you go on.`,
        confirmLabel: "Download anyway",
        altLabel: clean.length > 0 ? `Only the other ${clean.length === 1 ? "one" : clean.length}` : undefined,
      });
      logger.info(`${open.length} file(s) without a scan result: ${answer}`);
      return answer === "confirm" ? files.filter((f) => f.scan.state !== "found") : answer === "alt" ? clean : [];
    },
    queueDownload: async (request) => {
      const [passed] = await get().passScan([request]);
      if (!passed) return;
      const downloads = await get().run(`download:${request.fileId}`, () => api.downloadMod(asked(passed)));
      if (downloads) {
        set({ downloads });
        get().downloadToast(`Downloading "${request.name}"`, [request.fileId]);
      }
    },
    queueDownloads: async (wanted, modName) => {
      const requests = await get().passScan(wanted);
      let downloads: DownloadItem[] | null = null;
      for (const request of requests) {
        const answer = await get().run(`download:${request.fileId}`, () => api.downloadMod(asked(request)));
        if (answer) downloads = answer;
      }
      if (downloads) {
        set({ downloads });
        logger.info(`queued ${requests.length} file(s) of "${modName}"`);
        get().downloadToast(`Downloading ${requests.length} files of "${modName}"`, requests.map((r) => r.fileId));
      }
    },
    queueAllFiles: async (wanted, modName) => {
      const requests = await get().passScan(wanted);
      if (requests.length === 0) return;
      const batch: Batch = { modName, left: new Set(requests.map((r) => r.fileId)), size: requests.length, arrived: 0, off: 0, modId: null };
      for (const request of requests) batches.set(request.fileId, batch);
      let downloads: DownloadItem[] | null = null;
      for (const request of requests) {
        const answer = await get().run(`download:${request.fileId}`, () => api.downloadMod(asked(request)));
        if (answer) downloads = answer;
        else {
          // Not taken: said by the error message, and nothing to wait for.
          batches.delete(request.fileId);
          batch.left.delete(request.fileId);
        }
      }
      if (!downloads) return;
      set({ downloads });
      logger.info(`queued all ${requests.length} missing files of "${modName}"`);
      get().downloadToast(`Downloading ${requests.length} files of "${modName}"`, requests.map((r) => r.fileId));
    },
    donePicking: (modId, fileId) => set((s) => ({ filePicks: s.filePicks.filter((p) => !(p.modId === modId && p.fileId === fileId)) })),
    pauseDownload: async (id) => {
      const downloads = await get().run(`dl:${id}`, () => api.pauseDownload(id));
      if (downloads) set({ downloads });
    },
    resumeDownload: async (id) => {
      const downloads = await get().run(`dl:${id}`, () => api.resumeDownload(id));
      if (downloads) set({ downloads });
    },
    quickInstall: async (mod) => {
      const key = `${mod.model}:${mod.id}`;
      const open = () => get().showMod({ model: mod.model, id: mod.id });
      // Mature mods are confirmed in the details dialog, as before.
      if (isMature(mod, get().settings.nsfwLikely) && veilOf(get().settings.nsfwMode, get().nsfwChoices[key]) !== "shown") return open();
      const details = await get().run(`quick:${key}`, () => api.gbDetails(mod.model, mod.id));
      if (!details) return;
      const files = details.files.filter((f) => !f.archived);
      const only = files.length === 1 ? files[0] : null;
      const rarSupported = get().boot?.rarSupported ?? true;
      if (!only || details.removed || (/\.rar$/i.test(only.name) && !rarSupported)) {
        logger.info(`quick install of "${mod.name}": ${files.length} file(s) to choose from, opening the details`);
        return open();
      }
      logger.info(`quick install of "${mod.name}": queueing its only file ${only.name}`);
      set((s) => ({ quickQueued: { ...s.quickQueued, [key]: only.id } }));
      await get().queueDownload(buildDownloadRequest(details, only));
    },
    checkUpdates: async (quiet = false) => {
      if (get().busy.updates) return;
      set((s) => ({ busy: { ...s.busy, updates: true } }));
      try {
        const result = await api.checkUpdates();
        get().setLibrary(result.library);
        if (result.updates > 0) {
          get().toast("info", `${result.updates} mod update${result.updates === 1 ? "" : "s"} available`);
        } else if (!quiet) {
          get().toast(
            result.failed > 0 && result.failed === result.checked ? "warning" : "success",
            result.checked === 0
              ? "No mods to check: yours were all added from files"
              : result.failed === result.checked
                ? `Could not check for updates: ${get().library.mods.some((m) => m.source.type === "site") ? "no site answered" : "GameBanana could not be reached"}`
                : "All mods are up to date",
          );
        }
      } catch (error) {
        logger.warn("update check failed", error);
        if (!quiet) get().toast("error", describeError(error));
      } finally {
        set((s) => {
          const { updates: _done, ...busy } = s.busy;
          return { busy };
        });
      }
    },
    updateMods: async (id, file = null) => {
      const { mods } = get().library;
      const wanted = mods.filter((m) => (id ? m.id === id : m.update));
      const allowed = await get().mayUpdate(wanted);
      if (!allowed) return;
      const downloads = await get().run(id ? `mod:${id}` : "update-all", () => (id || allowed.length === wanted.length ? api.updateMods(id, file) : api.updateSelected(allowed.map((m) => m.id))));
      if (downloads) set({ downloads });
    },
  }) satisfies Partial<AppStore>;
