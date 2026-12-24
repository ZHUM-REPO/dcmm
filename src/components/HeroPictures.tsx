// Pictures of your own for a hero: the card, the portrait, the icon on the
// map and so on. Each is chosen, moved and zoomed in the frame the game has
// for it, and all of them become one mod that can be changed later.

import { FlipHorizontal2, ImagePlus, Images, Minus, Plus, RotateCcw, Save } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../lib/api";
import { plural } from "../lib/format";
import { compose, coverOf, KINDS, pixelsOf, place, trimmed, ZOOM, zoomAt, type Placed } from "../lib/heroPictures";
import { logger } from "../lib/log";
import type { HeroPicture, InstalledMod, PictureKind } from "../lib/types";
import { useApp } from "../store/app";
import type { PicturesTarget } from "../store/state";
import { Badge, Button, Modal, Notice, Spinner } from "./ui";

/** Larger files are refused before they fill the memory. */
const MAX_FILE = 60 * 1024 * 1024;

export function HeroPictures() {
  const target = useApp((s) => s.picturing);
  const mod = useApp((s) => s.library.mods.find((m) => m.id === s.picturing?.modId)) ?? null;
  if (!target || (target.modId && !mod)) return null;
  return <PicturesWindow key={target.modId ?? target.hero} target={target} mod={mod} />;
}

/** Draws a picture as the game shows it: the chosen one, or the one that is there. */
function Shown({ picture, chosen, ...rest }: { picture: HeroPicture; chosen: Placed | undefined } & React.CanvasHTMLAttributes<HTMLCanvasElement>) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    if (!canvas.current) return;
    if (chosen) return compose(canvas.current, chosen, picture.width, picture.height);
    [canvas.current.width, canvas.current.height] = [picture.width, picture.height];
    canvas.current.getContext("2d")!.putImageData(new ImageData(picture.pixels, picture.width, picture.height), 0, 0);
  }, [picture, chosen]);
  return <canvas ref={canvas} {...rest} />;
}

