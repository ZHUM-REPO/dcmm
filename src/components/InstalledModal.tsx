import { ArrowUpCircle, AudioLines, ChevronDown, ChevronUp, ExternalLink, FileQuestion, Files, FolderOpen, Images, Link2, Link2Off, PackageOpen, RotateCcw, Search, Sparkles, Swords, Trash2, Wrench } from "lucide-react";
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, formatDate, formatDateTime, kindLabel, plural, versionLabel } from "../lib/format";
import { logger } from "../lib/log";
import { fileOfUnit, fileTitle, madeHere, pendingFiles, unitsOfFile } from "../lib/modFiles";
import { isUnchanged } from "../lib/recolor";
import type { InstalledMod, ModFile, ModHealth, UnitFiles } from "../lib/types";
import { isMatureMod } from "../lib/mature";
import { useInstalledBlurs } from "../lib/useMature";
import { useApp } from "../store/app";
import { activeProfile } from "../store/selectors";
import { localOrigin } from "./LinkModal";
import { ModFileList } from "./ModFileList";
import { ModReports } from "./ModReports";
import { NeedsList } from "./NeedsList";
import { PreviewButton } from "./ModelPreview";
import { OtherFiles } from "./OtherFiles";
import { PlayMap } from "./PlayMap";
import { ReplaceFiles } from "./ReplaceFiles";
import { saveAsVpk } from "./SaveVpk";
import { canReplace, formerHeroes, isOld, needsWhat, partName } from "../lib/health";
import { fromDay, listsWords, listWords, tableProblem, tableSentence } from "../lib/tables";
import { Badge, Button, Modal, Notice, Spinner, Toggle } from "./ui";
import { ModFonts } from "./ModFonts";
import { ModThumb } from "./ModThumb";

const fileNameOf = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** Where the mod's files came from, in one line. */
function sourceLine(mod: InstalledMod): string {
  const source = mod.source;
  if (mod.recolored) {
    const { from, fromName, recolor, hidden = [] } = mod.recolored;
    const how = [!isUnchanged(recolor) && "changing its colors", hidden.length > 0 && `hiding ${plural(hidden.length, "part")} of the model`].filter(Boolean).join(" and ");
    return `Made with DCMM from ${from === null ? `the game's own look of ${fromName}` : `"${fromName}"`} by ${how}`;
  }
  if (mod.pictures) return `Made with DCMM: pictures of ${mod.pictures.hero} you chose`;
  if (mod.sounds) return `Made with DCMM: ${plural(mod.sounds.count, "sound")} of ${mod.sounds.hero}`;
  if (mod.effects) return `Made with DCMM: the abilities of ${mod.effects.hero} in other colors`;
  if (source.type === "local") return `Local file: ${source.originalPath}`;
  if (source.type === "site") return `From ${source.siteName}, a mod source you added: ${mod.files.length > 1 ? plural(mod.files.length, "file") : source.fileName}`;
  const origin = localOrigin(mod);
  if (mod.files.length > 1) return `From GameBanana: ${mod.files.length} files of its page`;
  if (!mod.linkKind || !origin) return `From GameBanana: ${source.fileName}`;
  const file = fileNameOf(origin);
  if (mod.linkKind === "identical") return `Local file ${file}, identical to ${source.fileName} on GameBanana`;
  if (mod.linkKind === "otherVersion") return `Local file ${file}, another version of ${source.fileName} on GameBanana`;
  return `Local file ${file}, linked to a GameBanana page without a match`;
}

/** "citadel_gc_hero_names_english.txt" from the path inside the VPK. */
const fileName = (path: string) => path.split("/").pop() ?? path;

/** What is out of date, in words: "37 lines of the game's text are missing
 *  and a model plays no footstep sounds". */
