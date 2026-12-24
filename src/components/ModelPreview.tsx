// A mod's model in 3D: turn it around, compare it with the game's own, and
// see which of a mod's variants is which before playing with it.

import { Box, Maximize, Pause, RotateCw, Save } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, pickPicturePath } from "../lib/api";
import { plural } from "../lib/format";
import { logger } from "../lib/log";
import { fileOfUnit, fileTitle } from "../lib/modFiles";
import type { InstalledMod, PreviewModel, PreviewWith } from "../lib/types";
import { ModelView, readScene, type Light, type Scene } from "../lib/viewer3d";
import { useApp } from "../store/app";
import { Button, Empty, Modal, Notice, Segmented, Spinner } from "./ui";

/** Whether a VPK or a mod may hold something to look at. */
export const hasModels = (mod: InstalledMod) => mod.units.some((u) => (u.folders["models"] ?? 0) > 0);

const WITH: { value: PreviewWith; label: string }[] = [
  { value: "mod", label: "This mod" },
  { value: "all", label: "All mods that are on" },
  { value: "game", label: "No mods" },
];

const LIGHTS: { value: Light; label: string }[] = [
  { value: "studio", label: "Studio" },
  { value: "day", label: "Day" },
  { value: "dark", label: "Dark" },
];

/** "gun_on_hip" as "gun on hip". */
const words = (name: string) => name.replace(/_/g, " ").trim() || "model";

/** Scenes kept for switching back and forth; each can hold some 50 MB. */
const KEPT = 3;

export function ModelPreview() {
  const target = useApp((s) => s.previewing);
  const mod = useApp((s) => s.library.mods.find((m) => m.id === s.previewing?.modId)) ?? null;
  if (!target || !mod) return null;
  return <PreviewWindow key={mod.id} mod={mod} unit={target.unit ?? null} />;
}

function PreviewWindow({ mod, unit: asked }: { mod: InstalledMod; unit: number | null }) {
  const close = useApp((s) => s.showPreview);
  const [models, setModels] = useState<PreviewModel[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    api
      .previewModels(mod.id)
      .then((list) => current && setModels(list))
      .catch((e: Error) => {
        logger.warn(`preview: the models of ${mod.id} could not be listed`, e);
        if (current) setProblem(e.message);
      });
    return () => {
      current = false;
    };
  }, [mod.id]);

  return (
    <Modal size="xl" title={`${mod.name} in 3D`} onClose={() => close(null)}>
      {problem ? (
        <Notice tone="danger">The models could not be listed: {problem}</Notice>
      ) : !models ? (
        <div className="preview-wait">
          <Spinner label="Looking for models…" />
        </div>
      ) : models.length === 0 ? (
        <Empty icon={<Box size={34} aria-hidden />} title="Nothing to look at in 3D">
          This mod has no model, and no model of the game wears its files. Effects, sounds and icons have no 3D preview.
        </Empty>
      ) : (
        <Preview mod={mod} models={models} asked={asked} />
      )}
    </Modal>
  );
}

