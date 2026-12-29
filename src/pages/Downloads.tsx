import { CircleAlert, CircleCheck, Clock, ClockAlert, Download, Gauge, Hourglass, Info, Pause, Play, RotateCcw, X } from "lucide-react";
import { Badge, Button, Empty, PageHead, Progress, Thumb } from "../components/ui";
import { api } from "../lib/api";
import { formatBytes, timeAgo } from "../lib/format";
import { isMature } from "../lib/mature";
import { isOpen } from "../lib/scans";
import type { DownloadItem } from "../lib/types";
import { useState } from "react";
import { useApp } from "../store/app";
import { configOf } from "../store/state";

type Filter = "all" | "active" | "completed" | "failed";

/** Not finished yet (a paused download too). */
const ACTIVE = new Set(["queued", "downloading", "paused", "waiting", "installing"]);

function matches(item: DownloadItem, filter: Filter): boolean {
  if (filter === "all") return true;
  if (filter === "active") return ACTIVE.has(item.status);
  if (filter === "completed") return item.status === "done";
  return item.status === "failed" || item.status === "cancelled";
}

/** "42%" of a download whose size is known. */
function percent(item: DownloadItem): string {
  return item.total > 0 ? `${Math.floor((item.received / item.total) * 100)}%` : "";
}

/** A server silent this long gets a notice (it is left after 20 seconds). */
const QUIET_NOTICE = 5;

/** What a running download should tell about its server, if anything. */
function Notice({ item }: { item: DownloadItem }) {
  if (item.quiet >= QUIET_NOTICE) {
    return (
      <div className="small row dl-note dl-warn" role="status">
        <ClockAlert size={13} aria-hidden />
        <span>
          Waiting for {item.server ?? "the server"}: nothing has arrived for {item.quiet} seconds. After 20 seconds of silence{" "}
          {item.site ? "the download stops; Retry goes on from the same byte." : "DCMM goes on from another GameBanana server, from the same byte."}
        </span>
      </div>
    );
  }
  if (item.slow) {
    return (
      <div className="small row dl-note dl-warn" role="status">
        <Gauge size={13} aria-hidden />
        <span>
          {item.site ?? "GameBanana"} is sending this slowly{item.speed > 0 ? ` (${formatBytes(item.speed)}/s)` : ""}. The servers may be busy or holding the speed down; a slow
          connection does the same. The download keeps going, and Pause keeps what has arrived.
        </span>
      </div>
    );
  }
  return null;
}

function eta(item: DownloadItem): string {
  if (item.speed <= 0 || item.total <= item.received) return "";
  const seconds = Math.round((item.total - item.received) / item.speed);
  if (seconds < 60) return `${seconds}s left`;
  return `${Math.floor(seconds / 60)}m ${seconds % 60}s left`;
}