function problemWords(health: ModHealth, which: "fixable" | "all"): string {
  const parts: string[] = [];
  const lines = health.outdatedText.reduce((n, t) => n + t.missing, 0);
  if (lines > 0) parts.push(`${plural(lines, "line")} of the game's text ${lines === 1 ? "is" : "are"} missing`);
  const former = health.outdatedModels.filter((m) => m.former && (which === "all" || !m.misfit));
  if (former.length > 0) {
    const what = former.length === 1 ? "a skin does not show, as it is for a former model of" : `${former.length} skins do not show, as they are for former models of`;
    parts.push(`${what} ${formerHeroes(former)} that the game no longer uses`);
  }
  const stiff = health.outdatedModels.filter((m) => m.animations && (which === "all" || !m.misfit));
  if (stiff.length > 0) parts.push(`${stiff.length === 1 ? "a skin does" : `${stiff.length} skins do`} not move, as ${stiff.length === 1 ? "it is" : "they are"} from before the game's present animations`);
  const skeletons = health.outdatedSkeletons.filter((s) => which === "all" || canReplace(s));
  if (skeletons.some((s) => s.copy)) parts.push("it brings an old copy of a skeleton, so the game's animations move the wrong bones");
  const clips = skeletons.reduce((n, s) => n + s.clips, 0);
  if (clips > 0) parts.push(`${plural(clips, "animation")} of its own ${clips === 1 ? "is" : "are"} for an older skeleton`);
  const silent = health.outdatedModels.filter((m) => m.footsteps);
  const camera = health.outdatedModels.filter((m) => m.camera && (which === "all" || m.cameraFixable));
  const before = "from before the 16 October 2026 update";
  if (silent.length === 1 && camera.length === 1 && silent[0].path === camera[0].path) {
    // One model with both problems is one model, not two.
    parts.push(`a model plays no footstep sounds and has its camera and aim points ${before}`);
  } else {
    if (silent.length > 0) parts.push(silent.length === 1 ? "a model plays no footstep sounds" : `${silent.length} models play no footstep sounds`);
    if (camera.length > 0) parts.push(camera.length === 1 ? `a model has its camera and aim points ${before}` : `${camera.length} models have their camera and aim points ${before}`);
  }
  if (which === "all" && health.outdatedLayouts.length > 0) {
    const count = health.outdatedLayouts.reduce((n, l) => n + l.lacks.length, 0);
    const layouts = health.outdatedLayouts.length === 1 ? "its layout of the interface lacks" : `${health.outdatedLayouts.length} of its layouts of the interface lack`;
    parts.push(`${layouts} ${plural(count, "part")} that came with later updates, so what ${count === 1 ? "it shows" : "they show"} can be missing`);
  }
  parts.push(...health.outdatedTables.map(tableSentence));
  if (parts.length <= 1) return parts.join("");
  const last = parts[parts.length - 1];
  return `${parts.slice(0, -1).join(", ")}${last.includes(" and ") ? ", and " : " and "}${last}`;
}

/** How many of the parts a layout lacks are named. */
const PARTS = 6;

/** How many of the files a mod needs are named. */
const NAMED = 5;

/** Files the mod's own ones name, and neither it nor the game has. */
function LostFiles({ mod, health }: { mod: InstalledMod; health: ModHealth }) {
  const mods = useApp((s) => s.library.mods);
  const toggleMod = useApp((s) => s.toggleMod);
  const busy = useApp((s) => s.busy);
  const files = health.lostFiles;
  if (files.length === 0) return null;
  const gone = files.filter((f) => !f.heldBy).length;
  const holders = [...new Set(files.flatMap((f) => (f.heldBy ? [f.heldBy] : [])))];
  const count = (id: string) => files.filter((f) => f.heldBy === id).length;
  return (
    <section className="game-version lost-files">
      <h3>
        <FileQuestion size={15} aria-hidden /> Files it needs
      </h3>
      {gone > 0 && (
        <Notice tone="warning">
          {plural(gone, "file")} this mod needs {gone === 1 ? "is" : "are"} neither in it nor in the game any more, so parts of it can be missing or look plain. An
          update of the mod from its author fixes it.
        </Notice>
      )}
      {holders.map((id) => {
        const name = mods.find((m) => m.id === id)?.name ?? "Another mod";
        return id === mod.id ? (
          <Notice key={id} tone="warning">
            {plural(count(id), "file")} this mod needs {count(id) === 1 ? "is" : "are"} in a part of it that is not in use.
          </Notice>
        ) : (
          <Notice
            key={id}
            tone="warning"
            actions={
              <Button size="sm" variant="primary" busy={busy[`mod:${id}`]} onClick={() => void toggleMod(id, true)}>
                Switch it on
              </Button>
            }
          >
            "{name}" has {plural(count(id), "file")} this mod needs, but is switched off.
          </Notice>
        );
      })}
      <ul className="game-version-list">
        {files.slice(0, NAMED).map((f) => (
          <li key={f.path}>
            <span className="mono truncate" title={f.path}>
              {fileName(f.path)}
            </span>
            <span className="faint small truncate" title={f.by}>
              for {fileName(f.by)}
            </span>
          </li>
        ))}
        {files.length > NAMED && (
          <li>
            <span className="faint small">and {plural(files.length - NAMED, "more file")}</span>
          </li>
        )}
      </ul>
    </section>
  );
}

