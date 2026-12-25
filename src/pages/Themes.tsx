import { Check, ClipboardPaste, Copy, Pencil, Plus, Trash2 } from "lucide-react";
import { useState, type CSSProperties } from "react";
import { BackdropSettings } from "../components/Backdrop";
import { Badge, Button, Modal, Notice, PageHead, Segmented } from "../components/ui";
import { copyText } from "../lib/api";
import {
  BUILT_IN_THEMES,
  contrast,
  DEFAULT_THEME,
  isHexColor,
  parseTheme,
  themeVariables,
  type Theme,
  type ThemeFont,
} from "../lib/themes";
import { useApp } from "../store/app";

const FONTS: { value: ThemeFont; label: string }[] = [
  { value: "sans", label: "Sans" },
  { value: "system", label: "System" },
  { value: "condensed", label: "Condensed" },
  { value: "serif", label: "Serif" },
  { value: "mono", label: "Monospace" },
];

const BLANK: Theme = {
  id: "",
  name: "My theme",
  mode: "dark",
  bg: "#101216",
  surface: "#181b21",
  text: "#eceff4",
  accent: "#7cc4ff",
  radius: 10,
  font: "system",
};

/** A miniature of the interface drawn with a theme's own variables. */
function Miniature({ theme }: { theme: Theme }) {
  return (
    <div className="theme-mini" style={themeVariables(theme) as CSSProperties}>
      <div className="mini-side">
        <span className="mini-logo" />
        <span className="mini-nav active" />
        <span className="mini-nav" />
        <span className="mini-nav" />
        <span className="mini-launch" />
      </div>
      <div className="mini-main">
        <span className="mini-title">Aa</span>
        <div className="mini-cards">
          <span />
          <span />
          <span />
        </div>
        <div className="mini-row">
          <span className="mini-line" />
          <span className="mini-toggle" />
        </div>
        <div className="mini-row">
          <span className="mini-line short" />
          <span className="mini-toggle off" />
        </div>
      </div>
    </div>
  );
}

interface ColorFieldProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
}

function ColorField({ label, value, onChange }: ColorFieldProps) {
  const [text, setText] = useState(value);
  // Keep the text box in step when the picker (or a preset) changes the value.
  if (isHexColor(text) && text.toLowerCase() !== value.toLowerCase()) setText(value);
  return (
    <label className="color-field">
      <span>{label}</span>
      <input type="color" value={value} aria-label={`${label} color`} onChange={(e) => { setText(e.target.value); onChange(e.target.value); }} />
      <input
        className="input mono"
        value={text}
        maxLength={7}
        aria-label={`${label} hex value`}
        onChange={(e) => {
          const next = e.target.value.trim();
          setText(next);
          if (isHexColor(next)) onChange(next.toLowerCase());
        }}
      />
    </label>
  );
}

