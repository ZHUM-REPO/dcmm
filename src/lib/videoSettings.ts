// Deadlock's video settings as its Settings screen shows them: the name on
// the screen and the choices behind each `setting.<name>` of video.txt.
//
// Read from the menu of the installed game (build 6942, 22 December 2026:
// panorama/layout/popups/popup_settings and its English texts). Names that
// are not here have no place in the menu; they are shown as they are.

import type { CommandChoice } from "./commandLibrary";

export interface VideoSetting {
  name: string;
  /** What the game's menu calls it. */
  label: string;
  /** Without choices: a switch for "toggle", else a number. */
  choices?: CommandChoice[];
  toggle?: true;
  /** What a number means. */
  hint?: string;
}

const choices = (...list: [value: string, label: string][]): CommandChoice[] => list.map(([value, label]) => ({ value, label }));
const LOW_TO_ULTRA = choices(["0", "Low"], ["1", "Med"], ["2", "High"], ["3", "Ultra"]);

/** In the order of the menu. */
export const VIDEO_SETTINGS: VideoSetting[] = [
  { name: "r_citadel_upscaling", label: "Upscaling technology", choices: choices(["0", "Stretch"], ["1", "FSR"], ["2", "FSR2 (TAA)"], ["3", "FSR3 (TAA)"], ["4", "NVIDIA DLSS"]) },
  { name: "mat_viewportscale", label: "Render quality", hint: "1 is the full resolution, 0.5 half of it" },
  { name: "r_citadel_dlss_settings_mode", label: "Scaling mode (DLSS)", choices: choices(["4", "1x (DLAA)"], ["3", "1.5x"], ["2", "1.7x"], ["1", "2x"], ["0", "Auto"]) },
  { name: "r_dlss_preset", label: "DLSS model", choices: choices(["6", "CNN"], ["10", "Transformer"]) },
  { name: "r_citadel_fsr_rcas_sharpness", label: "FSR sharpness", hint: "0 to 1" },
  { name: "r_citadel_fsr2_sharpness", label: "FSR sharpness (FSR2 and FSR3)", hint: "0 to 1" },
  { name: "r_citadel_antialiasing", label: "Anti-aliasing", choices: choices(["0", "None"], ["1", "FXAA"]) },
  { name: "r_citadel_shader_quality", label: "Shader detail", choices: choices(["0", "Low"], ["1", "Med"], ["2", "High"]) },
  { name: "r_citadel_ssao_quality", label: "Screen space AO", choices: choices(["0", "Off"], ["1", "Low"], ["2", "Med"], ["3", "High"], ["4", "Ultra"]) },
  { name: "r_citadel_shadow_quality", label: "Shadow quality", choices: LOW_TO_ULTRA },
  { name: "r_citadel_fog_quality", label: "Fog quality", choices: choices(["0", "Low"], ["1", "High"]) },
  { name: "r_texture_stream_mip_bias", label: "Texture quality", choices: choices(["2", "Low"], ["1", "Med"], ["0", "High"]) },
  { name: "r_post_bloom", label: "Post process bloom", toggle: true },
  { name: "r_effects_bloom", label: "Effects bloom", toggle: true },
  { name: "r_depth_of_field", label: "Depth of field", toggle: true },
  { name: "mat_vsync", label: "VSync", toggle: true },
  { name: "r_low_latency", label: "NVIDIA Reflex", choices: choices(["0", "Disabled"], ["1", "Enabled"], ["2", "Enabled + Boost"]) },
  { name: "fps_max", label: "In-game maximum FPS", hint: "frames per second; 0 is no limit" },
  { name: "r_fullscreen_gamma", label: "Full screen brightness", hint: "2.2 is the usual value, a lower one is brighter" },
  { name: "r_light_sensitivity_mode", label: "Reduce flashing effects", toggle: true },
];

const BY_NAME = new Map(VIDEO_SETTINGS.map((s, order) => [s.name, { ...s, order }]));

export const videoSetting = (name: string) => BY_NAME.get(name.toLowerCase());

/** The menu's own order first, then the names it does not have. */
export function byMenu<T extends { name: string }>(rows: T[]): T[] {
  const place = (row: T) => videoSetting(row.name)?.order ?? VIDEO_SETTINGS.length;
  return [...rows].sort((a, b) => place(a) - place(b));
}
