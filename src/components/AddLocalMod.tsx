// "Add local mod": a form for adding mod files from the computer, with a
// name, category, hero, cover picture and description, from VPK files, one
// archive or a folder; several VPKs become one mod (in the order shown) or a
// mod each.

import { ArrowDown, ArrowUp, FileWarning, FolderOpen, ImagePlus, Package, X } from "lucide-react";
import { useRef, useState } from "react";
import { api, pickFolder, pickModFiles } from "../lib/api";
import { formatBytes, kindLabel, plural } from "../lib/format";
import { logger } from "../lib/log";
import type { LocalPart, LocalPreview } from "../lib/types";
import { useApp } from "../store/app";
import { Badge, Button, Field, Modal, Segmented } from "./ui";

/** The categories a mod can be given, as GameBanana names them. */
const CATEGORIES = ["Skins", "HUD", "Sounds", "Maps", "Effects", "Gameplay", "Other/Misc"];

/** Makes a small JPEG of a picture for a mod's cover (at most 640 pixels). */
async function coverFrom(file: File): Promise<string> {
  const url = URL.createObjectURL(file);
  try {
    const img = new Image();
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve();
      img.onerror = () => reject(new Error(`${file.name} is not a picture this window can read`));
      img.src = url;
    });
    const scale = Math.min(1, 640 / Math.max(img.naturalWidth, img.naturalHeight, 1));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(img.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(img.naturalHeight * scale));
    const context = canvas.getContext("2d");
    if (!context) throw new Error("the picture could not be resized");
    context.drawImage(img, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL("image/jpeg", 0.85);
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** "6.2 MB · Skin · Haze · 40 files", or why it could not be read. */
function partText(part: LocalPart): string {
  if (part.problem) return `Cannot be read, so it is left out: ${part.problem}`;
  const bits = [formatBytes(part.size), part.chunks > 0 ? `+ ${plural(part.chunks, "chunk file")}` : null, part.kind ? kindLabel(part.kind) : null, part.hero, part.entries !== null ? plural(part.entries, "file") : null];
  return bits.filter(Boolean).join(" · ");
}

export function AddLocalMod({ onClose }: { onClose: () => void }) {
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const busy = useApp((s) => s.busy);
  const heroNames = useApp((s) => s.boot?.heroNames);
  const makeCovers = useApp((s) => s.settings.makeCovers);
  const [preview, setPreview] = useState<LocalPreview | null>(null);
  const [parts, setParts] = useState<LocalPart[]>([]);
  const [separate, setSeparate] = useState(false);
  const [name, setName] = useState("");
  const [category, setCategory] = useState("");
  const [hero, setHero] = useState("");
  const [cover, setCover] = useState<string | null>(null);
  const [description, setDescription] = useState("");
  const pictureInput = useRef<HTMLInputElement>(null);

  const choose = async (paths: string[]) => {
    if (paths.length === 0) return;
    logger.info(`add local mod: ${plural(paths.length, "place")} chosen`);
    const found = await run("local-preview", () => api.previewLocalMod(paths));
    if (!found) return;
    setPreview(found);
    setParts(found.parts);
    setSeparate(false);
    setName(found.name);
  };
  const chooseFolder = async () => {
    const folder = await pickFolder("Choose a folder with .vpk files");
    if (folder) await choose([folder]);
  };
  const move = (index: number, by: -1 | 1) => {
    const next = [...parts];
    const [part] = next.splice(index, 1);
    next.splice(index + by, 0, part);
    setParts(next);
  };
  const pickPicture = async (file: File | undefined) => {
    if (!file) return;
    try {
      setCover(await coverFrom(file));
      logger.info(`add local mod: cover picture ${file.name}`);
    } catch (e) {
      toast("error", e instanceof Error ? e.message : String(e));
    }
  };

  const readable = parts.filter((p) => !p.problem);
  const left = parts.length - readable.length;
  const several = readable.length > 1;
  const count = preview?.archive ? 1 : separate ? readable.length : readable.length > 0 ? 1 : 0;
  const needsName = !separate || !!preview?.archive;
  const canAdd = !!preview && count > 0 && (!needsName || name.trim() !== "");

  const add = async () => {
    if (!preview || !canAdd) return;
    const outcome = await run("add-local", () =>
      api.addLocalMod({
        archive: preview.archive,
        parts: preview.archive ? [] : readable.map((p) => ({ label: p.label, path: p.path })),
        name: name.trim(),
        category: category || null,
        hero: hero || null,
        thumbnail: cover,
        description: description.trim() || null,
        separate: separate && !preview.archive,
        fonts: preview.fonts,
      }),
    );
    if (outcome && outcome.installed.length > 0) onClose();
  };

  const detected = preview?.kind ? kindLabel(preview.kind) : null;
  return (
    <Modal
      size="lg"
      sticky={preview !== null}
      title="Add local mod"
      onClose={onClose}
      footer={
        <>
          <span className="grow" />
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" icon={<Package size={15} aria-hidden />} disabled={!canAdd} busy={busy["add-local"]} onClick={() => void add()}>
            {count > 1 ? `Add ${count} mods` : "Add mod"}
          </Button>
        </>
      }
    >
      <div className="row wrap local-choose">
        <span className="grow faint">
          {preview
            ? preview.archive
              ? `Archive: ${preview.archive.split(/[\\/]/).pop()}. Its VPKs are read when it is added.`
              : `${plural(parts.length, "VPK")} chosen.`
            : "Choose .vpk files (or one .zip, .7z or .rar archive), or a folder with .vpk files in it."}
        </span>
        <Button icon={<Package size={15} aria-hidden />} busy={busy["local-preview"]} onClick={async () => choose(await pickModFiles())}>
          {preview ? "Choose other files" : "Choose files…"}
        </Button>
        <Button icon={<FolderOpen size={15} aria-hidden />} busy={busy["local-preview"]} onClick={() => void chooseFolder()}>
          {preview ? "Choose another folder" : "Choose a folder…"}
        </Button>
      </div>

      {preview && parts.length > 0 && (
        <>
          <ul className="local-parts">
            {parts.map((part, index) => (
              <li key={part.path} className={`local-part${part.problem ? " off" : ""}`}>
                <div className="grow local-part-main">
                  <div className="row wrap">
                    <span className="mono truncate">{part.label}</span>
                    {part.problem && (
                      <Badge tone="warning">
                        <FileWarning size={11} aria-hidden /> Unreadable
                      </Badge>
                    )}
                  </div>
                  <div className={`small${part.problem ? " warning-text" : " faint"}`}>{partText(part)}</div>
                </div>
                {parts.length > 1 && (
                  <span className="row local-part-actions">
                    <button type="button" className="mini" aria-label={`Move ${part.label} up`} disabled={index === 0} onClick={() => move(index, -1)}>
                      <ArrowUp size={14} aria-hidden />
                    </button>
                    <button type="button" className="mini" aria-label={`Move ${part.label} down`} disabled={index === parts.length - 1} onClick={() => move(index, 1)}>
                      <ArrowDown size={14} aria-hidden />
                    </button>
                    <button type="button" className="mini danger" aria-label={`Leave out ${part.label}`} onClick={() => setParts(parts.filter((p) => p !== part))}>
                      <X size={14} aria-hidden />
                    </button>
                  </span>
                )}
              </li>
            ))}
          </ul>
          {left > 0 && <p className="small warning-text">{plural(left, "file")} cannot be read and {left === 1 ? "is" : "are"} left out.</p>}
          {several && (
            <Field label="Add as" inline>
              <Segmented
                label="Add as"
                value={separate ? "separate" : "one"}
                onChange={(v) => setSeparate(v === "separate")}
                options={[
                  { value: "one", label: `One mod with ${readable.length} VPKs` },
                  { value: "separate", label: `${readable.length} separate mods` },
                ]}
              />
            </Field>
          )}
          {several && !separate && <p className="small faint">The VPKs load in the order shown: a higher one wins where two change the same file. Any of them can be switched off later under Manage files.</p>}
          {preview.fonts.length > 0 && !separate && (
            <p className="small faint local-fonts">
              {plural(preview.fonts.length, "font")} in the folder {preview.fonts.length === 1 ? "goes" : "go"} with the mod:{" "}
              {preview.fonts
                .slice(0, 4)
                .map((f) => f.split(/[\\/]/).pop())
                .join(", ")}
              {preview.fonts.length > 4 ? " and more" : ""}. Its page shows them, and can keep them out of the game.
            </p>
          )}
          {separate && <p className="small faint">Each VPK is added as a mod of its own, named after its file (or its folder). The details below apply to all of them.</p>}
        </>
      )}

      {preview && (
        <div className="local-details">
          {needsName && (
            <Field label="Name">
              <input className="input" value={name} placeholder="The mod's name" onChange={(e) => setName(e.target.value)} aria-label="Name" />
            </Field>
          )}
          <Field label="Category" hint={detected ? `Its files look like a ${detected.toLowerCase()} mod.` : undefined}>
            <select className="input" aria-label="Category" value={category} onChange={(e) => setCategory(e.target.value)}>
              <option value="">Not set</option>
              {CATEGORIES.map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </select>
          </Field>
          <Field label="Hero">
            <select className="input" aria-label="Hero" value={hero} onChange={(e) => setHero(e.target.value)}>
              <option value="">{preview.hero ? `${preview.hero} (found in the files)` : preview.archive ? "Found in the files when added" : "None found in the files"}</option>
              {(heroNames ?? []).map((h) => (
                <option key={h} value={h}>
                  {h}
                </option>
              ))}
            </select>
          </Field>
          <Field label="Cover picture" hint={makeCovers ? "Optional: shown on the mod's card. Without one, a skin gets a picture of its 3D model." : "Optional: shown on the mod's card."}>
            <div className="row wrap local-cover">
              {cover && <img src={cover} alt="The chosen cover" className="local-cover-preview" />}
              <input ref={pictureInput} type="file" accept="image/*" hidden aria-label="Cover picture file" onChange={(e) => void pickPicture(e.target.files?.[0])} />
              <Button size="sm" icon={<ImagePlus size={14} aria-hidden />} onClick={() => pictureInput.current?.click()}>
                {cover ? "Choose another picture" : "Choose a picture…"}
              </Button>
              {cover && (
                <Button size="sm" variant="ghost" onClick={() => setCover(null)}>
                  Remove picture
                </Button>
              )}
            </div>
          </Field>
          <Field label="Description">
            <textarea className="input" rows={3} value={description} placeholder="Optional" aria-label="Description" onChange={(e) => setDescription(e.target.value)} />
          </Field>
        </div>
      )}
    </Modal>
  );
}