export function Themes() {
  const activeId = useApp((s) => s.settings.theme);
  const custom = useApp((s) => s.customThemes);
  const saveSettings = useApp((s) => s.saveSettings);
  const setCustomThemes = useApp((s) => s.setCustomThemes);
  const toast = useApp((s) => s.toast);
  const ask = useApp((s) => s.ask);

  const [draft, setDraft] = useState<Theme | null>(null);
  const [importing, setImporting] = useState(false);
  const [json, setJson] = useState("");

  const edit = (patch: Partial<Theme>) => setDraft((d) => (d ? { ...d, ...patch } : d));

  const saveDraft = async () => {
    if (!draft) return;
    const name = draft.name.trim() || "My theme";
    const id = draft.id || `custom-${Date.now().toString(36)}`;
    const theme: Theme = { ...draft, id, name };
    await setCustomThemes([...custom.filter((t) => t.id !== id), theme]);
    await saveSettings({ theme: id });
    setDraft(null);
    toast("success", `Theme "${name}" saved and applied`);
  };

  const remove = async (theme: Theme) => {
    const ok = await ask({ title: `Delete theme "${theme.name}"?`, message: "This cannot be undone.", confirmLabel: "Delete", danger: true });
    if (!ok) return;
    if (activeId === theme.id) await saveSettings({ theme: DEFAULT_THEME.id });
    await setCustomThemes(custom.filter((t) => t.id !== theme.id));
  };

  const importJson = async () => {
    let parsed: unknown;
    try {
      parsed = JSON.parse(json);
    } catch {
      toast("error", "That is not valid JSON.");
      return;
    }
    const theme = parseTheme(parsed);
    if (!theme) {
      toast("error", "That JSON is not a DCMM theme (it needs name, bg, surface, text and accent colors).");
      return;
    }
    const unique = { ...theme, id: `custom-${Date.now().toString(36)}` };
    await setCustomThemes([...custom, unique]);
    setImporting(false);
    setJson("");
    toast("success", `Theme "${unique.name}" imported`);
  };

  const card = (theme: Theme) => {
    const active = theme.id === activeId;
    return (
      <div key={theme.id} className={`theme-card${active ? " active" : ""}`}>
        <button type="button" className="theme-pick" aria-pressed={active} onClick={() => void saveSettings({ theme: theme.id })}>
          <Miniature theme={theme} />
          <span className="theme-name">
            {theme.name}
            {active && (
              <Badge tone="accent">
                <Check size={11} aria-hidden /> Active
              </Badge>
            )}
          </span>
          <span className="theme-swatches" aria-hidden>
            {[theme.bg, theme.surface, theme.text, theme.accent].map((c, i) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: two colors of a theme can be the same
              <span key={`${c}-${i}`} style={{ background: c }} />
            ))}
          </span>
        </button>
        <div className="theme-actions">
          <button
            type="button"
            className="mini"
            title="Copy as JSON"
            aria-label={`Copy ${theme.name} as JSON`}
            onClick={async () => {
              const { builtIn: _builtIn, ...plain } = theme;
              const ok = await copyText(JSON.stringify(plain, null, 2));
              toast(ok ? "success" : "error", ok ? "Theme JSON copied" : "Could not copy to the clipboard");
            }}
          >
            <Copy size={13} aria-hidden />
          </button>
          <button
            type="button"
            className="mini"
            title={theme.builtIn ? "Use as a starting point" : "Edit"}
            aria-label={theme.builtIn ? `Customise ${theme.name}` : `Edit ${theme.name}`}
            onClick={() => setDraft(theme.builtIn ? { ...theme, id: "", builtIn: undefined, name: `${theme.name} (custom)` } : theme)}
          >
            <Pencil size={13} aria-hidden />
          </button>
          {!theme.builtIn && (
            <button type="button" className="mini danger" title="Delete" aria-label={`Delete ${theme.name}`} onClick={() => void remove(theme)}>
              <Trash2 size={13} aria-hidden />
            </button>
          )}
        </div>
      </div>
    );
  };

  const readable = draft ? contrast(draft.text, draft.bg) : 21;
  const accentVisible = draft ? contrast(draft.accent, draft.surface) : 21;

  return (
    <div className="page-inner">
      <PageHead
        title="Themes"
        sub="Pick a look, tweak one, or build your own from four colors."
        actions={
          <>
            <Button icon={<ClipboardPaste size={15} aria-hidden />} onClick={() => setImporting(true)}>
              Import JSON
            </Button>
            <Button variant="primary" icon={<Plus size={15} aria-hidden />} onClick={() => setDraft({ ...BLANK })}>
              Create theme
            </Button>
          </>
        }
      />

      <div className="theme-grid">{BUILT_IN_THEMES.map(card)}</div>

      <section>
        <h2>Your themes</h2>
        {custom.length === 0 ? (
          <p className="muted">None yet. Create one, or press the pencil on a built-in theme to start from it.</p>
        ) : (
          <div className="theme-grid">{custom.map(card)}</div>
        )}
      </section>

      <BackdropSettings />

      {draft && (
        <Modal
          size="lg"
          sticky
          title={draft.id ? `Edit "${draft.name}"` : "Create a theme"}
          onClose={() => setDraft(null)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setDraft(null)}>
                Cancel
              </Button>
              <Button variant="primary" onClick={() => void saveDraft()}>
                Save and apply
              </Button>
            </>
          }
        >
          <div className="builder">
            <div className="col">
              <label className="field">
                <span className="field-label">Name</span>
                <input className="input" value={draft.name} maxLength={40} onChange={(e) => edit({ name: e.target.value })} />
              </label>
              <div className="switch-row">
                <span>Base</span>
                <Segmented
                  label="Base"
                  value={draft.mode}
                  options={[
                    { value: "dark", label: "Dark" },
                    { value: "light", label: "Light" },
                  ]}
                  onChange={(mode) => edit({ mode })}
                />
              </div>
              <ColorField label="Background" value={draft.bg} onChange={(bg) => edit({ bg })} />
              <ColorField label="Surface" value={draft.surface} onChange={(surface) => edit({ surface })} />
              <ColorField label="Text" value={draft.text} onChange={(text) => edit({ text })} />
              <ColorField label="Accent" value={draft.accent} onChange={(accent) => edit({ accent })} />
              <label className="slider-row">
                <span>Corners</span>
                <input type="range" min={0} max={20} step={1} value={draft.radius} onChange={(e) => edit({ radius: Number(e.target.value) })} />
                <span className="faint num">{draft.radius}px</span>
              </label>
              <div className="switch-row">
                <span>Font</span>
                <Segmented label="Font" value={draft.font} options={FONTS} onChange={(font) => edit({ font })} />
              </div>
              {readable < 4.5 && (
                <Notice tone="warning">Text on this background has low contrast ({readable.toFixed(1)}:1). Aim for 4.5:1 or more.</Notice>
              )}
              {accentVisible < 2.5 && (
                <Notice tone="warning">The accent is hard to tell apart from the surface color ({accentVisible.toFixed(1)}:1).</Notice>
              )}
            </div>
            <div className="builder-preview" style={themeVariables(draft) as CSSProperties}>
              <div className="preview-window">
                <div className="row">
                  <strong className="preview-title">Preview</strong>
                  <span className="grow" />
                  <span className="badge badge-accent">Update</span>
                  <span className="badge badge-muted">Skin</span>
                </div>
                <p>Body text on the window background.</p>
                <div className="preview-card">
                  <strong>A card</strong>
                  <span className="muted">Secondary text on a surface.</span>
                  <div className="row">
                    <span className="btn btn-primary btn-sm">Primary</span>
                    <span className="btn btn-sm">Default</span>
                    <span className="toggle on">
                      <span className="toggle-knob" />
                    </span>
                  </div>
                </div>
                <input className="input" readOnly value="An input field" aria-label="Preview input" />
              </div>
            </div>
          </div>
        </Modal>
      )}

      {importing && (
        <Modal
          size="md"
          sticky
          title="Import a theme"
          onClose={() => setImporting(false)}
          footer={
            <>
              <Button variant="ghost" onClick={() => setImporting(false)}>
                Cancel
              </Button>
              <Button variant="primary" disabled={!json.trim()} onClick={() => void importJson()}>
                Import
              </Button>
            </>
          }
        >
          <p className="muted">Paste theme JSON copied from DCMM (the copy button on any theme).</p>
          <textarea className="input mono" rows={10} autoFocus value={json} onChange={(e) => setJson(e.target.value)} placeholder='{ "name": "…", "bg": "#101216", … }' />
        </Modal>
      )}
    </div>
  );
}