export function Downloads() {
  const downloads = useApp((s) => s.downloads);
  const run = useApp((s) => s.run);
  const busy = useApp((s) => s.busy);
  const navigate = useApp((s) => s.navigate);
  const showInstalled = useApp((s) => s.showInstalled);
  const pauseDownload = useApp((s) => s.pauseDownload);
  const resumeDownload = useApp((s) => s.resumeDownload);
  const showConfigIn = useApp((s) => s.showConfigIn);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);
  const nsfwLikely = useApp((s) => s.settings.nsfwLikely);
  // Paused downloads are not "in progress", but they are not finished either.
  const unfinished = downloads.filter((d) => ACTIVE.has(d.status)).length;
  const [filter, setFilter] = useState<Filter>("all");
  const count = (f: Filter) => downloads.filter((d) => matches(d, f)).length;
  const shown = downloads.filter((d) => matches(d, filter));
  const filters: { value: Filter; label: string }[] = [
    { value: "all", label: "All" },
    { value: "active", label: "Active" },
    { value: "completed", label: "Completed" },
    { value: "failed", label: "Failed" },
  ];

  const act = async (key: string, action: () => Promise<DownloadItem[]>) => {
    const updated = await run(key, action);
    if (updated) useApp.setState({ downloads: updated });
  };
  // Many at once, after an update of everything or a reinstall.
  const waiting = downloads.filter((d) => d.status === "queued");
  const failed = downloads.filter((d) => d.status === "failed" && d.scan?.state !== "found");
  const each = (items: DownloadItem[], action: (id: string) => Promise<DownloadItem[]>) =>
    act("downloads", async () => {
      let list = downloads;
      for (const item of items) list = await action(item.id);
      return list;
    });

  return (
    <div className="page-inner">
      <PageHead
        title="Downloads"
        sub={`${count("active")} active, ${count("completed")} completed, ${count("failed")} failed, ${downloads.length} total`}
        actions={
          <>
            <div className="pills" role="group" aria-label="Show downloads">
              {filters.map((f) => (
                <button key={f.value} type="button" className={`pill${filter === f.value ? " active" : ""}`} aria-pressed={filter === f.value} onClick={() => setFilter(f.value)}>
                  {f.label} ({count(f.value)})
                </button>
              ))}
            </div>
            {waiting.length > 1 && (
              <Button variant="ghost" icon={<X size={14} aria-hidden />} busy={busy.downloads} title="The ones that are running go on" onClick={() => void each(waiting, api.cancelDownload)}>
                Cancel {waiting.length} waiting
              </Button>
            )}
            {failed.length > 1 && (
              <Button icon={<RotateCcw size={14} aria-hidden />} busy={busy.downloads} onClick={() => void each(failed, (id) => api.retryDownload(id))}>
                Retry {failed.length} failed
              </Button>
            )}
            <Button disabled={downloads.length === unfinished} onClick={() => void act("downloads", () => api.clearDownloads())}>
              Clear finished
            </Button>
          </>
        }
      />

      {shown.length === 0 ? (
        <Empty
          tall
          icon={<Download size={34} aria-hidden />}
          title={downloads.length === 0 ? "No downloads yet" : "No downloads found"}
          actions={
            downloads.length === 0 ? (
              <Button variant="primary" onClick={() => navigate("browse")}>
                Browse Store
              </Button>
            ) : undefined
          }
        >
          {downloads.length === 0
            ? "Mods you install from the Mods Store show up here with their progress."
            : "There are no downloads matching your current filter."}
        </Empty>
      ) : (
        <ul className="dl-list">
          {shown.map((item) => {
            const fraction = item.total > 0 ? item.received / item.total : null;
            return (
              <li key={item.id} className={`dl-row dl-${item.status}`}>
                <Thumb src={item.thumbnail} alt="" blur={isMature(item, nsfwLikely) && nsfwMode !== "show"} className="row-thumb" />
                <div className="grow dl-main">
                  <div className="row">
                    <strong className="truncate">{item.name}</strong>
                    {item.isUpdate && <Badge tone="info">Update</Badge>}
                  </div>
                  <div className="faint small truncate">
                    {item.fileName}
                    {item.site && ` · from ${item.site}`}
                  </div>
                  {item.status === "downloading" && (
                    <>
                      <Progress value={fraction} />
                      <div className="faint small dl-progress-line">
                        {formatBytes(item.received)}
                        {item.total > 0 && ` of ${formatBytes(item.total)}`}
                        {item.speed > 0 && ` · ${formatBytes(item.speed)}/s`}
                        {eta(item) && ` · ${eta(item)}`}
                        {item.pieces > 1 && ` · ${item.pieces} parts`}
                        {item.server && ` from ${item.server}`}
                      </div>
                      <Notice item={item} />
                      {item.switched && (
                        <div className="small row dl-note">
                          <Info size={13} aria-hidden /> {item.switched}
                        </div>
                      )}
                    </>
                  )}
                  {item.status === "paused" && (
                    <>
                      <Progress value={fraction} />
                      <div className="faint small row dl-paused-line">
                        <Pause size={12} aria-hidden /> Paused{percent(item) && ` at ${percent(item)}`} · {formatBytes(item.received)}
                        {item.total > 0 && ` of ${formatBytes(item.total)}`}
                      </div>
                      {item.note && (
                        <div className="small row dl-note">
                          <Info size={13} aria-hidden /> {item.note}
                        </div>
                      )}
                    </>
                  )}
                  {item.status === "installing" && (
                    <>
                      <Progress value={null} />
                      <div className="faint small">Unpacking and adding to your library…</div>
                    </>
                  )}
                  {item.status === "queued" && (
                    <div className="faint small row">
                      <Clock size={12} aria-hidden /> Waiting for a free slot
                    </div>
                  )}
                  {item.status === "waiting" && (
                    <div className="small row dl-note">
                      <Hourglass size={13} aria-hidden /> {item.note ?? "Waiting for Deadlock to close"}
                    </div>
                  )}
                  {item.status === "failed" && (
                    <div className="small dl-error">
                      <CircleAlert size={13} aria-hidden /> {item.error ?? "Failed"}
                    </div>
                  )}
                  {item.status === "cancelled" && <div className="faint small">Cancelled</div>}
                  {item.status === "done" && (
                    <div className="small dl-done">
                      <CircleCheck size={13} aria-hidden /> {item.config?.only ? "Downloaded" : "Installed"} {item.finishedAt ? timeAgo(item.finishedAt) : ""}
                    </div>
                  )}
                  {item.status === "done" && item.note && (
                    <div className="small row dl-note">
                      <Info size={13} aria-hidden /> {item.note}
                    </div>
                  )}
                </div>
                <div className="row">
                  {(item.status === "queued" || item.status === "downloading") && (
                    <Button size="sm" variant="ghost" icon={<Pause size={14} aria-hidden />} title="Stop for now and keep what has arrived" onClick={() => void pauseDownload(item.id)}>
                      Pause
                    </Button>
                  )}
                  {item.status === "paused" && (
                    <Button size="sm" icon={<Play size={14} aria-hidden />} title="Continue where it stopped" onClick={() => void resumeDownload(item.id)}>
                      Resume
                    </Button>
                  )}
                  {(item.status === "queued" || item.status === "downloading" || item.status === "paused" || item.status === "waiting") && (
                    <Button size="sm" variant="ghost" icon={<X size={14} aria-hidden />} onClick={() => void act(`dl:${item.id}`, () => api.cancelDownload(item.id))}>
                      Cancel
                    </Button>
                  )}
                  {item.status === "failed" && item.scan && isOpen(item.scan) && (
                    <Button size="sm" variant="ghost" icon={<Download size={14} aria-hidden />} title="DCMM never runs anything from a mod, but look at who made it" onClick={() => void act(`dl:${item.id}`, () => api.retryDownload(item.id, true))}>
                      Download anyway
                    </Button>
                  )}
                  {(item.status === "failed" || item.status === "cancelled") && item.scan?.state !== "found" && (
                    <Button size="sm" icon={<RotateCcw size={14} aria-hidden />} onClick={() => void act(`dl:${item.id}`, () => api.retryDownload(item.id))}>
                      Retry
                    </Button>
                  )}
                  {item.status === "done" && item.config && (
                    <Button size="sm" icon={<Gauge size={14} aria-hidden />} title="The settings for gameinfo.gi in this download. Nothing is written before you say so." onClick={() => showConfigIn(configOf(item))}>
                      Look at the config
                    </Button>
                  )}
                  {item.status === "done" && item.modId && (
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        navigate("library");
                        showInstalled(item.modId);
                      }}
                    >
                      Show mod
                    </Button>
                  )}
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
