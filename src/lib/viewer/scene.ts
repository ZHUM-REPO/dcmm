// A model and its movements as the core writes them for the window (`preview.rs`,
// `moves.rs`): numbers and pictures behind a description of them.

import type { SceneCloth } from "../cloth";

export interface SceneMesh {
  name: string;
  options: number[] | null;
  vertices: number;
  verticesAt: number;
  /** For each vertex the place whose pattern it shows; `null`: its own. */
  groundsAt: number | null;
  /** For each vertex the bones it moves with; `null`: none. */
  bonesAt: number | null;
  indices: number;
  indicesAt: number;
  /** `wears` is the material the model itself names for the part; a look can
   *  put another one (`material`) in its place. Parts are hidden by it. */
  parts: { material: number; wears: string; first: number; count: number; tint: [number, number, number, number] }[];
}

interface SceneChoice {
  name: string;
  options: { name: string; number: number; on: boolean }[];
}

export interface SceneMaterial {
  name: string;
  own: boolean;
  color: number | null;
  normal: number | null;
  occlusion: number | null;
  glow: number | null;
  tintMask: number | null;
  tint: [number, number, number];
  adjust: [number, number, number];
  average: [number, number, number];
  glowTint: [number, number, number];
  glowScale: number;
  glowColor: number;
  cut: number | null;
  blend: "solid" | "mix" | "add" | "glass";
  opacity: number;
  twoSided: boolean;
  unlit: boolean;
  paint: number;
}

export interface SceneInfo {
  name: string;
  own: boolean;
  triangles: number;
  /** From where to where it reaches in height. */
  span: [number, number];
  /** A pattern is the same on both sides. */
  mirrored: boolean;
  /** How many bones the model has. */
  bones: number;
  /** What of it hangs and swings. */
  cloth?: SceneCloth | null;
  meshes: SceneMesh[];
  choices: SceneChoice[];
  looks: [number, string][];
  look: number;
  materials: SceneMaterial[];
  /** `sheet`: a pattern lies flat on it, its middle at this place of the model
   *  and as wide as the last number says; 0: there is no room for a pattern. */
  pictures: { name: string; own: boolean; paint: boolean; sheet: [number, number, number, number] | null; width: number; height: number; channels: number; at: number }[];
  missing: string[];
}

export interface Scene {
  info: SceneInfo;
  bytes: ArrayBuffer;
  /** Where the vertices, triangles and pictures start in `bytes`. */
  data: number;
}

export function readScene(bytes: ArrayBuffer): Scene {
  const head = new Uint8Array(bytes, 0, 8);
  if (String.fromCharCode(...head.subarray(0, 4)) !== "DCM3") throw new Error("This is not a preview.");
  const length = new DataView(bytes).getUint32(4, true);
  const info = JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 8, length))) as SceneInfo;
  return { info, bytes, data: 8 + length };
}

/** An animation: for each frame and bone a matrix of three rows, which takes
 *  a vertex from where it was made to where it is then. */
export interface Motion {
  frames: number;
  bones: number;
  seconds: number;
  matrices: Float32Array;
}

export const MATRIX = 12;

export function readMotion(bytes: ArrayBuffer): Motion {
  const head = new DataView(bytes);
  if (bytes.byteLength < 16 || String.fromCharCode(...new Uint8Array(bytes, 0, 4)) !== "DCMA") throw new Error("This is not an animation.");
  const [frames, bones] = [head.getUint32(4, true), head.getUint32(8, true)];
  if (frames < 1 || bytes.byteLength !== 16 + frames * bones * MATRIX * 4) throw new Error("The animation is cut short.");
  return { frames, bones, seconds: head.getFloat32(12, true), matrices: new Float32Array(bytes, 16) };
}
