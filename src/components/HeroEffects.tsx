// The colors of a hero's abilities and weapon: what is purple in the game can
// be green here. The backend finds the effects and their colors; what one
// becomes is worked out by `lib/recolor.ts`, as for the colors of a skin.

import { ArrowRight, Palette, Save } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, EVENTS, on } from "../lib/api";
import { plural } from "../lib/format";
import { coverOf } from "../lib/heroPictures";
import { logger } from "../lib/log";
import { hexOf, isUnchanged, mainOf, paintColor, rgbOf, UNCHANGED, type Recolor } from "../lib/recolor";
import type { EffectGroup, EffectShade, HeroEffect, InstalledMod } from "../lib/types";
import { useApp } from "../store/app";
import type { EffectsTarget } from "../store/state";
import { cleaned, ColorPanel, draftOf, type ColorDraft } from "./ColorPanel";
import { Button, Modal, Notice, Spinner } from "./ui";

/** The entry for every group that has no colors of its own. */
const ALL = "all";
const NOTHING = draftOf(UNCHANGED);

const paint = (recolor: Recolor, shade: EffectShade) => (shade.stays ? shade.color : hexOf(paintColor(recolor, rgbOf(shade.color)).color));

/** One color, or several that follow each other. */
const fill = (colors: string[]) => (colors.length === 1 ? colors[0]! : `linear-gradient(90deg, ${colors.join(", ")})`);

/** Shades of gray say little about an effect, so they come after the colors. */
const isGray = (hex: string) => {
  const rgb = rgbOf(hex);
  return Math.max(...rgb) - Math.min(...rgb) < 14;
};

/** The colors that most of these effects have. */
function mainColors(effects: HeroEffect[]): string[] {
  const colors = effects.flatMap((e) =>
    e.colors.flatMap((strip) => {
      const seen = strip.filter((s) => !s.stays);
      return seen.map((s) => ({ rgb: rgbOf(s.color), weight: (isGray(s.color) ? 0.3 : 1) / seen.length }));
    }),
  );
  const main = mainOf(colors, 9, 0.02).map(hexOf);
  return [...main.filter((c) => !isGray(c)), ...main.filter(isGray)];
}

const LIGHTS = 20;

/** An impression of the effects: each a light in its colors, all of them in the dark together. */
function shine(pen: CanvasRenderingContext2D, effects: HeroEffect[], recolor: (e: HeroEffect) => Recolor, [left, top, width, height]: [number, number, number, number]) {
  pen.save();
  pen.beginPath();
  pen.rect(left, top, width, height);
  pen.clip();
  pen.fillStyle = "#0b0c12";
  pen.fillRect(left, top, width, height);
  pen.globalCompositeOperation = "lighter";
  // Many lights together would only be white, so some speak for the rest.
  const all = effects.flatMap((e) => e.colors.map((strip): [HeroEffect, EffectShade[]] => [e, strip]));
  const some = Array.from({ length: Math.min(LIGHTS, all.length) }, (_, i) => all[Math.floor((i * all.length) / Math.min(LIGHTS, all.length))]!);
  const strips = some.map(([e, strip]) => strip.map((s) => paint(recolor(e), s)));
  const each = Math.min(0.55, 1.5 / Math.sqrt(strips.length));
  strips.forEach((colors, i) => {
    // Spread like the seeds of a sunflower, the first ones large in the middle.
    const far = Math.sqrt(i / strips.length);
    const [x, y] = [left + width / 2 + Math.cos(i * 2.4) * far * width * 0.42, top + height / 2 + Math.sin(i * 2.4) * far * height * 0.42];
    const size = height * (0.52 - 0.3 * far);
    const light = pen.createRadialGradient(x, y, 0, x, y, size);
    colors.forEach((c, k) => light.addColorStop((k / colors.length) * 0.55, c));
    light.addColorStop(1, "#000000");
    pen.globalAlpha = each;
    pen.fillStyle = light;
    pen.fillRect(x - size, y - size, size * 2, size * 2);
  });
  pen.restore();
}

function Impression({ effects, recolor }: { effects: HeroEffect[]; recolor: (e: HeroEffect) => Recolor }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const at = canvas.current;
    if (!at) return;
    const scale = Math.min(2, window.devicePixelRatio || 1);
    const [w, h] = [Math.max(1, Math.round(at.clientWidth * scale)), Math.max(1, Math.round(at.clientHeight * scale))];
    [at.width, at.height] = [w, h];
    const pen = at.getContext("2d")!;
    const half = Math.floor((w - 4 * scale) / 2);
    shine(pen, effects, () => UNCHANGED, [0, 0, half, h]);
    shine(pen, effects, recolor, [w - half, 0, half, h]);
  }, [effects, recolor]);
  return (
    <figure className="fx-impression">
      <canvas ref={canvas} role="img" aria-label="An impression of the colors, on the left as the game has them, on the right yours" />
      <figcaption className="faint small">
        <span>In the game</span>
        <span>Yours</span>
      </figcaption>
    </figure>
  );
}

