// A mod's model in 3D: turn it around, watch it move, compare it with the
// game's own, and see which of a mod's variants is which before playing with
// it. Its colors
// can be changed here (`ColorPanel.tsx`) and parts of it hidden
// (`PartsPanel.tsx`), which makes a skin of its own (`SaveSkin.tsx`).

import { Box, Maximize, Paintbrush, Pause, Play, RotateCw, Save, Sparkles, SquareUser, Wind } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, EVENTS, on, pickPicturePath } from "../lib/api";
import type { Effects } from "../lib/effects/player";
import { AHEAD, type How, type Which } from "../lib/effects/show";
import { listed, plural } from "../lib/format";
import { logger } from "../lib/log";
import { fileOfUnit, fileTitle } from "../lib/modFiles";
import { isCalm } from "../lib/motion";
import { groupMoves } from "../lib/moves";
import { readPref, writePref } from "../lib/prefs";
import { UNCHANGED } from "../lib/recolor";
import type { InstalledMod, PaintFrom, PreviewModel, PreviewWith } from "../lib/types";
import { readScene, type Scene } from "../lib/viewer/scene";
import { ModelView, type Light, type ScenePart } from "../lib/viewer3d";
import { useApp } from "../store/app";
import { cleaned, ColorPanel, draftOf, takeUp } from "./ColorPanel";
import { partName, PartsPanel } from "./PartsPanel";
import { SaveSkin, type SaveHow } from "./SaveSkin";
import { Button, Empty, Modal, Notice, Segmented, Spinner } from "./ui";
import { useChoices, useEffects, useMotion } from "./usePreview";

const holds = (mod: InstalledMod, folder: string, unit?: number) => mod.units.some((u, i) => (unit === undefined || unit === i) && (u.folders[folder] ?? 0) > 0);
/** Whether a mod, or one VPK of it, may have models with another look. */
export const hasLooks = (mod: InstalledMod, unit?: number) => holds(mod, "models", unit);
/** Whether there may be something of it to look at: models, or effects of a hero. */
export const hasModels = (mod: InstalledMod, unit?: number) => hasLooks(mod, unit) || holds(mod, "particles", unit);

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

type Tab = "view" | "colors" | "parts";

const TABS: { value: Tab; label: string }[] = [
  { value: "view", label: "View" },
  { value: "colors", label: "Colors" },
  { value: "parts", label: "Parts" },
];

const NONE: string[] = [];
/** The animation that was looked at last; "": none, the pose a model was made in. */
const MOVE_PREF = "preview-move";
/** "off": what hangs on a model only goes along with its animations. */
const CLOTH_PREF = "preview-cloth";
/** "off": the effects of a model are not shown. */
const EFFECTS_PREF = "preview-effects";

/** What about the picture is not as in the game. */
function honest(moves: boolean, cloth: boolean, effects: boolean) {
  const near = [...(moves && cloth ? ["cloth"] : []), ...(effects ? ["effects"] : [])];
  const but = near.length > 0 ? `, and ${listed(near)} ${effects ? "move" : "swings"} near enough, not as in the game` : "";
  const light = `The light is not the game's${but}.`;
  const lacks = effects ? " Lights, models and marks on the ground that belong to effects are left out." : "";
  return moves ? light + lacks : `The model stands in the pose it was made in. ${light}${lacks}`;
}

/** What would go on forever begins again after so many seconds when an effect was chosen. */
const ROUND = 8;
/** "wraith_ult_cast.vpcf_c" as "wraith ult cast". */
const fileWords = (path: string) => words(path.split("/").at(-1)!.replace(/\.vpcf(_c)?$/, ""));

export function ModelPreview() {
  const target = useApp((s) => s.previewing);
  const mod = useApp((s) => s.library.mods.find((m) => m.id === s.previewing?.modId)) ?? null;
  if (!target || (!mod && !target.hero)) return null;
  return <PreviewWindow key={mod?.id ?? `hero ${target.hero}`} mod={mod} hero={target.hero ?? ""} unit={target.unit ?? null} colors={!!target.colors} />;
}

/** A mod's model, or without one the model of a hero as the game has it. */
interface Subject {
  mod: InstalledMod | null;
  hero: string;
}

