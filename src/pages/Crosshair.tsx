import { ClipboardPaste, Copy, Save, Trash2, Undo2, Wand2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Badge, Button, Modal, Notice, PageHead, Segmented, Toggle } from "../components/ui";
import { api, copyText } from "../lib/api";
import { useAsync } from "../lib/hooks";
import type { Crosshair } from "../lib/types";
import { useApp } from "../store/app";

const DEFAULT: Crosshair = {
  gap: 0,
  width: 2,
  height: 12,
  pipOpacity: 1,
  pipBorder: true,
  pipGapStatic: false,
  dotOpacity: 1,
  dotOutlineOpacity: 1,
  red: 255,
  green: 255,
  blue: 255,
};

interface Preset {
  id: string;
  name: string;
  crosshair: Crosshair;
}

const BUILT_IN: Preset[] = [
  { id: "builtin-default", name: "Game default", crosshair: DEFAULT },
  { id: "builtin-tight", name: "Tight cross", crosshair: { ...DEFAULT, gap: -2, height: 6, dotOpacity: 0, dotOutlineOpacity: 0, green: 255, red: 0, blue: 255 } },
  { id: "builtin-dot", name: "Dot only", crosshair: { ...DEFAULT, pipOpacity: 0, pipBorder: false, red: 255, green: 60, blue: 60 } },
  { id: "builtin-wide", name: "Wide gap", crosshair: { ...DEFAULT, gap: 8, height: 8, width: 3, dotOpacity: 0.6, red: 80, green: 255, blue: 120 } },
  { id: "builtin-bars", name: "Short bars", crosshair: { ...DEFAULT, gap: 2, height: 4, width: 4, dotOpacity: 0, dotOutlineOpacity: 0, red: 255, green: 210, blue: 60 } },
];

type Scene = "night" | "day" | "brick" | "leaf";

const SCENES: { value: Scene; label: string }[] = [
  { value: "night", label: "Night" },
  { value: "day", label: "Daylight" },
  { value: "brick", label: "Brick" },
  { value: "leaf", label: "Foliage" },
];

/** Distance between centre and pips at gap 0, in game pixels. */
const BASE_GAP = 4;
const DOT_RADIUS = 2;

/** Draws an approximation of the in-game reticle. */
function draw(canvas: HTMLCanvasElement, c: Crosshair, zoom: number) {
  const ratio = window.devicePixelRatio || 1;
  const size = canvas.clientWidth;
  canvas.width = Math.round(size * ratio);
  canvas.height = Math.round(size * ratio);
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  ctx.clearRect(0, 0, size, size);

  const centre = size / 2;
  const colour = (alpha: number) => `rgba(${c.red}, ${c.green}, ${c.blue}, ${alpha})`;
  const thickness = c.width * zoom;
  const length = c.height * zoom;
  const offset = (c.gap + BASE_GAP) * zoom;
  const border = Math.max(1, zoom * 0.75);

  if (c.pipOpacity > 0 && thickness > 0 && length > 0) {
    // [x, y, w, h] of the top, bottom, left and right pips
    const pips: [number, number, number, number][] = [
      [centre - thickness / 2, centre - offset - length, thickness, length],
      [centre - thickness / 2, centre + offset, thickness, length],
      [centre - offset - length, centre - thickness / 2, length, thickness],
      [centre + offset, centre - thickness / 2, length, thickness],
    ];
    for (const [x, y, w, h] of pips) {
      if (c.pipBorder) {
        ctx.fillStyle = `rgba(0, 0, 0, ${c.pipOpacity})`;
        ctx.fillRect(x - border, y - border, w + border * 2, h + border * 2);
      }
      ctx.fillStyle = colour(c.pipOpacity);
      ctx.fillRect(x, y, w, h);
    }
  }
  const radius = DOT_RADIUS * zoom;
  if (c.dotOutlineOpacity > 0) {
    ctx.beginPath();
    ctx.arc(centre, centre, radius + border, 0, Math.PI * 2);
    ctx.fillStyle = `rgba(0, 0, 0, ${c.dotOutlineOpacity})`;
    ctx.fill();
  }
  if (c.dotOpacity > 0) {
    ctx.beginPath();
    ctx.arc(centre, centre, radius, 0, Math.PI * 2);
    ctx.fillStyle = colour(c.dotOpacity);
    ctx.fill();
  }
}

function Preview({ crosshair, zoom, scene }: { crosshair: Crosshair; zoom: number; scene: Scene }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    if (ref.current) draw(ref.current, crosshair, zoom);
  }, [crosshair, zoom]);
  return (
    <div className={`xhair-stage scene-${scene}`}>
      <canvas ref={ref} aria-label="Crosshair preview" />
      <span className="xhair-zoom">{zoom}×</span>
    </div>
  );
}

interface SliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  onChange: (value: number) => void;
}

