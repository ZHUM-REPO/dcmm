// Pictures for skins that came without one: a view of their 3D model, in the
// pose of the hero selection. They are drawn one after another while nothing
// else goes on, and kept in the cache.
import { api } from "./api";
import { logger } from "./log";
import { FIRST, firstMove } from "./moves";
import type { InstalledMod } from "./types";
import { readMotion, readScene } from "./viewer/scene";
import { ModelView } from "./viewer3d";

/** Which state of a mod a picture is of: its files, and which are in use. */
export function markOf(mod: InstalledMod): string {
  let hash = 0x811c9dc5;
  for (const c of `${mod.updatedAt} ${mod.units.map((u) => `${u.file}${u.enabled ? "+" : "-"}`).join(" ")}`) hash = Math.imul(hash ^ (c.codePointAt(0) ?? 0), 0x01000193) >>> 0;
  return hash.toString(16).padStart(8, "0");
}

/** By the id of the mod: pictures by the state they are of. */
export type Covers = Record<string, Record<string, string>>;

/** The picture of a mod: its own, or the one DCMM made. */
export const pictureOf = (mod: InstalledMod, covers: Covers): string | null => mod.thumbnail ?? covers[mod.id]?.[markOf(mod)] ?? null;

/** A mod that has no picture, and a model that one can be made of. */
export const lacksCover = (mod: InstalledMod, covers: Covers) => !mod.thumbnail && !covers[mod.id]?.[markOf(mod)] && mod.units.some((u) => u.enabled && ((u.folders.models ?? 0) > 0 || (u.folders.materials ?? 0) > 0));

/** Draws a mod's model, out of sight. Nothing when there is none to see. */
export async function drawCover(mod: InstalledMod): Promise<string | null> {
  const begun = performance.now();
  const models = (await api.previewModels(mod.id)).filter((m) => !m.effectsOnly);
  // The hero, else the largest model the mod brings itself.
  const model = models.find((m) => m.hero && m.own) ?? models.find((m) => m.hero) ?? models.find((m) => m.own);
  if (!model) return null;
  const unit = model.units.find((n) => mod.units[n]?.enabled) ?? model.units[0] ?? null;
  const from = { type: "mod", id: mod.id, unit } as const;
  const scene = readScene(await api.previewScene(from, model.path, 0, "mod", false));
  const { list } = await api.previewMoves(from, model.path, "mod", false, FIRST).catch(() => ({ list: [] }));
  const pose = firstMove(list);
  const motion = pose ? await api.previewMove(from, model.path, "mod", false, pose.path).then(readMotion, () => null) : null;

  const canvas = document.createElement("canvas");
  // It needs a size on the page to be drawn at.
  Object.assign(canvas.style, { position: "fixed", left: "-4000px", top: "0", width: "960px", height: "540px", pointerEvents: "none" });
  canvas.setAttribute("aria-hidden", "true");
  document.body.append(canvas);
  let view: ModelView | null = null;
  try {
    view = new ModelView(canvas);
    view.play(false);
    view.show(scene);
    view.setMotion(motion);
    const picture = await view.cover(512, 0.82);
    logger.info(`covers: a picture of "${mod.name}" was made in ${Math.round(performance.now() - begun)} ms`);
    return picture;
  } finally {
    view?.dispose();
    canvas.remove();
  }
}
