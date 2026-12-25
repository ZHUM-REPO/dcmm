// Draws effects over the model that is there already. Light adds up, so they
// are drawn into a picture of their own that counts light and not what a
// screen shows, and only then put over the model. What is behind the model is
// found from how far away each of its pixels is.

import { CORNER, MOST_LAYERS, type Album, type Camera, type Cards, type Look } from "./cards";
import type { Effects } from "./player";
import type { Vec } from "./values";

const VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec3 aPlace;
layout(location = 1) in vec4 aColor;
layout(location = 2) in vec2 aBetween;
layout(location = 3) in vec4 aLayer0;
layout(location = 4) in vec4 aLayer1;
layout(location = 5) in vec4 aLayer2;
layout(location = 6) in vec4 aLayer3;
layout(location = 7) in vec4 aLayer4;
layout(location = 8) in vec4 aMore;
uniform mat4 uView;
out vec4 vColor;
out vec2 vBetween;
out vec4 vLayer0;
out vec4 vLayer1;
out vec4 vLayer2;
out vec4 vLayer3;
out vec4 vLayer4;
out vec4 vMore;
out float vAway;
void main() {
  gl_Position = uView * vec4(aPlace, 1.0);
  vAway = gl_Position.w;
  vec3 c = aColor.rgb;
  vColor = vec4(mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c)), aColor.a);
  vBetween = aBetween;
  vLayer0 = aLayer0;
  vLayer1 = aLayer1;
  vLayer2 = aLayer2;
  vLayer3 = aLayer3;
  vLayer4 = aLayer4;
  vMore = aMore;
}`;

const FRAGMENT = `#version 300 es
precision highp float;
precision highp int;
uniform sampler2D uPicture0;
uniform sampler2D uPicture1;
uniform sampler2D uPicture2;
uniform sampler2D uPicture3;
uniform sampler2D uPicture4;
uniform highp sampler2D uBody;
uniform int uLayers;
uniform int uKind[${MOST_LAYERS}];
uniform int uChannels[${MOST_LAYERS}];
uniform int uMixing[${MOST_LAYERS}];
uniform vec3 uShare[${MOST_LAYERS}]; // how much of the layer, how much it bends, how far it zooms
uniform float uCover;
uniform float uGlow;
uniform float uLit;
uniform float uGray;
uniform vec2 uAlpha;
uniform vec2 uEdges;
uniform vec2 uFar; // what makes a distance from what the depth picture holds
uniform float uNearer;
uniform vec2 uSoft;
uniform bool uFree;
uniform bool uCut;
uniform vec3 uCutBy; // soft edge below and above; whether the picture's opacity counts there
uniform float uCutOwn;
in vec4 vColor;
in vec2 vBetween;
in vec4 vLayer0;
in vec4 vLayer1;
in vec4 vLayer2;
in vec4 vLayer3;
in vec4 vLayer4;
in vec4 vMore;
in float vAway;
out vec4 result;

