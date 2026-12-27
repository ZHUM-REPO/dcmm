// A mod as a row of the list.

import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { ArrowDown, ArrowUp, ArrowUpCircle, FileX, GripVertical, Hourglass, Swords, Trash2 } from "lucide-react";
import type { MouseEvent as ReactMouseEvent } from "react";
import { Badge, Toggle } from "../ui";
import { useInstalledBlur } from "../../lib/useMature";
import { formatBytes, kindLabel } from "../../lib/format";
import { originMark } from "../../lib/modFiles";
import type { InstalledMod, ModHealth } from "../../lib/types";
import { useApp } from "../../store/app";
import { LibraryClip } from "../ListenButton";
import { ModThumb } from "../ModThumb";
import { ReportedMark } from "../ModReports";
import { HealthMark, SelectBox, type Selecting } from "./marks";
import { downloadedText, filesInUse, HELD_TITLE, MISSING_TITLE } from "./words";

interface RowProps {
  mod: InstalledMod;
  enabled: boolean;
  /** Position among enabled mods (1 = wins every conflict), or null. */
  priority: number | null;
  conflict: string | null;
  /** What dragging it changes: the load order, or the group it is in. */
  drag: "order" | "group" | null;
  first: boolean;
  last: boolean;
  onMove: (direction: -1 | 1) => void;
  /** Listed newest download first: show when it was downloaded. */
  recent: boolean;
  health: ModHealth | undefined;
  selecting: Selecting;
  onMenu: (e: ReactMouseEvent) => void;
  filesMissing: boolean;
}

export function Row({ mod, enabled, priority, conflict, drag, first, last, onMove, recent, health, selecting, onMenu, filesMissing }: RowProps) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: mod.id,
    disabled: !drag,
  });
  const busy = useApp((s) => s.busy[`mod:${mod.id}`]);
  const blurred = useInstalledBlur(mod);
  const toggleMod = useApp((s) => s.toggleMod);
  const removeMod = useApp((s) => s.removeMod);
  const marked = useApp((s) => s.settings.updateBadges);
  const updateMods = useApp((s) => s.updateMods);
  const showInstalled = useApp((s) => s.showInstalled);

  const activeUnits = mod.units.filter((u) => u.enabled).length;
  const origin = originMark(mod);

  return (
    <li
      ref={setNodeRef}
      style={{ transform: CSS.Transform.toString(transform), transition }}
      className={`mod-row${enabled ? "" : " off"}${isDragging ? " dragging" : ""}${selecting.active && selecting.selected ? " selected" : ""}`}
      onContextMenu={onMenu}
    >
      {selecting.active ? (
        <SelectBox name={mod.name} selecting={selecting} className="select-box row-select" />
      ) : (
        <button
          type="button"
          className="drag-handle"
          aria-label={drag === "group" ? `Move ${mod.name} to another group` : `Reorder ${mod.name}`}
          title={drag === "group" ? "Drag to another group" : drag ? "Drag to change the load order" : "Reordering works in Load order, with no search or filter"}
          disabled={!drag}
          {...attributes}
          {...listeners}
        >
          <GripVertical size={16} aria-hidden />
        </button>
      )}
      <span className="slot" title={priority ? "Position in the load order" : "Not loaded"}>
        {priority ? `#${priority}` : "–"}
      </span>
      <button
        type="button"
        className="row-open"
        aria-label={selecting.active ? `${selecting.selected ? "Unselect" : "Select"} ${mod.name}` : undefined}
        onClick={(e) => (selecting.active ? selecting.onSelect(e.shiftKey) : showInstalled(mod.id))}
      >
        <ModThumb mod={mod} alt="" blur={blurred} className="row-thumb" />
        <span className="row-main">
          <span className="row-name truncate">{mod.name}</span>
          <span className="row-meta truncate">
            {kindLabel(mod.kind)}
            {mod.hero && ` · ${mod.hero}`}
            {mod.author && ` · ${mod.author}`} · {formatBytes(mod.size)}
            {mod.files.length > 1 ? ` · using ${filesInUse(mod)}` : mod.units.length > 1 && ` · ${activeUnits}/${mod.units.length} VPKs`}
            {recent && ` · ${downloadedText(mod)}`}
          </span>
        </span>
      </button>
      <span className="row-badges">
        {filesMissing && (
          <Badge tone="danger" title={MISSING_TITLE}>
            <FileX size={11} aria-hidden /> Files missing
          </Badge>
        )}
        {marked && mod.update && (
          <Badge tone="info" title={`New file: ${mod.update.fileName}`}>
            Update
          </Badge>
        )}
        {conflict && (
          <Badge tone="warning" title={conflict}>
            <Swords size={11} aria-hidden /> Conflict
          </Badge>
        )}
        <HealthMark health={health} />
        <ReportedMark mod={mod} badge />
        {mod.files.length > 1 ? (
          <Badge title={`${mod.files.length} files of its page are in this mod. In use: ${filesInUse(mod)}. Open the mod to switch.`}>{mod.files.length} files</Badge>
        ) : (
          mod.hasVariants && <Badge title="Contains alternative versions; open the mod to pick one">Variants</Badge>
        )}
        {origin && <Badge title={origin.title}>{origin.label}</Badge>}
        {mod.held && (
          <Badge tone="info" title={HELD_TITLE}>
            <Hourglass size={11} aria-hidden /> Waits for the game to close
          </Badge>
        )}
      </span>
      <span className="row-actions">
        <LibraryClip mod={mod} />
        {drag === "order" && (
          <>
            <button type="button" className="mini" aria-label="Move up" title="Move up (higher priority)" disabled={first} onClick={() => onMove(-1)}>
              <ArrowUp size={14} aria-hidden />
            </button>
            <button type="button" className="mini" aria-label="Move down" title="Move down (lower priority)" disabled={last} onClick={() => onMove(1)}>
              <ArrowDown size={14} aria-hidden />
            </button>
          </>
        )}
        {mod.update && (
          <button type="button" className="mini accent" aria-label="Update" title="Download the newer file" disabled={busy} onClick={() => void updateMods(mod.id)}>
            <ArrowUpCircle size={15} aria-hidden />
          </button>
        )}
        <button type="button" className="mini danger" aria-label={`Remove ${mod.name}`} title="Remove" onClick={() => void removeMod(mod)}>
          <Trash2 size={14} aria-hidden />
        </button>
        <Toggle checked={enabled} disabled={busy} label={enabled ? `Disable ${mod.name}` : `Enable ${mod.name}`} onChange={(on) => void toggleMod(mod.id, on)} />
      </span>
    </li>
  );
}