function Preview({ mod, models, asked }: { mod: InstalledMod; models: PreviewModel[]; asked: number | null }) {
  const run = useApp((s) => s.run);
  const saving = useApp((s) => s.busy.picture);
  const first = (asked !== null && models.find((m) => m.units.includes(asked))) || models[0]!;
  const [path, setPath] = useState(first.path);
  const model = models.find((m) => m.path === path) ?? models[0]!;
  const [chosenUnit, setChosenUnit] = useState<number | null>(asked);
  // The VPK asked for, else the first one that is on.
  const unit = chosenUnit !== null && model.units.includes(chosenUnit) ? chosenUnit : (model.units.find((u) => mod.units[u]?.enabled) ?? model.units[0] ?? 0);
  const [wish, setWish] = useState<PreviewWith>("mod");
  const compare = WITH.filter((w) => w.value !== "game" || model.inGame);
  const shownWith = compare.some((w) => w.value === wish) ? wish : "mod";
  const [look, setLook] = useState(0);
  const [light, setLight] = useState<Light>("studio");
  const [spinning, setSpinning] = useState(false);

  const canvas = useRef<HTMLCanvasElement>(null);
  const view = useRef<ModelView | null>(null);
  const kept = useRef(new Map<string, Scene>());
  const [scene, setScene] = useState<Scene | null>(null);
  const [options, setOptions] = useState<Record<string, number>>({});
  const [loading, setLoading] = useState(true);
  const [problem, setProblem] = useState<string | null>(null);
  /** The model on screen, so that a comparison keeps the camera where it is. */
  const onScreen = useRef("");

  useEffect(() => {
    if (!canvas.current) return;
    try {
      view.current = new ModelView(canvas.current, (state) => {
        if (state.spinning !== undefined) setSpinning(state.spinning);
        if (state.lost) logger.warn("preview: the graphics card dropped the picture; it is drawn again when it is back");
      });
    } catch (e) {
      logger.error("preview: models cannot be drawn here", e);
      setProblem(e instanceof Error ? e.message : String(e));
    }
    return () => {
      view.current?.dispose();
      view.current = null;
      onScreen.current = "";
    };
  }, []);

  const key = [path, shownWith === "mod" ? unit : "", shownWith, look].join("|");
  useEffect(() => {
    let current = true;
    const show = (next: Scene) => {
      const same = onScreen.current === path;
      onScreen.current = path;
      setScene(next);
      setProblem(null);
      setLoading(false);
      setOptions((old) => Object.fromEntries(next.info.choices.map((c) => [c.name, (same && c.options.some((o) => o.number === old[c.name]) ? old[c.name] : c.options.find((o) => o.on)?.number) ?? c.options[0]!.number])));
      try {
        view.current?.show(next, !same);
      } catch (e) {
        logger.error(`preview: ${path} could not be drawn`, e);
        setProblem(e instanceof Error ? e.message : String(e));
      }
    };
    const ready = kept.current.get(key);
    if (ready) {
      show(ready);
      return;
    }
    setLoading(true);
    api
      .previewScene(mod.id, unit, path, look, shownWith)
      .then((bytes) => {
        const next = readScene(bytes);
        kept.current.set(key, next);
        while (kept.current.size > KEPT) kept.current.delete(kept.current.keys().next().value as string);
        if (current) show(next);
      })
      .catch((e: Error) => {
        logger.warn(`preview: ${path} could not be loaded`, e);
        if (!current) return;
        setLoading(false);
        setProblem(e.message);
      });
    return () => {
      current = false;
    };
  }, [key, mod.id, unit, path, look, shownWith]);

  useEffect(() => view.current?.choose(Object.values(options)), [options, scene]);
  useEffect(() => view.current?.setLight(light), [light]);

  const info = scene?.info;
  const missing = info?.missing.length ?? 0;
  // The first of several files with the same name does not say which it is.
  const twice = useMemo(() => new Set(models.map((m) => m.name).filter((n, i, all) => all.indexOf(n) !== i)), [models]);
  const modelName = (m: PreviewModel) => (twice.has(m.name) ? m.path.replace(/^models\//, "").replace(/\.vmdl$/, "") : words(m.name));
  const unitName = (index: number) => {
    const file = fileOfUnit(mod, index);
    const label = mod.units[index]?.label ?? `VPK ${index + 1}`;
    return `${file ? `${fileTitle(file)}: ` : ""}${label}${mod.units[index]?.enabled ? " (in use)" : ""}`;
  };

  const save = async () => {
    const name = `${mod.name} - ${words(model.name)}`.replace(/[\\/:*?"<>|]+/g, " ").trim();
    const target = await pickPicturePath(`${name}.png`);
    if (!target) return;
    await run(
      "picture",
      async () => {
        const blob = await view.current?.picture();
        if (!blob) throw new Error("the picture could not be made");
        return api.savePicture(target, Array.from(new Uint8Array(await blob.arrayBuffer())));
      },
      "Picture saved",
    );
  };

  return (
    <div className="preview3d">
      <div className="preview-main">
        <div className={`preview-stage light-${light}`}>
          <canvas
            ref={canvas}
            tabIndex={0}
            role="img"
            aria-label={`${words(model.name)} in 3D. Turn it with the arrow keys, plus and minus zoom, Home shows all of it.`}
            data-shown={!loading && !problem ? key : undefined}
          />
          {(loading || problem) && (
            <div className="preview-over">{problem ? <Notice tone="danger">This model cannot be shown: {problem}</Notice> : <Spinner label="Loading the model…" />}</div>
          )}
          <div className="preview-tools">
            <button type="button" className="mini" title="Show all of it" aria-label="Show all of it" onClick={() => view.current?.fit()}>
              <Maximize size={15} aria-hidden />
            </button>
            <button type="button" className="mini" title={spinning ? "Stop turning" : "Turn slowly"} aria-label={spinning ? "Stop turning" : "Turn slowly"} onClick={() => view.current?.spin(!spinning)}>
              {spinning ? <Pause size={15} aria-hidden /> : <RotateCw size={15} aria-hidden />}
            </button>
            <button type="button" className="mini" title="Save as a picture" aria-label="Save as a picture" disabled={saving || loading || !!problem} onClick={() => void save()}>
              <Save size={15} aria-hidden />
            </button>
          </div>
        </div>
        <p className="faint small">
          Drag to turn it, right-drag to move it, the wheel zooms, a double click shows all of it again.
          {info && ` ${info.triangles.toLocaleString("en-US")} triangles, ${plural(info.materials.length, "material")}.`} The model stands in the pose it was made in, and the light is not the game's; moving parts and effects are not shown.
        </p>
        {missing > 0 && (
          <p className="faint small" title={info!.missing.join("\n")}>
            {plural(missing, "file")} it refers to {missing === 1 ? "is" : "are"} neither in the mod nor in the game, so some parts can look plain here and in the game.
          </p>
        )}
      </div>
      <div className="preview-side">
        {models.length > 1 && (
          <label className="field">
            <span className="field-label">Model</span>
            <select
              className="input"
              value={model.path}
              onChange={(e) => {
                setPath(e.target.value);
                setLook(0);
              }}
            >
              {models.map((m) => (
                <option key={m.path} value={m.path}>
                  {modelName(m)}
                  {m.own ? "" : " (repainted)"}
                </option>
              ))}
            </select>
          </label>
        )}
        <div className="field">
          <span className="field-label">Shown with</span>
          <div className="preview-with" role="radiogroup" aria-label="Shown with">
            {compare.map((w) => (
              <button key={w.value} type="button" role="radio" aria-checked={w.value === shownWith} className={w.value === shownWith ? "active" : ""} onClick={() => setWish(w.value)}>
                {w.label}
              </button>
            ))}
          </div>
          <span className="field-hint">
            {shownWith === "all"
              ? "As the game shows it now: every mod that is on, the higher one in the load order first."
              : shownWith === "game"
                ? "The game's own model, to compare with."
                : model.own
                  ? "This mod alone, on top of the game."
                  : "The game's model with this mod's materials and textures."}
          </span>
        </div>
        {model.units.length > 1 && shownWith === "mod" && (
          <label className="field">
            <span className="field-label">Variant</span>
            <select className="input" value={unit} onChange={(e) => setChosenUnit(Number(e.target.value))}>
              {model.units.map((u) => (
                <option key={u} value={u}>
                  {unitName(u)}
                </option>
              ))}
            </select>
          </label>
        )}
        {info && info.looks.length > 1 && (
          <label className="field">
            <span className="field-label">Look</span>
            <select className="input" value={look} onChange={(e) => setLook(Number(e.target.value))}>
              {info.looks.map(([number, name]) => (
                <option key={number} value={number}>
                  {words(name)}
                </option>
              ))}
            </select>
          </label>
        )}
        {info?.choices.map((choice) => (
          <label className="field" key={choice.name}>
            <span className="field-label preview-choice">{choice.name === "default" ? "Body" : words(choice.name)}</span>
            <select className="input" value={options[choice.name]} onChange={(e) => setOptions((old) => ({ ...old, [choice.name]: Number(e.target.value) }))}>
              {choice.options.map((o) => (
                <option key={o.number} value={o.number}>
                  {words(o.name)}
                </option>
              ))}
            </select>
          </label>
        ))}
        <div className="field">
          <span className="field-label">Light</span>
          <Segmented label="Light" value={light} options={LIGHTS} onChange={setLight} />
        </div>
      </div>
    </div>
  );
}

/** Opens the preview, for a mod or for one VPK of it. */
export function PreviewButton({ mod, unit, name, small = false }: { mod: InstalledMod; unit?: number; name?: string; small?: boolean }) {
  const open = useApp((s) => s.showPreview);
  const has = unit === undefined ? hasModels(mod) : (mod.units[unit]?.folders["models"] ?? 0) > 0;
  if (!has) return null;
  const act = () => open({ modId: mod.id, unit });
  if (small) {
    const label = `Look at ${name ?? mod.name} in 3D`;
    return (
      <button type="button" className="mini preview-open" title={label} aria-label={label} onClick={act}>
        <Box size={15} aria-hidden />
      </button>
    );
  }
  return (
    <Button size="sm" icon={<Box size={14} aria-hidden />} onClick={act}>
      3D preview
    </Button>
  );
}
