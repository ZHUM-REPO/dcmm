// A mod as a card with its picture.

import { ArrowUpCircle, FileX, Hourglass, Swords, Trash2 } from "lucide-react";
import type { MouseEvent as ReactMouseEvent } from "react";
import { Toggle } from "../ui";
import { useInstalledBlur } from "../../lib/useMature";
import { kindLabel } from "../../lib/format";
import { originMark } from "../../lib/modFiles";
import type { InstalledMod, ModHealth } from "../../lib/types";
import { useApp } from "../../store/app";
import { LibraryClip } from "../ListenButton";
import { ModThumb } from "../ModThumb";
import { ReportedMark } from "../ModReports";
import { HealthMark, SelectBox, type Selecting } from "./marks";
import { downloadedText, filesInUse, HELD_TITLE, MISSING_TITLE } from "./words";

interface CardProps {
  mod: InstalledMod;
  enabled: boolean;
  priority: number | null;
  conflict: string | null;
  /** Listed newest download first: show when it was downloaded. */
  recent: boolean;
  health: ModHealth | undefined;
  selecting: Selecting;
  /** Opens the mod's right-click menu. */
  onMenu: (e: ReactMouseEvent) => void;
  /** Its files were deleted outside DCMM. */
  filesMissing: boolean;
}

/** One installed mod in the grid view: picture, name, on/off switch, remove.
 *  The load order is changed in the list view. */
export function Card({ mod, enabled, priority, conflict, recent, health, selecting, onMenu, filesMissing }: CardProps) {
  const busy = useApp((s) => s.busy[`mod:${mod.id}`]);
  const blurred = useInstalledBlur(mod);
  const marked = useApp((s) => s.settings.updateBadges);
  const toggleMod = useApp((s) => s.toggleMod);
  const removeMod = useApp((s) => s.removeMod);
  const showInstalled = useApp((s) => s.showInstalled);
  const origin = originMark(mod);
  // In selection mode the picture and the name select the mod.
  const open = (e: ReactMouseEvent) => (selecting.active ? selecting.onSelect(e.shiftKey) : showInstalled(mod.id));

  return (
    <li className={`mod-card${enabled ? "" : " off"}${selecting.active && selecting.selected ? " selected" : ""}`} onContextMenu={onMenu}>
      <div className="mod-card-media">
        <button
          type="button"
          className="mod-card-open"
          aria-label={selecting.active ? `${selecting.selected ? "Unselect" : "Select"} ${mod.name}` : `Open ${mod.name}`}
          onClick={open}
        >
          <ModThumb mod={mod} alt="" blur={blurred} />
        </button>
        <div className="mod-card-flags">
          {filesMissing && (
            <span className="flag flag-danger" title={MISSING_TITLE}>
              <FileX size={11} aria-hidden /> Files missing
            </span>
          )}
          {marked && mod.update && (
            <span className="flag flag-accent" title={`New file: ${mod.update.fileName}`}>
              <ArrowUpCircle size={12} aria-hidden /> Update available
            </span>
          )}
          {conflict && (
            <span className="flag flag-warning" title={conflict}>
              <Swords size={11} aria-hidden /> Conflict
            </span>
          )}
          <HealthMark health={health} flag />
          <ReportedMark mod={mod} />
          {mod.files.length > 1 ? (
            <span className="flag" title={`${mod.files.length} files of its page are in this mod. In use: ${filesInUse(mod)}. Open the mod to switch.`}>
              {mod.files.length} files
            </span>
          ) : (
            mod.hasVariants && <span className="flag">Variants</span>
          )}
          {origin && (
            <span className="flag" title={origin.title}>
              {origin.label}
            </span>
          )}
          {mod.held && (
            <span className="flag flag-accent" title={HELD_TITLE}>
              <Hourglass size={11} aria-hidden /> Waits for the game to close
            </span>
          )}
        </div>
        {!selecting.active && <LibraryClip mod={mod} />}
        {priority && (
          <span className="mod-card-order" title="Position in the load order">
            #{priority}
          </span>
        )}
        {selecting.active && <SelectBox name={mod.name} selecting={selecting} className="select-box card-select" />}
      </div>
      <div className="mod-card-body">
        <button type="button" className="mod-name" title={mod.name} onClick={open}>
          {mod.name}
        </button>
        <div className="mod-meta truncate">
          {mod.author ? `By ${mod.author}` : kindLabel(mod.kind)}
          {mod.hero && ` · ${mod.hero}`}
        </div>
        {recent && <div className="mod-meta faint small truncate downloaded-when">{downloadedText(mod)}</div>}
        <div className="mod-card-foot">
          <div className="mod-card-toggle">
            <Toggle
              checked={enabled}
              disabled={busy}
              label={enabled ? `Disable ${mod.name}` : `Enable ${mod.name}`}
              onChange={(next) => void toggleMod(mod.id, next)}
            />
            <span className={enabled ? "" : "faint"}>{enabled ? "Enabled" : "Disabled"}</span>
          </div>
          <button
            type="button"
            className="card-action danger"
            aria-label={`Remove ${mod.name}`}
            title="Remove"
            disabled={busy}
            onClick={() => void removeMod(mod)}
          >
            <Trash2 size={15} aria-hidden />
          </button>
        </div>
      </div>
    </li>
  );
}