function Slider({ label, value, min, max, step, onChange }: SliderProps) {
  const set = (raw: string) => {
    const parsed = Number(raw);
    if (Number.isFinite(parsed)) onChange(Math.min(max, Math.max(min, parsed)));
  };
  return (
    <label className="slider-row">
      <span>{label}</span>
      <input type="range" min={min} max={max} step={step} value={value} onChange={(e) => set(e.target.value)} />
      <input className="input num" type="number" min={min} max={max} step={step} value={value} onChange={(e) => set(e.target.value)} aria-label={`${label} value`} />
    </label>
  );
}

const toHex = (c: Crosshair) => `#${[c.red, c.green, c.blue].map((v) => v.toString(16).padStart(2, "0")).join("")}`;

export function CrosshairPage() {
  const game = useApp((s) => s.game);
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);

  const [crosshair, setCrosshair] = useState<Crosshair>(DEFAULT);
  const [scene, setScene] = useState<Scene>("night");
  const [presets, setPresets] = useState<Preset[]>([]);
  const [presetName, setPresetName] = useState("");
  const [pasting, setPasting] = useState(false);
  const [pasted, setPasted] = useState("");
  const [code, setCode] = useState("");

  const autoexec = useAsync(() => (game.found ? api.readAutoexec() : Promise.resolve(null)), [game.found], "autoexec");
  const activeBlock = autoexec.data?.blocks.find((b) => b.id === "crosshair") ?? null;

  // Saved presets, and the crosshair currently written to autoexec.cfg.
  useEffect(() => {
    api
      .storeGet<Preset[]>("crosshairs")
      .then((stored) => Array.isArray(stored) && setPresets(stored.filter((p) => p && typeof p.name === "string" && p.crosshair)))
      .catch(() => undefined);
  }, []);
  const loadedActive = useRef(false);
  useEffect(() => {
    if (!activeBlock || loadedActive.current) return;
    loadedActive.current = true;
    api
      .parseCrosshair(activeBlock.lines.join("; "))
      .then(setCrosshair)
      .catch(() => undefined);
  }, [activeBlock]);

  // Keep the shareable code in sync (generated by the same code that writes the file).
  useEffect(() => {
    let cancelled = false;
    api
      .crosshairCode(crosshair)
      .then((c) => !cancelled && setCode(c))
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [crosshair]);

  const change = (patch: Partial<Crosshair>) => setCrosshair((c) => ({ ...c, ...patch }));
  const savePresets = (next: Preset[]) => {
    setPresets(next);
    void run("presets", () => api.storeSet("crosshairs", next));
  };

  const apply = async () => {
    const updated = await run("crosshair", () => api.applyCrosshair(crosshair), "Crosshair written to autoexec.cfg. It applies the next time Deadlock starts.");
    if (updated) autoexec.setData(updated);
  };
  const remove = async () => {
    const updated = await run("crosshair", () => api.removeCrosshair(), "Crosshair removed from autoexec.cfg");
    if (updated) autoexec.setData(updated);
  };
  const importCode = async () => {
    const parsed = await run("parse", () => api.parseCrosshair(pasted));
    if (parsed) {
      setCrosshair(parsed);
      setPasting(false);
      setPasted("");
      toast("success", "Crosshair imported");
    }
  };

  const allPresets = useMemo(() => [...BUILT_IN, ...presets], [presets]);

  return (
    <div className="page-inner">
      <PageHead
        title="Crosshairs"
        sub="Design a reticle, then let DCMM write it into autoexec.cfg so the game applies it on every launch."
        actions={
          <>
            <Button icon={<ClipboardPaste size={15} aria-hidden />} onClick={() => setPasting(true)}>
              Paste a code
            </Button>
            <Button
              icon={<Copy size={15} aria-hidden />}
              onClick={async () => {
                const ok = await copyText(code);
                toast(ok ? "success" : "error", ok ? "Crosshair code copied" : "Could not copy to the clipboard");
              }}
            >
              Copy code
            </Button>
            <Button variant="primary" icon={<Wand2 size={15} aria-hidden />} busy={busy.crosshair} disabled={!game.found} onClick={() => void apply()}>
              Apply to game
            </Button>
          </>
        }
      />

      {!game.found && <Notice tone="warning">Set the game folder in Settings to apply a crosshair. You can still design and copy one.</Notice>}
      {activeBlock && (
        <Notice
          tone="success"
          actions={
            <Button size="sm" variant="ghost" icon={<Undo2 size={14} aria-hidden />} busy={busy.crosshair} onClick={() => void remove()}>
              Remove from game
            </Button>
          }
        >
          A DCMM crosshair is active in <span className="mono">autoexec.cfg</span>.
        </Notice>
      )}

      <div className="xhair-layout">
        <section className="card">
          <h2>Shape</h2>
          <Slider label="Gap" value={crosshair.gap} min={-20} max={50} step={1} onChange={(gap) => change({ gap })} />
          <Slider label="Width" value={crosshair.width} min={0} max={30} step={0.5} onChange={(width) => change({ width })} />
          <Slider label="Height" value={crosshair.height} min={0} max={50} step={0.5} onChange={(height) => change({ height })} />
          <Slider label="Pip opacity" value={crosshair.pipOpacity} min={0} max={1} step={0.05} onChange={(pipOpacity) => change({ pipOpacity })} />
          <div className="switch-row">
            <span>Pip border</span>
            <Toggle checked={crosshair.pipBorder} label="Pip border" onChange={(pipBorder) => change({ pipBorder })} />
          </div>
          <div className="switch-row">
            <span>
              Static gap <span className="faint small">(do not widen with spread)</span>
            </span>
            <Toggle checked={crosshair.pipGapStatic} label="Static gap" onChange={(pipGapStatic) => change({ pipGapStatic })} />
          </div>

          <h2>Dot</h2>
          <Slider label="Dot opacity" value={crosshair.dotOpacity} min={0} max={1} step={0.05} onChange={(dotOpacity) => change({ dotOpacity })} />
          <Slider label="Outline opacity" value={crosshair.dotOutlineOpacity} min={0} max={1} step={0.05} onChange={(dotOutlineOpacity) => change({ dotOutlineOpacity })} />

          <h2>Colour</h2>
          <div className="colour-row">
            <input
              type="color"
              aria-label="Crosshair colour"
              value={toHex(crosshair)}
              onChange={(e) => {
                const hex = e.target.value;
                change({
                  red: Number.parseInt(hex.slice(1, 3), 16),
                  green: Number.parseInt(hex.slice(3, 5), 16),
                  blue: Number.parseInt(hex.slice(5, 7), 16),
                });
              }}
            />
            {(["red", "green", "blue"] as const).map((channel) => (
              <label key={channel} className="rgb">
                <span>{channel[0].toUpperCase()}</span>
                <input
                  className="input num"
                  type="number"
                  min={0}
                  max={255}
                  value={crosshair[channel]}
                  aria-label={channel}
                  onChange={(e) => change({ [channel]: Math.min(255, Math.max(0, Math.round(Number(e.target.value) || 0))) })}
                />
              </label>
            ))}
            <Button size="sm" variant="ghost" onClick={() => setCrosshair(DEFAULT)}>
              Reset
            </Button>
          </div>
        </section>

        <section className="card">
          <div className="card-head">
            <h2>Preview</h2>
            <Segmented label="Background" value={scene} options={SCENES} onChange={setScene} />
          </div>
          <div className="xhair-previews">
            <Preview crosshair={crosshair} zoom={1} scene={scene} />
            <Preview crosshair={crosshair} zoom={4} scene={scene} />
          </div>
          <p className="faint small">
            Approximate preview at 1× and 4×. Per-hero crosshair settings made in the game's own menu can take precedence
            over these values.
          </p>

          <h2>Code</h2>
          <textarea className="input mono code-box" readOnly rows={3} value={code} aria-label="Crosshair code" onFocus={(e) => e.target.select()} />

          <h2>Presets</h2>
          <div className="preset-list">
            {allPresets.map((preset) => (
              <span key={preset.id} className="preset">
                <button type="button" onClick={() => setCrosshair(preset.crosshair)} title="Load this preset">
                  <span className="preset-dot" style={{ background: toHex(preset.crosshair) }} />
                  {preset.name}
                </button>
                {!preset.id.startsWith("builtin-") && (
                  <button type="button" className="preset-remove" aria-label={`Delete preset ${preset.name}`} onClick={() => savePresets(presets.filter((p) => p.id !== preset.id))}>
                    <Trash2 size={12} aria-hidden />
                  </button>
                )}
              </span>
            ))}
          </div>
          <form
            className="row"
            onSubmit={(e) => {
              e.preventDefault();
              const name = presetName.trim();
              if (!name) return;
              savePresets([...presets, { id: `preset-${Date.now().toString(36)}`, name, crosshair }]);
              setPresetName("");
              toast("success", `Preset "${name}" saved`);
            }}
          >
            <input className="input grow" placeholder="Name this crosshair…" value={presetName} maxLength={40} onChange={(e) => setPresetName(e.target.value)} />
            <Button type="submit" icon={<Save size={15} aria-hidden />} disabled={!presetName.trim()}>
              Save preset
            </Button>
          </form>
          {presets.length === 0 && <Badge>Your saved presets appear next to the built-in ones</Badge>}
        </section>
      </div>

      {pasting && (
        <Modal
          size="md"
          sticky
          title="Paste a crosshair code"
          onClose={() => setPasting(false)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setPasting(false)}>
                Cancel
              </Button>
              <Button variant="primary" busy={busy.parse} disabled={!pasted.trim()} onClick={() => void importCode()}>
                Import
              </Button>
            </>
          }
        >
          <p className="muted">
            Paste the console commands someone shared, for example{" "}
            <span className="mono">citadel_crosshair_pip_gap 2; citadel_crosshair_pip_width 3</span>.
          </p>
          <textarea className="input mono" rows={6} autoFocus value={pasted} onChange={(e) => setPasted(e.target.value)} placeholder="citadel_crosshair_…" />
        </Modal>
      )}
    </div>
  );
}
