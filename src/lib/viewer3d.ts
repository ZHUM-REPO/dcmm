// Draws a model for the 3D preview with WebGL 2. The scene comes from the
// backend (crates/dcmm-core/src/preview.rs) as one block of bytes: "DCM3",
// the length of a JSON description, the description, then vertices,
// triangles and pictures. Nothing is drawn while nothing changes.

export interface SceneMesh {
  name: string;
  options: number[] | null;
  vertices: number;
  verticesAt: number;
  indices: number;
  indicesAt: number;
  parts: { material: number; first: number; count: number; tint: [number, number, number, number] }[];
}

export interface SceneChoice {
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
  blend: "solid" | "mix" | "add";
  opacity: number;
  twoSided: boolean;
  unlit: boolean;
  paint: number;
}

export interface SceneInfo {
  name: string;
  own: boolean;
  triangles: number;
  meshes: SceneMesh[];
  choices: SceneChoice[];
  looks: [number, string][];
  look: number;
  materials: SceneMaterial[];
  pictures: { name: string; own: boolean; width: number; height: number; channels: number; at: number }[];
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

const VERTEX_BYTES = 28;

export type Light = "studio" | "day" | "dark";

/** Direction, color and strength of the lights; the sky lights from above, the ground from below. */
const LIGHTS: Record<Light, { key: number[]; color: number[]; sky: number[]; ground: number[]; rim: number[] }> = {
  studio: { key: [0.6, 0.45, 0.66], color: [2.9, 2.75, 2.6], sky: [1.35, 1.42, 1.55], ground: [0.72, 0.67, 0.65], rim: [0.75, 0.82, 0.95] },
  day: { key: [0.45, -0.5, 0.74], color: [3.9, 3.7, 3.3], sky: [1.5, 1.7, 2.0], ground: [0.85, 0.8, 0.7], rim: [0.35, 0.4, 0.45] },
  dark: { key: [-0.35, 0.6, 0.72], color: [1.5, 1.55, 1.9], sky: [0.36, 0.42, 0.62], ground: [0.2, 0.17, 0.19], rim: [1.3, 0.95, 0.7] },
};

const VERTEX = `#version 300 es
layout(location=0) in vec3 aPlace;
layout(location=1) in vec3 aFacing;
layout(location=2) in vec2 aTexture;
layout(location=3) in vec4 aPaint;
uniform mat4 uView;
out vec3 vPlace;
out vec3 vFacing;
out vec2 vTexture;
out vec4 vPaint;
void main() {
  vPlace = aPlace;
  vFacing = aFacing;
  vTexture = aTexture;
  vPaint = aPaint;
  gl_Position = uView * vec4(aPlace, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
in vec3 vPlace;
in vec3 vFacing;
in vec2 vTexture;
in vec4 vPaint;
uniform sampler2D uColor, uNormal, uOcclusion, uGlow, uTintMask;
uniform bool uHasNormal, uUnlit, uSolid;
uniform vec3 uEye, uTint, uAdjust, uAverage, uGlowTint;
uniform vec3 uKey, uKeyColor, uSky, uGround, uRim;
uniform vec4 uPart;
uniform float uGlowScale, uGlowColor, uCut, uOpacity, uPaint;
out vec4 result;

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

  vec3 albedo = color.rgb;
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
  // Bright parts fade towards white instead of being cut off.
  light = light * (1.0 + light / 9.0) / (1.0 + light);
  result = vec4(pow(light * 1.25, vec3(1.0 / 2.2)), opacity);
}`;

type Vec = [number, number, number];
const cross = (a: Vec, b: Vec): Vec => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a: Vec, b: Vec) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const unit = (a: Vec): Vec => {
  const l = Math.hypot(...a) || 1;
  return [a[0] / l, a[1] / l, a[2] / l];
};

interface Loaded {
  scene: Scene;
  meshes: { info: SceneMesh; array: WebGLVertexArrayObject; low: Vec; high: Vec }[];
  pictures: WebGLTexture[];
  buffers: WebGLBuffer[];
}

const FIELD = (32 * Math.PI) / 180;

export class ModelView {
  private gl: WebGL2RenderingContext;
  private program!: WebGLProgram;
  private places = new Map<string, WebGLUniformLocation | null>();
  private white!: WebGLTexture;
  private loaded: Loaded | null = null;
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