export function HeroEffects() {
  const target = useApp((s) => s.shining);
  const mod = useApp((s) => s.library.mods.find((m) => m.id === s.shining?.modId)) ?? null;
  if (!target || (target.modId && !mod)) return null;
  return <EffectsWindow key={mod?.id ?? target.hero} target={target} mod={mod} />;
}

function EffectsWindow({ target: { hero }, mod }: { target: EffectsTarget; mod: InstalledMod | null }) {
  const show = useApp((s) => s.showEffects);
  const showInstalled = useApp((s) => s.showInstalled);
  const ask = useApp((s) => s.ask);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const saving = useApp((s) => s.busy.effects);
  const [groups, setGroups] = useState<EffectGroup[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [group, setGroup] = useState(ALL);
  const saved = mod?.effects?.colors;
  const [drafts, setDrafts] = useState<Record<string, ColorDraft>>(() => Object.fromEntries(Object.entries(saved ?? {}).map(([id, recolor]) => [id, draftOf(recolor)])));
  const [name, setName] = useState(mod?.name ?? `${hero}: my colors`);
  const [lit, setLit] = useState(false);
  const [peek, setPeek] = useState(false);
  const [progress, setProgress] = useState<[number, number] | null>(null);

  useEffect(() => {
    let current = true;
    api
      .heroEffects(hero)
      .then((found) => {
        logger.info(`effects: ${found.reduce((n, g) => n + g.effects.length, 0)} of ${hero} in ${found.length} groups`);
        if (current) setGroups(found);
      })
      .catch((e: Error) => {
        logger.warn(`effects: those of ${hero} could not be listed`, e);
        if (current) setProblem(e.message);
      });
    return () => {
      current = false;
    };
  }, [hero]);

  /** What is sent: only what does something. */
  const colors = useMemo(() => {
    const all = drafts[ALL] && !isUnchanged(drafts[ALL].recolor);
    return Object.fromEntries(Object.entries(drafts).filter(([id, d]) => (id === ALL ? all : all || !isUnchanged(d.recolor))).map(([id, d]) => [id, cleaned(d.recolor)]));
  }, [drafts]);
  const text = (of: Record<string, Recolor>) => JSON.stringify(Object.entries(of).sort(([a], [b]) => a.localeCompare(b)));
  const dirty = text(colors) !== text(saved ?? {});
  const count = Object.values(colors).filter((c) => !isUnchanged(c)).length;

  const home = useMemo(() => new Map((groups ?? []).flatMap((g) => g.effects.map((e): [HeroEffect, string] => [e, g.id]))), [groups]);
  const recolorOf = useMemo(() => (e: HeroEffect) => drafts[home.get(e)!]?.recolor ?? drafts[ALL]?.recolor ?? UNCHANGED, [drafts, home]);
  const effects = useMemo(() => (group === ALL ? (groups ?? []).flatMap((g) => g.effects) : (groups?.find((g) => g.id === group)?.effects ?? [])), [group, groups]);
  const main = useMemo(() => mainColors(effects), [effects]);
  const draft = drafts[group] ?? NOTHING;
  /** This group is colored like all of them. */
  const follows = group !== ALL && !drafts[group] && !isUnchanged(drafts[ALL]?.recolor ?? UNCHANGED);
  const set = (next: ColorDraft) => setDrafts((all) => ({ ...all, [group]: next }));
  const forget = (id: string) => setDrafts((all) => Object.fromEntries(Object.entries(all).filter(([k]) => k !== id)));
  const marked = (id: string) => !!drafts[id] && (!isUnchanged(drafts[id].recolor) || (id !== ALL && !!colors[ALL]));
  /** The change that is open, when what it touches is to be seen. */
  const shown = (lit || peek) && draft.open !== null ? draft.open : null;
  const touches = (shade: EffectShade) => shown === null || (!shade.stays && (paintColor(draft.recolor, rgbOf(shade.color)).weights[shown] ?? 0) > 0.3);

  const close = async () => {
    if (dirty && !(await ask({ title: "Close without saving?", message: "The colors you chose are not saved and will be lost.", confirmLabel: "Close", danger: true }))) return;
    show(null);
  };

  /** A picture for the library: the hero's card, and the effects beside it. */
  const cover = async (): Promise<string | null> => {
    try {
      const card = (await api.heroPictures(hero, null)).find((p) => p.kind === "card");
      if (!card || !groups) return null;
      const canvas = document.createElement("canvas");
      [canvas.width, canvas.height] = [Math.round(card.width * 1.9), card.height];
      const pen = canvas.getContext("2d")!;
      shine(pen, groups.flatMap((g) => g.effects), recolorOf, [0, 0, canvas.width, canvas.height]);
      pen.drawImage(await createImageBitmap(new ImageData(card.pixels, card.width, card.height)), 0, 0);
      return coverOf(canvas);
    } catch (e) {
      logger.debug(`effects: no cover could be made for ${hero}: ${e instanceof Error ? e.message : String(e)}`);
      return null;
    }
  };
  const save = async () => {
    const off = await on(EVENTS.painting, (done: [number, number]) => setProgress(done));
    const made = await run("effects", async () => api.saveHeroEffects({ hero, name: name.trim(), colors, cover: await cover(), replace: mod?.id ?? null }));
    off();
    setProgress(null);
    if (!made) return;
    logger.info(`effects: "${made.name}" (${made.id}) ${mod ? "was changed" : "was made"}`);
    const action = { label: "Open", run: () => showInstalled(made.id) };
    if (mod) toast("success", `"${made.name}" has its new colors`, action);
    else if (made.held) toast("info", `"${made.name}" was made and is switched on when Deadlock closes`, action);
    else toast("success", `"${made.name}" was made and is switched ${made.on ? "on" : "off"}`, action);
    show(null);
  };

  return (
    <Modal
      size="xl"
      title={`Colors of ${hero}'s abilities`}
      onClose={() => void close()}
      footer={
        <form
          className="row grow pics-save"
          onSubmit={(e) => {
            e.preventDefault();
            void save();
          }}
        >
          <input className="input grow" aria-label="Name of the mod" value={name} maxLength={120} onChange={(e) => setName(e.target.value)} />
          <span className="faint small">
            {saving && progress ? `Painting ${Math.min(progress[0] + 1, progress[1])} of ${progress[1]}…` : count > 0 ? "It works together with any skin of the hero." : mod ? "None would be left: remove the mod instead." : "Nothing is changed yet."}
          </span>
          <Button type="submit" variant="primary" icon={<Save size={15} aria-hidden />} busy={saving} disabled={!name.trim() || count === 0 || (!dirty && name.trim() === mod?.name)}>
            {mod ? "Save the colors" : "Save as a mod"}
          </Button>
        </form>
      }
    >
      {problem ? (
        <Notice tone="danger">The effects of {hero} could not be found: {problem}</Notice>
      ) : !groups ? (
        <div className="preview-wait">
          <Spinner label="Looking for the hero's effects…" />
        </div>
      ) : (
        <div className="snd fx">
          <nav className="snd-groups" aria-label="Abilities">
            {[{ id: ALL, name: "All of them", effects: groups.flatMap((g) => g.effects) }, ...groups].map((g) => (
              <button key={g.id} type="button" className={g.id === group ? "active" : ""} aria-current={g.id === group} onClick={() => setGroup(g.id)}>
                <span className="grow">{g.name}</span>
                {marked(g.id) && <span className="snd-changed" title="It has colors of its own" />}
                <span className="faint small">{g.effects.length}</span>
              </button>
            ))}
          </nav>
          <div className="snd-middle">
            <Impression effects={effects} recolor={recolorOf} />
            <ul className="snd-list fx-list" aria-label="Effects">
              {effects.map((e) => (
                <li key={e.path} title={e.path}>
                  <span className="grow">
                    {group === ALL && <span className="faint">{groups.find((g) => g.id === home.get(e))?.name}: </span>}
                    {e.name}
                    {e.kind !== "effect" && <span className="faint small"> ({e.kind})</span>}
                  </span>
                  <span className="fx-strips">
                    {e.colors.map((strip, i) => {
                      const [before, after] = [strip.map((s) => s.color), strip.map((s) => paint(recolorOf(e), s))];
                      return (
                        // biome-ignore lint/suspicious/noArrayIndexKey: strips of an effect keep their places
                        <span key={i} className={`fx-strip${strip.some(touches) ? "" : " away"}`} title={before.join() === after.join() ? before.join(", ") : `${before.join(", ")} becomes ${after.join(", ")}`}>
                          <i style={{ background: fill(before) }} />
                          {before.join() !== after.join() && (
                            <>
                              <ArrowRight size={11} aria-hidden />
                              <i className="after" style={{ background: fill(after) }} />
                            </>
                          )}
                        </span>
                      );
                    })}
                  </span>
                </li>
              ))}
            </ul>
            <p className="faint small">An impression of the colors: how the effects move and shine is only seen in the game. Those that other heroes or items use, too, stay as they are.</p>
          </div>
          <div className="snd-details">
            {follows ? (
              <div className="colors">
                <p className="small">Colored like all of them.</p>
                <Button size="sm" icon={<Palette size={14} aria-hidden />} onClick={() => set({ ...draftOf(drafts[ALL]!.recolor) })}>
                  Give it colors of its own
                </Button>
              </div>
            ) : (
              <>
                <ColorPanel key={group} draft={draft} onDraft={set} main={main} hint="Choose a color and what it becomes. Lighter and darker shades of it change along." note={null} lit={lit} onLit={setLit} onPeek={setPeek} patterns={false} />
                {group !== ALL && drafts[group] && colors[ALL] && (
                  <Button size="sm" variant="ghost" onClick={() => forget(group)}>
                    Color it like all of them
                  </Button>
                )}
                {group === ALL && Object.keys(colors).some((id) => id !== ALL) && <p className="faint small">{plural(Object.keys(colors).filter((id) => id !== ALL).length, "ability", "abilities")} with colors of {Object.keys(colors).filter((id) => id !== ALL).length === 1 ? "its" : "their"} own {Object.keys(colors).filter((id) => id !== ALL).length === 1 ? "is" : "are"} left alone.</p>}
              </>
            )}
          </div>
        </div>
      )}
    </Modal>
  );
}
