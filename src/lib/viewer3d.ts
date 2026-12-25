// Draws a model for the 3D preview with WebGL 2. The scene comes from the
// backend (crates/dcmm-core/src/preview.rs) as one block of bytes: "DCM3",
// the length of a JSON description, the description, then vertices,
// triangles and pictures. Nothing is drawn while nothing changes.

import { distance, hexOf, mainOf, PAINTER, painterValues, rgbOf, setPainter, toLight, toScreen, type Recolor } from "./recolor";
import { Swing, type SceneCloth } from "./cloth";
import { Painter } from "./effects/paint";
import { Player, type Effects } from "./effects/player";

interface SceneMesh {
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

interface SceneMaterial {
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

const MATRIX = 12;

export function readMotion(bytes: ArrayBuffer): Motion {
  const head = new DataView(bytes);
  if (bytes.byteLength < 16 || String.fromCharCode(...new Uint8Array(bytes, 0, 4)) !== "DCMA") throw new Error("This is not an animation.");
  const [frames, bones] = [head.getUint32(4, true), head.getUint32(8, true)];
  if (frames < 1 || bytes.byteLength !== 16 + frames * bones * MATRIX * 4) throw new Error("The animation is cut short.");
  return { frames, bones, seconds: head.getFloat32(12, true), matrices: new Float32Array(bytes, 16) };
}

const VERTEX_BYTES = 28;
const BONE_BYTES = 12;

export type Light = "studio" | "day" | "dark";

/** Direction, color and strength of the lights; the sky lights from above, the
 *  ground from below. `page` is the backdrop as `preview.css` has it: the color
 *  in the middle, the one further out and where that is, the one in the corners. */
const LIGHTS: Record<Light, { key: number[]; color: number[]; sky: number[]; ground: number[]; rim: number[]; page: [string, string, number, string] }> = {
  studio: { key: [0.6, 0.45, 0.66], color: [2.9, 2.75, 2.6], sky: [1.35, 1.42, 1.55], ground: [0.72, 0.67, 0.65], rim: [0.75, 0.82, 0.95], page: ["#5a6076", "#343949", 0.55, "#1d2029"] },
  day: { key: [0.45, -0.5, 0.74], color: [3.9, 3.7, 3.3], sky: [1.5, 1.7, 2.0], ground: [0.85, 0.8, 0.7], rim: [0.35, 0.4, 0.45], page: ["#a3b0c2", "#6f7c90", 0.6, "#454f60"] },
  dark: { key: [-0.35, 0.6, 0.72], color: [1.5, 1.55, 1.9], sky: [0.36, 0.42, 0.62], ground: [0.2, 0.17, 0.19], rim: [1.3, 0.95, 0.7], page: ["#2f3242", "#181a23", 0.6, "#0c0d12"] },
};

const VERTEX = `#version 300 es
layout(location=0) in vec3 aPlace;
layout(location=1) in vec3 aFacing;
layout(location=2) in vec2 aTexture;
layout(location=3) in vec4 aPaint;
layout(location=4) in vec3 aGround;
layout(location=5) in uvec4 aBones;
layout(location=6) in vec4 aShares;
uniform mat4 uView;
// The matrices of the bones as they are now, a row in each pixel.
uniform highp sampler2D uBones;
uniform bool uMoved;
out vec3 vPlace;
out vec3 vGround;
out vec3 vFacing;
out vec2 vTexture;
out vec4 vPaint;
void main() {
  vPlace = aPlace;
  vFacing = aFacing;
  if (uMoved) {
    vec4 x = vec4(0.0), y = vec4(0.0), z = vec4(0.0);
    for (int i = 0; i < 4; i++) {
      int bone = int(aBones[i]);
      x += texelFetch(uBones, ivec2(0, bone), 0) * aShares[i];
      y += texelFetch(uBones, ivec2(1, bone), 0) * aShares[i];
      z += texelFetch(uBones, ivec2(2, bone), 0) * aShares[i];
    }
    vec4 place = vec4(aPlace, 1.0);
    vPlace = vec3(dot(x, place), dot(y, place), dot(z, place));
    vFacing = vec3(dot(x.xyz, aFacing), dot(y.xyz, aFacing), dot(z.xyz, aFacing));
  }
  vGround = aGround;
  vTexture = aTexture;
  vPaint = aPaint;
  gl_Position = uView * vec4(vPlace, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
in vec3 vPlace;
in vec3 vGround;
in vec3 vFacing;
in vec2 vTexture;
in vec4 vPaint;
uniform sampler2D uColor, uNormal, uOcclusion, uGlow, uTintMask;
uniform bool uHasNormal, uUnlit, uSolid, uGlass;
uniform vec3 uEye, uTint, uAdjust, uAverage, uGlowTint;
uniform vec3 uKey, uKeyColor, uSky, uGround, uRim;
uniform vec4 uPart;
uniform float uGlowScale, uGlowColor, uCut, uOpacity, uPaint;
// What is drawn: 0 the model, 1 the plain colors of its textures, 2 a number
// for each of its parts, 3 the model with one change of color lit up, 5 only
// how far away it is.
uniform int uDraw, uNumber;
// The part pointed at: 1 it is lit up, 2 it is hidden and drawn as a shade,
// 3 what is in front of it lets it shine through.
uniform int uMark;
uniform vec3 uMarkColor;
// Where patterns lie: on the model, or flat on the texture (see SceneInfo).
uniform bool uMirrored;
uniform vec4 uSheet;
out vec4 result;
${PAINTER}
vec3 ground() {
  if (uSheet.w > 0.0) {
    vec2 at = (fract(vTexture) - 0.5) * uSheet.w;
    return vec3(uSheet.x, uSheet.y + at.x, uSheet.z - at.y);
  }
  return uMirrored ? vec3(vGround.x, abs(vGround.y), vGround.z) : vGround;
}

vec3 linear(vec3 c) { return pow(max(c, 0.0), vec3(2.2)); }

// The normal map stores a direction on half an octahedron. The model carries
// no tangents, so the texture's directions come from how it changes on screen.
vec3 bumped(vec3 n) {
  vec2 e = texture(uNormal, vTexture).rg * 2.0 - 1.0;
  vec2 t = vec2(e.x + e.y, e.x - e.y) * 0.5;
  vec3 bump = normalize(vec3(t, 1.0 - abs(t.x) - abs(t.y)));
  vec3 px = dFdx(vPlace), py = dFdy(vPlace);
  vec2 tx = dFdx(vTexture), ty = dFdy(vTexture);
  vec3 a = cross(py, n), b = cross(n, px);
  vec3 tangent = a * tx.x + b * ty.x, bitangent = a * tx.y + b * ty.y;
  float size = max(dot(tangent, tangent), dot(bitangent, bitangent));
  if (!(size > 0.0)) return n;
  float scale = inversesqrt(size);
  return normalize(tangent * scale * bump.x + bitangent * scale * bump.y + n * bump.z);
}

void main() {
  vec4 color = texture(uColor, vTexture);
  float opacity = uSolid ? 1.0 : color.a * uOpacity * uPart.a * mix(1.0, vPaint.a, uPaint);
  if (uCut >= 0.0 && color.a < uCut) discard;
  if (uDraw == 5) return;
  if (uDraw == 1 || uDraw == 2) {
    if (opacity < 0.5) discard;
    vec3 plain = mix(1.055 * pow(color.rgb, vec3(1.0 / 2.4)) - 0.055, color.rgb * 12.92, vec3(lessThanEqual(color.rgb, vec3(0.0031308))));
    result = uDraw == 1 ? vec4(plain, 1.0) : vec4(float(uNumber & 255) / 255.0, float(uNumber >> 8) / 255.0, 0.0, 1.0);
    return;
  }

  float mark = 0.0;
  vec3 albedo = uPainted ? painted(color.rgb, ground(), mark) : color.rgb;
  albedo = ((albedo - uAverage) * uAdjust.x + uAverage) * uAdjust.z;
  float gray = dot(albedo, vec3(0.2126, 0.7152, 0.0722));
  albedo = max(mix(vec3(gray), albedo, uAdjust.y), 0.0);
  albedo = mix(albedo, albedo * linear(uTint), texture(uTintMask, vTexture).r);
  albedo *= mix(vec3(1.0), linear(vPaint.rgb), uPaint) * linear(uPart.rgb);

  vec3 toEye = normalize(uEye - vPlace);
  vec3 n = normalize(vFacing);
  if (!gl_FrontFacing) n = -n;
  if (uHasNormal) n = bumped(n);

  float glow = texture(uGlow, vTexture).r * uGlowScale;
  vec3 light;
  if (uUnlit) {
    light = albedo;
  } else {
    float occlusion = texture(uOcclusion, vTexture).r;
    float key = dot(n, uKey) * 0.5 + 0.5;
    vec3 around = mix(uGround, uSky, n.z * 0.5 + 0.5) * occlusion;
    float edge = pow(1.0 - max(dot(n, toEye), 0.0), 3.0);
    light = albedo * (uKeyColor * key * key * mix(0.6, 1.0, occlusion) + around) * 0.62;
    light += uRim * edge * (n.z * 0.4 + 0.6) * 0.16 * occlusion;
  }
  vec3 shine = mix(linear(uGlowTint), linear(uGlowTint) * albedo, uGlowColor);
  light = mix(light, shine, clamp(glow, 0.0, 1.0)) + shine * glow * 0.5;
  if (uGlass) {
    // Its color takes from what shines through it, more so where one looks along it.
    float facing = max(abs(dot(n, toEye)), 0.05);
    vec3 through = min(pow(clamp(albedo, 0.01, 1.0), vec3(1.0 / facing)), 1.0) * uOpacity;
    float clear = dot(through, vec3(0.2126, 0.7152, 0.0722));
    float edge = pow(1.0 - facing, 3.0);
    float spot = pow(max(dot(n, normalize(uKey + toEye)), 0.0), 160.0);
    light = light * (1.0 - uOpacity) + (through - clear) * 0.35 + (uSky * 0.02 + uRim * edge * 0.12) + uKeyColor * spot * 0.35;
    if (uMark == 0) opacity = 1.0 - pow(clear, 1.0 / 2.2);
  }
  // Bright parts fade towards white instead of being cut off.
  light = light * (1.0 + light / 9.0) / (1.0 + light);
  if (uDraw == 3) light = mix(vec3(dot(light, vec3(0.2126, 0.7152, 0.0722)) * 0.12 + 0.01), light, mark);
  if (uMark > 0) {
    float edge = pow(1.0 - abs(dot(n, toEye)), 2.0);
    light = uMark == 1 ? light * 0.5 + linear(uMarkColor) * (0.22 + 0.7 * edge) : linear(uMarkColor) * (0.6 + 0.4 * edge);
    if (uMark == 2) opacity = 0.3 + 0.5 * edge;
    if (uMark == 3) opacity = 0.22 + 0.45 * edge;
  }
  // Times its opacity, so that hair has no dark rim where nothing is behind it. What glass throws back is there in full.
  result = vec4(pow(max(light, 0.0) * 1.25, vec3(1.0 / 2.2)) * (uGlass && uMark == 0 ? 1.0 : opacity), opacity);
}`;

type Vec = [number, number, number];
const cross = (a: Vec, b: Vec): Vec => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a: Vec, b: Vec) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const unit = (a: Vec): Vec => {
  const l = Math.hypot(...a) || 1;
  return [a[0] / l, a[1] / l, a[2] / l];
};

/** A part of the model, by the material it wears. */
export interface ScenePart {
  /** `models/heroes_staging/haze/materials/haze_backpack.vmat` */
  path: string;
  triangles: number;
  /** It belongs to what the current choices show. */
  here: boolean;
}

/** A color of the model, as its texture has it, and where it is. */
export interface Picked {
  color: string;
  /** The texture's file. */
  texture: string;
  /** Its colors can be changed. */
  paint: boolean;
}

interface Loaded {
  scene: Scene;
  meshes: { info: SceneMesh; array: WebGLVertexArrayObject; low: Vec; high: Vec }[];
  pictures: WebGLTexture[];
  buffers: WebGLBuffer[];
}

/** Behind the five pictures of a material. */
const BONES_UNIT = 5;
const NONE = new Float32Array(0);
/** Projection times view, column by column, and what makes a distance from how deep something was drawn. */
interface View {
  view: Float32Array;
  far: [number, number];
}
const FIELD = (32 * Math.PI) / 180;
const DRAW = { model: 0, colors: 1, materials: 2, lit: 3, parts: 4, depth: 5 };
/** Pixels in each direction that are looked at to pick a color. */
const PICK = 5;
const MIDDLE = (PICK * PICK) >> 1;
/** The number a pixel was drawn with; 0: nothing is there. */
const numberAt = (pixels: Uint8Array, i: number) => pixels[i * 4]! + pixels[i * 4 + 1]! * 256;
/** Places on a triangle, as shares of its corners. */
const SAMPLES = [
  [0.34, 0.33, 0.33],
  [0.7, 0.15, 0.15],
  [0.15, 0.7, 0.15],
  [0.15, 0.15, 0.7],
];

export class ModelView {
  private gl: WebGL2RenderingContext;
  private program!: WebGLProgram;
  private places = new Map<string, WebGLUniformLocation | null>();
  private white!: WebGLTexture;
  private loaded: Loaded | null = null;
  /** The parts of the model, for numbers to draw them with. */
  private names: string[] = [];
  private chosen = new Set<number>();
  private light: Light = "studio";
  private radius = 60;
  /** Where the camera is: around, up, and how far; and what it looks at. */
  private turn = 0.35;
  private lift = 0.12;
  private away = 200;
  private target: Vec = [0, 0, 45];
  private frame = 0;
  private spinning = false;
  private last = 0;
  private lost = false;
  private stop: (() => void)[] = [];
  private recolor: Recolor | null = null;
  /** The change that is lit up, by its place in the list. */
  private shown: number | null = null;
  /** Parts that are not drawn, and the one that is pointed at. */
  private hidden: ReadonlySet<string> = new Set();
  private marked: string | null = null;
  /** The theme's accent, as red, green and blue from 0 to 1. */
  private markColor: Vec = [1, 0.62, 0.2];
  private picking: WebGLFramebuffer | null = null;
  /** The animation the model is shown in, whether it goes on, and where it is, in seconds. */
  private motion: Motion | null = null;
  private playing = false;
  private at = 0;
  /** The cloth of the model that is shown, whether it may swing, and whether it still moves by itself. */
  private swing: Swing | null = null;
  private loose = true;
  private swaying = false;
  /** The effects of the model that is shown, what plays and what draws them, and whether they are to be seen. */
  private effects: Effects | null = null;
  private player: Player | null = null;
  private painter: Painter | null = null;
  private glows = true;
  private bones!: WebGLTexture;
  private pose = new Float32Array(0);
  /** The player has moved the camera since all of the model was put in view. */
  private touched = false;

