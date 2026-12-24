// Performance configs hold console names like "r_citadel_shadow_quality".
// They are shown in groups, so a list of two hundred can be read.

export interface PerfGroup {
  id: string;
  label: string;
  test: RegExp;
  /** Said above the group; its settings are off until they are ticked. */
  care?: string;
}

/** The first group whose words are in the name takes it. */
export const PERF_GROUPS: PerfGroup[] = [
  {
    id: "view",
    label: "Camera and what you see",
    test: /fov|camera|outline|glow|wireframe|fullbright|fog|viewmodel|thirdperson|visib|occlu|drawothermodels|drawworld|xray|silhouette/,
    care: "These change what you can see of a match. Others can take that for cheating, so they are off until you tick them.",
  },
  { id: "frames", label: "Frame rate", test: /^fps_|vsync|frame|low_?latency|refresh/ },
  { id: "shadows", label: "Shadows", test: /shadow|csm/ },
  { id: "light", label: "Lighting", test: /light|ssao|_ao|ao_|^lb_|ambient|volumetric|probe|cubemap|bloom|exposure|tonemap|reflect/ },
  { id: "effects", label: "Particles and effects", test: /particle|effect|_fx|fx_|beam|blood|gib|trail|decal|impact/ },
  { id: "physics", label: "Physics", test: /ragdoll|cloth|phys|jiggle|rope|softbody|^ik_|_ik_/ },
  { id: "detail", label: "Textures and detail", test: /textur|mip|lod|aniso|detail|grass|foliage|distance|cull|skybox|resolution|upscal|fsr|msaa|_aa|quality/ },
  { id: "menus", label: "Menus and HUD", test: /panorama|hud|^ui_|_ui_|dashboard|minimap|chat/ },
  { id: "sound", label: "Sound", test: /^snd|^voice|sound|audio|^sos_|music/ },
  { id: "network", label: "Network", test: /^cl_(interp|update|cmd|tick|pred|lag|poll|async)|^rate$|^net|^sv_|^cq_|lagcomp|packet/ },
  { id: "engine", label: "Threads and memory", test: /thread|parallel|queue|cache|memory|preload|pool|stream|async|batch/ },
];
const OTHER: PerfGroup = { id: "other", label: "Everything else", test: /./ };

export const groupOf = (name: string): PerfGroup => PERF_GROUPS.find((g) => g.test.test(name.toLowerCase())) ?? OTHER;

/** Rows by group, in the order above, without empty groups. */
export function grouped<T extends { name: string }>(rows: T[]): { group: PerfGroup; rows: T[] }[] {
  return [...PERF_GROUPS, OTHER].map((group) => ({ group, rows: rows.filter((r) => groupOf(r.name) === group) })).filter((g) => g.rows.length > 0);
}
