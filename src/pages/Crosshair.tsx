import { ClipboardPaste, Copy, Gamepad2, Save, Trash2, Undo2, Wand2 } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button, Modal, Notice, PageHead, Segmented, Toggle } from "../components/ui";
import { api, copyText } from "../lib/api";
import { BUILT_IN, complete, draw, followsWeapon, fromHex, GAME_DEFAULT, hex, type Preset, reach, WEAPONS } from "../lib/crosshair";
import { listed } from "../lib/format";
import { useAsync } from "../lib/hooks";
import { useStoredList } from "../lib/stored";
import type { Crosshair, CrosshairView } from "../lib/types";
import { useApp } from "../store/app";

type Scene = "night" | "day" | "brick" | "leaf";

const SCENES: { value: Scene; label: string }[] = [
  { value: "night", label: "Night" },
  { value: "day", label: "Daylight" },
  { value: "brick", label: "Brick" },
  { value: "leaf", label: "Foliage" },
];

type Weapon = keyof typeof WEAPONS;

/** The crosshair in its true size, or `large`: up to four times as large, as
 *  far as it fits. */
function Preview({ crosshair, large, scene, weapon }: { crosshair: Crosshair; large?: boolean; scene: Scene; weapon: Weapon }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const [zoom, setZoom] = useState(1);
  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const ratio = window.devicePixelRatio || 1;
    const size = canvas.clientWidth;
    const own = WEAPONS[weapon];
    const times = large ? Math.min(4, Math.max(1, Math.floor((size / 2 - 6) / reach(crosshair, own)))) : 1;
    canvas.width = Math.round(size * ratio);
    canvas.height = Math.round(size * ratio);
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    draw(ctx, size, crosshair, times, own);
    setZoom(times);
  }, [crosshair, large, weapon]);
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
  /** Opacities: from 0 to 1, shown in percent. */
  percent?: boolean;
  onChange: (value: number) => void;
}

function Slider({ label, value, min, max, percent, onChange }: SliderProps) {
  const times = percent ? 100 : 1;
  const set = (raw: string) => {
    const parsed = Number(raw);
    if (raw.trim() && Number.isFinite(parsed)) onChange(Math.min(max, Math.max(min, parsed / times)));
  };
  const shown = Math.round(value * times * 100) / 100;
  const limits = { min: min * times, max: max * times, step: 1, value: shown };
  return (
    <label className="slider-row">
      <span>{label}</span>
      <input type="range" {...limits} onChange={(e) => set(e.target.value)} />
      <span className="slider-value">
        <input className="input num" type="number" {...limits} onChange={(e) => set(e.target.value)} aria-label={`${label} value`} />
        <span className="faint small">{percent ? "%" : "px"}</span>
      </span>
    </label>
  );
}

function ColorRow({ label, rgb, onChange }: { label: string; rgb: [number, number, number]; onChange: (rgb: [number, number, number]) => void }) {
  const value = hex(...rgb);
  const [text, setText] = useState(value);
  useLayoutEffect(() => setText(value), [value]);
  const set = (next: string) => {
    setText(next);
    const read = fromHex(next);
    if (read) onChange(read);
  };
  return (
    <div className="color-row">
      <span>{label}</span>
      <input type="color" aria-label={label} value={value} onChange={(e) => set(e.target.value)} />
      <input className="input mono" value={text} maxLength={7} spellCheck={false} aria-label={`${label} code`} onChange={(e) => set(e.target.value)} onBlur={() => setText(value)} />
    </div>
  );
}

function SwitchRow({ label, hint, checked, disabled, onChange }: { label: string; hint: string; checked: boolean; disabled?: boolean; onChange: (on: boolean) => void }) {
  return (
    <div className="switch-row">
      <span>
        {label}
        <span className="faint small">{hint}</span>
      </span>
      <Toggle checked={checked} label={label} disabled={disabled} onChange={onChange} />
    </div>
  );
}