  constructor(
    private canvas: HTMLCanvasElement,
    private onChange: (state: { lost?: boolean; spinning?: boolean; broken?: unknown }) => void = () => {},
    /** A click that did not turn the model, by its place in the window. */
    private onClick: (x: number, y: number) => void = () => {},
    /** Where the pointer is while it does not turn the model; `null`: gone. */
    private onPoint: (place: { x: number; y: number } | null) => void = () => {},
  ) {
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: true, premultipliedAlpha: true });
    if (!gl) throw new Error("WebGL 2 is not available, so models cannot be drawn here.");
    this.gl = gl;
    this.prepare();
    const on = <K extends keyof HTMLElementEventMap>(name: K, run: (e: HTMLElementEventMap[K]) => void, options?: AddEventListenerOptions) => {
      canvas.addEventListener(name, run, options);
      this.stop.push(() => canvas.removeEventListener(name, run));
    };
    let held: { x: number; y: number; move: boolean } | null = null;
    // Where the button went down, until the pointer has moved away from there.
    let click: { x: number; y: number } | null = null;
    on("pointerdown", (e) => {
      held = { x: e.clientX, y: e.clientY, move: e.button === 2 || e.button === 1 || e.shiftKey };
      click = held.move ? null : { x: e.clientX, y: e.clientY };
      canvas.setPointerCapture(e.pointerId);
      this.spin(false);
    });
    on("pointermove", (e) => {
      if (!held) return this.onPoint({ x: e.clientX, y: e.clientY });
      // A hand that shakes a little still clicks.
      if (click && Math.hypot(e.clientX - click.x, e.clientY - click.y) < 4) return;
      if (click) this.onPoint(null);
      click = null;
      const [dx, dy] = [e.clientX - held.x, e.clientY - held.y];
      held.x = e.clientX;
      held.y = e.clientY;
      if (held.move) this.pan(dx, dy);
      else this.rotate(-dx * 0.008, dy * 0.006);
    });
    on("pointerup", () => {
      if (click) this.onClick(click.x, click.y);
      held = click = null;
    });
    on("pointercancel", () => (held = click = null));
    on("pointerleave", () => this.onPoint(null));
    on("contextmenu", (e) => e.preventDefault());
    on("wheel", (e) => {
      e.preventDefault();
      this.zoom(Math.exp(Math.max(-100, Math.min(100, e.deltaY)) * 0.0015));
    }, { passive: false });
    on("dblclick", () => this.fit());
    on("keydown", (e) => {
      const step: Record<string, () => void> = {
        ArrowLeft: () => this.rotate(-0.15, 0),
        ArrowRight: () => this.rotate(0.15, 0),
        ArrowUp: () => this.rotate(0, 0.1),
        ArrowDown: () => this.rotate(0, -0.1),
        "+": () => this.zoom(0.87),
        "=": () => this.zoom(0.87),
        "-": () => this.zoom(1.15),
        Home: () => this.fit(),
      };
      if (e.ctrlKey || e.altKey || e.metaKey || !step[e.key]) return;
      e.preventDefault();
      this.spin(false);
      step[e.key]!();
    });
    const lost = (e: Event) => {
      e.preventDefault();
      this.lost = true;
      this.onChange({ lost: true });
    };
    const back = () => {
      this.lost = false;
      this.places.clear();
      this.picking = null;
      this.painter = null;
      this.prepare();
      const scene = this.loaded?.scene;
      const { effects } = this;
      this.loaded = null;
      if (scene) this.show(scene, false);
      this.setEffects(effects);
      this.onChange({ lost: false });
    };
    canvas.addEventListener("webglcontextlost", lost);
    canvas.addEventListener("webglcontextrestored", back);
    this.stop.push(() => {
      canvas.removeEventListener("webglcontextlost", lost);
      canvas.removeEventListener("webglcontextrestored", back);
    });
    const resize = new ResizeObserver(() => this.draw());
    resize.observe(canvas);
    this.stop.push(() => resize.disconnect());
  }

  private prepare() {
    const gl = this.gl;
    const shader = (kind: number, source: string) => {
      const s = gl.createShader(kind)!;
      gl.shaderSource(s, source);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(`The preview's drawing program does not work here: ${gl.getShaderInfoLog(s)}`);
      return s;
    };
    this.program = gl.createProgram()!;
    gl.attachShader(this.program, shader(gl.VERTEX_SHADER, VERTEX));
    gl.attachShader(this.program, shader(gl.FRAGMENT_SHADER, FRAGMENT));
    gl.linkProgram(this.program);
    if (!gl.getProgramParameter(this.program, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error(`The preview's drawing program does not work here: ${gl.getProgramInfoLog(this.program)}`);
    this.white = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, this.white);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([255, 255, 255, 255]));
    this.bones = gl.createTexture()!;
    this.pose = new Float32Array(0);
    // What a mesh without bones has instead; the numbers are of another kind than the others.
    gl.vertexAttribI4ui(5, 0, 0, 0, 0);
    this.stand();
  }

  /** Whether the animation fits the model that is loaded. */
  private moves() {
    return this.motion !== null && this.motion.bones === this.loaded?.scene.info.bones;
  }

  /** Works out how the bones stand at the moment, between two frames. The cloth has `seconds` to fall; after a `cut` it starts where the body is now. */
  private stand(seconds = 0, cut = false) {
    const { gl, motion } = this;
    if (!motion) return;
    const place = motion.seconds > 0 ? (this.at / motion.seconds) * (motion.frames - 1) : 0;
    const from = Math.min(motion.frames - 1, Math.floor(place));
    const to = Math.min(motion.frames - 1, from + 1);
    const share = place - from;
    const size = motion.bones * MATRIX;
    const fresh = this.pose.length !== size;
    if (fresh) this.pose = new Float32Array(size);
    const { pose } = this;
    const { matrices } = motion;
    for (let i = 0, a = from * size, b = to * size; i < size; i++) pose[i] = matrices[a + i]! * (1 - share) + matrices[b + i]! * share;
    if (this.swing && this.moves()) {
      if (cut && motion.frames > 1) this.swing.carry(matrices.subarray((motion.frames - 1) * size, motion.frames * size), matrices.subarray(0, size));
      this.swaying = this.swing.step(pose, seconds, this.loose);
      // For the checks: how far the cloth hangs from where the animation alone has it.
      const hangs = this.loose ? this.swing.off.toFixed(0) : "still";
      if (this.canvas.dataset.cloth !== hangs) this.canvas.dataset.cloth = hangs;
    }
    gl.activeTexture(gl.TEXTURE0 + BONES_UNIT);
    gl.bindTexture(gl.TEXTURE_2D, this.bones);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    if (fresh) {
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, 3, motion.bones, 0, gl.RGBA, gl.FLOAT, pose);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    } else gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 3, motion.bones, gl.RGBA, gl.FLOAT, pose);
    gl.activeTexture(gl.TEXTURE0);
  }

  /** From where to where a mesh reaches as it stands now, near enough. */
  private reach({ info, low, high }: Loaded["meshes"][number]): { low: Vec; high: Vec } {
    if (!this.moves() || info.bonesAt === null) return { low, high };
    const { bytes, data } = this.loaded!.scene;
    const places = new DataView(bytes, data + info.verticesAt, info.vertices * VERTEX_BYTES);
    const hung = new DataView(bytes, data + info.bonesAt, info.vertices * BONE_BYTES);
    const out: { low: Vec; high: Vec } = { low: [Infinity, Infinity, Infinity], high: [-Infinity, -Infinity, -Infinity] };
    const step = Math.max(1, Math.floor(info.vertices / 5000));
    for (let i = 0; i < info.vertices; i += step) {
      const [x, y, z] = [0, 4, 8].map((o) => places.getFloat32(i * VERTEX_BYTES + o, true)) as Vec;
      const place: Vec = [0, 0, 0];
      for (let k = 0; k < 4; k++) {
        const share = hung.getUint8(i * BONE_BYTES + 8 + k) / 255;
        if (share === 0) continue;
        const at = hung.getUint16(i * BONE_BYTES + k * 2, true) * MATRIX;
        for (let a = 0; a < 3; a++) place[a] = place[a]! + share * (this.pose[at + a * 4]! * x + this.pose[at + a * 4 + 1]! * y + this.pose[at + a * 4 + 2]! * z + this.pose[at + a * 4 + 3]!);
      }
      for (let a = 0; a < 3; a++) {
        out.low[a] = Math.min(out.low[a]!, place[a]!);
        out.high[a] = Math.max(out.high[a]!, place[a]!);
      }
    }
    return out;
  }

  /** Shows the model in an animation from its start, or with `null` as it was made. */
  setMotion(motion: Motion | null) {
    if (motion === this.motion) return;
    this.motion = motion;
    this.at = 0;
    this.last = 0;
    this.swing?.reset();
    this.swaying = this.swing !== null;
    if (!motion) delete this.canvas.dataset.cloth;
    this.stand();
    this.burn((player) => player.settle(this.stands()));
    // Until the player has moved the camera, all of the model stays in view.
    if (this.touched) this.draw();
    else this.frameIt();
  }

  /** Lets what hangs on the model swing, or only go with the animation. */
  setCloth(on: boolean) {
    if (on === this.loose) return;
    this.loose = on;
    this.swing?.reset();
    this.swaying = on && this.swing !== null;
    this.last = 0;
    this.stand();
    this.draw();
  }

  /** The matrices of the bones as they are now; none while the model stands as it was made. */
  private stands(): Float32Array {
    return this.moves() ? this.pose : NONE;
  }

  /** Takes the effects the model shows by itself, or with `null` none. Gives
   *  back whether there is anything to see of them, and which of their steps
   *  are not known here. */
  setEffects(effects: Effects | null): { any: boolean; strange: string[] } {
    this.effects = null;
    this.player = null;
    let strange: string[] = [];
    delete this.canvas.dataset.effects;
    if (effects && effects.info.roots.length > 0) {
      const player = new Player(effects.info);
      if (player.any) {
        this.painter ??= new Painter(this.gl);
        this.painter.load(effects);
        player.settle(this.stands());
        this.player = player;
        this.effects = effects;
      }
      strange = [...player.stage.strange].sort();
    }
    this.last = 0;
    this.draw();
    return { any: this.player !== null, strange };
  }

  /** Does something with the effects. When one of them cannot go on, the model is shown without. */
  private burn(run: (player: Player) => void) {
    if (!this.player) return;
    try {
      run(this.player);
    } catch (e) {
      this.player = this.effects = null;
      delete this.canvas.dataset.effects;
      this.onChange({ broken: e });
    }
  }

  /** Whether the effects are to be seen. */
  setGlow(on: boolean) {
    if (on === this.glows) return;
    this.glows = on;
    this.last = 0;
    this.draw();
  }

  /** Lets the animation go on, or stops it where it is. */
  play(on: boolean) {
    if (on === this.playing) return;
    this.playing = on;
    this.last = 0;
    this.draw();
  }

  /** Shows a scene. The camera stays where it is unless `fit`. */
  show(scene: Scene, fit = true, keep = false) {
    const gl = this.gl;
    this.clear();
    const { info, bytes, data } = scene;
    const buffers: WebGLBuffer[] = [];
    const buffer = (target: number, at: number, length: number) => {
      const b = gl.createBuffer()!;
      buffers.push(b);
      gl.bindBuffer(target, b);
      gl.bufferData(target, new Uint8Array(bytes, data + at, length), gl.STATIC_DRAW);
    };
    const meshes = info.meshes.map((mesh) => {
      const array = gl.createVertexArray()!;
      gl.bindVertexArray(array);
      buffer(gl.ARRAY_BUFFER, mesh.verticesAt, mesh.vertices * VERTEX_BYTES);
      buffer(gl.ELEMENT_ARRAY_BUFFER, mesh.indicesAt, mesh.indices * 4);
      const field = (index: number, size: number, type: number, normalized: boolean, offset: number, step = VERTEX_BYTES) => {
        gl.enableVertexAttribArray(index);
        gl.vertexAttribPointer(index, size, type, normalized, step, offset);
      };
      field(0, 3, gl.FLOAT, false, 0);
      field(1, 3, gl.BYTE, true, 12);
      field(2, 2, gl.FLOAT, false, 16);
      field(3, 4, gl.UNSIGNED_BYTE, true, 24);
      if (mesh.groundsAt !== null) buffer(gl.ARRAY_BUFFER, mesh.groundsAt, mesh.vertices * 12);
      field(4, 3, gl.FLOAT, false, 0, mesh.groundsAt === null ? VERTEX_BYTES : 12);
      if (mesh.bonesAt !== null) {
        buffer(gl.ARRAY_BUFFER, mesh.bonesAt, mesh.vertices * BONE_BYTES);
        gl.enableVertexAttribArray(5);
        gl.vertexAttribIPointer(5, 4, gl.UNSIGNED_SHORT, BONE_BYTES, 0);
        field(6, 4, gl.UNSIGNED_BYTE, true, 8, BONE_BYTES);
      }
      const view = new DataView(bytes, data + mesh.verticesAt, mesh.vertices * VERTEX_BYTES);
      const low: Vec = [Infinity, Infinity, Infinity];
      const high: Vec = [-Infinity, -Infinity, -Infinity];
      for (let i = 0; i < mesh.vertices; i++) {
        for (let a = 0; a < 3; a++) {
          const v = view.getFloat32(i * VERTEX_BYTES + a * 4, true);
          if (v < low[a]!) low[a] = v;
          if (v > high[a]!) high[a] = v;
        }
      }
      return { info: mesh, array, low, high };
    });
    gl.bindVertexArray(null);
    const sharp = gl.getExtension("EXT_texture_filter_anisotropic");
    const largest = gl.getParameter(gl.MAX_TEXTURE_SIZE) as number;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    const pictures = info.pictures.map((p) => {
      const t = gl.createTexture()!;
      gl.bindTexture(gl.TEXTURE_2D, t);
      const [inside, outside] = p.channels === 4 ? [gl.SRGB8_ALPHA8, gl.RGBA] : p.channels === 2 ? [gl.RG8, gl.RG] : [gl.R8, gl.RED];
      if (p.width <= largest && p.height <= largest) {
        gl.texImage2D(gl.TEXTURE_2D, 0, inside!, p.width, p.height, 0, outside!, gl.UNSIGNED_BYTE, new Uint8Array(bytes, data + p.at, p.width * p.height * p.channels));
        gl.generateMipmap(gl.TEXTURE_2D);
      }
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 4);
      return t;
    });
    this.loaded = { scene, meshes, pictures, buffers };
    const swing = info.cloth ? new Swing(info.cloth) : null;
    this.swing = swing?.suits(info.bones) ? swing : null;
    this.swaying = this.swing !== null;
    delete this.canvas.dataset.cloth;
    this.names = [...new Set(info.meshes.flatMap((m) => m.parts.map((p) => p.wears)))];
    if (!keep) this.chosen = new Set(info.choices.flatMap((c) => c.options.filter((o) => o.on).map((o) => o.number)));
    if (fit) this.fit();
    else this.draw();
  }

  private clear() {
    const gl = this.gl;
    if (!this.loaded) return;
    this.loaded.meshes.forEach((m) => gl.deleteVertexArray(m.array));
    this.loaded.buffers.forEach((b) => gl.deleteBuffer(b));
    this.loaded.pictures.forEach((t) => gl.deleteTexture(t));
    this.loaded = null;
  }

  /** The meshes the current choices show. */
  private visible() {
    const single = new Set(this.loaded?.scene.info.choices.flatMap((c) => c.options.map((o) => o.number)) ?? []);
    return (this.loaded?.meshes ?? []).filter(({ info }) => {
      const mine = info.options?.filter((o) => single.has(o)) ?? [];
      return mine.length === 0 || mine.some((o) => this.chosen.has(o));
    });
  }

  choose(options: Iterable<number>) {
    this.chosen = new Set(options);
    this.draw();
  }

  setLight(light: Light) {
    this.light = light;
    this.draw();
  }

  /** Puts the whole model in view, seen from the front. */
  fit() {
    this.turn = 0.35;
    this.lift = 0.12;
    this.touched = false;
    this.frameIt();
  }

  /** Puts the whole model in view from where the camera is. */
  private frameIt() {
    const low: Vec = [Infinity, Infinity, Infinity];
    const high: Vec = [-Infinity, -Infinity, -Infinity];
    const materials = this.loaded?.scene.info.materials ?? [];
    const all = this.visible();
    // A glow around a model does not count for its size, nor does what is hidden.
    const solid = all.filter((m) => m.info.parts.some((p) => materials[p.material]?.blend === "solid" && !this.hidden.has(p.wears)));
    for (const mesh of solid.length > 0 ? solid : all) {
      const now = this.reach(mesh);
      for (let a = 0; a < 3; a++) {
        low[a] = Math.min(low[a]!, now.low[a]!);
        high[a] = Math.max(high[a]!, now.high[a]!);
      }
    }
    if (!Number.isFinite(low[0])) return this.draw();
    const [deep, broad, tall] = [(high[0] - low[0]) / 2, (high[1] - low[1]) / 2, (high[2] - low[2]) / 2];
    this.radius = Math.max(0.01, Math.hypot(deep, broad, tall));
    this.target = [(low[0] + high[0]) / 2, (low[1] + high[1]) / 2, (low[2] + high[2]) / 2];
    // Far enough for its height and its width, however it is turned.
    const around = Math.hypot(deep, broad);
    const wide = (this.canvas.clientWidth || 1) / (this.canvas.clientHeight || 1);
    const half = Math.tan(FIELD / 2) * 0.94;
    this.away = Math.max(tall / half, around / (half * wide)) + around;
    this.draw();
  }

  rotate(around: number, up: number) {
    this.touched = true;
    this.turn += around;
    this.lift = Math.max(-1.5, Math.min(1.5, this.lift + up));
    this.draw();
  }

  zoom(by: number) {
    this.touched = true;
    this.away = Math.max(this.radius * 0.15, Math.min(this.radius * 14, this.away * by));
    this.draw();
  }

  private pan(dx: number, dy: number) {
    this.touched = true;
    const { right, up } = this.camera();
    const size = (2 * this.away * Math.tan(FIELD / 2)) / (this.canvas.clientHeight || 1);
    for (let a = 0; a < 3; a++) this.target[a] = this.target[a]! - right[a]! * dx * size + up[a]! * dy * size;
    this.draw();
  }

  spin(on: boolean) {
    if (on === this.spinning) return;
    this.spinning = on;
    if (!this.playing) this.last = 0;
    this.onChange({ spinning: on });
    this.draw();
  }

  private camera() {
    const flat = Math.cos(this.lift);
    const from: Vec = [Math.cos(this.turn) * flat, Math.sin(this.turn) * flat, Math.sin(this.lift)];
    const eye: Vec = [this.target[0] + from[0] * this.away, this.target[1] + from[1] * this.away, this.target[2] + from[2] * this.away];
    const right = unit(cross([0, 0, 1], from));
    return { eye, from, right, up: cross(from, right) };
  }

  draw() {
    if (!this.frame) this.frame = requestAnimationFrame((time) => this.paint(time));
  }

  private place(name: string) {
    if (!this.places.has(name)) this.places.set(name, this.gl.getUniformLocation(this.program, name));
    return this.places.get(name)!;
  }

  private paint(time: number) {
    this.frame = 0;
    const { gl, canvas } = this;
    if (this.lost || gl.isContextLost()) return;
    const goes = this.playing && this.motion !== null && this.motion.frames > 1 && this.motion.seconds > 0;
    // Cloth goes on falling while the animation is held, until it hangs still.
    const sways = this.swing !== null && this.loose && this.moves() && this.swaying;
    const burns = this.player !== null && this.glows && this.playing;
    if (this.spinning || goes || sways || burns) {
      // A picture that is saved in between has no time of its own.
      if (time > 0) {
        const since = this.last ? Math.min(100, time - this.last) : 0;
        this.last = time;
        if (this.spinning) this.turn += since * 0.0006;
        let cut = false;
        if (goes) {
          const next = this.at + since / 1000;
          cut = next >= this.motion!.seconds;
          this.at = next % this.motion!.seconds;
        }
        if (goes || sways) this.stand(since / 1000, cut);
        if (burns) {
          this.burn((player) => {
            player.follow(this.stands(), cut);
            player.advance(since / 1000);
          });
        }
      }
      this.draw();
    }
    const scale = Math.min(2, window.devicePixelRatio || 1);
    const [w, h] = [Math.max(1, Math.round(canvas.clientWidth * scale)), Math.max(1, Math.round(canvas.clientHeight * scale))];
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    gl.viewport(0, 0, w, h);
    const what = this.recolor && this.shown !== null ? DRAW.lit : DRAW.model;
    const matrix = this.render(w / h, what);
    if (what === DRAW.model && this.loaded) this.burn((player) => this.sparkle(player, matrix, w, h, time === 0));
  }

  /** Draws the effects over the model; `alone`: for a picture without a background. */
  private sparkle(player: Player, matrix: View, w: number, h: number, alone: boolean) {
    const { eye, from, right, up } = this.camera();
    const cards = this.glows ? player.build({ eye, from, right, up }) : null;
    const seen = !cards ? "off" : cards.count > 0 ? "seen" : "none";
    if (this.canvas.dataset.effects !== seen) this.canvas.dataset.effects = seen;
    if (!cards) return;
    const { color, sky, ground, page } = LIGHTS[this.light];
    const middle = (list: number[]) => (list[0]! + list[1]! + list[2]!) / 3;
    const part = (hex: string) => rgbOf(hex).map((v) => v / 255) as Vec;
    const light = (middle(sky) + middle(ground)) * 0.31 + middle(color) * 0.155;
    this.painter!.draw(cards, { matrix: matrix.view, far: matrix.far, camera: { eye, from, right, up }, light, page: [part(page[0]), part(page[1]), page[2], part(page[3])], alone }, w, h, () => this.render(w / h, DRAW.depth));
  }

  /** Draws the model into what is bound, `wide` times as wide as high. */
  private render(wide: number, what: number): View {
    const { gl } = this;
    gl.clearColor(0, 0, 0, 0);
    gl.depthMask(true);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    const { eye, from, right, up } = this.camera();
    const near = Math.max(this.away * 0.01, this.away - this.radius * 4);
    const far = this.away + this.radius * 8;
    const f = 1 / Math.tan(FIELD / 2);
    const [sx, sy] = [f / wide, f];
    const [a, b] = [(far + near) / (near - far), (2 * far * near) / (near - far)];
    // Projection times view, column by column.
    const view = new Float32Array(16);
    for (let c = 0; c < 3; c++) {
      view[c * 4] = sx * right[c]!;
      view[c * 4 + 1] = sy * up[c]!;
      view[c * 4 + 2] = a * from[c]!;
      view[c * 4 + 3] = -from[c]!;
    }
    view[12] = -sx * dot(right, eye);
    view[13] = -sy * dot(up, eye);
    view[14] = -a * dot(from, eye) + b;
    view[15] = dot(from, eye);
    const out: View = { view, far: [a, b] };
    if (!this.loaded) return out;

    gl.useProgram(this.program);
    gl.uniformMatrix4fv(this.place("uView"), false, view);
    gl.uniform3fv(this.place("uEye"), eye);
    gl.uniform1i(this.place("uDraw"), what === DRAW.parts ? DRAW.materials : what);
    gl.uniform3fv(this.place("uMarkColor"), this.markColor);
    const light = LIGHTS[this.light];
    // The light turns with the camera, so the side one looks at is never dark.
    const side: Vec = unit([
      from[0] * light.key[0]! + right[0] * light.key[1]! + up[0] * light.key[2]!,
      from[1] * light.key[0]! + right[1] * light.key[1]! + up[1] * light.key[2]!,
      from[2] * light.key[0]! + right[2] * light.key[1]! + up[2] * light.key[2]!,
    ]);
    gl.uniform3fv(this.place("uKey"), side);
    gl.uniform3fv(this.place("uKeyColor"), light.color);
    gl.uniform3fv(this.place("uSky"), light.sky);
    gl.uniform3fv(this.place("uGround"), light.ground);
    gl.uniform3fv(this.place("uRim"), light.rim);
    ["uColor", "uNormal", "uOcclusion", "uGlow", "uTintMask", "uBones"].forEach((name, i) => gl.uniform1i(this.place(name), i));
    gl.activeTexture(gl.TEXTURE0 + BONES_UNIT);
    gl.bindTexture(gl.TEXTURE_2D, this.bones);
    const moved = this.moves();
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    const picking = what === DRAW.colors || what === DRAW.materials || what === DRAW.parts;
    const { materials } = this.loaded.scene.info;
    const marked = what === DRAW.model ? this.marked : null;
    const drawParts = (mark: 1 | 2 | 3, wanted: (part: SceneMesh["parts"][number], material: SceneMaterial) => boolean) => {
      for (const mesh of this.visible()) {
        let bound = false;
        for (const part of mesh.info.parts) {
          const m = materials[part.material];
          if (!m || !wanted(part, m)) continue;
          if (!bound) {
            gl.bindVertexArray(mesh.array);
            gl.uniform1i(this.place("uMoved"), moved && mesh.info.bonesAt !== null ? 1 : 0);
          }
          bound = true;
          this.wear(m);
          gl.uniform1i(this.place("uNumber"), (what === DRAW.parts ? this.names.indexOf(part.wears) : part.material) + 1);
          gl.uniform1i(this.place("uMark"), part.wears === marked ? mark : 0);
          gl.uniform4fv(this.place("uPart"), part.tint);
          gl.drawElements(gl.TRIANGLES, part.count, gl.UNSIGNED_INT, part.first * 4);
        }
      }
    };
    for (const pass of what === DRAW.depth ? (["solid"] as const) : picking ? (["solid", "mix"] as const) : (["solid", "mix", "add"] as const)) {
      if (pass === "solid" || picking) gl.disable(gl.BLEND);
      else {
        gl.enable(gl.BLEND);
        gl.blendFunc(gl.ONE, pass === "mix" ? gl.ONE_MINUS_SRC_ALPHA : gl.ONE);
      }
      gl.depthMask(pass === "solid" || picking);
      drawParts(1, (part, m) => (m.blend === "glass" ? "mix" : m.blend) === pass && !this.hidden.has(part.wears));
    }
    if (marked !== null) {
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      // Where the hidden part would be; and either way what is behind the rest.
      if (this.hidden.has(marked)) drawParts(2, (part) => part.wears === marked);
      gl.depthFunc(gl.GREATER);
      drawParts(3, (part) => part.wears === marked);
    }
    gl.depthMask(true);
    gl.bindVertexArray(null);
    return out;
  }

  /** Shows the model with other colors; `shown` lights up what one of the changes touches. */
  setColors(recolor: Recolor | null, shown: number | null = null) {
    this.recolor = recolor;
    this.shown = shown;
    this.draw();
  }

  /** Leaves parts of the model out, and lights up the one that is pointed at. */
  setParts(hidden: ReadonlySet<string>, marked: string | null = null) {
    this.hidden = hidden;
    this.marked = marked;
    const accent = marked === null ? "" : getComputedStyle(this.canvas).getPropertyValue("--accent").trim();
    if (/^#[0-9a-f]{6}$/i.test(accent)) this.markColor = rgbOf(accent).map((v) => v / 255) as Vec;
    this.draw();
  }

  /** What the model is made of, the largest part first. */
  parts(): ScenePart[] {
    const here = new Set(this.visible().map((m) => m.info));
    const found = new Map<string, ScenePart>();
    for (const mesh of this.loaded?.scene.info.meshes ?? []) {
      for (const { wears, count } of mesh.parts) {
        const part = found.get(wears) ?? { path: wears, triangles: 0, here: false };
        part.triangles += count / 3;
        part.here ||= here.has(mesh);
        found.set(wears, part);
      }
    }
    return [...found.values()].sort((a, b) => b.triangles - a.triangles);
  }

  /** The color texture of a material. */
  private texture(material: number) {
    const info = this.loaded?.scene.info;
    const color = info?.materials[material]?.color;
    return color === null || color === undefined ? null : (info?.pictures[color] ?? null);
  }

  /** Draws the few pixels around a place in the window, once for each of `what`. */
  private around(x: number, y: number, ...what: number[]): Uint8Array[] | null {
    const { gl, canvas } = this;
    if (!this.loaded || this.lost || gl.isContextLost()) return null;
    const box = canvas.getBoundingClientRect();
    const [w, h] = [canvas.width, canvas.height];
    const [px, py] = [Math.floor(((x - box.left) / box.width) * w), Math.floor((1 - (y - box.top) / box.height) * h)];
    if (!this.picking) {
      this.picking = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.picking);
      for (const [place, format] of [
        [gl.COLOR_ATTACHMENT0, gl.RGBA8],
        [gl.DEPTH_ATTACHMENT, gl.DEPTH_COMPONENT24],
      ] as const) {
        const store = gl.createRenderbuffer();
        gl.bindRenderbuffer(gl.RENDERBUFFER, store);
        gl.renderbufferStorage(gl.RENDERBUFFER, format, PICK, PICK);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, place, gl.RENDERBUFFER, store);
      }
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.picking);
    // The whole picture as on screen, moved so that the few pixels wanted fall into the small one.
    gl.viewport((PICK >> 1) - px, (PICK >> 1) - py, w, h);
    const read = what.map((one) => {
      this.render(w / h, one);
      const pixels = new Uint8Array(PICK * PICK * 4);
      gl.readPixels(0, 0, PICK, PICK, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
      return pixels;
    });
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    return read;
  }

  /** The part of the model at a place in the window. */
  partAt(x: number, y: number): string | null {
    const [numbers] = this.around(x, y, DRAW.parts) ?? [];
    return numbers ? (this.names[numberAt(numbers, MIDDLE) - 1] ?? null) : null;
  }

  /** The plain color of the texture at a place in the window: the mean of the
   *  pixels right around it that are like the one in the middle. */
  pick(x: number, y: number): Picked | null {
    const [colors, materials] = this.around(x, y, DRAW.colors, DRAW.materials) ?? [];
    if (!colors || !materials) return null;
    const at = (pixels: Uint8Array, i: number): [number, number, number] => [pixels[i * 4]!, pixels[i * 4 + 1]!, pixels[i * 4 + 2]!];
    const material = numberAt(materials, MIDDLE);
    const picture = material > 0 ? this.texture(material - 1) : null;
    if (!picture) return null;
    const here = at(colors, MIDDLE);
    const sum = [0, 0, 0];
    let count = 0;
    for (let i = 0; i < PICK * PICK; i++) {
      const color = at(colors, i);
      if (numberAt(materials, i) !== material || distance(here, color) > 0.08) continue;
      color.forEach((v, c) => (sum[c]! += toLight(v)));
      count++;
    }
    return { color: hexOf(sum.map((v) => toScreen(v / count))), texture: picture.name, paint: picture.paint };
  }

  /** The colors most of the model has, by the area they cover. */
  mainColors(most = 8): string[] {
    const loaded = this.loaded;
    if (!loaded) return [];
    const { bytes, data } = loaded.scene;
    const bins = new Map<number, { weight: number; light: [number, number, number] }>();
    for (const mesh of this.visible()) {
      const vertices = new DataView(bytes, data + mesh.info.verticesAt, mesh.info.vertices * VERTEX_BYTES);
      const indices = new DataView(bytes, data + mesh.info.indicesAt, mesh.info.indices * 4);
      const number = (vertex: number, at: number) => vertices.getFloat32(vertex * VERTEX_BYTES + at, true);
      for (const part of mesh.info.parts) {
        const picture = this.texture(part.material);
        if (!picture?.paint || this.hidden.has(part.wears)) continue;
        const pixels = new Uint8Array(bytes, data + picture.at, picture.width * picture.height * 4);
        const triangles = Math.floor(part.count / 3);
        const step = Math.max(1, Math.floor(triangles / 3000));
        for (let t = 0; t < triangles; t += step) {
          const corners = [0, 1, 2].map((c) => indices.getUint32((part.first + t * 3 + c) * 4, true));
          const [p, q, r] = corners.map((v): Vec => [number(v, 0), number(v, 4), number(v, 8)]) as [Vec, Vec, Vec];
          const area = Math.hypot(...cross([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [r[0] - p[0], r[1] - p[1], r[2] - p[2]])) * step;
          for (const share of SAMPLES) {
            const place = (at: number) => corners.reduce((sum, v, i) => sum + number(v, at) * share[i]!, 0);
            const texel = (v: number, size: number) => Math.min(size - 1, Math.floor((v - Math.floor(v)) * size));
            const i = (texel(place(20), picture.height) * picture.width + texel(place(16), picture.width)) * 4;
            const rgb = [pixels[i]!, pixels[i + 1]!, pixels[i + 2]!];
            const key = (rgb[0]! >> 4) * 256 + (rgb[1]! >> 4) * 16 + (rgb[2]! >> 4);
            const bin = bins.get(key) ?? { weight: 0, light: [0, 0, 0] };
            bin.weight += area;
            rgb.forEach((v, c) => (bin.light[c]! += toLight(v) * area));
            bins.set(key, bin);
          }
        }
      }
    }
    const colors = [...bins.values()].map(({ weight, light }) => ({ weight, rgb: light.map((v) => toScreen(v / weight)) as [number, number, number] }));
    return mainOf(colors, most).map(hexOf);
  }

  private wear(m: SceneMaterial) {
    const gl = this.gl;
    const picture = (unit: number, index: number | null) => {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, (index === null ? null : this.loaded!.pictures[index]) ?? this.white);
    };
    picture(0, m.color);
    picture(1, m.normal);
    picture(2, m.occlusion);
    picture(3, m.glow);
    picture(4, m.tintMask);
    const own = m.color === null ? null : this.loaded!.scene.info.pictures[m.color];
    const { span, mirrored } = this.loaded!.scene.info;
    setPainter(gl, (name) => this.place(name), painterValues(own?.paint ? this.recolor : null, own?.name ?? "", this.shown, own?.sheet?.[3] !== 0), span);
    gl.uniform1i(this.place("uMirrored"), mirrored ? 1 : 0);
    gl.uniform4fv(this.place("uSheet"), own?.sheet ?? [0, 0, 0, 0]);
    gl.uniform1i(this.place("uHasNormal"), m.normal === null ? 0 : 1);
    gl.uniform1i(this.place("uUnlit"), m.unlit ? 1 : 0);
    gl.uniform1i(this.place("uSolid"), m.blend === "solid" || m.blend === "glass" ? 1 : 0);
    gl.uniform1i(this.place("uGlass"), m.blend === "glass" ? 1 : 0);
    gl.uniform3fv(this.place("uTint"), m.tint);
    gl.uniform3fv(this.place("uAdjust"), m.adjust);
    gl.uniform3fv(this.place("uAverage"), m.average);
    gl.uniform3fv(this.place("uGlowTint"), m.glowTint);
    gl.uniform1f(this.place("uGlowScale"), m.glowScale);
    gl.uniform1f(this.place("uGlowColor"), m.glowColor);
    gl.uniform1f(this.place("uCut"), m.cut ?? -1);
    gl.uniform1f(this.place("uOpacity"), m.opacity);
    gl.uniform1f(this.place("uPaint"), m.paint);
    if (m.twoSided) gl.disable(gl.CULL_FACE);
    else {
      gl.enable(gl.CULL_FACE);
      gl.cullFace(gl.BACK);
    }
  }

  /** The picture as it is now, without a background. */
  picture(): Promise<Blob | null> {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.paint(0);
    const picture = new Promise<Blob | null>((done) => this.canvas.toBlob(done, "image/png"));
    // On the page the effects lie over the backdrop again.
    if (this.player) this.draw();
    return picture;
  }

  /** The whole model from the front, as the cover of a mod (a data URL). */
  async cover(w = 640, quality = 0.9): Promise<string> {
    const { canvas } = this;
    const before = { turn: this.turn, lift: this.lift, away: this.away, target: this.target, radius: this.radius, touched: this.touched, shown: this.shown, marked: this.marked };
    const h = Math.round((w * 9) / 16);
    this.shown = this.marked = null;
    this.fit();
    // Nearer than what leaves room to turn it, but all of its width on the cover.
    this.away *= 0.94 * Math.max(1, (canvas.clientWidth || 1) / (canvas.clientHeight || 1) / (w / h));
    const blob = await this.picture();
    Object.assign(this, before);
    this.draw();
    if (!blob) throw new Error("the picture could not be made");
    const picture = await createImageBitmap(blob);
    const page = document.createElement("canvas");
    [page.width, page.height] = [w, h];
    const pen = page.getContext("2d")!;
    const glow = pen.createRadialGradient(w / 2, h * 0.45, h * 0.1, w / 2, h / 2, w * 0.6);
    glow.addColorStop(0, "#4a4f66");
    glow.addColorStop(1, "#1b1d29");
    pen.fillStyle = glow;
    pen.fillRect(0, 0, w, h);
    // The height counts; what is beside it on a wide window is cut off.
    const wide = (picture.width / picture.height) * h;
    pen.drawImage(picture, (w - wide) / 2, 0, wide, h);
    return page.toDataURL("image/jpeg", quality);
  }

  dispose() {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = -1;
    this.stop.forEach((s) => s());
    this.painter?.dispose();
    this.clear();
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