function PreviewWindow({ mod, hero, unit: asked, colors }: Subject & { unit: number | null; colors: boolean }) {
  const show = useApp((s) => s.showPreview);
  const ask = useApp((s) => s.ask);
  const [models, setModels] = useState<PreviewModel[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  /** Something was changed and not saved. */
  const unsaved = useRef(false);
  const id = mod?.id;

  useEffect(() => {
    let current = true;
    (id ? api.previewModels(id) : api.previewHero(hero))
      .then((list) => current && setModels(list))
      .catch((e: Error) => {
        logger.warn(`preview: the models of ${id ?? hero} could not be listed`, e);
        if (current) setProblem(e.message);
      });
    return () => {
      current = false;
    };
  }, [id, hero]);

  const close = async () => {
    if (unsaved.current && !(await ask({ title: "Close without saving?", message: "What you changed on this skin is not saved and will be lost.", confirmLabel: "Close", danger: true }))) return;
    show(null);
  };

  return (
    <Modal size="xl" title={`${mod?.name ?? hero} in 3D`} onClose={() => void close()}>
      {problem ? (
        <Notice tone="danger">The models could not be listed: {problem}</Notice>
      ) : !models ? (
        <div className="preview-wait">
          <Spinner label="Looking for models…" />
        </div>
      ) : models.length === 0 ? (
        <Empty icon={<Box size={34} aria-hidden />} title="Nothing to look at in 3D">
          This mod has no model, no model of the game wears its files, and no hero has its effects. Sounds and icons have no 3D preview.
        </Empty>
      ) : (
        <Preview mod={mod} hero={hero} models={models} asked={asked} colors={colors} onUnsaved={(is) => (unsaved.current = is)} />
      )}
    </Modal>
  );
}

function Preview({ mod, hero, models, asked, colors, onUnsaved }: Subject & { models: PreviewModel[]; asked: number | null; colors: boolean; onUnsaved: (is: boolean) => void }) {
  const run = useApp((s) => s.run);
  const saving = useApp((s) => s.busy.picture);
  const painting = useApp((s) => s.busy.paint);
  const toast = useApp((s) => s.toast);
  const show = useApp((s) => s.showPreview);
  const showInstalled = useApp((s) => s.showInstalled);
  const showPictures = useApp((s) => s.showPictures);
  const made = mod?.recolored ?? null;
  // A skin with changed colors opens with the model they were changed on.
  const first = (asked !== null && models.find((m) => m.units.includes(asked))) || models.find((m) => m.path === made?.model) || models[0]!;
  const [path, setPath] = useState(first.path);
  const model = models.find((m) => m.path === path) ?? models[0]!;
  const [chosenUnit, setChosenUnit] = useState<number | null>(asked);
  // The VPK asked for, else the first one that is on.
  const unit = chosenUnit !== null && model.units.includes(chosenUnit) ? chosenUnit : (model.units.find((u) => mod?.units[u]?.enabled) ?? model.units[0] ?? 0);
  /** What the colors are changed of: the mod, or the game's own look. */
  const base: PreviewWith = mod ? "mod" : "game";
  const [wish, setWish] = useState<PreviewWith>(base);
  const compare = mod
    ? WITH.filter((w) => w.value !== "game" || model.inGame)
    : [
        { value: "game" as const, label: "As the game has it" },
        { value: "all" as const, label: "All mods that are on" },
      ];
  const shownWith = compare.some((w) => w.value === wish) ? wish : base;
  const [look, setLook] = useState(0);
  const [light, setLight] = useState<Light>("studio");
  const [spinning, setSpinning] = useState(false);
  const [moveName, setMoveName] = useState(() => readPref(MOVE_PREF));
  const [playing, setPlaying] = useState(() => !isCalm());
  const [swings, setSwings] = useState(() => readPref(CLOTH_PREF) !== "off");
  const [glows, setGlows] = useState(() => readPref(EFFECTS_PREF) !== "off");
  /** Which effects there are to see here: those of the model itself, and those that go with what it does. */
  const [burning, setBurning] = useState<Record<Which, boolean>>({ own: false, more: false });
  const burns = burning.own || burning.more;
  /** The effect that was chosen for a model; "": those that go with the movement. */
  const [picked, setPicked] = useState<{ path: string; effect: string } | null>(null);

  const [tab, setTab] = useState<Tab>(colors ? "colors" : "view");
  const saved = made?.recolor ?? UNCHANGED;
  const [draft, setDraft] = useState(() => draftOf(saved));
  /** The hidden parts of each model that was looked at. */
  const [without, setWithout] = useState<Record<string, string[]>>(() => (made ? { [made.model]: made.hidden ?? NONE } : {}));
  const hiddenHere = without[path] ?? NONE;
  const hidden = useMemo(() => new Set(hiddenHere), [hiddenHere]);
  const savedHidden = made?.model === path ? (made.hidden ?? NONE) : NONE;
  const dirty = JSON.stringify(cleaned(draft.recolor)) !== JSON.stringify(cleaned(saved)) || [...hidden].sort().join("|") !== [...savedHidden].sort().join("|");
  const [parts, setParts] = useState<ScenePart[]>([]);
  const [marked, setMarked] = useState<string | null>(null);
  const [main, setMain] = useState<string[]>([]);
  const [note, setNote] = useState<string | null>(null);
  const [lit, setLit] = useState(false);
  const [peek, setPeek] = useState(false);
  const [progress, setProgress] = useState<[number, number] | null>(null);
  /** The skin is shown as it is being changed, on what it is changed from. */
  const changing = (tab !== "view" || dirty) && shownWith === base;
  useEffect(() => {
    onUnsaved(dirty);
    return () => onUnsaved(false);
  }, [dirty, onUnsaved]);

  const canvas = useRef<HTMLCanvasElement>(null);
  const view = useRef<ModelView | null>(null);
  const kept = useRef(new Map<string, Scene>());
  const [scene, setScene] = useState<Scene | null>(null);
  const [options, setOptions] = useState<Record<string, number>>({});
  const [loading, setLoading] = useState(true);
  const [problem, setProblem] = useState<string | null>(null);
  /** What the scene on screen is (`key`), and its model, so that a comparison keeps the camera where it is. */
  const [drawn, setDrawn] = useState("");
  const onScreen = useRef("");
  const toggle = (part: string) => setWithout((old) => ({ ...old, [path]: hidden.has(part) ? hiddenHere.filter((p) => p !== part) : [...hiddenHere, part] }));
  const onClick = useRef<(x: number, y: number) => void>(() => {});
  onClick.current = (x, y) => {
    if (tab === "view" || shownWith !== base) return;
    if (tab === "parts") {
      const part = parts.length > 1 && view.current?.partAt(x, y);
      if (!part) return;
      logger.debug(`preview: ${part} is hidden`);
      toggle(part);
      return;
    }
    const picked = view.current?.pick(x, y);
    if (!picked) return;
    if (!picked.paint) {
      setNote("This part wears a texture the game uses for other things, too, so its colors cannot be changed.");
      return;
    }
    const next = takeUp(draft, picked.color, picked.texture);
    setNote(next ? null : "These are as many colors as can be changed at once.");
    if (next) setDraft(next);
  };
  // Looking up what the pointer is on draws the model, so once a frame is enough.
  const pointer = useRef<{ x: number; y: number } | null>(null);
  const looking = useRef(0);
  const onPoint = useRef<(place: { x: number; y: number } | null) => void>(() => {});
  onPoint.current = (place) => {
    if (tab !== "parts" || shownWith !== base || parts.length < 2) return;
    pointer.current = place;
    if (!place) {
      // At once: the pointer may be on a row of the list next.
      cancelAnimationFrame(looking.current);
      looking.current = 0;
      setMarked(null);
      return;
    }
    looking.current ||= requestAnimationFrame(() => {
      looking.current = 0;
      const { x, y } = pointer.current!;
      setMarked(view.current?.partAt(x, y) ?? null);
    });
  };

  useEffect(() => {
    if (!canvas.current) return;
    try {
      view.current = new ModelView(
        canvas.current,
        (state) => {
          if (state.spinning !== undefined) setSpinning(state.spinning);
          if (state.lost) logger.warn("preview: the graphics card dropped the picture; it is drawn again when it is back");
          if (state.broken !== undefined) {
            logger.error("preview: an effect could not go on, so the model is shown without it", state.broken);
          }
        },
        (x, y) => onClick.current(x, y),
        (place) => onPoint.current(place),
      );
    } catch (e) {
      logger.error("preview: models cannot be drawn here", e);
      setProblem(e instanceof Error ? e.message : String(e));
    }
    return () => {
      cancelAnimationFrame(looking.current);
      looking.current = 0;
      view.current?.dispose();
      view.current = null;
      onScreen.current = "";
    };
  }, []);

  // A skin made here is changed from what is underneath.
  const plain = changing && made !== null;
  const key = [path, shownWith === "mod" ? unit : "", shownWith, look, ...(plain ? ["plain"] : [])].join("|");
  const modId = mod?.id;
  const wanted = { from: modId ? { type: "mod" as const, id: modId, unit } : { type: "hero" as const, hero }, path, shownWith, plain };
  const { moves, lent, chosen, shown } = useMotion({ ...wanted, name: moveName });
  const effects = useEffects(wanted, {});
  const choices = useChoices(wanted, model.hero);
  // A mod that only changes effects opens with the first of them.
  const first3d = model.effectsOnly && shownWith !== "game" ? choices?.flatMap((g) => g.effects).find((e) => e.own)?.path : undefined;
  const effect = picked?.path === path ? picked.effect : (first3d ?? "");
  // It stays chosen when the model is compared with the game's.
  useEffect(() => {
    if (first3d && picked?.path !== path) setPicked({ path, effect: first3d });
  }, [first3d, path]);
  const more = useEffects(wanted, !glows || tab !== "view" || choices === null ? null : effect ? { effect } : shown ? { clip: shown.move.path } : null);
  /** The hero whose former model this is; the game has another one now. */
  const former = useApp((s) => {
    const found = shownWith === "game" ? undefined : s.library.health.find((h) => h.modId === modId)?.outdatedModels.find((m) => m.path === `${path}_c`);
    return found && !found.misfit ? found.former : null;
  });
  const fixed = useApp((s) => s.library.health.some((h) => h.modId === modId && h.status === "fixed"));
  const motion = shown?.motion ?? null;
  useEffect(() => view.current?.setMotion(motion), [motion]);
  useEffect(() => view.current?.setCloth(swings), [swings]);
  const putEffects = (which: Which, effects: Effects | null, how: How) => {
    let seen = false;
    try {
      const { any, strange } = view.current?.setEffects(which, effects, how) ?? { any: false, strange: [] };
      seen = any;
      if (strange.length > 0) logger.info(`preview: effects on ${path} are not all as in the game; not known here: ${strange.join(", ")}`);
    } catch (e) {
      logger.error("preview: effects cannot be drawn here", e);
    }
    setBurning((old) => ({ ...old, [which]: seen }));
  };
  useEffect(() => putEffects("own", effects, { ahead: AHEAD }), [effects]);
  useEffect(() => putEffects("more", more, effect ? { rounds: ROUND } : { along: true }), [more]);
  // They would lie over what is to be picked.
  useEffect(() => view.current?.setGlow(glows && tab === "view"), [glows, tab]);
  // Colors and parts are easier to hit on a model that stands still.
  useEffect(() => view.current?.play(playing && tab === "view"), [playing, tab]);
  useEffect(() => {
    let current = true;
    const show = (next: Scene) => {
      const same = onScreen.current === path;
      onScreen.current = path;
      setScene(next);
      setDrawn(key);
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
    const from: PaintFrom = modId ? { type: "mod", id: modId, unit } : { type: "hero", hero };
    api
      .previewScene(from, path, look, shownWith, plain)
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
  }, [key, modId, hero, unit, path, look, shownWith, plain]);

  useEffect(() => view.current?.choose(Object.values(options)), [options, scene]);
  useEffect(() => view.current?.setLight(light), [light]);
  useEffect(() => view.current?.setColors(changing ? draft.recolor : null, changing && (lit || peek) ? draft.open : null), [changing, draft, lit, peek, scene]);
  useEffect(() => view.current?.setParts(changing ? hidden : new Set(), changing && tab === "parts" ? marked : null), [changing, hidden, marked, tab, scene]);
  useEffect(() => {
    if (tab === "colors" && scene && !loading) setMain(view.current?.mainColors() ?? []);
    // A skin made here lacks the hidden ones until it is shown without its changes.
    if (tab === "parts" && scene && !loading && drawn === key) setParts(view.current?.parts() ?? []);
  }, [tab, scene, loading, options, drawn, key]);

  const info = scene?.info;
  const missing = info?.missing.length ?? 0;
  // The first of several files with the same name does not say which it is.
  const twice = useMemo(() => new Set(models.map((m) => m.name).filter((n, i, all) => all.indexOf(n) !== i)), [models]);
  const modelName = (m: PreviewModel) => (twice.has(m.name) ? m.path.replace(/^models\//, "").replace(/\.vmdl$/, "") : words(m.name));
  const unitName = (index: number) => {
    const file = mod && fileOfUnit(mod, index);
    const label = mod?.units[index]?.label ?? `VPK ${index + 1}`;
    return `${file ? `${fileTitle(file)}: ` : ""}${label}${mod?.units[index]?.enabled ? " (in use)" : ""}`;
  };

  /** What there is to say about the effects that go with what the hero does. */
  const effectHint = () => {
    if (!glows) return "Effects are hidden.";
    if (!more) return effect || shown ? "Looking for it…" : "Choose a movement or an effect.";
    if (effect) return burning.more ? "Plays again and again on the hero. In the game it can be somewhere else, like where a shot hits." : "Nothing of this effect can be shown here.";
    const names = [...new Set(more.info.roots.map((root) => more.info.effects[root.effect]!.path))].map((of) => choices?.flatMap((g) => g.effects).find((e) => e.path === of)?.name ?? fileWords(of));
    return names.length > 0 ? `This movement comes with: ${names.join(", ")}.` : "No effect goes with this movement.";
  };

  const save = async () => {
    const name = `${mod?.name ?? hero} - ${words(model.name)}`.replace(/[\\/:*?"<>|]+/g, " ").trim();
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

  /** Goes on to the hero's pictures with what is on the stage now. */
  const portrait = async () => {
    const image = await view.current?.picture();
    if (image) showPictures({ hero: mod?.hero ?? hero, image });
  };

  const paint = async ({ name, again, instead, pictures }: SaveHow) => {
    const off = await on(EVENTS.painting, (done: [number, number]) => setProgress(done));
    const done = await run("paint", async () => {
      // The cover is a nicety: the skin is made without one if need be.
      const cover = await view.current?.cover().catch((e: unknown) => {
        logger.warn("preview: the cover of the new skin could not be made", e);
        return null;
      });
      const from: PaintFrom = mod ? { type: "mod", id: mod.id, unit } : { type: "hero", hero };
      return api.paintSkin({ from, model: path, recolor: cleaned(draft.recolor), hidden: hiddenHere, name: name.trim(), cover: cover ?? null, replace: again && mod ? mod.id : null, instead, pictures });
    });
    off();
    setProgress(null);
    if (!done) return;
    logger.info(`preview: "${done.name}" (${done.id}) ${again ? "was changed" : "was made"}`);
    const open = { label: "Open", run: () => showInstalled(done.id) };
    if (again) toast("success", `"${done.name}" was changed`, open);
    else if (done.held) toast("info", `"${done.name}" was made and is switched on when Deadlock closes`, open);
    else toast("success", `"${done.name}" was made and is switched ${done.on ? "on" : "off"}`, open);
    onUnsaved(false);
    show(null);
  };

  return (
    <div className="preview3d">
      <div className="preview-main">
        <div className={`preview-stage light-${light}${tab === "colors" && changing ? " picking" : ""}${tab === "parts" && changing && marked ? " pointing" : ""}`}>
          <canvas
            ref={canvas}
            tabIndex={0}
            role="img"
            aria-label={`${words(model.name)} in 3D. Turn it with the arrow keys, plus and minus zoom, Home shows all of it.`}
            data-shown={!loading && !problem && drawn === key ? key : undefined}
            data-move={shown?.move.name}
          />
          {painting && !loading && !problem && (
            <div className="preview-over">
              <Spinner label={progress && progress[1] > 0 ? `Painting texture ${Math.min(progress[0] + 1, progress[1])} of ${progress[1]}…` : "Making the skin…"} />
            </div>
          )}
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
            {tab === "view" && ((motion && motion.frames > 1) || (burns && glows)) && (
              <button type="button" className="mini" title={playing ? "Hold it still" : "Let it move"} aria-label={playing ? "Hold it still" : "Let it move"} onClick={() => setPlaying(!playing)}>
                {playing ? <Pause size={15} aria-hidden /> : <Play size={15} aria-hidden />}
              </button>
            )}
            {tab === "view" && motion && info?.cloth && (
              <button
                type="button"
                className={swings ? "mini accent" : "mini"}
                title={swings ? "Hold the cloth still" : "Let the cloth swing"}
                aria-label={swings ? "Hold the cloth still" : "Let the cloth swing"}
                aria-pressed={swings}
                onClick={() => {
                  writePref(CLOTH_PREF, swings ? "off" : "on");
                  setSwings(!swings);
                }}
              >
                <Wind size={15} aria-hidden />
              </button>
            )}
            {tab === "view" && (burns || !!choices?.length) && (
              <button
                type="button"
                className={glows ? "mini accent" : "mini"}
                title={glows ? "Hide the effects" : "Show the effects"}
                aria-label={glows ? "Hide the effects" : "Show the effects"}
                aria-pressed={glows}
                onClick={() => {
                  writePref(EFFECTS_PREF, glows ? "off" : "on");
                  setGlows(!glows);
                }}
              >
                <Sparkles size={15} aria-hidden />
              </button>
            )}
            <button type="button" className="mini" title="Save as a picture" aria-label="Save as a picture" disabled={saving || loading || !!problem} onClick={() => void save()}>
              <Save size={15} aria-hidden />
            </button>
            {(mod?.hero ?? hero) && (
              <button type="button" className="mini" title={`Use this view as a picture of ${mod?.hero ?? hero}`} aria-label={`Use this view as a picture of ${mod?.hero ?? hero}`} disabled={loading || !!problem} onClick={() => void portrait()}>
                <SquareUser size={15} aria-hidden />
              </button>
            )}
          </div>
        </div>
        <p className="faint small">
          Drag to turn it, right-drag to move it, the wheel zooms, a double click shows all of it again.
          {tab === "colors" && " Click a color to change it."}
          {tab === "parts" && parts.length > 1 && ` Click a part to hide it.${marked ? ` This is ${partName(marked)}.` : ""}`}
          {info && ` ${info.triangles.toLocaleString("en-US")} triangles, ${plural(info.materials.length, "material")}.`}{" "}
          {honest(motion !== null, !!info?.cloth, burns && glows)}
        </p>
        {missing > 0 && (
          <p className="faint small" title={info!.missing.join("\n")}>
            {plural(missing, "file")} it refers to {missing === 1 ? "is" : "are"} neither in the mod nor in the game, so some parts can look plain here and in the game.
          </p>
        )}
      </div>
      <div className="preview-side">
        {!model.effectsOnly && (
          <Segmented
            label="What to do"
            value={tab}
            options={TABS}
            onChange={(next) => {
              setTab(next);
              setNote(null);
              setMarked(null);
              if (next !== "view") setWish(base);
            }}
          />
        )}
        {models.length > 1 && (
          <label className="field">
            <span className="field-label">Model</span>
            <select
              className="input"
              value={model.path}
              onChange={(e) => {
                setPath(e.target.value);
                if (models.find((m) => m.path === e.target.value)?.effectsOnly) setTab("view");
                setLook(0);
                setParts([]);
                setMarked(null);
              }}
            >
              {models.map((m) => (
                <option key={m.path} value={m.path}>
                  {modelName(m)}
                  {m.own ? "" : m.effectsOnly ? " (effects)" : " (repainted)"}
                </option>
              ))}
            </select>
          </label>
        )}
        {tab === "view" && (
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
                  ? mod
                    ? "The game's own model, to compare with."
                    : "The game's own model, without any mod."
                  : model.own
                    ? "This mod alone, on top of the game."
                    : model.effectsOnly
                      ? "The game's model with this mod's effects."
                      : "The game's model with this mod's materials and textures."}
            </span>
          </div>
        )}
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
        {tab === "view" && info && info.looks.length > 1 && (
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
        {tab === "view" && info?.choices.map((choice) => (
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
        {tab === "view" && moves.length > 0 && (
          <label className="field">
            <span className="field-label">Pose or movement</span>
            <select
              className="input"
              value={chosen?.path ?? ""}
              onChange={(e) => {
                const name = moves.find((m) => m.path === e.target.value)?.name ?? "";
                logger.debug(`preview: shown in ${name || "the pose it was made in"}`);
                setMoveName(name);
                writePref(MOVE_PREF, name);
                setPlaying(!isCalm());
              }}
            >
              <option value="">As it was made</option>
              {groupMoves(moves).map((group) => (
                <optgroup key={group.label} label={group.label}>
                  {group.moves.map(({ move, label }) => (
                    <option key={move.path} value={move.path}>
                      {label}
                    </option>
                  ))}
                </optgroup>
              ))}
            </select>
            {former ? (
              <span className="muted small">
                This skin is for a former model of {former} that the game no longer uses.{" "}
                {fixed ? "DCMM's fix is on for this mod, so it shows in the game all the same." : "It only shows in the game with DCMM's fix, which is offered on the mod's page."}
              </span>
            ) : (
              lent && (
                <span className="muted small">
                  This skin is from before the game's present animations and names none of them.{" "}
                  {fixed ? "DCMM's fix is on for this mod, so it moves in the game as well." : "In the game it only moves with DCMM's fix, which is offered on the mod's page."}
                </span>
              )
            )}
          </label>
        )}
        {tab === "view" && !!choices?.length && (
          <label className="field">
            <span className="field-label">Effect</span>
            <select
              className="input"
              value={effect}
              onChange={(e) => {
                logger.debug(`preview: ${e.target.value ? `the effect ${e.target.value}` : "the effects of the movement"} on ${path}`);
                setPicked({ path, effect: e.target.value });
                if (!glows) setGlows(true);
                setPlaying(!isCalm());
              }}
            >
              <option value="">With the movement</option>
              {choices.map((group) => (
                <optgroup key={group.name} label={group.name}>
                  {group.effects.map((e) => (
                    <option key={e.path} value={e.path}>
                      {e.own && shownWith !== "game" ? `${e.name} (changed by a mod)` : e.name}
                    </option>
                  ))}
                </optgroup>
              ))}
            </select>
            <span className="field-hint">{effectHint()}</span>
          </label>
        )}
        {tab === "view" && (
          <>
            <div className="field">
              <span className="field-label">Light</span>
              <Segmented label="Light" value={light} options={LIGHTS} onChange={setLight} />
            </div>
            {dirty && <p className="small">What you changed is shown, but not saved yet.</p>}
          </>
        )}
        {tab === "colors" && (
          <ColorPanel
            draft={draft}
            onDraft={(next) => {
              setDraft(next);
              setNote(null);
            }}
            main={main}
            note={note}
            lit={lit}
            onLit={setLit}
            onPeek={setPeek}
          />
        )}
        {tab === "parts" && parts.length > 0 && <PartsPanel parts={parts} hidden={hidden} onToggle={toggle} onAll={() => setWithout((old) => ({ ...old, [path]: NONE }))} marked={marked} onMark={setMarked} />}
        <SaveSkin
          recolor={draft.recolor}
          hidden={hidden.size}
          bare={parts.length > 0 && parts.every((p) => hidden.has(p.path))}
          dirty={dirty}
          from={mod ? (made?.fromName ?? mod.name) : null}
          made={made && mod ? mod.name : null}
          suggested={`${mod?.name ?? hero} (my version)`}
          hero={mod ? mod.hero : hero}
          painted={!!made?.pictures}
          saving={painting || loading || !!problem}
          away={tab === "view"}
          onSave={(how) => void paint(how)}
        />
      </div>
    </div>
  );
}

export const CHANGE_LOOK = "Make a skin of your own out of it: other colors, parts taken off";

/** Opens the preview, for a mod or for one VPK of it. */
export function PreviewButton({ mod, unit, name, small = false }: { mod: InstalledMod; unit?: number; name?: string; small?: boolean }) {
  const open = useApp((s) => s.showPreview);
  if (!hasModels(mod, unit)) return null;
  if (small) return <PreviewIcon label={`Look at ${name ?? mod.name} in 3D`} onOpen={() => open({ modId: mod.id, unit })} />;
  return (
    <>
      <Button size="sm" icon={<Box size={14} aria-hidden />} onClick={() => open({ modId: mod.id, unit })}>
        3D preview
      </Button>
      {hasLooks(mod, unit) && (
        <Button size="sm" icon={<Paintbrush size={14} aria-hidden />} title={CHANGE_LOOK} onClick={() => open({ modId: mod.id, unit, colors: true })}>
          Change look
        </Button>
      )}
    </>
  );
}

/** The small button with a box beside a skin. */
export function PreviewIcon({ label, onOpen }: { label: string; onOpen: () => void }) {
  return (
    <button type="button" className="mini preview-open" title={label} aria-label={label} onClick={onOpen}>
      <Box size={15} aria-hidden />
    </button>
  );
}