/** What became of the crosshair in the game. */
function InGame({ view, busy, onRemove }: { view: CrosshairView; busy: boolean; onRemove: () => void }) {
  const running = useApp((s) => s.gameRunning);
  const remove = (
    <Button size="sm" variant="ghost" icon={<Undo2 size={14} aria-hidden />} busy={busy} onClick={onRemove}>
      Take it out
    </Button>
  );
  if (view.problem) return <Notice tone="danger">{view.problem}</Notice>;
  if (!view.wanted) {
    if (view.waiting) return <Notice>Your former crosshair comes back when Deadlock is closed.</Notice>;
    if (view.old) {
      return (
        <Notice tone="warning" actions={remove}>
          An older DCMM put a crosshair into <span className="mono">autoexec.cfg</span>, and Deadlock no longer follows that. It is loaded here: press "Use in game" to put it into the game's own settings.
        </Notice>
      );
    }
    return null;
  }
  if (!view.file) {
    return (
      <Notice tone="warning" actions={remove}>
        Deadlock has not written its settings yet. Start it once and close it again; DCMM then puts your crosshair in before the next start.
      </Notice>
    );
  }
  const of = listed(view.heroes, 4);
  return (
    <Notice tone={view.waiting ? "info" : "success"} actions={remove}>
      {view.waiting ? (running ? "Deadlock is running. Your crosshair goes into the game when it is closed." : "Your crosshair goes into the game before the next start.") : "Your crosshair is in the game."}
      {view.changed && ' You changed it in the game since, and that stays. "Use in game" puts this one back.'}
      {view.heroes.length > 0 && ` ${of} ${view.heroes.length === 1 ? "has reticle settings of its own" : "have reticle settings of their own"} in the game, which go before it.`}
    </Notice>
  );
}

/** What was changed here and is not in the game yet. It stays while somebody
 *  looks at another page. */
let design: Crosshair | null = null;

