// Themes: a handful of colors from which every CSS variable is derived.

/** "system": text in the system UI font, headings condensed. "sans": the
 *  system UI font for both. */
export type ThemeFont = "sans" | "system" | "condensed" | "serif" | "mono";

export interface Theme {
  id: string;
  name: string;
  mode: "dark" | "light";
  /** Window background. */
  bg: string;
  /** Cards, sidebar, inputs. */
  surface: string;
  text: string;
  accent: string;
  /** Background of the selected sidebar entry; the accent when left out. */
  highlight?: string;
  /** Corner radius in px. */
  radius: number;
  font: ThemeFont;
  builtIn?: boolean;
}

export const BUILT_IN_THEMES: Theme[] = [
  { id: "nocturne", name: "Nocturne", mode: "dark", bg: "#171928", surface: "#21263c", text: "#eceefb", accent: "#98a7fc", highlight: "#c5effd", radius: 8, font: "sans", builtIn: true },
  { id: "vellum", name: "Vellum", mode: "dark", bg: "#0c0c0b", surface: "#141413", text: "#f4f2ec", accent: "#ead9ad", radius: 10, font: "sans", builtIn: true },
  { id: "ember", name: "Ember", mode: "dark", bg: "#12100d", surface: "#1b1814", text: "#f3ebdf", accent: "#f0a445", radius: 10, font: "system", builtIn: true },
  { id: "midnight", name: "Midnight Rail", mode: "dark", bg: "#0b1017", surface: "#121a25", text: "#e6edf5", accent: "#4cc2ff", radius: 10, font: "system", builtIn: true },
  { id: "patina", name: "Patina", mode: "dark", bg: "#0c1311", surface: "#13201b", text: "#e3efe9", accent: "#5fd0a5", radius: 12, font: "system", builtIn: true },
  { id: "oxblood", name: "Oxblood", mode: "dark", bg: "#130b0c", surface: "#1e1113", text: "#f4e6e4", accent: "#ff6b61", radius: 8, font: "system", builtIn: true },
  { id: "amethyst", name: "Amethyst Hour", mode: "dark", bg: "#110d17", surface: "#1a1425", text: "#ece6f6", accent: "#b28cff", radius: 14, font: "system", builtIn: true },
  { id: "sodium", name: "Sodium Lamp", mode: "dark", bg: "#14120b", surface: "#1e1b11", text: "#f5efd6", accent: "#ffd23f", radius: 4, font: "condensed", builtIn: true },
  { id: "void", name: "Void (OLED)", mode: "dark", bg: "#000000", surface: "#0a0a0a", text: "#f2f2f2", accent: "#2dd4bf", radius: 10, font: "system", builtIn: true },
  { id: "newsprint", name: "Newsprint", mode: "light", bg: "#efeadf", surface: "#faf7f0", text: "#2a241c", accent: "#b3541e", radius: 8, font: "serif", builtIn: true },
];

export const DEFAULT_THEME = BUILT_IN_THEMES[0];

const FONT_STACKS: Record<ThemeFont, string> = {
  sans: '"Geist Variable", Inter, "Segoe UI Variable Text", "Segoe UI", system-ui, -apple-system, "Noto Sans", Roboto, Ubuntu, sans-serif',
  system: '"Segoe UI Variable Text", "Segoe UI", system-ui, -apple-system, "Noto Sans", Roboto, Ubuntu, sans-serif',
  condensed: 'Bahnschrift, "DIN Alternate", "Roboto Condensed", "Arial Narrow", system-ui, sans-serif',
  serif: 'Georgia, "Iowan Old Style", "Palatino Linotype", "Times New Roman", serif',
  mono: '"Cascadia Code", "JetBrains Mono", Consolas, "DejaVu Sans Mono", monospace',
};

type Rgb = [number, number, number];

export function isHexColor(value: string): boolean {
  return /^#[0-9a-fA-F]{6}$/.test(value);
}

function parse(hex: string): Rgb {
  const clean = isHexColor(hex) ? hex : "#000000";
  return [1, 3, 5].map((i) => Number.parseInt(clean.slice(i, i + 2), 16)) as Rgb;
}

function toHex([r, g, b]: Rgb): string {
  return `#${[r, g, b].map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0")).join("")}`;
}

/** Mixes `amount` (0..1) of `b` into `a`. */
export function mix(a: string, b: string, amount: number): string {
  const [x, y] = [parse(a), parse(b)];
  return toHex(x.map((v, i) => v + (y[i] - v) * amount) as Rgb);
}