vec4 look(int i, vec2 at) {
  if (i == 0) return texture(uPicture0, at);
  if (i == 1) return texture(uPicture1, at);
  if (i == 2) return texture(uPicture2, at);
  if (i == 3) return texture(uPicture3, at);
  return texture(uPicture4, at);
}
vec4 laid(int i) {
  if (i == 0) return vLayer0;
  if (i == 1) return vLayer1;
  if (i == 2) return vLayer2;
  if (i == 3) return vLayer3;
  return vLayer4;
}
vec3 seen(vec3 c) { return mix(c * 12.92, 1.055 * pow(max(c, 0.0), vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c)); }
float gray(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
float bright(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }

// Which parts of a layer count, on top of what there is.
vec4 parts(vec4 all, vec4 l, int channels, float less) {
  float keep = 1.0 - less;
  if (channels == 0) return vec4(l.rgb, all.a * keep);
  if (channels == 2) return vec4(all.rgb * keep, l.a);
  if (channels == 3) return vec4(l.rgb, all.a * l.a);
  if (channels == 4) return vec4(mix(all.rgb, l.rgb, l.a), all.a);
  if (channels == 5) return vec4(mix(all.rgb, l.rgb, bright(l.rgb)), all.a);
  if (channels == 6) return vec4(l.rgb, bright(l.rgb));
  if (channels == 7) return vec4(all.rgb * keep, bright(l.rgb));
  if (channels == 8) return vec4(all.rgb, all.a * bright(l.rgb));
  if (channels == 9) return vec4(l.r, l.r * keep, l.r * keep, all.a * keep);
  if (channels == 10) return vec4(l.g * keep, l.g, l.g * keep, all.a * keep);
  if (channels == 11) return vec4(l.b * keep, l.b * keep, l.b, all.a * keep);
  if (channels == 12) return vec4(l.r, l.r * keep, l.r * keep, l.r);
  if (channels == 13) return vec4(l.g * keep, l.g, l.g * keep, l.g);
  if (channels == 14) return vec4(l.b * keep, l.b * keep, l.b, l.b);
  return l;
}

vec4 mixed(vec4 all, vec4 l, int how) {
  if (how == 1) return all * l * 2.0;
  if (how == 2) return l;
  if (how == 3) return all + l;
  if (how == 4) return all - l;
  if (how == 5) return (all + l) * 0.5;
  if (how == 6) return vec4(all.rgb * gray(l.rgb), l.a);
  return all * l;
}

void main() {
  float away = vAway - uNearer;
  float behind = 0.0;
  if (!uFree || uSoft.y > uSoft.x) {
    behind = uFar.y / (texelFetch(uBody, ivec2(gl_FragCoord.xy), 0).r * 2.0 - 1.0 + uFar.x);
    if (!uFree && away > behind) discard;
  }
  vec4 all = vec4(1.0);
  int before = 0;
  vec2 last = vec2(vLayer0.x / vMore.x, vLayer0.y);
  for (int i = 0; i < uLayers; i++) {
    vec4 at = laid(i);
    vec4 l;
    float share = uShare[i].x;
    if (uKind[i] == ${2}) {
      // Colors to look up by how bright it is so far.
      vec4 own = i == 0 ? look(0, vec2(0.5)) : all;
      bool byAlpha = uChannels[i] == 2 || uChannels[i] == 7;
      bool whole = uChannels[i] == 1 || uChannels[i] == 3 || uChannels[i] == 6 || uChannels[i] == 8 || uChannels[i] > 11;
      vec3 from = byAlpha ? own.aaa : whole ? own.rgb * own.a : own.rgb;
      l = look(i, vec2((gray(seen(from)) + at.x) * at.z, at.y));
      l.a = byAlpha ? bright(l.rgb) : own.a;
      share *= at.w;
    } else {
      at.xz /= vMore.x;
      l = look(i, at.xy);
      if (i < 2) {
        float between = i == 0 ? vBetween.x : vBetween.y;
        if (between > 0.0) l = mix(l, look(i, at.zw), between);
      }
      if (uKind[i] == 1 || uKind[i] == 4) {
        // Two sizes of the picture, one growing into the other.
        float t = fract(uShare[i].z);
        float eased = t / (1.0 - 0.4 * (1.0 - t));
        vec2 middle = at.xy - 0.5;
        l = mix(look(i, middle * mix(1.0, 0.0625, eased) + 0.5), look(i, middle * mix(4.0, 1.0, eased) + 0.5), eased * eased);
      }
      if (uKind[i] == 3 || uKind[i] == 4) l = look(before, last - (seen(l.rgb).xy - 0.5) * 2.0 * uShare[i].y * vMore.w * 0.125 * l.a);
      before = i;
      last = at.xy;
    }
    float less = uMixing[i] == 4 ? 1.0 : 0.0;
    all = clamp(mix(all, mixed(all, parts(all, l, uChannels[i], less), uMixing[i]), share), 0.0, 1.0);
  }
  vec3 color = vColor.rgb * all.rgb;
  color = mix(color, vec3(gray(color)), uGray);
  float alpha = all.a;
  if (uEdges.x < uEdges.y) alpha = smoothstep(uEdges.x, uEdges.y, alpha);
  alpha = clamp(alpha * uAlpha.x + uAlpha.y, 0.0, 1.0);
  if (uCut) {
    float over = alpha - vMore.y;
    float under = vMore.y + vMore.z - alpha;
    float band = min(uCutBy.x > 0.0 ? clamp(over / uCutBy.x, 0.0, 1.0) : step(1e-5, over), uCutBy.y > 0.0 ? clamp(under / uCutBy.y, 0.0, 1.0) : step(1e-5, under));
    alpha = max(uCutBy.z, alpha) * band * max(uCutOwn, vColor.a);
  } else alpha *= vColor.a;
  if (uSoft.y > uSoft.x) alpha *= clamp((behind - away - uSoft.x) / (uSoft.y - uSoft.x), 0.0, 1.0);
  color *= uLit * uGlow;
  result = vec4(color * mix(alpha, 1.0, clamp(-uCover, 0.0, 1.0)), alpha * abs(uCover));
}`;

const OVER_VERTEX = `#version 300 es
void main() {
  gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4.0 - 1.0, 0.0, 1.0);
}`;

/** The same curve from light to screen as the model's (`viewer3d.ts`), and back. */
const OVER_FRAGMENT = `#version 300 es
precision highp float;
uniform highp sampler2D uEffects;
uniform sampler2D uModel;
// The backdrop on the page: its colors in the middle, further out and in the
// corners, where the second one is, and one over the size of the picture.
uniform vec3 uPage[3];
uniform vec3 uPageAt;
uniform bool uAlone;
out vec4 result;
vec3 page() {
  vec2 at = gl_FragCoord.xy * uPageAt.yz;
  // An ellipse around 50% 38% from the top that goes through the farthest corners.
  float t = length(vec2((at.x - 0.5) / 0.5, (1.0 - at.y - 0.38) / 0.62)) / sqrt(2.0);
  return t < uPageAt.x ? mix(uPage[0], uPage[1], t / uPageAt.x) : mix(uPage[1], uPage[2], min((t - uPageAt.x) / (1.0 - uPageAt.x), 1.0));
}
vec3 shown(vec3 light) {
  light = light * (1.0 + light / 9.0) / (1.0 + light);
  return pow(light * 1.25, vec3(1.0 / 2.2));
}
vec3 light(vec3 shown) {
  vec3 t = pow(clamp(shown, 0.0, 1.0), vec3(2.2)) / 1.25;
  return (sqrt((1.0 - t) * (1.0 - t) + t * 4.0 / 9.0) - (1.0 - t)) * 4.5;
}
void main() {
  ivec2 at = ivec2(gl_FragCoord.xy);
  vec4 effect = texelFetch(uEffects, at, 0);
  vec4 model = texelFetch(uModel, at, 0);
  if (effect == vec4(0.0)) {
    result = model;
    return;
  }
  effect.a = clamp(effect.a, 0.0, 1.0);
  float open = (1.0 - model.a) * (1.0 - effect.a);
  vec3 back = uAlone ? vec3(0.0) : page();
  vec3 behind = model.rgb + back * (1.0 - model.a);
  vec3 seen = min(shown(light(behind) * (1.0 - effect.a) + max(effect.rgb, 0.0)), 1.0);
  if (uAlone) result = vec4(seen, max(1.0 - open, max(seen.r, max(seen.g, seen.b))));
  else result = vec4(max(seen - back * open, 0.0), 1.0 - open);
}`;

/** What the drawing needs to know about how the model was drawn. */
export interface View {
  matrix: Float32Array;
  camera: Camera;
  /** What makes a distance from the depth picture: added, and divided by. */
  far: [number, number];
  /** How bright it is where nothing shines on it in particular. */
  light: number;
  /** The backdrop on the page: in the middle, further out and how far, in the corners. */
  page: [Vec, Vec, number, Vec];
  /** For a picture without a background. */
  alone: boolean;
}

export class Painter {
  private cards: WebGLProgram;
  private over: WebGLProgram;
  private places = new Map<string, WebGLUniformLocation | null>();
  private array: WebGLVertexArrayObject;
  private corners: WebGLBuffer;
  private order: WebGLBuffer;
  private ordered = 0;
  private room = 0;
  private albums = new Map<Album, WebGLTexture[]>();
  private ramps = new Map<string, WebGLTexture>();
  private repeat: WebGLSampler;
  private stop: WebGLSampler;
  private size = [0, 0];
  private light: WebGLTexture | null = null;
  private depth: WebGLTexture | null = null;
  private model: WebGLTexture | null = null;
  private into: WebGLFramebuffer | null = null;
  private body: WebGLFramebuffer | null = null;
  private fine: boolean;

  constructor(private gl: WebGL2RenderingContext) {
    const program = (vertex: string, fragment: string) => {
      const p = gl.createProgram()!;
      for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
        const s = gl.createShader(kind)!;
        gl.shaderSource(s, source);
        gl.compileShader(s);
        if (!gl.getShaderParameter(s, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(`The drawing program for effects does not work here: ${gl.getShaderInfoLog(s) ?? ""}`);
        gl.attachShader(p, s);
        gl.deleteShader(s);
      }
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error(`The drawing program for effects does not work here: ${gl.getProgramInfoLog(p) ?? ""}`);
      return p;
    };
    this.cards = program(VERTEX, FRAGMENT);
    this.over = program(OVER_VERTEX, OVER_FRAGMENT);
    // Without it bright light is cut off at white; everything else stays the same.
    this.fine = gl.getExtension("EXT_color_buffer_float") !== null;
    this.array = gl.createVertexArray()!;
    this.corners = gl.createBuffer()!;
    this.order = gl.createBuffer()!;
    gl.bindVertexArray(this.array);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.corners);
    let at = 0;
    [3, 4, 2, 4, 4, 4, 4, 4, 4].forEach((size, index) => {
      gl.enableVertexAttribArray(index);
      gl.vertexAttribPointer(index, size, gl.FLOAT, false, CORNER * 4, at * 4);
      at += size;
    });
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.order);
    gl.bindVertexArray(null);
    const sampler = (wrap: number) => {
      const s = gl.createSampler()!;
      gl.samplerParameteri(s, gl.TEXTURE_WRAP_S, wrap);
      gl.samplerParameteri(s, gl.TEXTURE_WRAP_T, wrap);
      gl.samplerParameteri(s, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.samplerParameteri(s, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      return s;
    };
    this.repeat = sampler(gl.REPEAT);
    this.stop = sampler(gl.CLAMP_TO_EDGE);
  }

  private place(program: WebGLProgram, name: string) {
    const key = (program === this.cards ? "c" : "o") + name;
    if (!this.places.has(key)) this.places.set(key, this.gl.getUniformLocation(program, name));
    return this.places.get(key)!;
  }

  /** Takes the pictures of effects along; `drop` lets go of them. */
  take({ info, bytes, data }: Effects) {
    const { gl } = this;
    if (this.albums.has(info)) return;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    const pictures = info.pictures.map((p) => {
      const t = gl.createTexture()!;
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, p.width, p.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(bytes, data + p.at, p.width * p.height * 4));
      gl.generateMipmap(gl.TEXTURE_2D);
      return t;
    });
    this.albums.set(info, pictures);
  }

  drop(album: Album) {
    for (const t of this.albums.get(album) ?? []) this.gl.deleteTexture(t);
    this.albums.delete(album);
    if (this.albums.size > 0) return;
    for (const t of this.ramps.values()) this.gl.deleteTexture(t);
    this.ramps.clear();
  }

  /** The colors of a gradient as a picture one pixel high. */
  private ramp(stops: number[][]): WebGLTexture {
    const key = JSON.stringify(stops);
    const known = this.ramps.get(key);
    if (known) return known;
    const { gl } = this;
    const pixels = new Uint8Array(256 * 4);
    for (let x = 0; x < 256; x++) {
      const t = x / 255;
      let end = 0;
      while (end < stops.length && stops[end]![0]! < t) end++;
      const [a, b] = [stops[Math.max(0, end - 1)]!, stops[Math.min(stops.length - 1, end)]!];
      const share = b[0]! > a[0]! ? Math.min(1, Math.max(0, (t - a[0]!) / (b[0]! - a[0]!))) : 0;
      for (let k = 0; k < 4; k++) pixels[x * 4 + k] = Math.round(a[k + 1]! + (b[k + 1]! - a[k + 1]!) * share);
    }
    const t = gl.createTexture()!;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, 256, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    gl.generateMipmap(gl.TEXTURE_2D);
    this.ramps.set(key, t);
    return t;
  }

  /** Makes the pictures that are drawn into as large as the canvas. */
  private fit(width: number, height: number) {
    if (this.size[0] === width && this.size[1] === height && this.light) return;
    const { gl } = this;
    for (const t of [this.light, this.depth, this.model]) if (t) gl.deleteTexture(t);
    const picture = (inside: number, format: number, type: number) => {
      const t = gl.createTexture()!;
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texImage2D(gl.TEXTURE_2D, 0, inside, width, height, 0, format, type, null);
      for (const [name, value] of [[gl.TEXTURE_MIN_FILTER, gl.NEAREST], [gl.TEXTURE_MAG_FILTER, gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]] as const) gl.texParameteri(gl.TEXTURE_2D, name, value);
      return t;
    };
    gl.activeTexture(gl.TEXTURE0);
    this.light = this.fine ? picture(gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT) : picture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE);
    this.depth = picture(gl.DEPTH_COMPONENT24, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT);
    this.model = picture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE);
    this.into ??= gl.createFramebuffer()!;
    this.body ??= gl.createFramebuffer()!;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.into);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.light, 0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.body);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, this.depth, 0);
    gl.drawBuffers([gl.NONE]);
    gl.readBuffer(gl.NONE);
    this.size = [width, height];
  }

  /** Puts the effects over what the canvas shows. `body` draws the model again, only for how far away it is. */
  draw(cards: Cards, view: View, width: number, height: number, body: () => void) {
    const { gl } = this;
    if (cards.batches.length === 0) return;
    this.fit(width, height);
    gl.viewport(0, 0, width, height);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.body);
    body();

    gl.bindFramebuffer(gl.FRAMEBUFFER, this.into);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.useProgram(this.cards);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.CULL_FACE);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.bindVertexArray(this.array);
    this.fill(cards);
    const at = (name: string) => this.place(this.cards, name);
    gl.uniformMatrix4fv(at("uView"), false, view.matrix);
    gl.uniform2fv(at("uFar"), view.far);
    for (let i = 0; i < MOST_LAYERS; i++) gl.uniform1i(at(`uPicture${i}`), i);
    gl.uniform1i(at("uBody"), MOST_LAYERS);
    gl.activeTexture(gl.TEXTURE0 + MOST_LAYERS);
    gl.bindTexture(gl.TEXTURE_2D, this.depth);
    for (const { look, first, count } of cards.batches) {
      this.wear(look, view.light);
      gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_INT, first * 4);
    }
    for (let i = 0; i < MOST_LAYERS; i++) gl.bindSampler(i, null);

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.model);
    gl.copyTexSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 0, 0, width, height);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.light);
    gl.useProgram(this.over);
    gl.uniform1i(this.place(this.over, "uEffects"), 0);
    gl.uniform1i(this.place(this.over, "uModel"), 1);
    const [middle, further, where, corners] = view.page;
    gl.uniform3fv(this.place(this.over, "uPage[0]"), [...middle, ...further, ...corners]);
    gl.uniform3f(this.place(this.over, "uPageAt"), where, 1 / width, 1 / height);
    gl.uniform1i(this.place(this.over, "uAlone"), view.alone ? 1 : 0);
    gl.disable(gl.BLEND);
    gl.depthMask(false);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.depthMask(true);
    gl.bindVertexArray(null);
  }

  private fill(cards: Cards) {
    const { gl } = this;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.corners);
    const used = cards.corners.subarray(0, cards.count * CORNER);
    if (cards.count > this.room) {
      this.room = Math.ceil(cards.count * 1.5);
      gl.bufferData(gl.ARRAY_BUFFER, this.room * CORNER * 4, gl.DYNAMIC_DRAW);
    }
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, used);
    const quads = this.room / 4;
    if (quads > this.ordered) {
      this.ordered = Math.ceil(quads);
      const order = new Uint32Array(this.ordered * 6);
      for (let q = 0; q < this.ordered; q++) order.set([0, 1, 2, 2, 1, 3].map((k) => q * 4 + k), q * 6);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, order, gl.STATIC_DRAW);
    }
  }

  /** Sets everything that one way of drawing has for itself. */
  private wear(look: Look, light: number) {
    const { gl } = this;
    const at = (name: string) => this.place(this.cards, name);
    const pictures = this.albums.get(look.album) ?? [];
    gl.uniform1i(at("uLayers"), look.layers.length);
    gl.uniform1iv(at("uKind[0]"), look.layers.map((l) => l.kind));
    gl.uniform1iv(at("uChannels[0]"), look.layers.map((l) => l.channels));
    gl.uniform1iv(at("uMixing[0]"), look.layers.map((l) => l.mixing));
    gl.uniform3fv(at("uShare[0]"), look.layers.flatMap((l) => [l.share(-1), l.warp(-1), l.zoom(-1)]));
    look.layers.forEach((layer, i) => {
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindSampler(i, null);
      const picture = layer.stops ? this.ramp(layer.stops) : pictures[layer.picture!]!;
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(gl.TEXTURE_2D, picture);
      gl.bindSampler(i, layer.clamped || layer.stops ? this.stop : this.repeat);
    });
    gl.uniform1f(at("uCover"), look.cover);
    gl.uniform1f(at("uGlow"), look.glow(-1));
    gl.uniform1f(at("uLit"), look.bright(-1) + look.lit(-1) * light);
    gl.uniform1f(at("uGray"), Math.min(1, Math.max(0, look.gray(-1))));
    const [low, high] = [look.low(-1), look.high(-1)];
    gl.uniform2f(at("uAlpha"), 1 / (high - low || 1), -low);
    gl.uniform2fv(at("uEdges"), look.edges ?? [1, 0]);
    gl.uniform1f(at("uNearer"), look.nearer(-1));
    gl.uniform1i(at("uFree"), look.free ? 1 : 0);
    gl.uniform2fv(at("uSoft"), look.soft ? [look.soft[0](-1), look.soft[1](-1)] : [0, 0]);
    gl.uniform1i(at("uCut"), look.cut ? 1 : 0);
    if (look.cut) {
      const soft = look.cut.soft(-1);
      gl.uniform3f(at("uCutBy"), look.cut.window ? soft / 2 : soft, look.cut.window ? soft / 2 : 0, look.cut.opaque[0]);
      gl.uniform1f(at("uCutOwn"), look.cut.opaque[1]);
    }
  }

  dispose() {
    const { gl } = this;
    for (const album of [...this.albums.keys()]) this.drop(album);
    for (const t of [this.light, this.depth, this.model]) if (t) gl.deleteTexture(t);
    for (const f of [this.into, this.body]) if (f) gl.deleteFramebuffer(f);
    gl.deleteBuffer(this.corners);
    gl.deleteBuffer(this.order);
    gl.deleteVertexArray(this.array);
    gl.deleteSampler(this.repeat);
    gl.deleteSampler(this.stop);
    gl.deleteProgram(this.cards);
    gl.deleteProgram(this.over);
  }
}