export function CrosshairPage() {
  const game = useApp((s) => s.game);
  const running = useApp((s) => s.gameRunning);
  const busy = useApp((s) => s.busy);
  const run = useApp((s) => s.run);
  const toast = useApp((s) => s.toast);

  const [crosshair, setCrosshair] = useState<Crosshair>(design ?? GAME_DEFAULT);
  const [scene, setScene] = useState<Scene>("night");
  const [weapon, setWeapon] = useState<Weapon>("haze");
  const stored = useStoredList<Preset>("crosshairs", (p) => (typeof p.name === "string" && p.crosshair ? { ...p, crosshair: complete(p.crosshair) } : null));
  const presets = stored.list ?? [];
  const [presetName, setPresetName] = useState("");
  const [pasting, setPasting] = useState(false);
  const [pasted, setPasted] = useState("");
  const [code, setCode] = useState("");

  const state = useAsync(() => (game.found ? api.crosshairView() : Promise.resolve(null)), [game.found, running], "crosshair");
  const view = state.data;
  const { reload } = state;

  // The editor starts with what is in the game.
  const started = useRef(design !== null);
  useEffect(() => {
    const now = view && (view.wanted ?? view.old ?? view.game);
    if (!now || started.current) return;
    started.current = true;
    setCrosshair(now);
  }, [view]);

  // The game was closed: DCMM writes what waited a moment later.
  useEffect(() => {
    if (!view?.waiting || !view.file || view.problem || running) return;
    const timer = window.setTimeout(reload, 2500);
    return () => window.clearTimeout(timer);
  }, [view, running, reload]);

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

  const change = (patch: Partial<Crosshair>) => {
    started.current = true;
    design = { ...(design ?? crosshair), ...patch };
    setCrosshair(design);
  };
  /** Another one takes its place, and a click brings it back. */
  const load = (other: Crosshair, said: string) => {
    const before = crosshair;
    change(other);
    toast("success", said, { label: "Undo", run: () => change(before) });
  };

  const apply = async () => {
    const now = await run("crosshair", () => api.applyCrosshair(crosshair));
    if (!now) return;
    design = null;
    state.setData(now);
    toast("success", now.waiting ? (now.file ? "Saved. It goes into the game when Deadlock is closed." : "Saved for the game's first start.") : "Your crosshair is in the game.");
  };
  const remove = async () => {
    const now = await run("crosshair", () => api.removeCrosshair());
    if (!now) return;
    design = crosshair;
    state.setData(now);
    toast("success", now.waiting ? "Your former crosshair comes back when Deadlock is closed." : "Your former crosshair is back in the game.");
  };
  const importCode = async () => {
    const parsed = await run("parse", () => api.parseCrosshair(pasted));
    if (parsed) {
      load(parsed, "Crosshair loaded");
      setPasting(false);
      setPasted("");
    }
  };

  const allPresets = useMemo(() => [...BUILT_IN, ...presets], [presets]);

  return (
    <div className="page-inner">
      <PageHead
        title="Crosshairs"
        sub="Design a crosshair, and DCMM puts it into Deadlock's own reticle settings."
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
            {view?.game && (
              <Button icon={<Gamepad2 size={15} aria-hidden />} title="Load the crosshair the game has now" onClick={() => view.game && load(view.game, "The game's crosshair is loaded")}>
                Load the game's
              </Button>
            )}
            <Button variant="primary" icon={<Wand2 size={15} aria-hidden />} busy={busy.crosshair} disabled={!game.found} onClick={() => void apply()}>
              Use in game
            </Button>
          </>
        }
      />

      {!game.found && <Notice tone="warning">Set the game folder in Settings to use a crosshair in the game. You can still design and copy one.</Notice>}
      {state.error && <Notice tone="danger">{state.error}</Notice>}
      {view && <InGame view={view} busy={!!busy.crosshair} onRemove={() => void remove()} />}

      <div className="xhair-layout">
        <section className="card">
          <h2>Lines</h2>
          <Slider label="Width" value={crosshair.width} min={1} max={50} onChange={(width) => change({ width })} />
          <Slider label="Length" value={crosshair.height} min={1} max={50} onChange={(height) => change({ height })} />
          <Slider label="Gap" value={crosshair.gap} min={-40} max={50} onChange={(gap) => change({ gap })} />
          <Slider label="Opacity" value={crosshair.pipOpacity} min={0} max={1} percent onChange={(pipOpacity) => change({ pipOpacity })} />
          <Slider label="Border" value={crosshair.pipOutline} min={0} max={10} onChange={(pipOutline) => change({ pipOutline })} />
          <Slider label="Border gap" value={crosshair.pipOutlineGap} min={0} max={100} onChange={(pipOutlineGap) => change({ pipOutlineGap })} />
          <Slider label="Border opacity" value={crosshair.pipOutlineOpacity} min={0} max={1} percent onChange={(pipOutlineOpacity) => change({ pipOutlineOpacity })} />

          <h2>Dot</h2>
          <Slider label="Dot size" value={crosshair.dotSize} min={1} max={100} onChange={(dotSize) => change({ dotSize })} />
          <Slider label="Dot opacity" value={crosshair.dotOpacity} min={0} max={1} percent onChange={(dotOpacity) => change({ dotOpacity })} />
          <Slider label="Dot border" value={crosshair.dotOutline} min={0} max={10} onChange={(dotOutline) => change({ dotOutline })} />
          <Slider label="Dot border gap" value={crosshair.dotOutlineGap} min={0} max={100} onChange={(dotOutlineGap) => change({ dotOutlineGap })} />
          <Slider label="Dot border opacity" value={crosshair.dotOutlineOpacity} min={0} max={1} percent onChange={(dotOutlineOpacity) => change({ dotOutlineOpacity })} />

          <h2>Colors</h2>
          <ColorRow label="Color" rgb={[crosshair.red, crosshair.green, crosshair.blue]} onChange={([red, green, blue]) => change({ red, green, blue })} />
          <ColorRow label="Border color" rgb={[crosshair.outlineRed, crosshair.outlineGreen, crosshair.outlineBlue]} onChange={([outlineRed, outlineGreen, outlineBlue]) => change({ outlineRed, outlineGreen, outlineBlue })} />

          <h2>In the game</h2>
          <SwitchRow
            label="Lines move"
            hint="They spread as your aim does while you shoot, zoom or use an ability."
            checked={!crosshair.pipGapStatic}
            onChange={(on) => change({ pipGapStatic: !on })}
          />
          <SwitchRow
            label="Same gap for every hero"
            hint="Without the gap each hero's weapon adds. Only when the lines do not move."
            checked={crosshair.pipGapStatic && crosshair.pipGapCollapse}
            disabled={!crosshair.pipGapStatic}
            onChange={(pipGapCollapse) => change({ pipGapCollapse })}
          />
          <SwitchRow
            label="Heroes keep their own reticle"
            hint="Some, like Victor and Vyper, have one of a special shape. Off: they show this one too."
            checked={crosshair.themed}
            onChange={(themed) => change({ themed })}
          />
        </section>

        <section className="card">
          <div className="card-head">
            <h2>Preview</h2>
            <Segmented label="Background" value={scene} options={SCENES} onChange={setScene} />
          </div>
          <div className="xhair-previews">
            <Preview crosshair={crosshair} scene={scene} weapon={weapon} />
            <Preview crosshair={crosshair} large scene={scene} weapon={weapon} />
          </div>
          {followsWeapon(crosshair) && (
            <div className="switch-row">
              <span>
                Weapon
                <span className="faint small">Every hero's weapon adds a gap of its own: Haze's a small one, Abrams' a wide one.</span>
              </span>
              <Segmented
                label="Weapon"
                value={weapon}
                options={[
                  { value: "haze", label: "Haze" },
                  { value: "abrams", label: "Abrams" },
                ]}
                onChange={setWeapon}
              />
            </div>
          )}

          <h2>Code</h2>
          <textarea className="input mono code-box" readOnly rows={4} value={code} aria-label="Crosshair code" onFocus={(e) => e.target.select()} />
          <p className="faint small">For friends: they paste it here, or in Deadlock's settings with "Paste &amp; apply code" under Reticle.</p>

          <h2>Presets</h2>
          <div className="preset-list">
            {allPresets.map((preset) => (
              <span key={preset.id} className="preset">
                <button type="button" onClick={() => load(preset.crosshair, `"${preset.name}" is loaded`)} title="Load this preset">
                  <span className="preset-dot" style={{ background: hex(preset.crosshair.red, preset.crosshair.green, preset.crosshair.blue) }} />
                  {preset.name}
                </button>
                {!preset.id.startsWith("builtin-") && (
                  <button type="button" className="preset-remove" aria-label={`Delete preset ${preset.name}`} onClick={() => void stored.save(presets.filter((p) => p.id !== preset.id))}>
                    <Trash2 size={12} aria-hidden />
                  </button>
                )}
              </span>
            ))}
          </div>
          <form
            className="row preset-new"
            onSubmit={(e) => {
              e.preventDefault();
              const name = presetName.trim();
              if (!name) return;
              void stored.save([...presets, { id: `preset-${Date.now().toString(36)}`, name, crosshair }]).then((done) => {
                if (!done) return;
                setPresetName("");
                toast("success", `Preset "${name}" saved`);
              });
            }}
          >
            <input className="input grow" placeholder="Name this crosshair…" value={presetName} maxLength={40} onChange={(e) => setPresetName(e.target.value)} />
            <Button type="submit" icon={<Save size={15} aria-hidden />} disabled={!stored.list || !presetName.trim()}>
              Save preset
            </Button>
          </form>
          {stored.error ? (
            <p className="small warning-text" role="alert">
              Your saved presets could not be read: {stored.error}{" "}
              <Button size="sm" variant="ghost" onClick={stored.reload}>
                Try again
              </Button>
            </p>
          ) : (
            presets.length === 0 && <p className="faint small">Your saved presets appear next to the built-in ones.</p>
          )}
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
                Load it
              </Button>
            </>
          }
        >
          <p className="muted">
            A code from Deadlock's reticle settings, which begins with <span className="mono">DL.</span>, or an older one of console commands, such as{" "}
            <span className="mono">citadel_crosshair_pip_gap 2; citadel_crosshair_pip_width 3</span>.
          </p>
          <textarea className="input mono" rows={6} autoFocus value={pasted} onChange={(e) => setPasted(e.target.value)} placeholder="DL.…" aria-label="Code to load" />
        </Modal>
      )}
    </div>
  );
}