function luminance(hex: string): number {
  const [r, g, b] = parse(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG contrast ratio between two colors (1..21). */
export function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/** `color`, pulled towards `strong` only as far as it takes to read it on every
 *  one of `on`. WCAG asks for 4.5 to 1 for text of a normal size. */
function legible(color: string, strong: string, on: string[], least = 4.5): string {
  for (let step = 0; step < 25; step++) {
    const tried = mix(color, strong, step / 25);
    if (on.every((under) => contrast(tried, under) >= least)) return tried;
  }
  return strong;
}

/** Black or white letters for a surface of this color. */
function inkOn(color: string): string {
  return contrast(color, "#14100b") >= contrast(color, "#ffffff") ? "#14100b" : "#ffffff";
}

/** `color`, as dark as it has to be for white letters. */
function solid(color: string): string {
  let dark = color;
  for (let step = 1; contrast(dark, "#ffffff") < 4.5 && step < 20; step++) dark = mix(color, "#000000", step / 20);
  return dark;
}

function rgba(hex: string, alpha: number): string {
  const [r, g, b] = parse(hex);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

/** Every CSS custom property the stylesheets use, for one theme. */
export function themeVariables(theme: Theme): Record<string, string> {
  const dark = theme.mode === "dark";
  const { bg, surface, text, accent } = theme;
  const onAccent = inkOn(accent);
  const radius = Math.min(24, Math.max(0, theme.radius));
  const highlight = theme.highlight && isHexColor(theme.highlight) ? theme.highlight : accent;
  const onHighlight = contrast(highlight, "#14100b") >= contrast(highlight, "#ffffff") ? "#10131f" : "#ffffff";
  const surface2 = mix(surface, text, dark ? 0.06 : 0.05);
  // What text stands on. The quiet kinds of text still have to be readable
  // there, whatever four colors somebody builds a theme from.
  const under = [bg, surface, surface2];
  // A color that says something is also written on a thin wash of itself.
  const wash = dark ? 0.14 : 0.12;
  const signal = (color: string) => legible(color, dark ? "#ffffff" : "#000000", [...under, mix(surface, color, wash), mix(surface2, color, wash)]);
  const danger = signal(dark ? "#f0705f" : "#bf3b28");
  const success = signal(dark ? "#6ccb7b" : "#2c8a45");
  const warning = signal(dark ? "#e6b84a" : "#9c6a00");
  return {
    "--bg": bg,
    "--surface": surface,
    "--surface-2": surface2,
    "--surface-3": mix(surface, text, dark ? 0.11 : 0.09),
    "--border": mix(surface, text, dark ? 0.13 : 0.16),
    "--border-strong": mix(surface, text, dark ? 0.26 : 0.3),
    "--text": text,
    "--text-muted": legible(mix(text, bg, 0.36), text, under, 6),
    "--text-faint": legible(mix(text, bg, 0.58), text, under),
    "--accent": accent,
    "--accent-text": legible(accent, text, [...under, mix(surface, accent, wash), mix(surface2, accent, wash)]),
    "--accent-hover": mix(accent, dark ? "#ffffff" : "#000000", 0.14),
    "--accent-soft": rgba(accent, wash),
    "--accent-line": rgba(accent, 0.45),
    "--on-accent": onAccent,
    "--nav-active": highlight,
    "--on-nav-active": onHighlight,
    "--danger": danger,
    // Behind white letters.
    "--danger-solid": solid(danger),
    "--danger-soft": dark ? "rgba(240, 112, 95, 0.14)" : "rgba(191, 59, 40, 0.1)",
    "--success": success,
    "--on-success": inkOn(success),
    "--success-soft": dark ? "rgba(108, 203, 123, 0.14)" : "rgba(44, 138, 69, 0.1)",
    "--warning": warning,
    "--on-warning": inkOn(warning),
    "--warning-soft": dark ? "rgba(230, 184, 74, 0.14)" : "rgba(156, 106, 0, 0.1)",
    "--info": signal(dark ? "#63b0ec" : "#1f6fb5"),
    "--shadow": dark ? "0 12px 34px rgba(0, 0, 0, 0.5)" : "0 12px 30px rgba(40, 28, 12, 0.16)",
    "--overlay": dark ? "rgba(4, 3, 2, 0.66)" : "rgba(40, 32, 20, 0.38)",
    "--radius": `${radius}px`,
    "--radius-sm": `${Math.round(radius * 0.6)}px`,
    "--font-ui": FONT_STACKS[theme.font],
    "--font-display": theme.font === "system" ? FONT_STACKS.condensed : FONT_STACKS[theme.font],
    "--font-mono": FONT_STACKS.mono,
    "--font-brand": '"Fraunces Variable", Georgia, "Times New Roman", serif',
  };
}

export function applyTheme(theme: Theme, target: HTMLElement = document.documentElement) {
  for (const [name, value] of Object.entries(themeVariables(theme))) {
    target.style.setProperty(name, value);
  }
  target.style.colorScheme = theme.mode;
  target.dataset.themeMode = theme.mode;
}

export function findTheme(id: string, custom: Theme[]): Theme {
  return [...BUILT_IN_THEMES, ...custom].find((t) => t.id === id) ?? DEFAULT_THEME;
}

/** Validates a theme coming from storage or pasted JSON. */
export function parseTheme(raw: unknown): Theme | null {
  if (!raw || typeof raw !== "object") return null;
  const t = raw as Record<string, unknown>;
  const colors = [t.bg, t.surface, t.text, t.accent];
  if (!colors.every((c) => typeof c === "string" && isHexColor(c))) return null;
  const name = typeof t.name === "string" ? t.name.trim().slice(0, 40) : "";
  if (!name) return null;
  const fonts: ThemeFont[] = ["sans", "system", "condensed", "serif", "mono"];
  return {
    id: typeof t.id === "string" && /^[a-z0-9-]{1,48}$/.test(t.id) ? t.id : `custom-${Date.now().toString(36)}`,
    name,
    mode: t.mode === "light" ? "light" : "dark",
    bg: t.bg as string,
    surface: t.surface as string,
    text: t.text as string,
    accent: t.accent as string,
    radius: typeof t.radius === "number" && Number.isFinite(t.radius) ? Math.min(24, Math.max(0, Math.round(t.radius))) : 10,
    font: fonts.includes(t.font as ThemeFont) ? (t.font as ThemeFont) : "system",
    ...(typeof t.highlight === "string" && isHexColor(t.highlight) ? { highlight: t.highlight } : {}),
  };
}