/** Whether the mod still fits the current game, and the fix DCMM offers. */
function GameVersion({ mod, health }: { mod: InstalledMod; health: ModHealth }) {
  const busy = useApp((s) => s.busy.fix);
  const setFixChoice = useApp((s) => s.setFixChoice);
  if (health.status === "works" || (health.status === "needsUpdate" && !isOld(health))) return null;
  if (health.status === "unchecked") {
    return health.note ? (
      <section>
        <h3>
          <Wrench size={15} aria-hidden /> Game version
        </h3>
        <Notice tone="info">DCMM could not compare this mod with the game. {health.note}</Notice>
      </section>
    ) : null;
  }
  const fix = (
    <Button size="sm" variant="primary" icon={<Wrench size={14} aria-hidden />} busy={busy} onClick={() => void setFixChoice([mod.id], "fix")}>
      Fix
    </Button>
  );
  const original = (
    <Button size="sm" busy={busy} onClick={() => void setFixChoice([mod.id], "original")}>
      Use original files
    </Button>
  );
  const fixes: string[] = [];
  if (health.outdatedText.length > 0) fixes.push("the missing text");
  if (health.outdatedModels.some((m) => m.animations && !m.misfit)) fixes.push("the animations, camera and footstep sounds");
  if (health.outdatedSkeletons.some(canReplace)) fixes.push(health.outdatedSkeletons.some((s) => canReplace(s) && s.clips > 0) ? "the skeleton and the mod's own animations" : "the skeleton");
  if (health.outdatedModels.some((m) => m.footsteps)) fixes.push("the footstep sounds");
  if (health.outdatedModels.some((m) => m.camera && m.cameraFixable)) fixes.push("the camera and aim points");
  fixes.push(...health.outdatedTables.map((t) => `the ${listWords(t.path)}`));
  const fixWhat = fixes.length <= 1 ? fixes.join("") : `${fixes.slice(0, -1).join(", ")} and ${fixes[fixes.length - 1]}`;
  const placed = health.outdatedModels.some((m) => m.former && !m.misfit) && "put the skin in the place of the hero's present model, with the animations of that one,";
  const does = [fixWhat && `fix ${fixWhat}`, placed].filter(Boolean).join(", and ");
  const cameraLeft = health.outdatedModels.some((m) => m.camera && !m.cameraFixable);
  // Why a skin cannot be given the game's animations.
  const misfits = health.outdatedModels.filter((m) => m.misfit);
  const reasons = [...new Set(misfits.map((m) => m.misfit))].join("; ");
  const misfit = misfits.length > 0 && `DCMM cannot ${misfits.some((m) => m.former) ? "put it in the place of the hero's present model" : "give it the present ones"}: ${reasons}.`;
  const ownClips = health.outdatedSkeletons.some((s) => s.stuck > 0) && "DCMM cannot carry the mod's own animations over to the present skeleton.";
  const oldLayouts = health.outdatedLayouts.length > 0 && "DCMM cannot put new parts into the mod's layouts.";
  const left = `${cameraLeft ? " DCMM cannot convert the camera and aim points of this model; an update of the mod from its author would." : ""}${[misfit, ownClips, oldLayouts].map((why) => (why ? ` ${why}` : "")).join("")}`;
  return (
    <section className="game-version">
      <h3>
        <Wrench size={15} aria-hidden /> Game version
      </h3>
      {health.status === "fixable" && (
        <Notice
          tone="warning"
          actions={
            <>
              {fix}
              {original}
            </>
          }
        >
          This mod was made for an older version of Deadlock: {problemWords(health, "all")}. DCMM can {does} without changing the mod files.
          {left}
        </Notice>
      )}
      {health.status === "fixed" && (
        <Notice tone="success" actions={original}>
          DCMM fixes this mod in the game, and the mod files are unchanged. It was made for an older version of Deadlock:{" "}
          {problemWords(health, "fixable")}.{left}
        </Notice>
      )}
      {health.status === "originalFiles" && (
        <Notice tone="info" actions={fix}>
          This mod was made for an older version of Deadlock ({problemWords(health, "all")}). You chose to use its files as they are.
        </Notice>
      )}
      {health.status === "needsUpdate" && (
        <Notice tone="warning">
          This mod was made for an older version of Deadlock: {problemWords(health, "all")}.{" "}
          {[misfit, ownClips, oldLayouts].filter(Boolean).join(" ") || "DCMM cannot convert these points, so the camera can sit in the wrong place with this skin."}{" "}
          An update of the mod from its author fixes it.
        </Notice>
      )}
      <ul className="game-version-list">
        {health.outdatedText.map((t) => (
          <li key={t.path}>
            <span className="mono truncate" title={t.path}>
              {fileName(t.path)}
            </span>
            <span className="faint small nowrap">
              {plural(t.missing, "line")} missing
              {t.examples.length > 0 && (
                <>
                  , e.g. <span className="mono">{t.examples[0]}</span>
                </>
              )}
            </span>
          </li>
        ))}
        {health.outdatedModels.map((m) => (
          <li key={m.path}>
            <span className="mono truncate" title={m.path}>
              {fileName(m.path)}
            </span>
            <span className="faint small nowrap" title={m.misfit ?? undefined}>
              {[m.former && `former model of ${m.former}${m.misfit ? " (not fixable)" : ""}`, m.animations && (m.misfit ? "does not move (not fixable)" : "does not move"), m.footsteps && "no footstep sounds", m.camera && (m.cameraFixable ? "old camera and aim points" : "old camera and aim points (not fixable)"), m.bones && "bones of an older skeleton"]
                .filter(Boolean)
                .join(", ")}
            </span>
          </li>
        ))}
        {health.outdatedSkeletons.map((s) => (
          <li key={s.path}>
            <span className="mono truncate" title={s.path}>
              {fileName(s.path)}
            </span>
            <span className="faint small nowrap">
              {[s.copy && (s.lacks > 0 ? `old copy, ${plural(s.lacks, "bone")} missing` : "old copy with other bones"), s.clips > 0 && `${plural(s.clips, "animation")} for other bones${s.stuck === 0 ? "" : s.stuck === s.clips ? " (not fixable)" : ` (${s.stuck} of them not fixable)`}`].filter(Boolean).join(", ")}
            </span>
          </li>
        ))}
        {health.outdatedLayouts.map((l) => (
          <li key={l.path} className="game-version-table">
            <span className="mono truncate" title={l.path}>
              {fileName(l.path)}
            </span>
            <span className="faint small nowrap">
              {plural(l.lacks.length, "part")} missing, {l.since ? `the first since ${formatDate(l.since)}` : "all of them new"}
            </span>
            <span className="faint small">
              {l.lacks.slice(0, PARTS).map(partName).join(", ")}
              {l.lacks.length > PARTS && ` and ${l.lacks.length - PARTS} more`}
            </span>
          </li>
        ))}
        {health.outdatedTables.map((t) => (
          <li key={t.path} className="game-version-table">
            <span className="mono truncate" title={t.path}>
              {fileName(t.path)}
            </span>
            <span className="faint small nowrap" title={t.examples.length > 0 ? `Missing: ${t.examples.join(", ")}${t.missing > t.examples.length ? " and more" : ""}` : undefined}>
              {[fromDay(t) && `from ${fromDay(t)}`, tableProblem(t)].filter(Boolean).join(" · ")}
            </span>
            <span className="faint small">
              {t.own === 0
                ? "The mod changes nothing in it itself."
                : `The mod itself changes ${plural(t.own, "value")} in it (${t.ownRows.join(", ")}${t.ownRows.length >= 12 ? ", …" : ""}). The fix is the game's current list with ${t.own === 1 ? "this change" : "these changes"}.`}
              {t.lost > 0 && ` ${t.lost === 1 ? "One of them points to a file" : `${t.lost} of them point to files`} the game no longer has; the game's own value stays there.`}
            </span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** Everything about one installed mod: files, variants, conflicts, notes. */
export function InstalledModal() {
  const id = useApp((s) => s.openInstalled);
  const close = useApp((s) => s.showInstalled);
  const library = useApp((s) => s.library);
  const heroNames = useApp((s) => s.boot?.heroNames ?? []);
  const blurred = useInstalledBlurs();
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const toggleMod = useApp((s) => s.toggleMod);
  const removeMod = useApp((s) => s.removeMod);
  const settings = useApp((s) => s.settings);
  const saveSettings = useApp((s) => s.saveSettings);
  const updateMods = useApp((s) => s.updateMods);
  const reinstallMod = useApp((s) => s.reinstallMod);
  const showMod = useApp((s) => s.showMod);
  const showSiteMod = useApp((s) => s.showSiteMod);
  const sites = useApp((s) => s.sites);
  const showLink = useApp((s) => s.showLink);
  const showPictures = useApp((s) => s.showPictures);
  const showSounds = useApp((s) => s.showSounds);
  const showEffects = useApp((s) => s.showEffects);
  const ask = useApp((s) => s.ask);

  const mod = library.mods.find((m) => m.id === id) ?? null;
  const health = library.health.find((h) => h.modId === id);
  const [name, setName] = useState("");
  const [notes, setNotes] = useState("");
  const [files, setFiles] = useState<UnitFiles[] | null>(null);
  const [filesError, setFilesError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");

  /** What is on its way to the disk, by mod: the window can be closed and opened again meanwhile. */
  const sending = useRef(new Map<string, { name?: string; notes?: string }>());
  /** What the two fields started from. */
  const from = useRef({ id: "", name: "", notes: "" });
  useLayoutEffect(() => {
    const sent = sending.current.get(mod?.id ?? "");
    const saved = { id: mod?.id ?? "", name: sent?.name ?? mod?.name ?? "", notes: sent?.notes ?? mod?.notes ?? "" };
    const before = from.current;
    from.current = saved;
    // Another mod starts anew. The same one takes in what was saved, unless something else was typed.
    setName((now) => (saved.id !== before.id || now === before.name ? saved.name : now));
    setNotes((now) => (saved.id !== before.id || now === before.notes ? saved.notes : now));
  }, [mod?.id, mod?.name, mod?.notes]);

  useLayoutEffect(() => {
    setFiles(null);
    setFilesError(null);
    setFilter("");
  }, [id]);

  const conflicts = useMemo(() => {
    if (!mod) return [];
    const nameOf = (modId: string) => library.mods.find((m) => m.id === modId)?.name ?? modId;
    return library.conflicts
      .filter((c) => c.winner === mod.id || c.loser === mod.id)
      .map((c) => ({
        wins: c.winner === mod.id,
        other: nameOf(c.winner === mod.id ? c.loser : c.winner),
        files: c.files - (c.combined ? c.tables.length : 0),
        examples: c.combined ? c.examples.filter((e) => !c.tables.includes(e)) : c.examples,
        tables: c.tables,
        combined: c.combined,
      }));
  }, [library, mod]);

  if (!id || !mod) return null;

  const enabled = activeProfile(library).entries.some((e) => e.modId === mod.id && e.enabled);
  const key = `mod:${mod.id}`;

  const patch = async (change: { name?: string; hero?: string; notes?: string }) => {
    const sent = { ...sending.current.get(mod.id), ...change };
    sending.current.set(mod.id, sent);
    const updated = await run(key, () => api.patchMod(mod.id, change));
    if (sending.current.get(mod.id) === sent) sending.current.delete(mod.id);
    if (updated) setLibrary(updated);
  };
  const usedUnits = mod.units.filter((u) => u.enabled).length;
  const setUnit = async (unit: number, on: boolean) => {
    // As in Deadlock Mod Manager: nothing left switched on means the mod is
    // off. Its last VPK stays chosen for when it is switched on again.
    if (!on && usedUnits <= 1 && mod.units[unit].enabled) {
      if (enabled) await toggleMod(mod.id, false);
      return;
    }
    const updated = await run(key, () => api.setUnitEnabled(mod.id, unit, on));
    if (updated) setLibrary(updated);
  };
  const moveUnit = async (from: number, to: number) => {
    const updated = await run(key, () => api.moveUnit(mod.id, from, to));
    if (updated) setLibrary(updated);
  };
  const loadFiles = () => {
    setFilesError(null);
    api
      .modFiles(mod.id)
      .then(setFiles)
      .catch((e: Error) => {
        logger.warn(`could not list files of ${mod.id}`, e);
        setFilesError(e.message);
      });
  };

  const needle = filter.trim().toLowerCase();
  const source = mod.source;
  const site = source.type === "site" ? sites.find((s) => s.key === source.site && s.enabled) : undefined;
  // Files of the mod with a newer upload on GameBanana.
  const pending = pendingFiles(mod);
  /** A VPK's name; with the file it came with in front when the mod holds several files
   *  (their VPKs often share a name, `pak01_dir.vpk`). */
  const unitName = (index: number) => {
    const file = fileOfUnit(mod, index);
    return file ? `${fileTitle(file)}: ${mod.units[index].label}` : mod.units[index].label;
  };
  const unlink = async () => {
    const confirmed = await ask({
      title: "Remove the link to GameBanana?",
      message: "The mod stays installed as it is. Its page's name, picture and description are removed again, and it is no longer checked for updates.",
      confirmLabel: "Unlink",
    });
    if (!confirmed) return;
    const updated = await run(key, () => api.unlinkMod(mod.id), "Link to GameBanana removed");
    if (updated) setLibrary(updated);
  };

  // Every VPK of the mod with its switch and its place in the mod's own order.
  const vpkList = (
    <>
      <ul className="unit-list">
        {mod.units.map((unit, index) => (
          <li key={unit.file}>
            <Toggle checked={unit.enabled} label={`Use ${unitName(index)}`} disabled={busy[key]} onChange={(on) => void setUnit(index, on)} />
            <span className="grow truncate" title={unitName(index)}>
              {fileOfUnit(mod, index) && <span className="unit-file">{fileTitle(fileOfUnit(mod, index) as ModFile)}</span>}
              {unit.label}
            </span>
            <span className="faint small nowrap">
              {formatBytes(unit.size)} · {plural(unit.entryCount, "file")}
            </span>
            <span className="unit-order">
              {mod.units.length > 1 && <PreviewButton mod={mod} unit={index} name={unitName(index)} small />}
              <button
                type="button"
                className="mini"
                aria-label={`Move ${unitName(index)} up`}
                title="Move up"
                disabled={index === 0 || busy[key]}
                onClick={() => void moveUnit(index, index - 1)}
              >
                <ChevronUp size={14} aria-hidden />
              </button>
              <button
                type="button"
                className="mini"
                aria-label={`Move ${unitName(index)} down`}
                title="Move down"
                disabled={index === mod.units.length - 1 || busy[key]}
                onClick={() => void moveUnit(index, index + 1)}
              >
                <ChevronDown size={14} aria-hidden />
              </button>
            </span>
          </li>
        ))}
      </ul>
      <p className="faint small">
        A VPK higher in the list wins where two of them change the same file. Switching off the last VPK that is on switches the whole mod off.
      </p>
    </>
  );

  return (
    <Modal
      size="lg"
      title={mod.name}
      onClose={() => close(null)}
      footer={
        <>
          <Button variant="danger" icon={<Trash2 size={15} aria-hidden />} onClick={() => void removeMod(mod)}>
            Remove
          </Button>
          <span className="grow" />
          <Button variant="ghost" icon={<FolderOpen size={15} aria-hidden />} onClick={() => void api.openFolder(`mod:${mod.id}`)}>
            Open folder
          </Button>
          {source.type !== "local" && (
            <Button
              variant="ghost"
              icon={<RotateCcw size={15} aria-hidden />}
              title={
                mod.files.length > 1
                  ? "Download the files you have again and put them in place of the installed ones, when the mod is broken or its files were changed"
                  : "Download the file you have again and put it in place of the installed files, when the mod is broken or its files were changed"
              }
              busy={busy[key]}
              onClick={() => void reinstallMod(mod)}
            >
              Reinstall
            </Button>
          )}
          {source.type === "gameBanana" && (
            <Button
              variant="ghost"
              icon={<ExternalLink size={15} aria-hidden />}
              onClick={() => {
                close(null);
                showMod({ model: source.model, id: source.itemId });
              }}
            >
              GameBanana page
            </Button>
          )}
          {source.type === "site" && (site || source.page) && (
            <Button
              variant="ghost"
              icon={<ExternalLink size={15} aria-hidden />}
              title={site ? undefined : `Opens in your browser: ${source.page}`}
              onClick={() => {
                if (!site) return void api.openExternal(source.page as string);
                close(null);
                showSiteMod({ key: site.key, id: source.listing });
              }}
            >
              Its page
            </Button>
          )}
          {mod.update && (
            <Button variant="primary" icon={<ArrowUpCircle size={15} aria-hidden />} busy={busy[key]} onClick={() => void updateMods(mod.id)}>
              Update
            </Button>
          )}
        </>
      }
    >
      <div className="installed-head">
        <ModThumb mod={mod} alt="" blur={blurred(mod)} className="installed-thumb" />
        <div className="col grow">
          <div className="row wrap">
            <Badge tone="accent">{kindLabel(mod.kind)}</Badge>
            {mod.category && <Badge>{mod.category}</Badge>}
            {mod.hero && <Badge>{mod.hero}</Badge>}
            {mod.version && <Badge>{versionLabel(mod.version)}</Badge>}
            {mod.update && <Badge tone="info">Update available</Badge>}
            {health?.status === "fixable" && <Badge tone="warning">Outdated</Badge>}
            {health?.status === "fixed" && <Badge tone="success">Fixed</Badge>}
            {health?.status === "originalFiles" && <Badge>Original files</Badge>}
            {health?.status === "needsUpdate" && <Badge tone="warning">{needsWhat(health) ?? "Needs update"}</Badge>}
            {mod.nsfw && <Badge tone="danger">NSFW</Badge>}
            {!mod.nsfw && isMatureMod(mod, library.nsfwByName, settings.nsfwLikely) && (
              <Badge tone="warning" title="Not marked as NSFW, but its name says so">
                NSFW?
              </Badge>
            )}
          </div>
          <div className="muted small">
            {mod.author ? `by ${mod.author} · ` : ""}
            {formatBytes(mod.size)} · {plural(mod.units.reduce((n, u) => n + u.entryCount, 0), "file")} in{" "}
            {plural(mod.units.length, "VPK")} · installed {formatDateTime(mod.installedAt)}
            {mod.updatedAt > mod.installedAt + 5 && ` · updated ${formatDateTime(mod.updatedAt)}`}
          </div>
          <div className="muted small source-line">{sourceLine(mod)}</div>
          {mod.description && <p className="small">{mod.description}</p>}
          <label className="row">
            <Toggle checked={enabled} label={enabled ? "Disable mod" : "Enable mod"} disabled={busy[key]} onChange={(on) => void toggleMod(mod.id, on)} />
            <span>{enabled ? "Enabled in this profile" : "Disabled in this profile"}</span>
          </label>
          <div className="row">
            <PreviewButton mod={mod} />
            {mod.pictures && (
              <Button size="sm" icon={<Images size={14} aria-hidden />} onClick={() => showPictures({ hero: mod.pictures!.hero, modId: mod.id })}>
                Change pictures
              </Button>
            )}
            {mod.sounds && (
              <Button size="sm" icon={<AudioLines size={14} aria-hidden />} onClick={() => showSounds({ hero: mod.sounds!.hero, modId: mod.id })}>
                Change sounds
              </Button>
            )}
            {mod.effects && (
              <Button size="sm" icon={<Sparkles size={14} aria-hidden />} onClick={() => showEffects({ hero: mod.effects!.hero, modId: mod.id })}>
                Change colors
              </Button>
            )}
          </div>
        </div>
      </div>

      <NeedsList mod={mod} />
      {library.missing?.includes(mod.id) && (
        <Notice
          tone="danger"
          actions={
            source.type !== "local" ? (
              <Button size="sm" variant="primary" icon={<RotateCcw size={14} aria-hidden />} busy={busy[key]} onClick={() => void reinstallMod(mod)}>
                Download again
              </Button>
            ) : undefined
          }
        >
          Files missing: some of this mod's files were deleted from DCMM's storage outside DCMM, so it is left out of the game.{" "}
          {source.type !== "local"
            ? `Download again gets them from ${source.type === "site" ? source.siteName : "GameBanana"}; Remove takes the mod out of the library.`
            : "Replace files below puts the mod's VPKs back from your computer; Remove takes it out of the library."}
        </Notice>
      )}
      {source.type === "local" && !madeHere(mod) && (
        <Notice
          tone="info"
          actions={
            <Button size="sm" variant="primary" icon={<Link2 size={14} aria-hidden />} onClick={() => showLink(mod.id)}>
              Find on GameBanana
            </Button>
          }
        >
          This mod was added from a file, so DCMM does not know its GameBanana page and cannot check it for updates.
        </Notice>
      )}
      {source.type === "gameBanana" && mod.linkKind && (
        <Notice
          tone={mod.linkKind === "unverified" ? "warning" : "success"}
          actions={
            <>
              <Button size="sm" onClick={() => showLink(mod.id)}>
                Change
              </Button>
              <Button size="sm" variant="ghost" icon={<Link2Off size={14} aria-hidden />} disabled={busy[key]} onClick={() => void unlink()}>
                Unlink
              </Button>
            </>
          }
        >
          {mod.linkKind === "identical" && <>You linked this local mod to its GameBanana page. Its files are identical to a download there, so it is checked for updates like any other mod.</>}
          {mod.linkKind === "otherVersion" && <>You linked this local mod to its GameBanana page. Your files are another version of a download there; the newest upload is offered as an update.</>}
          {mod.linkKind === "unverified" && <>You linked this local mod to a GameBanana page, but DCMM found no matching files there. The page's newest upload is offered as an update; installing it replaces your files.</>}
        </Notice>
      )}

      {pending.length === 1 && pending[0].update && (
        <Notice tone="info">
          A newer file is available: <strong>{pending[0].update.fileName}</strong> ({formatBytes(pending[0].update.fileSize)})
          {mod.files.length > 1 && <>, for {fileTitle(pending[0])}</>}.
        </Notice>
      )}
      {pending.length > 1 && (
        <Notice tone="info">
          Newer files are available for {pending.length} of this mod's files: {pending.map((f) => fileTitle(f)).join(", ")}. Update gets all of
          them; each file below has its own Update button.
        </Notice>
      )}

      {health && <GameVersion mod={mod} health={health} />}
      {health && <LostFiles mod={mod} health={health} />}

      {mod.kind === "map" && <PlayMap mod={mod} />}
      <ModFonts mod={mod} />

      <div className="form-grid">
        <label className="field">
          <span className="field-label">Name</span>
          <input
            className="input"
            value={name}
            maxLength={120}
            onChange={(e) => setName(e.target.value)}
            onBlur={() => name.trim() && name.trim() !== mod.name && void patch({ name })}
            onKeyDown={(e) => {
              // Enter confirms the new name (it is saved when the field loses focus).
              if (e.key === "Enter") e.currentTarget.blur();
            }}
          />
        </label>
        <label className="field">
          <span className="field-label">Hero</span>
          <select className="input" value={mod.hero ?? ""} onChange={(e) => void patch({ hero: e.target.value })}>
            <option value="">None / not hero specific</option>
            {mod.hero && !heroNames.includes(mod.hero) && <option value={mod.hero}>{mod.hero}</option>}
            {heroNames.map((hero) => (
              <option key={hero} value={hero}>
                {hero}
              </option>
            ))}
          </select>
        </label>
        <label className="field span-2">
          <span className="field-label">Notes</span>
          <textarea
            className="input"
            rows={2}
            value={notes}
            maxLength={2000}
            placeholder="Anything you want to remember about this mod"
            onChange={(e) => setNotes(e.target.value)}
            onBlur={() => notes.trim() !== (mod.notes ?? "") && void patch({ notes })}
          />
        </label>
      </div>

      <ModReports mod={mod} />

      {(mod.units.length > 1 || source.type === "gameBanana") && (
        <section className="manage-files">
          <h3>
            <Files size={15} aria-hidden /> Manage files
          </h3>
          {mod.files.length > 1 && <ModFileList mod={mod} />}
          {mod.files.length > 1 ? (
            // The files above are what one chooses between; their VPKs are there for the details.
            <details className="vpk-details" open={mod.files.some((f) => unitsOfFile(mod, f.key).length > 1)}>
              <summary>
                Every VPK of this mod <span className="faint small">{usedUnits} of {mod.units.length} switched on, and their order</span>
              </summary>
              {vpkList}
            </details>
          ) : (
            mod.units.length > 1 && (
              <>
                <div className="row manage-files-head">
                  <strong className="small">VPKs in this download</strong>
                  <span className="faint small">
                    {usedUnits} of {mod.units.length} switched on
                  </span>
                </div>
                {mod.hasVariants && (
                  <Notice tone="warning">
                    These VPKs replace the same game files, so they look like variants. Keep only the one you want switched on.
                  </Notice>
                )}
                {vpkList}
              </>
            )
          )}
          <OtherFiles mod={mod} />
        </section>
      )}

      {source.type === "local" && !madeHere(mod) && <ReplaceFiles mod={mod} />}

      {conflicts.length > 0 && (
        <section>
          <h3>
            <Swords size={15} aria-hidden /> Conflicts
          </h3>
          <ul className="conflict-list">
            {conflicts.map((c) => (
              <li key={`${c.other}-${c.wins}`}>
                {c.files > 0 ? <Badge tone={c.wins ? "success" : "warning"}>{c.wins ? "Wins over" : "Overridden by"}</Badge> : <Badge tone="success">Together with</Badge>}
                <strong>{c.other}</strong>
                {c.files > 0 && (
                  <span className="muted">
                    {plural(c.files, "shared file")}
                    {c.examples[0] && (
                      <>
                        , e.g. <span className="mono">{c.examples[0]}</span>
                      </>
                    )}
                  </span>
                )}
                {c.tables.length > 0 && (
                  <span className="muted conflict-lists">
                    {c.combined
                      ? `Both change the game's ${listsWords(c.tables)}. DCMM puts their changes together.`
                      : `Both have the game's ${listsWords(c.tables)}, and only one counts: what ${c.wins ? "the other mod" : "this mod"} changes there does not show.${
                          settings.combineTables ? " DCMM can put them together once neither is outdated without a fix or set to its original files." : ""
                        }`}
                    {!c.combined && !settings.combineTables && (
                      <Button size="sm" busy={busy.settings} onClick={() => void saveSettings({ combineTables: true })}>
                        Put them together
                      </Button>
                    )}
                  </span>
                )}
              </li>
            ))}
          </ul>
          {conflicts.some((c) => c.files > 0) && <p className="faint small">The mod higher up in the Mods Library wins. Drag it in the list view to change the order.</p>}
          {conflicts.some((c) => c.combined) && <p className="faint small">Where both change the same value of a list, the mod higher up counts. Settings &gt; Mods turns this off.</p>}
        </section>
      )}

      <section>
        <h3>Contents</h3>
        {filesError ? (
          <Notice tone="danger">{filesError}</Notice>
        ) : files === null ? (
          <div className="row">
            <Button size="sm" onClick={loadFiles}>
              Show packed files
            </Button>
            <Button size="sm" icon={<PackageOpen size={14} aria-hidden />} title="All of it in one file, for a friend or another mod manager" busy={busy[`vpk:${mod.id}`]} onClick={() => void saveAsVpk(mod)}>
              Save as one VPK
            </Button>
          </div>
        ) : (
          <>
            <div className="search-box">
              <Search size={14} aria-hidden />
              <input className="input" placeholder="Filter paths…" value={filter} onChange={(e) => setFilter(e.target.value)} />
            </div>
            {files.map((unit, index) => {
              const shown = needle ? unit.files.filter(([path]) => path.includes(needle)) : unit.files;
              return (
                // biome-ignore lint/suspicious/noArrayIndexKey: two VPKs can have the same name
                <div key={`${index}:${unit.label}`} className="file-tree">
                  <div className="file-tree-head">
                    <span className="truncate">{files.length === mod.units.length ? unitName(index) : unit.label}</span>
                    <span className="faint small">
                      {needle ? `${shown.length} of ` : ""}
                      {plural(unit.total, "file")}
                      {unit.total > unit.files.length && ` (first ${unit.files.length} listed)`}
                    </span>
                  </div>
                  <ul>
                    {shown.slice(0, 1500).map(([path, size]) => (
                      <li key={path}>
                        <span className="truncate">{path}</span>
                        <span className="faint">{formatBytes(size)}</span>
                      </li>
                    ))}
                  </ul>
                  {shown.length > 1500 && <div className="faint small">…and {shown.length - 1500} more. Narrow the filter to see them.</div>}
                </div>
              );
            })}
          </>
        )}
        {files === null && !filesError && busy[key] && <Spinner />}
      </section>
    </Modal>
  );
}
