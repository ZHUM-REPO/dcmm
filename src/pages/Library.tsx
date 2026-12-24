import {
  closestCenter,
  DndContext,
  KeyboardSensor,
  PointerSensor,
  useSensor,
  useSensors,
  type DragEndEvent,
} from "@dnd-kit/core";
import {
  arrayMove,
  SortableContext,
  sortableKeyboardCoordinates,
  useSortable,
  verticalListSortingStrategy,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import {
  ArrowDown,
  ArrowUp,
  ArrowUpCircle,
  Bug,
  CheckSquare,
  ClipboardList,
  FileSearch,
  FileX,
  FolderPlus,
  GripVertical,
  Hourglass,
  LayoutGrid,
  List,
  Package,
  PackageOpen,
  PackagePlus,
  Plus,
  RefreshCw,
  Search,
  Swords,
  Trash2,
  Wrench,
  X,
} from "lucide-react";
import { useEffect, useMemo, useState, type MouseEvent as ReactMouseEvent } from "react";
import { Badge, Button, Empty, Modal, Notice, PageHead, Segmented, Toggle } from "../components/ui";
import { UnmanagedNotice } from "../components/UnmanagedReview";
import { AddLocalMod } from "../components/AddLocalMod";
import { StorageNotice } from "../components/Storage";
import { useInstalledBlur } from "../lib/useMature";
import { UpdateDialog } from "../components/UpdateDialog";
import { ModMenu, type ModMenuAt } from "../components/ModMenu";
import { ExportDialog } from "../components/ExportDialog";
import { ImportDialog } from "../components/ImportDialog";
import { api, copyText, pickModFiles, pickVpk } from "../lib/api";
import { formatBytes, heroKey, kindLabel, plural, timeAgo } from "../lib/format";
import { effectsOf, formerHeroes, isOld, needsWhat } from "../lib/health";
import { heroesOf, heroNamesOf } from "../lib/heroOf";
import { logger } from "../lib/log";
import { fileInUse, fileTitle, madeHere } from "../lib/modFiles";
import { modListText, type ListedMod } from "../lib/modlist";
import { readPref, writePref } from "../lib/prefs";
import { isResolved, listWords } from "../lib/tables";
import type { InstalledMod, ModHealth, ModKind, VpkReport } from "../lib/types";
import { useApp } from "../store/app";
import { orderedMods, updateCount } from "../store/selectors";
import { ModThumb } from "../components/ModThumb";

const HELD_TITLE =
  "Added switched off because Deadlock was running. DCMM switches it on when the game is closed; switching it yourself cancels that.";

type StatusFilter = "all" | "enabled" | "disabled" | "updates" | "conflicts" | "local" | "outdated" | "missing";

const MISSING_TITLE =
  "Some of this mod's files were deleted from DCMM's storage outside DCMM, so it is left out of the game. Open it to download them again or remove it.";

/** Made for an older game version (whatever was decided about it). */
const isOutdated = (health: ModHealth | undefined) =>
  !!health && (health.status === "fixable" || health.status === "fixed" || health.status === "originalFiles" || health.status === "needsUpdate");

/** "37 lines of the game's text missing, a model without footstep sounds". */
function problemsText(health: ModHealth): string {
  const parts: string[] = [];
  const lines = health.outdatedText.reduce((n, t) => n + t.missing, 0);
  if (lines > 0) parts.push(`${plural(lines, "line")} of the game's text missing`);
  const former = formerHeroes(health.outdatedModels);
  if (former) parts.push(`made for a former model of ${former}`);
  const stiff = health.outdatedModels.filter((m) => m.animations).length;
  if (stiff > 0) parts.push(stiff === 1 ? "a skin that does not move" : `${stiff} skins that do not move`);
  const copies = health.outdatedSkeletons.filter((s) => s.copy).length;
  if (copies > 0) parts.push(copies === 1 ? "an old copy of a skeleton" : `old copies of ${copies} skeletons`);
  const clips = health.outdatedSkeletons.reduce((n, s) => n + s.clips, 0);
  if (clips > 0) parts.push(`${plural(clips, "animation")} for an older skeleton`);
  const silent = health.outdatedModels.filter((m) => m.footsteps).length;
  if (silent > 0) parts.push(silent === 1 ? "a model without footstep sounds" : `${silent} models without footstep sounds`);
  const camera = health.outdatedModels.filter((m) => m.camera).length;
  if (camera > 0) parts.push(camera === 1 ? "old camera and aim points" : `old camera and aim points in ${camera} models`);
  const layouts = health.outdatedLayouts.length;
  if (layouts > 0) parts.push(`${layouts === 1 ? "an old layout" : `${layouts} old layouts`} of the interface`);
  parts.push(...health.outdatedTables.map((t) => `an old ${listWords(t.path)}`));
  if (health.lostFiles.length > 0) parts.push(`${plural(health.lostFiles.length, "file")} it needs ${health.lostFiles.length === 1 ? "is" : "are"} missing`);
  return parts.join(", ");
}

/** What an update of the mod would do and DCMM cannot. */
function cannot(health: ModHealth): string {
  const { outdatedModels: models, outdatedSkeletons: skeletons } = health;
  if (!isOld(health)) return "bring those back";
  if (skeletons.some((s) => s.stuck > 0)) return "carry its animations over";
  if (models.some((m) => m.misfit && m.former)) return "put it in the place of the present model";
  if (models.length === 0 && health.outdatedLayouts.length > 0) return "put the new parts into its layouts";
  return models.some((m) => m.misfit) ? "give it the game's animations" : "convert its camera points";
}

/** "Outdated", "Fixed" or "Original files" on a mod made for an older game
 *  version; nothing otherwise. Cards show it as a flag on the picture. */
function HealthMark({ health, flag = false }: { health: ModHealth | undefined; flag?: boolean }) {
  if (!health || !isOutdated(health)) return null;
  const problems = problemsText(health);
  const needs = needsWhat(health);
  const mark =
    health.status === "fixable"
      ? { label: "Outdated", tone: "warning" as const, cls: "flag flag-warning", title: `Made for an older version of Deadlock (${problems}). Open the mod to fix it.` }
      : health.status === "fixed"
        ? { label: "Fixed", tone: "success" as const, cls: "flag flag-success", title: `Made for an older version of Deadlock (${problems}). DCMM fixes what it can in the game; the mod files are unchanged.` }
        : needs
          ? { label: needs, tone: "warning" as const, cls: "flag flag-warning", title: "Files this mod needs are in a mod that is switched off. Open it to switch that one on." }
          : health.status === "needsUpdate"
          ? { label: "Needs update", tone: "muted" as const, cls: "flag", title: `Made for an older version of Deadlock (${problems}). DCMM cannot ${cannot(health)}; an update of the mod would.` }
          : { label: "Original files", tone: "muted" as const, cls: "flag", title: `Made for an older version of Deadlock (${problems}). You chose to use its files as they are.` };
  const icon = health.status === "fixable" || health.status === "fixed" ? <Wrench size={11} aria-hidden /> : null;
  return flag ? (
    <span className={`${mark.cls} health-mark`} title={mark.title}>
      {icon} {mark.label}
    </span>
  ) : (
    <Badge tone={mark.tone} title={mark.title}>
      {icon} {mark.label}
    </Badge>
  );
}

/** How the mods are listed: the load order, or newest download first. */
type LibraryOrder = "load" | "recent";
const ORDER_PREF = "library-order";

/** "downloaded 3 hours ago" (a mod added from a file was "added"). */
/** The files of a mod that are in use, by name: "Winter Frontier, Voice lines". */
function filesInUse(mod: InstalledMod): string {
  const names = mod.files.filter((f) => fileInUse(mod, f.key)).map(fileTitle);
  return names.length > 0 ? names.join(", ") : "none of its files";
}

function downloadedText(mod: InstalledMod): string {
  return `${mod.source.type === "local" ? "added" : "downloaded"} ${timeAgo(mod.updatedAt)}`;
}

/** Choosing several mods to change together. */
interface Selecting {
  /** In selection mode: a click on a mod selects it instead of opening it. */
  active: boolean;
  selected: boolean;
  /** `range`: Shift was held, so every mod since the last one clicked follows. */
  onSelect: (range: boolean) => void;
}

/** The tick box of a mod in selection mode. */
function SelectBox({ name, selecting, className }: { name: string; selecting: Selecting; className: string }) {
  return (
    <input
      type="checkbox"
      className={className}
      aria-label={`Select ${name}`}
      title="Shift-click to select every mod from the last one you clicked"
      checked={selecting.selected}
      onChange={() => undefined}
      onClick={(e) => selecting.onSelect(e.shiftKey)}
    />
  );
}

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
function Card({ mod, enabled, priority, conflict, recent, health, selecting, onMenu, filesMissing }: CardProps) {
  const busy = useApp((s) => s.busy[`mod:${mod.id}`]);
  const blurred = useInstalledBlur(mod);
  const toggleMod = useApp((s) => s.toggleMod);
  const removeMod = useApp((s) => s.removeMod);
  const showInstalled = useApp((s) => s.showInstalled);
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
          {mod.update && (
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
          {mod.files.length > 1 ? (
            <span className="flag" title={`${mod.files.length} files of its GameBanana page are in this mod. In use: ${filesInUse(mod)}. Open the mod to switch.`}>
              {mod.files.length} files
            </span>
          ) : (
            mod.hasVariants && <span className="flag">Variants</span>
          )}
          {mod.source.type === "local" && <span className="flag">{madeHere(mod) ?? "Local"}</span>}
          {mod.held && (
            <span className="flag flag-accent" title={HELD_TITLE}>
              <Hourglass size={11} aria-hidden /> Waits for the game to close
            </span>
          )}
        </div>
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

interface RowProps {
  mod: InstalledMod;
  enabled: boolean;
  /** Position among enabled mods (1 = wins every conflict), or null. */
  priority: number | null;
  conflict: string | null;
  sortable: boolean;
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

function Row({ mod, enabled, priority, conflict, sortable, first, last, onMove, recent, health, selecting, onMenu, filesMissing }: RowProps) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: mod.id,
    disabled: !sortable,
  });
  const busy = useApp((s) => s.busy[`mod:${mod.id}`]);
  const blurred = useInstalledBlur(mod);
  const toggleMod = useApp((s) => s.toggleMod);
  const removeMod = useApp((s) => s.removeMod);
  const updateMods = useApp((s) => s.updateMods);
  const showInstalled = useApp((s) => s.showInstalled);

  const activeUnits = mod.units.filter((u) => u.enabled).length;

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
          aria-label={`Reorder ${mod.name}`}
          title={sortable ? "Drag to change the load order" : "Reordering works in Load order, with no search or filter"}
          disabled={!sortable}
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
        {mod.update && (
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
        {mod.files.length > 1 ? (
          <Badge title={`${mod.files.length} files of its GameBanana page are in this mod. In use: ${filesInUse(mod)}. Open the mod to switch.`}>{mod.files.length} files</Badge>
        ) : (
          mod.hasVariants && <Badge title="Contains alternative versions; open the mod to pick one">Variants</Badge>
        )}
        {mod.source.type === "local" && <Badge>{madeHere(mod) ?? "Local"}</Badge>}
        {mod.held && (
          <Badge tone="info" title={HELD_TITLE}>
            <Hourglass size={11} aria-hidden /> Waits for the game to close
          </Badge>
        )}
      </span>
      <span className="row-actions">
        {sortable && (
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

function VpkInspector({ report, onClose }: { report: VpkReport; onClose: () => void }) {
  const [filter, setFilter] = useState("");
  const needle = filter.trim().toLowerCase();
  const shown = needle ? report.files.filter(([p]) => p.includes(needle)) : report.files;
  return (
    <Modal size="lg" title={`VPK inspector · ${report.fileName}`} onClose={onClose}>
      <div className="row wrap">
        <Badge tone="accent">{kindLabel(report.kind)}</Badge>
        {report.hero && <Badge>{report.hero}</Badge>}
        <Badge>VPK v{report.version}</Badge>
        <Badge>{plural(report.entries, "file")}</Badge>
        <Badge>{formatBytes(report.totalSize)} unpacked</Badge>
        {report.chunked && <Badge tone="warning">needs chunk files</Badge>}
      </div>
      <h3>Folders</h3>
      <div className="row wrap">
        {report.folders.map(([folder, count]) => (
          <Badge key={folder}>
            {folder} · {count}
          </Badge>
        ))}
      </div>
      <h3>Files</h3>
      <div className="search-box">
        <Search size={14} aria-hidden />
        <input className="input" placeholder="Filter paths…" value={filter} onChange={(e) => setFilter(e.target.value)} />
      </div>
      <div className="file-tree">
        <ul>
          {shown.slice(0, 1500).map(([path, size]) => (
            <li key={path}>
              <span className="truncate">{path}</span>
              <span className="faint">{formatBytes(size)}</span>
            </li>
          ))}
        </ul>
        {shown.length > 1500 && <div className="faint small">…and {shown.length - 1500} more.</div>}
      </div>
    </Modal>
  );
}

export function Library() {
  const library = useApp((s) => s.library);
  const searching = useApp((s) => s.search !== null);
  const openSearchSetup = useApp((s) => s.openSearchSetup);
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const navigate = useApp((s) => s.navigate);
  const reorder = useApp((s) => s.reorder);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const importPaths = useApp((s) => s.importPaths);
  const checkUpdates = useApp((s) => s.checkUpdates);
  const ask = useApp((s) => s.ask);
  const setFixChoice = useApp((s) => s.setFixChoice);
  const setManyEnabled = useApp((s) => s.setManyEnabled);
  const removeMany = useApp((s) => s.removeMany);
  const updateSelected = useApp((s) => s.updateSelected);
  const toast = useApp((s) => s.toast);
  const view = useApp((s) => s.libraryView);
  const setView = useApp((s) => s.setLibraryView);

  const [text, setText] = useState("");
  const [status, setStatus] = useState<StatusFilter>("all");
  const [kind, setKind] = useState<ModKind | "all">("all");
  /** A hero's key, "" for every mod, or "none" for mods without a hero. */
  const [hero, setHero] = useState("");
  // Remembered between visits and restarts.
  const [order, setOrderState] = useState<LibraryOrder>(() => (readPref(ORDER_PREF) === "recent" ? "recent" : "load"));
  const setOrder = (next: LibraryOrder) => {
    logger.debug(`mods library order: ${next}`);
    writePref(ORDER_PREF, next);
    setOrderState(next);
  };
  const [report, setReport] = useState<VpkReport | null>(null);
  const [addingLocal, setAddingLocal] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [menu, setMenu] = useState<ModMenuAt | null>(null);
  const [exporting, setExporting] = useState(false);
  const [importing, setImporting] = useState(false);
  // Selection mode: mods chosen to be switched, updated or removed together.
  const [selecting, setSelecting] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const [anchor, setAnchor] = useState<string | null>(null);

  const ordered = useMemo(() => orderedMods(library), [library]);
  const missing = useMemo(() => new Set(library.missing ?? []), [library]);
  const health = useMemo(() => new Map(library.health.map((h) => [h.modId, h])), [library]);
  const fixable = library.health.filter((h) => h.status === "fixable");
  const outdatedCount = library.health.filter(isOutdated).length;
  const updates = updateCount(library);

  // modId -> human description of its conflicts
  const conflictText = useMemo(() => {
    const names = new Map(library.mods.map((m) => [m.id, m.name]));
    const out = new Map<string, string[]>();
    for (const c of library.conflicts) {
      if (isResolved(c)) continue;
      const add = (id: string, line: string) => out.set(id, [...(out.get(id) ?? []), line]);
      const files = c.files - (c.combined ? c.tables.length : 0);
      add(c.winner, `Overrides ${plural(files, "file")} of "${names.get(c.loser) ?? c.loser}"`);
      add(c.loser, `${plural(files, "file")} overridden by "${names.get(c.winner) ?? c.winner}"`);
    }
    return out;
  }, [library]);

  const priorities = useMemo(() => {
    const map = new Map<string, number>();
    let n = 0;
    for (const item of ordered) if (item.enabled) map.set(item.mod.id, ++n);
    return map;
  }, [ordered]);

  // The heroes of each mod, by its category and its name, and how many mods each has.
  const bootHeroes = useApp((s) => s.boot?.heroNames);
  const { heroesByMod, heroOptions, heroless } = useMemo(() => {
    const names = heroNamesOf(bootHeroes ?? []);
    const heroesByMod = new Map(library.mods.map((m) => [m.id, heroesOf(m, names)]));
    const count = new Map<string, { name: string; mods: number }>();
    for (const list of heroesByMod.values()) for (const name of list) count.set(heroKey(name), { name, mods: (count.get(heroKey(name))?.mods ?? 0) + 1 });
    const heroOptions = [...count.entries()].map(([key, value]) => ({ key, ...value })).sort((a, b) => a.name.localeCompare(b.name));
    return { heroesByMod, heroOptions, heroless: [...heroesByMod.values()].filter((list) => list.length === 0).length };
  }, [library, bootHeroes]);
  // The last mod of the chosen hero is gone: every mod is listed again.
  useEffect(() => {
    if (hero && hero !== "none" && !heroOptions.some((h) => h.key === hero)) setHero("");
  }, [hero, heroOptions]);

  const localCount = ordered.filter(({ mod }) => mod.source.type === "local").length;
  const needle = text.trim().toLowerCase();
  const filtering = needle !== "" || status !== "all" || kind !== "all" || hero !== "";
  const matching = ordered.filter(({ mod, enabled }) => {
    if (needle && ![mod.name, mod.author ?? "", mod.hero ?? "", mod.category ?? ""].some((v) => v.toLowerCase().includes(needle))) return false;
    if (kind !== "all" && mod.kind !== kind) return false;
    if (hero) {
      const its = heroesByMod.get(mod.id) ?? [];
      if (hero === "none" ? its.length > 0 : !its.some((name) => heroKey(name) === hero)) return false;
    }
    if (status === "enabled") return enabled;
    if (status === "disabled") return !enabled;
    if (status === "updates") return !!mod.update;
    if (status === "conflicts") return conflictText.has(mod.id);
    if (status === "local") return mod.source.type === "local";
    if (status === "outdated") return isOutdated(health.get(mod.id));
    if (status === "missing") return missing.has(mod.id);
    return true;
  });
  const recent = order === "recent";
  // Newest download (or update) first; the load order itself is unchanged.
  const shown = recent ? [...matching].sort((a, b) => b.mod.updatedAt - a.mod.updatedAt || b.mod.installedAt - a.mod.installedAt) : matching;
  const reorderable = !filtering && !recent && !selecting;

  // A removed mod leaves the selection.
  useEffect(() => {
    setSelected((prev) => {
      const known = new Set(library.mods.map((m) => m.id));
      const kept = [...prev].filter((id) => known.has(id));
      return kept.length === prev.size ? prev : new Set(kept);
    });
  }, [library]);
  const startSelecting = () => {
    logger.debug("mods library: selection mode on");
    setSelecting(true);
  };
  const stopSelecting = () => {
    logger.debug("mods library: selection mode off");
    setSelecting(false);
    setSelected(new Set());
    setAnchor(null);
  };
  // Esc leaves selection mode, unless a dialog is open (Esc closes that).
  useEffect(() => {
    if (!selecting) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !document.querySelector(".modal")) stopSelecting();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selecting]);
  const shownIds = shown.map((s) => s.mod.id);
  const toggleSelected = (id: string, range: boolean) => {
    const next = new Set(selected);
    const on = !selected.has(id);
    const from = anchor ? shownIds.indexOf(anchor) : -1;
    const to = shownIds.indexOf(id);
    // Shift-click: everything from the last mod clicked to this one follows it.
    const ids = range && from >= 0 && to >= 0 ? shownIds.slice(Math.min(from, to), Math.max(from, to) + 1) : [id];
    for (const each of ids) {
      if (on) next.add(each);
      else next.delete(each);
    }
    setSelected(next);
    setAnchor(id);
  };
  const selectedMods = ordered.filter(({ mod }) => selected.has(mod.id));
  const selectedOff = selectedMods.filter(({ enabled }) => !enabled).map(({ mod }) => mod.id);
  const selectedOn = selectedMods.filter(({ enabled }) => enabled).map(({ mod }) => mod.id);
  const selectedUpdates = selectedMods.filter(({ mod }) => !!mod.update).map(({ mod }) => mod.id);
  const allShownSelected = shownIds.length > 0 && shownIds.every((id) => selected.has(id));
  /** Right-click (or the menu key) on a mod: its menu, at the pointer. */
  const menuFor = (mod: InstalledMod, enabled: boolean) => (e: ReactMouseEvent) => {
    e.preventDefault();
    // The menu key has no pointer position: use the mod's own place.
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const keyboard = e.clientX === 0 && e.clientY === 0;
    logger.debug(`mods library: menu of "${mod.name}"`);
    setMenu({ mod, enabled, x: keyboard ? box.left + 24 : e.clientX, y: keyboard ? box.top + 24 : e.clientY });
  };
  const selectFromMenu = (id: string) => {
    setSelecting(true);
    setSelected(new Set([...selected, id]));
    setAnchor(id);
  };
  const selectingFor = (mod: InstalledMod): Selecting => ({
    active: selecting,
    selected: selected.has(mod.id),
    onSelect: (range) => toggleSelected(mod.id, range),
  });

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 5 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );
  const ids = ordered.map((o) => o.mod.id);

  const onDragEnd = (event: DragEndEvent) => {
    const { active, over } = event;
    if (!over || active.id === over.id) return;
    const from = ids.indexOf(String(active.id));
    const to = ids.indexOf(String(over.id));
    if (from >= 0 && to >= 0) void reorder(arrayMove(ids, from, to));
  };
  const move = (id: string, direction: -1 | 1) => {
    const from = ids.indexOf(id);
    const to = from + direction;
    if (from >= 0 && to >= 0 && to < ids.length) void reorder(arrayMove(ids, from, to));
  };

  const setAll = async (enabled: boolean) => {
    const updated = await run("bulk", () => api.setAllEnabled(enabled));
    if (updated) setLibrary(updated);
  };
  const removeAll = async () => {
    const ok = await ask({
      title: `Remove all ${library.mods.length} mods?`,
      message: "Every installed mod is deleted from DCMM's storage and from the game's addons folder. Profiles stay but become empty.",
      confirmLabel: "Remove everything",
      danger: true,
    });
    if (!ok) return;
    const updated = await run("bulk", () => api.removeAllMods(), "All mods removed");
    if (updated) setLibrary(updated);
  };
  /** Puts a list of mods on the clipboard, one line each with its page. */
  const copyList = async (listed: ListedMod[], which: string, markDisabled: boolean) => {
    if (listed.length === 0) return;
    const ok = await copyText(modListText(listed, markDisabled));
    logger.info(`mods library: ${ok ? "copied" : "could not copy"} a list of ${plural(listed.length, "mod")} (${which})`);
    toast(ok ? "success" : "error", ok ? `Copied a list of ${plural(listed.length, "mod")}` : "Could not copy to the clipboard");
  };
  const inspect = async () => {
    const path = await pickVpk();
    if (!path) return;
    const result = await run("inspect", () => api.inspectVpk(path));
    if (result) setReport(result);
  };

  const kinds = Array.from(new Set(library.mods.map((m) => m.kind))).sort();

  return (
    <div className="page-inner">
      <PageHead
        title="Mods Library"
        sub={
          <>
            Mods you have downloaded or installed: {plural(library.mods.length, "mod")}, {priorities.size} enabled. When two
            change the same file, the one earlier in the load order wins.
          </>
        }
        actions={
          <>
            {!searching && (
              <Button data-hint="find-broken" variant="ghost" icon={<Bug size={15} aria-hidden />} title="Something is wrong in the game: find out which mod it is" onClick={() => openSearchSetup(true)}>
                Find a broken mod
              </Button>
            )}
            <Button variant="ghost" icon={<FileSearch size={15} aria-hidden />} busy={busy.inspect} onClick={() => void inspect()}>
              Inspect a VPK
            </Button>
            <Button icon={<RefreshCw size={15} aria-hidden />} busy={busy.updates} onClick={() => void checkUpdates()}>
              Check for updates
            </Button>
            {updates > 0 && (
              <Button variant="primary" icon={<ArrowUpCircle size={15} aria-hidden />} busy={busy["update-all"] || busy.selection} onClick={() => setUpdating(true)}>
                Update all ({updates})
              </Button>
            )}
            <Button icon={<FolderPlus size={15} aria-hidden />} title="Add files from your computer with a name, category, hero and cover" onClick={() => setAddingLocal(true)}>
              Add local mod
            </Button>
            <Button variant="primary" icon={<Plus size={15} aria-hidden />} busy={busy.import} onClick={async () => importPaths(await pickModFiles())}>
              Add mod files
            </Button>
          </>
        }
      />

      <UnmanagedNotice />
      {missing.size > 0 && (
        <Notice
          tone="danger"
          actions={
            status !== "missing" && (
              <Button size="sm" variant="ghost" onClick={() => setStatus("missing")}>
                Show {missing.size === 1 ? "it" : "them"}
              </Button>
            )
          }
        >
          {missing.size === 1 ? "1 mod has" : `${missing.size} mods have`} files missing: they were deleted from DCMM's storage outside
          DCMM, so {missing.size === 1 ? "it is" : "they are"} left out of the game. Open {missing.size === 1 ? "it" : "one"} to download its files
          again (or replace them, for a mod added from files), or remove it.
        </Notice>
      )}
      <StorageNotice />
      {library.applyError && (
        <Notice tone="warning">Your last change is saved but could not be applied: {library.applyError}</Notice>
      )}
      {fixable.length > 0 && (
        <Notice
          tone="warning"
          actions={
            <>
              <Button
                size="sm"
                variant="primary"
                icon={<Wrench size={14} aria-hidden />}
                busy={busy.fix}
                onClick={() => void setFixChoice(fixable.map((h) => h.modId), "fix")}
              >
                Fix {plural(fixable.length, "mod")}
              </Button>
              {status !== "outdated" && (
                <Button size="sm" variant="ghost" onClick={() => setStatus("outdated")}>
                  Show {fixable.length === 1 ? "it" : "them"}
                </Button>
              )}
            </>
          }
        >
          {fixable.length === 1 ? "1 mod was" : `${fixable.length} mods were`} made for an older version of Deadlock, so in the game{" "}
          {effectsOf(fixable)}. DCMM can fix this without changing the mod files.
        </Notice>
      )}
      {!game.found && library.mods.length > 0 && (
        <Notice tone="warning">Deadlock has not been located, so mods cannot be applied yet. Set the folder in Settings.</Notice>
      )}

      {library.mods.length === 0 ? (
        <Empty
          tall
          icon={<Package size={40} aria-hidden />}
          title="No mods installed"
          actions={
            <>
              <Button variant="primary" icon={<Search size={15} aria-hidden />} onClick={() => navigate("browse")}>
                Visit Mods Store
              </Button>
              <Button icon={<Plus size={15} aria-hidden />} onClick={async () => importPaths(await pickModFiles())}>
                Add mod files
              </Button>
              <Button icon={<FolderPlus size={15} aria-hidden />} onClick={() => setAddingLocal(true)}>
                Add local mod
              </Button>
              <Button icon={<PackagePlus size={15} aria-hidden />} title="Bring in a library exported by Deadlock Mod Manager, Grimoire or another DCMM" onClick={() => setImporting(true)}>
                Import from another mod manager
              </Button>
            </>
          }
        >
          You haven't installed any mods yet. Get started by browsing the store, or drop a .vpk, .zip, .7z or .rar onto this window.
        </Empty>
      ) : (
        <>
          <div className="toolbar">
            <div className="search-box grow">
              <Search size={15} aria-hidden />
              <input
                className="input"
                type="search"
                placeholder="Search by name, author or hero…"
                aria-label="Search installed mods"
                value={text}
                onChange={(e) => setText(e.target.value)}
              />
            </div>
            <Segmented
              label="Filter"
              value={status}
              onChange={setStatus}
              options={[
                { value: "all", label: "All" },
                { value: "enabled", label: "Enabled" },
                { value: "disabled", label: "Disabled" },
                { value: "updates", label: `Updates${updates ? ` (${updates})` : ""}` },
                { value: "conflicts", label: `Conflicts${conflictText.size ? ` (${conflictText.size})` : ""}` },
                // Mods added from a file: the ones that can still be given their GameBanana page.
                ...(localCount > 0 || status === "local" ? [{ value: "local" as const, label: `Local (${localCount})` }] : []),
                // Mods made for an older game version.
                ...(outdatedCount > 0 || status === "outdated" ? [{ value: "outdated" as const, label: `Outdated (${outdatedCount})` }] : []),
                // Mods whose files were deleted outside DCMM.
                ...(missing.size > 0 || status === "missing" ? [{ value: "missing" as const, label: `Files missing (${missing.size})` }] : []),
              ]}
            />
            <select className="input" aria-label="Order" title="How the mods are listed" value={order} onChange={(e) => setOrder(e.target.value as LibraryOrder)}>
              <option value="load">Load order</option>
              <option value="recent">Recently downloaded</option>
            </select>
            <select className="input" aria-label="Kind" value={kind} onChange={(e) => setKind(e.target.value as ModKind | "all")}>
              <option value="all">All kinds</option>
              {kinds.map((k) => (
                <option key={k} value={k}>
                  {kindLabel(k)}
                </option>
              ))}
            </select>
            <select
              className="input"
              aria-label="Hero"
              title="A hero's mods: filed under the hero, or with the hero's name in theirs"
              value={hero}
              onChange={(e) => {
                logger.debug(`mods library: hero filter "${e.target.value || "all"}"`);
                setHero(e.target.value);
              }}
            >
              <option value="">All heroes</option>
              {heroOptions.map((h) => (
                <option key={h.key} value={h.key}>
                  {h.name} ({h.mods})
                </option>
              ))}
              {heroless > 0 && <option value="none">No hero ({heroless})</option>}
            </select>
            <Button
              variant={selecting ? "primary" : "default"}
              data-hint="several"
              icon={<CheckSquare size={15} aria-hidden />}
              aria-pressed={selecting}
              title="Select several mods to enable, disable, update or remove them together"
              onClick={() => (selecting ? stopSelecting() : startSelecting())}
            >
              {selecting ? "Done" : "Select"}
            </Button>
            <div className="view-toggle" role="group" aria-label="View">
              <button
                type="button"
                className={view === "grid" ? "active" : ""}
                aria-pressed={view === "grid"}
                aria-label="Grid view"
                title="Grid view"
                onClick={() => setView("grid")}
              >
                <LayoutGrid size={15} aria-hidden />
              </button>
              <button
                type="button"
                className={view === "list" ? "active" : ""}
                aria-pressed={view === "list"}
                aria-label="List view"
                title="List view: shows and changes the load order"
                onClick={() => setView("list")}
              >
                <List size={15} aria-hidden />
              </button>
            </div>
          </div>

          {(filtering || recent) && (
            <p className="faint small library-note">
              {filtering && `Showing ${shown.length} of ${library.mods.length}. `}
              {recent && "Newest download first. "}
              {view === "list" && !selecting && "Reordering works in Load order, with no search or filter."}
            </p>
          )}

          {selecting && (
            <div className="selection-bar" role="toolbar" aria-label="Selected mods">
              <span className="selection-count">
                {selected.size === 0 ? "Click mods to select them" : `${plural(selected.size, "mod")} selected`}
              </span>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  if (allShownSelected) {
                    setSelected(new Set());
                  } else {
                    setSelected(new Set([...selected, ...shownIds]));
                  }
                  setAnchor(null);
                }}
              >
                {allShownSelected ? "Clear selection" : `Select all ${shownIds.length}${filtering ? " shown" : ""}`}
              </Button>
              <span className="grow" />
              <Button size="sm" disabled={selectedOff.length === 0} busy={busy.selection} onClick={() => void setManyEnabled(selectedOff, true)}>
                Enable ({selectedOff.length})
              </Button>
              <Button size="sm" disabled={selectedOn.length === 0} busy={busy.selection} onClick={() => void setManyEnabled(selectedOn, false)}>
                Disable ({selectedOn.length})
              </Button>
              {selectedUpdates.length > 0 && (
                <Button
                  size="sm"
                  icon={<ArrowUpCircle size={14} aria-hidden />}
                  busy={busy.selection}
                  onClick={() => void updateSelected(selectedUpdates)}
                >
                  Update ({selectedUpdates.length})
                </Button>
              )}
              <Button
                size="sm"
                icon={<ClipboardList size={14} aria-hidden />}
                disabled={selected.size === 0}
                title="Copy the names and GameBanana pages of the selected mods"
                onClick={() => void copyList(selectedMods, "selected", true)}
              >
                Copy ({selected.size})
              </Button>
              <Button
                size="sm"
                variant="danger"
                icon={<Trash2 size={14} aria-hidden />}
                disabled={selected.size === 0}
                busy={busy.selection}
                onClick={() => void removeMany(selectedMods.map(({ mod }) => mod))}
              >
                Remove ({selected.size})
              </Button>
              <Button size="sm" variant="ghost" icon={<X size={14} aria-hidden />} aria-label="Leave selection mode" title="Leave selection mode (Esc)" onClick={stopSelecting} />
            </div>
          )}

          {shown.length === 0 ? (
            <Empty title="No mods match">Try a different search or filter.</Empty>
          ) : view === "grid" ? (
            <ul className="mod-grid">
              {shown.map(({ mod, enabled }) => (
                <Card
                  key={mod.id}
                  mod={mod}
                  enabled={enabled}
                  priority={priorities.get(mod.id) ?? null}
                  conflict={conflictText.get(mod.id)?.join("\n") ?? null}
                  recent={recent}
                  health={health.get(mod.id)}
                  selecting={selectingFor(mod)}
                  onMenu={menuFor(mod, enabled)}
                  filesMissing={missing.has(mod.id)}
                />
              ))}
            </ul>
          ) : (
            <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd}>
              <SortableContext items={shown.map((s) => s.mod.id)} strategy={verticalListSortingStrategy}>
                <ul className="mod-list">
                  {shown.map(({ mod, enabled }) => (
                    <Row
                      key={mod.id}
                      mod={mod}
                      enabled={enabled}
                      priority={priorities.get(mod.id) ?? null}
                      conflict={conflictText.get(mod.id)?.join("\n") ?? null}
                      sortable={reorderable && !busy.reorder}
                      first={ids[0] === mod.id}
                      last={ids[ids.length - 1] === mod.id}
                      onMove={(direction) => move(mod.id, direction)}
                      recent={recent}
                      health={health.get(mod.id)}
                      selecting={selectingFor(mod)}
                      onMenu={menuFor(mod, enabled)}
                      filesMissing={missing.has(mod.id)}
                    />
                  ))}
                </ul>
              </SortableContext>
            </DndContext>
          )}

          <div className="row wrap bulk">
            <Button size="sm" variant="ghost" busy={busy.bulk} onClick={() => void setAll(true)}>
              Enable all
            </Button>
            <Button size="sm" variant="ghost" busy={busy.bulk} onClick={() => void setAll(false)}>
              Disable all
            </Button>
            <Button
              size="sm"
              variant="ghost"
              icon={<ClipboardList size={14} aria-hidden />}
              disabled={priorities.size === 0}
              title="Copy the names and GameBanana pages of the enabled mods, in load order"
              onClick={() => void copyList(ordered.filter(({ enabled }) => enabled), "enabled", false)}
            >
              Copy enabled mods
            </Button>
            <Button
              size="sm"
              variant="ghost"
              icon={<ClipboardList size={14} aria-hidden />}
              title="Copy the names and GameBanana pages of every mod, in load order; disabled ones are marked"
              onClick={() => void copyList(ordered, "all", true)}
            >
              Copy all mods
            </Button>
            <Button
              size="sm"
              variant="ghost"
              icon={<PackageOpen size={14} aria-hidden />}
              title="Save the library in the Mod Interchange format for Deadlock Mod Manager, Grimoire and others"
              onClick={() => setExporting(true)}
            >
              Export for other mod managers
            </Button>
            <Button
              size="sm"
              variant="ghost"
              icon={<PackagePlus size={14} aria-hidden />}
              title="Bring in mods, profiles and crosshairs that Deadlock Mod Manager, Grimoire or another DCMM exported"
              onClick={() => setImporting(true)}
            >
              Import from other mod managers
            </Button>
            <span className="grow" />
            <Button size="sm" variant="ghost" icon={<Trash2 size={14} aria-hidden />} onClick={() => void removeAll()}>
              Remove all mods
            </Button>
          </div>
        </>
      )}

      {report && <VpkInspector report={report} onClose={() => setReport(null)} />}
      {addingLocal && <AddLocalMod onClose={() => setAddingLocal(false)} />}
      {updating && <UpdateDialog onClose={() => setUpdating(false)} />}
      {menu && <ModMenu at={menu} onClose={() => setMenu(null)} onSelect={selectFromMenu} />}
      {exporting && <ExportDialog onClose={() => setExporting(false)} />}
      {importing && <ImportDialog onClose={() => setImporting(false)} />}
    </div>
  );
}