function PicturesWindow({ target, mod }: { target: PicturesTarget; mod: InstalledMod | null }) {
  const { hero } = target;
  const show = useApp((s) => s.showPictures);
  const showInstalled = useApp((s) => s.showInstalled);
  const ask = useApp((s) => s.ask);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);
  const saving = useApp((s) => s.busy.pictures);
  /** As the game has them, and as the mod shows them. */
  const [game, setGame] = useState<HeroPicture[] | null>(null);
  const [mine, setMine] = useState<HeroPicture[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const [chosen, setChosen] = useState<Partial<Record<PictureKind, Placed>>>({});
  /** Pictures of the mod that go back to the game's. */
  const [dropped, setDropped] = useState<PictureKind[]>([]);
  const [open, setOpen] = useState<PictureKind>("card");
  const [name, setName] = useState(mod?.name ?? `${hero}: my pictures`);
  const file = useRef<HTMLInputElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const id = mod?.id ?? null;

  useEffect(() => {
    let current = true;
    Promise.all([api.heroPictures(hero, null), id ? api.heroPictures(hero, id) : Promise.resolve([])])
      .then(([game, mine]) => {
        if (!current) return;
        setGame(game);
        setMine(mine.filter((p) => p.own));
      })
      .catch((e: Error) => {
        logger.warn(`pictures: those of ${hero} could not be loaded`, e);
        if (current) setProblem(e.message);
      });
    return () => {
      current = false;
    };
  }, [hero, id]);

  const changes = Object.keys(chosen).length + dropped.length;
  const list = useMemo(
    () =>
      KINDS.flatMap(({ kind, label, hint }) => {
        const own = dropped.includes(kind) ? undefined : mine.find((p) => p.kind === kind);
        const picture = own ?? game?.find((p) => p.kind === kind);
        return picture ? [{ kind, label, hint, picture, own: !!own, chosen: chosen[kind] }] : [];
      }),
    [game, mine, dropped, chosen],
  );
  const at = list.find((p) => p.kind === open) ?? list[0];
  const now = at?.chosen;
  const change = useCallback((kind: PictureKind, next: (old: Placed) => Placed) => setChosen((all) => (all[kind] ? { ...all, [kind]: next(all[kind]) } : all)), []);

  const take = useCallback(
    async (source: Blob, kind: PictureKind) => {
      const size = game?.find((p) => p.kind === kind);
      if (!size) return;
      try {
        if (source.size > MAX_FILE) throw new Error("The file is larger than 60 MB.");
        const image = await trimmed(await createImageBitmap(source));
        logger.info(`pictures: ${image.width} x ${image.height} pixels chosen for ${hero}'s ${kind}`);
        setChosen((all) => ({ ...all, [kind]: place(image, size.width, size.height) }));
        setDropped((all) => all.filter((k) => k !== kind));
      } catch (e) {
        logger.warn("pictures: the file could not be read", e);
        toast("error", e instanceof Error && e.message.startsWith("The file is") ? e.message : "This file could not be read as a picture.");
      }
    },
    [game, hero, toast],
  );
  // One that came along, from the 3D preview.
  const given = useRef(target.image ?? null);
  useEffect(() => {
    if (!game || !given.current) return;
    const image = given.current;
    given.current = null;
    void take(image, "card");
  }, [game, take]);
  // Ctrl+V with a picture in the clipboard.
  useEffect(() => {
    const paste = (e: ClipboardEvent) => {
      const image = [...(e.clipboardData?.files ?? [])].find((f) => f.type.startsWith("image/"));
      if (!image) return;
      e.preventDefault();
      void take(image, open);
    };
    window.addEventListener("paste", paste);
    return () => window.removeEventListener("paste", paste);
  }, [take, open]);
  // React listens to the wheel passively, which would let the window scroll.
  useEffect(() => {
    const box = frame.current;
    if (!box) return;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const { left, top, width, height } = box.getBoundingClientRect();
      change(open, (p) => zoomAt(p, Math.exp(-Math.max(-100, Math.min(100, e.deltaY)) * 0.0015), (e.clientX - left) / width - 0.5, (e.clientY - top) / height - 0.5));
    };
    box.addEventListener("wheel", wheel, { passive: false });
    return () => box.removeEventListener("wheel", wheel);
  }, [open, change, game]);

  const close = async () => {
    if (changes > 0 && !(await ask({ title: "Close without saving?", message: "The pictures you chose are not saved and will be lost.", confirmLabel: "Close", danger: true }))) return;
    show(null);
  };
  const forAll = () => {
    if (!now || !game) return;
    // The weapon is no picture of the hero.
    const others = game.filter((p) => p.kind !== open && p.kind !== "weapon");
    setChosen((all) => ({ ...all, ...Object.fromEntries(others.map((p) => [p.kind, { ...place(now.image, p.width, p.height), mirrored: now.mirrored }])) }));
    setDropped([]);
  };
  const back = () => {
    if (!at) return;
    setChosen((all) => Object.fromEntries(Object.entries(all).filter(([kind]) => kind !== at.kind)));
    if (!now && at.own) setDropped((all) => [...all, at.kind]);
  };
  const save = async () => {
    const drawn = list.flatMap((p) => {
      if (!p.chosen) return [];
      const canvas = document.createElement("canvas");
      compose(canvas, p.chosen, p.picture.width, p.picture.height);
      return [{ kind: p.kind, canvas }];
    });
    // The library shows the first one that is not the game's.
    const first = list.find((p) => p.chosen || p.own);
    const face = document.createElement("canvas");
    if (first?.chosen) compose(face, first.chosen, first.picture.width, first.picture.height);
    else if (first) {
      [face.width, face.height] = [first.picture.width, first.picture.height];
      face.getContext("2d")!.putImageData(new ImageData(first.picture.pixels, face.width, face.height), 0, 0);
    }
    const made = await run("pictures", () =>
      api.saveHeroPictures({ hero, name: name.trim(), pictures: drawn.map(({ kind, canvas }) => ({ kind, pixels: pixelsOf(canvas) })), cover: first ? coverOf(face) : null, replace: id, drop: dropped }),
    );
    if (!made) return;
    logger.info(`pictures: "${made.name}" (${made.id}) ${id ? "was changed" : "was made"} with ${drawn.length} new one(s)`);
    const action = { label: "Open", run: () => showInstalled(made.id) };
    if (id) toast("success", `"${made.name}" has its new pictures`, action);
    else if (made.held) toast("info", `"${made.name}" was made and is switched on when Deadlock closes`, action);
    else toast("success", `"${made.name}" was made and is switched ${made.on ? "on" : "off"}`, action);
    show(null);
  };

  const drag = useRef<{ x: number; y: number } | null>(null);
  const left = list.filter((p) => p.chosen || p.own).length;
  return (
    <Modal
      size="xl"
      title={`Pictures of ${hero}`}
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
          <span className="faint small">{changes === 0 ? "Nothing is chosen yet." : left === 0 ? "None would be left: remove the mod instead." : `${plural(left, "picture")} of your own.`}</span>
          <Button type="submit" variant="primary" icon={<Save size={15} aria-hidden />} busy={saving} disabled={!name.trim() || left === 0 || (changes === 0 && name.trim() === mod?.name) || (changes === 0 && !mod)}>
            {mod ? "Save the pictures" : "Save as a mod"}
          </Button>
        </form>
      }
    >
      {problem ? (
        <Notice tone="danger">The pictures of {hero} could not be loaded: {problem}</Notice>
      ) : !game || !at ? (
        <div className="preview-wait">
          <Spinner label="Loading the game's pictures…" />
        </div>
      ) : (
        <div className="pics">
          <ul className="pics-list" aria-label="Pictures">
            {list.map((p) => (
              <li key={p.kind}>
                <button type="button" className={p.kind === at.kind ? "active" : ""} aria-pressed={p.kind === at.kind} onClick={() => setOpen(p.kind)}>
                  <span className="pics-thumb">
                    <Shown picture={p.picture} chosen={p.chosen} aria-hidden />
                  </span>
                  <span className="grow">
                    <strong>{p.label}</strong>
                    <span className="muted small">{p.hint}</span>
                  </span>
                  {(p.chosen || p.own) && <Badge tone="accent">Yours</Badge>}
                </button>
              </li>
            ))}
          </ul>
          <div className="pics-main">
            <div className={`pics-stage${now ? " movable" : ""}`}>
              <div
                ref={frame}
                className="pics-frame"
                style={{ aspectRatio: `${at.picture.width} / ${at.picture.height}`, width: `min(100%, ${Math.round(Math.min(560, (340 * at.picture.width) / at.picture.height))}px)` }}
                tabIndex={now ? 0 : undefined}
                role="img"
                aria-label={`${at.label} of ${hero}, ${now ? "chosen by you: move it by dragging or with the arrow keys, zoom with the wheel or plus and minus" : at.own ? "from this mod" : "from the game"}`}
                onPointerDown={(e) => {
                  if (!now || e.button !== 0) return;
                  drag.current = { x: e.clientX, y: e.clientY };
                  e.currentTarget.setPointerCapture(e.pointerId);
                }}
                onPointerMove={(e) => {
                  if (!drag.current) return;
                  const { width, height } = e.currentTarget.getBoundingClientRect();
                  const [dx, dy] = [(e.clientX - drag.current.x) / width, (e.clientY - drag.current.y) / height];
                  drag.current = { x: e.clientX, y: e.clientY };
                  change(at.kind, (p) => ({ ...p, x: p.x + dx, y: p.y + dy }));
                }}
                onPointerUp={() => (drag.current = null)}
                onPointerCancel={() => (drag.current = null)}
                onKeyDown={(e) => {
                  const step: Record<string, (p: Placed) => Placed> = {
                    ArrowLeft: (p) => ({ ...p, x: p.x - 0.01 }),
                    ArrowRight: (p) => ({ ...p, x: p.x + 0.01 }),
                    ArrowUp: (p) => ({ ...p, y: p.y - 0.01 }),
                    ArrowDown: (p) => ({ ...p, y: p.y + 0.01 }),
                    "+": (p) => zoomAt(p, 1.05, 0, 0),
                    "=": (p) => zoomAt(p, 1.05, 0, 0),
                    "-": (p) => zoomAt(p, 1 / 1.05, 0, 0),
                  };
                  if (!now || e.ctrlKey || e.altKey || !step[e.key]) return;
                  e.preventDefault();
                  change(at.kind, step[e.key]!);
                }}
              >
                <Shown picture={at.picture} chosen={now} data-kind={at.kind} />
              </div>
            </div>
            <div className="row wrap">
              <Button variant={now ? "default" : "primary"} size="sm" icon={<ImagePlus size={14} aria-hidden />} onClick={() => file.current?.click()}>
                {now ? "Another picture" : "Choose a picture"}
              </Button>
              <input
                ref={file}
                type="file"
                accept="image/*"
                hidden
                aria-label="Picture file"
                onChange={(e) => {
                  const picked = e.target.files?.[0];
                  e.target.value = "";
                  if (picked) void take(picked, at.kind);
                }}
              />
              {now && at.kind !== "weapon" && (
                <Button size="sm" icon={<Images size={14} aria-hidden />} title="Card, portrait, minimap and top bar; each can be moved on its own" onClick={forAll}>
                  Use it for all of them
                </Button>
              )}
              {(now || at.own) && (
                <Button size="sm" variant="ghost" icon={<RotateCcw size={14} aria-hidden />} onClick={back}>
                  {now && mine.some((p) => p.kind === at.kind) && !dropped.includes(at.kind) ? "As it was" : "The game's own"}
                </Button>
              )}
            </div>
            {now ? (
              <div className="pics-tools">
                <Minus size={14} aria-hidden />
                <input type="range" aria-label="Zoom" min={Math.log(ZOOM.min)} max={Math.log(ZOOM.max)} step={0.01} value={Math.log(now.zoom)} onChange={(e) => change(at.kind, (p) => zoomAt(p, Math.exp(Number(e.target.value)) / p.zoom, 0, 0))} />
                <Plus size={14} aria-hidden />
                <button type="button" className={`mini${now.mirrored ? " active" : ""}`} aria-pressed={now.mirrored} title="Mirror it" aria-label="Mirror it" onClick={() => change(at.kind, (p) => ({ ...p, mirrored: !p.mirrored }))}>
                  <FlipHorizontal2 size={15} aria-hidden />
                </button>
                <label className="color-only small">
                  <input type="checkbox" checked={now.round} onChange={(e) => change(at.kind, (p) => ({ ...p, round: e.target.checked }))} />
                  Round
                </label>
              </div>
            ) : null}
            <p className="faint small">
              {now ? "Drag it to move it, the wheel zooms. " : "PNG with a see-through background looks best, as the game's own do. A copied picture can be pasted with Ctrl+V. "}
              The game shows it in {at.picture.width} x {at.picture.height} pixels.
            </p>
          </div>
        </div>
      )}
    </Modal>
  );
}
