import { ArrowUpCircle, ExternalLink, FolderOpen, Search, Swords, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import { formatBytes, formatDateTime, kindLabel, plural } from "../lib/format";
import { logger } from "../lib/log";
import type { UnitFiles } from "../lib/types";
import { activeProfile, useApp } from "../store/app";
import { Badge, Button, Modal, Notice, Spinner, Thumb, Toggle } from "./ui";

/** Everything about one installed mod: files, variants, conflicts, notes. */
export function InstalledModal() {
  const id = useApp((s) => s.openInstalled);
  const close = useApp((s) => s.showInstalled);
  const library = useApp((s) => s.library);
  const heroNames = useApp((s) => s.boot?.heroNames ?? []);
  const nsfwMode = useApp((s) => s.settings.nsfwMode);
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const setLibrary = useApp((s) => s.setLibrary);
  const toggleMod = useApp((s) => s.toggleMod);
  const removeMod = useApp((s) => s.removeMod);
  const updateMods = useApp((s) => s.updateMods);
  const showMod = useApp((s) => s.showMod);

  const mod = library.mods.find((m) => m.id === id) ?? null;
  const [name, setName] = useState("");
  const [notes, setNotes] = useState("");
  const [files, setFiles] = useState<UnitFiles[] | null>(null);
  const [filesError, setFilesError] = useState<string | null>(null);
  const [filter, setFilter] = useState("");

  useEffect(() => {
    setName(mod?.name ?? "");
    setNotes(mod?.notes ?? "");
    // Reset only when a different mod is opened, not on every library refresh.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mod?.id]);

  useEffect(() => {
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
        files: c.files,
        examples: c.examples,
      }));
  }, [library, mod]);

  if (!id || !mod) return null;

  const enabled = activeProfile(library).entries.some((e) => e.modId === mod.id && e.enabled);
  const key = `mod:${mod.id}`;

  const patch = async (change: { name?: string; hero?: string; notes?: string }) => {
    const updated = await run(key, () => api.patchMod(mod.id, change));
    if (updated) setLibrary(updated);
  };
  const setUnit = async (unit: number, on: boolean) => {
    const updated = await run(key, () => api.setUnitEnabled(mod.id, unit, on));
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
          {mod.update && (
            <Button variant="primary" icon={<ArrowUpCircle size={15} aria-hidden />} busy={busy[key]} onClick={() => void updateMods(mod.id)}>
              Update
            </Button>
          )}
        </>
      }
    >
      <div className="installed-head">
        <Thumb src={mod.thumbnail} alt="" blur={mod.nsfw && nsfwMode !== "show"} className="installed-thumb" />
        <div className="col grow">
          <div className="row wrap">
            <Badge tone="accent">{kindLabel(mod.kind)}</Badge>
            {mod.category && <Badge>{mod.category}</Badge>}
            {mod.hero && <Badge>{mod.hero}</Badge>}
            {mod.version && <Badge>v{mod.version}</Badge>}
            {mod.update && <Badge tone="info">Update available</Badge>}
            {mod.nsfw && <Badge tone="danger">NSFW</Badge>}
          </div>
          <div className="muted small">
            {mod.author ? `by ${mod.author} · ` : ""}
            {formatBytes(mod.size)} · {plural(mod.units.reduce((n, u) => n + u.entryCount, 0), "file")} in{" "}
            {plural(mod.units.length, "VPK")} · installed {formatDateTime(mod.installedAt)}
            {mod.updatedAt > mod.installedAt + 5 && ` · updated ${formatDateTime(mod.updatedAt)}`}
          </div>
          <div className="muted small">
            {source.type === "gameBanana" ? `From GameBanana: ${source.fileName}` : `Local file: ${source.originalPath}`}
          </div>
          {mod.description && <p className="small">{mod.description}</p>}
          <label className="row">
            <Toggle checked={enabled} label={enabled ? "Disable mod" : "Enable mod"} disabled={busy[key]} onChange={(on) => void toggleMod(mod.id, on)} />
            <span>{enabled ? "Enabled in this profile" : "Disabled in this profile"}</span>
          </label>
        </div>
      </div>

      {mod.update && (
        <Notice tone="info">
          A newer file is available: <strong>{mod.update.fileName}</strong> ({formatBytes(mod.update.fileSize)}).
        </Notice>
      )}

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

      {mod.units.length > 1 && (
        <section>
          <h3>Files in this mod</h3>
          {mod.hasVariants && (
            <Notice tone="warning">
              These VPKs replace the same game files, so they look like variants. Keep only the one you want switched on.
            </Notice>
          )}
          <ul className="unit-list">
            {mod.units.map((unit, index) => (
              <li key={unit.file}>
                <Toggle checked={unit.enabled} label={`Use ${unit.label}`} disabled={busy[key]} onChange={(on) => void setUnit(index, on)} />
                <span className="grow truncate" title={unit.label}>
                  {unit.label}
                </span>
                <span className="faint small nowrap">
                  {formatBytes(unit.size)} · {plural(unit.entryCount, "file")}
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}

      {conflicts.length > 0 && (
        <section>
          <h3>
            <Swords size={15} aria-hidden /> Conflicts
          </h3>
          <ul className="conflict-list">
            {conflicts.map((c) => (
              <li key={`${c.other}-${c.wins}`}>
                <Badge tone={c.wins ? "success" : "warning"}>{c.wins ? "Wins over" : "Overridden by"}</Badge>
                <strong>{c.other}</strong>
                <span className="muted">
                  {plural(c.files, "shared file")}, e.g. <span className="mono">{c.examples[0]}</span>
                </span>
              </li>
            ))}
          </ul>
          <p className="faint small">The mod higher up in the Mods Library wins. Drag it in the list view to change the order.</p>
        </section>
      )}

      <section>
        <h3>Contents</h3>
        {filesError ? (
          <Notice tone="danger">{filesError}</Notice>
        ) : files === null ? (
          <Button size="sm" onClick={loadFiles}>
            Show packed files
          </Button>
        ) : (
          <>
            <div className="search-box">
              <Search size={14} aria-hidden />
              <input className="input" placeholder="Filter paths…" value={filter} onChange={(e) => setFilter(e.target.value)} />
            </div>
            {files.map((unit) => {
              const shown = needle ? unit.files.filter(([path]) => path.includes(needle)) : unit.files;
              return (
                <div key={unit.label} className="file-tree">
                  <div className="file-tree-head">
                    <span className="truncate">{unit.label}</span>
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