  constructor(
    private canvas: HTMLCanvasElement,
    private onChange: (state: { lost?: boolean; spinning?: boolean }) => void = () => {},
  ) {
    const gl = canvas.getContext("webgl2", { antialias: true, alpha: true, premultipliedAlpha: false });
    if (!gl) throw new Error("WebGL 2 is not available, so models cannot be drawn here.");
    this.gl = gl;
    this.prepare();
    const on = <K extends keyof HTMLElementEventMap>(name: K, run: (e: HTMLElementEventMap[K]) => void, options?: AddEventListenerOptions) => {
      canvas.addEventListener(name, run, options);
      this.stop.push(() => canvas.removeEventListener(name, run));
    };
    let held: { x: number; y: number; move: boolean } | null = null;
    on("pointerdown", (e) => {
      held = { x: e.clientX, y: e.clientY, move: e.button === 2 || e.button === 1 || e.shiftKey };
      canvas.setPointerCapture(e.pointerId);
      this.spin(false);
    });
    on("pointermove", (e) => {
      if (!held) return;
      const [dx, dy] = [e.clientX - held.x, e.clientY - held.y];
      held.x = e.clientX;
      held.y = e.clientY;
      if (held.move) this.pan(dx, dy);
      else this.rotate(-dx * 0.008, dy * 0.006);
    });
    const release = () => (held = null);
    on("pointerup", release);
    on("pointercancel", release);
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
      this.prepare();
      const scene = this.loaded?.scene;
      this.loaded = null;
      if (scene) this.show(scene, false);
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
      const field = (index: number, size: number, type: number, normalized: boolean, offset: number) => {
        gl.enableVertexAttribArray(index);
        gl.vertexAttribPointer(index, size, type, normalized, VERTEX_BYTES, offset);
      };
      field(0, 3, gl.FLOAT, false, 0);
      field(1, 3, gl.BYTE, true, 12);
      field(2, 2, gl.FLOAT, false, 16);
      field(3, 4, gl.UNSIGNED_BYTE, true, 24);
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
    const low: Vec = [Infinity, Infinity, Infinity];
    const high: Vec = [-Infinity, -Infinity, -Infinity];
    const materials = this.loaded?.scene.info.materials ?? [];
    const all = this.visible();
    // A glow around a model does not count for its size.
    const solid = all.filter((m) => m.info.parts.some((p) => materials[p.material]?.blend === "solid"));
    for (const mesh of solid.length > 0 ? solid : all) {
      for (let a = 0; a < 3; a++) {
        low[a] = Math.min(low[a]!, mesh.low[a]!);
        high[a] = Math.max(high[a]!, mesh.high[a]!);
      }
    }
    if (!Number.isFinite(low[0])) return this.draw();
    const [deep, broad, tall] = [(high[0] - low[0]) / 2, (high[1] - low[1]) / 2, (high[2] - low[2]) / 2];
    this.radius = Math.max(0.01, Math.hypot(deep, broad, tall));
    this.target = [(low[0] + high[0]) / 2, (low[1] + high[1]) / 2, (low[2] + high[2]) / 2];
    this.turn = 0.35;
    this.lift = 0.12;
    // Far enough for its height and its width, however it is turned.
    const around = Math.hypot(deep, broad);
    const wide = (this.canvas.clientWidth || 1) / (this.canvas.clientHeight || 1);
    const half = Math.tan(FIELD / 2) * 0.94;
    this.away = Math.max(tall / half, around / (half * wide)) + around;
    this.draw();
  }

  rotate(around: number, up: number) {
    this.turn += around;
    this.lift = Math.max(-1.5, Math.min(1.5, this.lift + up));
    this.draw();
  }

  zoom(by: number) {
    this.away = Math.max(this.radius * 0.15, Math.min(this.radius * 14, this.away * by));
    this.draw();
  }

  private pan(dx: number, dy: number) {
    const { right, up } = this.camera();
    const size = (2 * this.away * Math.tan(FIELD / 2)) / (this.canvas.clientHeight || 1);
    for (let a = 0; a < 3; a++) this.target[a] = this.target[a]! - right[a]! * dx * size + up[a]! * dy * size;
    this.draw();
  }

  spin(on: boolean) {
    if (on === this.spinning) return;
    this.spinning = on;
    this.last = 0;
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
    if (this.spinning) {
      if (this.last) this.turn += Math.min(100, time - this.last) * 0.0006;
      this.last = time;
      this.draw();
    }
    const scale = Math.min(2, window.devicePixelRatio || 1);
    const [w, h] = [Math.max(1, Math.round(canvas.clientWidth * scale)), Math.max(1, Math.round(canvas.clientHeight * scale))];
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    gl.viewport(0, 0, w, h);
    gl.clearColor(0, 0, 0, 0);
    gl.depthMask(true);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    if (!this.loaded) return;

    const { eye, from, right, up } = this.camera();
    const near = Math.max(this.away * 0.01, this.away - this.radius * 4);
    const far = this.away + this.radius * 8;
    const f = 1 / Math.tan(FIELD / 2);
    const [sx, sy] = [f / (w / h), f];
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

    gl.useProgram(this.program);
    gl.uniformMatrix4fv(this.place("uView"), false, view);
    gl.uniform3fv(this.place("uEye"), eye);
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
    ["uColor", "uNormal", "uOcclusion", "uGlow", "uTintMask"].forEach((name, i) => gl.uniform1i(this.place(name), i));
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    const { materials } = this.loaded.scene.info;
    for (const pass of ["solid", "mix", "add"] as const) {
      if (pass === "solid") gl.disable(gl.BLEND);
      else {
        gl.enable(gl.BLEND);
        if (pass === "mix") gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        else gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE, gl.ONE, gl.ONE);
      }
      gl.depthMask(pass === "solid");
      for (const mesh of this.visible()) {
        let bound = false;
        for (const part of mesh.info.parts) {
          const m = materials[part.material];
          if (!m || m.blend !== pass) continue;
          if (!bound) gl.bindVertexArray(mesh.array);
          bound = true;
          this.wear(m);
          gl.uniform4fv(this.place("uPart"), part.tint);
          gl.drawElements(gl.TRIANGLES, part.count, gl.UNSIGNED_INT, part.first * 4);
        }
      }
    }
    gl.depthMask(true);
    gl.bindVertexArray(null);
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
    gl.uniform1i(this.place("uHasNormal"), m.normal === null ? 0 : 1);
    gl.uniform1i(this.place("uUnlit"), m.unlit ? 1 : 0);
    gl.uniform1i(this.place("uSolid"), m.blend === "solid" ? 1 : 0);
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
    return new Promise((done) => this.canvas.toBlob(done, "image/png"));
  }

  dispose() {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = -1;
    this.stop.forEach((s) => s());
    this.clear();
    this.gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
