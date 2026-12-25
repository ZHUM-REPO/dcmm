// How the particles of an effect look: flat cards that face the viewer,
// trails behind what moves, ribbons from one particle to the next. This turns
// them into triangles; `paint.ts` draws those.

import type { Run } from "./run";
import { clamp, FIELD, isTriple, mix, type Num, type Settings, type Tri, type Vec } from "./values";

/** Frames of a picture that belong together, as `particles.rs` reads them. */
export interface FrameRun {
  number: number;
  once: boolean;
  /** How long it stands, left, top, right, bottom, and what is left of that where the rest was empty. */
  frames: number[][];
}

/** Pictures that effects share. Who draws them keeps them under this. */
export interface Album {
  pictures: { width: number; height: number; at: number; runs?: FrameRun[] }[];
}

/** What a layer does with its picture. */
export const KIND = { plain: 0, zoom: 1, ramp: 2, warp: 3, warpZoom: 4 } as const;
const KINDS: Record<string, number> = { ZOOM: KIND.zoom, "1D_COLOR_LOOKUP": KIND.ramp, UVDISTORTION: KIND.warp, UVDISTORTION_ZOOM: KIND.warpZoom };
/** Which parts of a picture count, in the order the drawing program has them. */
const CHANNELS = ["RGB", "RGBA", "A", "RGB_A", "RGB_ALPHAMASK", "RGB_RGBMASK", "RGBA_RGBALPHA", "A_RGBALPHA", "RGB_A_RGBALPHA", "R", "G", "B", "RALPHA", "GALPHA", "BALPHA"];
const MIXES = ["MULTIPLY", "MOD2X", "REPLACE", "ADD", "SUBTRACT", "AVERAGE", "LUMINANCE"];
/** What makes a layer's setting another one for each particle. */
const BY = ["NONE", "PARTICLE_AGE", "ANIMATION_FRAME", "SHADER_EXTRA_DATA1", "SHADER_EXTRA_DATA2", "PARTICLE_ALPHA", "SHADER_RADIUS", "ROLL", "YAW", "PITCH", "RANDOM", "NEG_RANDOM", "RANDOM_TIME", "NEG_RANDOM_TIME"];

export interface Layer {
  /** Its place in the list of pictures, or the colors it runs through. */
  picture: number | null;
  stops: number[][] | null;
  kind: number;
  channels: number;
  mixing: number;
  clamped: boolean;
  share: Num;
  warp: Num;
  zoom: Num;
  scale: [Num, Num];
  offset: [Num, Num];
  turn: Num;
  anywhere: boolean;
  by: { scale: number; u: number; v: number; turn: number; zoom: number; warp: number; share: number };
}

/** Where the viewer is, and what is right, up and towards it. */
export interface Camera {
  eye: Vec;
  right: Vec;
  up: Vec;
  from: Vec;
}

/** Numbers for a corner: place, color, how far between two frames (twice),
 *  five layers of four, the weight of what is across, what cuts it off (two),
 *  how much one layer bends another. */
export const CORNER = 3 + 4 + 2 + 5 * 4 + 1 + 2 + 1;
export const MOST_LAYERS = 5;

export interface Batch {
  look: Look;
  first: number;
  count: number;
}

/** The triangles of all effects, one after the other. */
export class Cards {
  corners = new Float32Array(4096 * CORNER);
  count = 0;
  batches: Batch[] = [];

  clear() {
    this.count = 0;
    this.batches = [];
  }

  /** Room for four more corners; where the first one goes. */
  room(): number {
    if ((this.count + 4) * CORNER > this.corners.length) {
      const more = new Float32Array(this.corners.length * 2);
      more.set(this.corners);
      this.corners = more;
    }
    this.count += 4;
    return (this.count - 4) * CORNER;
  }
}

const name = (value: unknown, before: string) => (typeof value === "string" ? value.replace(before, "") : "");
const cross = (a: Vec, b: Vec): Vec => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = (v: Vec, other: Vec = [1, 0, 0]): Vec => {
  const l = Math.hypot(...v);
  return l > 1e-9 ? [v[0] / l, v[1] / l, v[2] / l] : other;
};
const part = (x: number) => x - Math.floor(x);

/** Across a ribbon that goes this way and faces that. */
function across(way: Vec, facing: Vec): Vec {
  const out = cross(way, facing);
  if (Math.hypot(...out) > 1e-6) return unit(out);
  return unit(cross(way, Math.abs(way[2]) < 0.999 ? [0, 0, 1] : [1, 0, 0]));
}

/** A point on the smooth line through the middle two of four. */
const line = (a: number, b: number, c: number, d: number, t: number) => 0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t * t * t);
const slope = (a: number, b: number, c: number, d: number, t: number) => 0.5 * (c - a + (4 * a - 10 * b + 8 * c - 2 * d) * t + (9 * b - 3 * a - 9 * c + 3 * d) * t * t);

/** One way an effect is drawn. */
export class Look {
  readonly layers: Layer[];
  readonly kind: string;
  /** How much of what is behind stays: 1 like paint, 0 like light. */
  readonly cover: number;
  readonly glow: Num;
  readonly bright: Num;
  readonly lit: Num;
  readonly gray: Num;
  readonly low: Num;
  readonly high: Num;
  readonly nearer: Num;
  readonly free: boolean;
  readonly soft: [Num, Num] | null;
  readonly edges: [number, number] | null;
  readonly cut: { by: number; window: number; soft: Num; opaque: [number, number] } | null;
  readonly blends: boolean;
  private size: Num;
  private alpha: Num;
  private rolls: Num;
  private color: Tri;
  private second: number;
  private orientation: string;
  private rate: number;
  private ages: string;
  private perSecond: boolean;
  private crops: boolean;
  /** How large something may look: a radius for each step away from the viewer. Beyond the middle two it fades. */
  private bounds: [Num, Num, Num, Num];
  /** Seen this much from the front it begins to fade, and is gone. */
  private front: [number, number] | null;

  constructor(private run: Run, private step: Settings, readonly album: Album) {
    const num = (key: string, other: number) => run.number(step[key], other);
    const flag = (key: string, other: boolean) => (typeof step[key] === "boolean" ? (step[key] as boolean) : typeof step[key] === "number" ? step[key] !== 0 : other);
    this.kind = name(step._class, "C_OP_Render");
    this.layers = ((step.m_vecTexturesInput as Settings[] | undefined) ?? []).filter((l) => l.m_bEnabled !== false).flatMap((l) => this.layer(l)).slice(0, MOST_LAYERS);
    const blend = name(step.m_nOutputBlendMode, "PARTICLE_OUTPUT_BLEND_MODE_");
    this.cover = { ADD: 0, BLEND_ADD: -1, HALF_BLEND_ADD: 0.5, NEG_HALF_BLEND_ADD: -0.5 }[blend] ?? 1;
    const [more, again] = [num("m_flOverbrightFactor", 1), num("m_flAddSelfAmount", 0)];
    this.glow = (i) => more(i) * (1 + Math.max(0, again(i)));
    this.bright = num("m_flSelfIllumAmount", 0);
    this.lit = num("m_flDiffuseAmount", 1);
    this.gray = num("m_flDesaturation", 0);
    this.low = num("m_flSourceAlphaValueToMapToZero", 0);
    this.high = num("m_flSourceAlphaValueToMapToOne", 1);
    this.nearer = num("m_flDepthBias", 0);
    this.free = flag("m_bDisableZBuffering", false);
    this.soft = name(step.m_nFeatheringMode, "PARTICLE_DEPTH_FEATHERING_").startsWith("ON") ? [num("m_flFeatheringMinDist", 0), num("m_flFeatheringMaxDist", 15)] : null;
    const fixed = (key: string, other: number) => (typeof step[key] === "number" ? (step[key] as number) : other);
    this.edges = flag("m_bDistanceAlpha", false) && flag("m_bSoftEdges", false) ? [fixed("m_flEdgeSoftnessEnd", 0.5), fixed("m_flEdgeSoftnessStart", 0.6)] : null;
    const by = BY.indexOf(name(step.m_nPerParticleAlphaReference, "SPRITECARD_TEXTURE_PP_SCALE_") || "NONE");
    const opaque = name(step.m_nAlphaReferenceType, "PARTICLE_ALPHA_REFERENCE_");
    this.cut = by > 0 ? { by, window: Math.max(0, BY.indexOf(name(step.m_nPerParticleAlphaRefWindow, "SPRITECARD_TEXTURE_PP_SCALE_") || "NONE")), soft: num("m_flAlphaReferenceSoftness", 0), opaque: [opaque.startsWith("OPAQUE") ? 1 : 0, opaque.endsWith("OPAQUE") ? 1 : 0] } : null;
    this.blends = flag("m_bBlendFramesSeq0", true);
    this.size = num("m_flRadiusScale", 1);
    this.alpha = num("m_flAlphaScale", 1);
    this.rolls = num("m_flRollScale", 1);
    this.color = run.triple(step.m_vecColorScale, [1, 1, 1]);
    this.second = fixed("m_nAlpha2Field", FIELD.alpha2);
    this.orientation = name(step.m_nOrientationType, "PARTICLE_ORIENTATION_") || "SCREEN_ALIGNED";
    this.rate = fixed("m_flAnimationRate", 0.1);
    this.ages = name(step.m_nAnimationType, "ANIMATION_TYPE_") || "FIXED_RATE";
    this.perSecond = flag("m_bAnimateInFPS", false);
    const crop = name(step.m_nCropTextureOverride, "PARTICLE_SEQUENCE_CROP_OVERRIDE_");
    this.crops = crop === "FORCE_ON" || (crop !== "FORCE_OFF" && this.layers.slice(1).every((l) => l.kind === KIND.ramp));
    const line = this.kind !== "Sprites";
    this.bounds = [num("m_flMinSize", 0), num("m_flStartFadeSize", line ? 1000 : 1e8), num("m_flEndFadeSize", line ? 2000 : 2e8), num("m_flMaxSize", line ? 2000 : 5000)];
    const front: [number, number] = [fixed("m_flStartFadeDot", 1), fixed("m_flEndFadeDot", 2)];
    this.front = front[0] < 1 && front[1] > front[0] ? front : null;
    this.fixed = fixed;
    this.flag = flag;
    this.num = num;
    // The lists have to be there before particles come.
    for (const field of [FIELD.place, FIELD.was, FIELD.color, FIELD.alpha, FIELD.radius, FIELD.roll, FIELD.yaw, FIELD.pitch, FIELD.normal, FIELD.run, FIELD.secondRun, FIELD.trail, FIELD.extra1, FIELD.extra2, FIELD.frame, FIELD.life]) run.flock.list(field);
  }
  private fixed: (key: string, other: number) => number;
  private flag: (key: string, other: boolean) => boolean;
  private num: (key: string, other: number) => Num;

  private layer(l: Settings): Layer[] {
    const kind = name(l.m_nTextureType, "SPRITECARD_TEXTURE_");
    // Bumps and the ways frames flow into each other are not drawn.
    if (kind === "NORMALMAP" || kind === "ANIMMOTIONVEC") return [];
    const stops = l.m_bReplaceTextureWithGradient ? ((l.m_Gradient as number[][] | undefined) ?? null) : null;
    const picture = typeof l.picture === "number" ? l.picture : null;
    if (!stops && picture === null) return [];
    const c = (l.m_TextureControls ?? {}) as Settings;
    const num = (key: string, other: number) => this.run.number(c[key], other);
    const by = (key: string) => Math.max(0, BY.indexOf(name(c[`m_nPerParticle${key}`], "SPRITECARD_TEXTURE_PP_SCALE_") || "NONE"));
    return [
      {
        picture,
        stops,
        kind: KINDS[kind] ?? KIND.plain,
        channels: Math.max(0, CHANNELS.indexOf(name(l.m_nTextureChannels, "SPRITECARD_TEXTURE_CHANNEL_MIX_") || "RGBA")),
        mixing: Math.max(0, MIXES.indexOf(name(l.m_nTextureBlendMode, "SPRITECARD_TEXTURE_BLEND_") || "MULTIPLY")),
        clamped: c.m_bClampUVs === true || c.m_bClampUVs === 1,
        share: this.run.number(l.m_flTextureBlend, 1),
        warp: num("m_flDistortion", 0),
        zoom: num("m_flZoomScale", 0),
        scale: [num("m_flFinalTextureScaleU", 1), num("m_flFinalTextureScaleV", 1)],
        offset: [num("m_flFinalTextureOffsetU", 0), num("m_flFinalTextureOffsetV", 0)],
        turn: num("m_flFinalTextureUVRotation", 0),
        anywhere: c.m_bRandomizeOffsets === true || c.m_bRandomizeOffsets === 1,
        by: { scale: by("Scale"), u: by("OffsetU"), v: by("OffsetV"), turn: by("Rotation"), zoom: by("Zoom"), warp: by("Distortion"), share: by("Blend") },
      },
    ];
  }

  /** What a layer's setting is multiplied with for a particle. */
  private each(by: number, i: number, key: number): number {
    if (by === 0) return 1;
    const { flock } = this.run;
    const age = () => this.run.age - flock.list(FIELD.born)[i]!;
    const any = () => part(Math.sin(flock.list(FIELD.id)[i]! * 12.9898 + key * 78.233) * 43758.5453);
    switch (by) {
      case 1:
        return age() + 1;
      case 2:
        return age() * this.rate + 1;
      case 3:
        return flock.list(FIELD.extra1)[i]!;
      case 4:
        return flock.list(FIELD.extra2)[i]!;
      case 5:
        return flock.list(FIELD.alpha)[i]!;
      case 6:
        return flock.list(FIELD.radius)[i]!;
      case 7:
        return flock.list(FIELD.roll)[i]!;
      case 8:
        return flock.list(FIELD.yaw)[i]!;
      case 9:
        return flock.list(FIELD.pitch)[i]!;
      case 10:
        return any();
      case 11:
        return any() * 2 - 1;
      case 12:
        return age() * any() + 1;
      default: {
        const v = any() * 2 - 1;
        return age() * v + Math.sign(v);
      }
    }
  }

  /** Where a layer's picture is for a particle: what makes its place from a
   *  place on the card. Along a `ribbon` it lies the same everywhere, but for
   *  what each particle has for itself. */
  private laid(n: number, i: number, ribbon = false): Laid {
    const layer = this.layers[n]!;
    const { flock } = this.run;
    // The settings of a layer are the same for all particles; what `by` names makes them different.
    const scale = [layer.scale[0](-1), layer.scale[1](-1)].map((v) => (Math.abs(v) < 1e-6 ? 1e-6 : v)) as [number, number];
    const runs = layer.picture === null ? undefined : this.album.pictures[layer.picture]?.runs;
    const key = n * 10;
    const anywhere = (more: number) => (!layer.anywhere ? 0 : ribbon ? part(Math.sin(key + more) * 43758.5453) : this.each(10, i, key + more));
    if (layer.kind === KIND.ramp) {
      const more = anywhere(7);
      const by = this.each(layer.by.scale, i, key);
      return { ramp: [layer.offset[0](-1) * this.each(layer.by.u, i, key + 1) + more, (layer.offset[1](-1) * this.each(layer.by.v, i, key + 2)) / (scale[1] * by), 1 / (scale[0] * by), this.each(layer.by.share, i, key + 6)] };
    }
    if (runs?.length) {
      const wanted = Math.round(flock.list(n === 0 ? FIELD.run : FIELD.secondRun)[i]!);
      const run = runs.find((r) => r.number === wanted) ?? runs[0]!;
      const whole = run.frames.reduce((sum, f) => sum + f[0]!, 0) || 1;
      const speed = (layer.turn(-1) || 1) * (this.ages === "MANUAL_FRAMES" ? 1 : this.rate);
      const age = this.ages === "MANUAL_FRAMES" ? flock.list(FIELD.frame)[i]! : this.run.age - flock.list(FIELD.born)[i]!;
      const lived = this.ages === "FIT_LIFETIME" ? age / Math.max(1e-6, flock.list(FIELD.life)[i]!) : age;
      let t = (lived * speed) / (this.perSecond ? whole : 1);
      t = (run.once ? clamp(t, 0, 0.9999) : part(t)) * whole;
      let now = 0;
      while (now < run.frames.length - 1 && t >= run.frames[now]![0]!) t -= run.frames[now++]![0]!;
      const next = now + 1 < run.frames.length ? now + 1 : run.once ? now : 0;
      const [a, b] = [run.frames[now]!, run.frames[next]!];
      const left = (f: number[]) => (f.length < 9 ? [0, 0, 1, 1] : [(f[5]! - f[1]!) / (f[3]! - f[1]!), (f[6]! - f[2]!) / (f[4]! - f[2]!), (f[7]! - f[1]!) / (f[3]! - f[1]!), (f[8]! - f[2]!) / (f[4]! - f[2]!)]);
      const [c, d] = [left(a), left(b)];
      return {
        tiles: [a.slice(1, 5), b.slice(1, 5)],
        between: this.blends && a[0]! > 0 ? clamp(t / a[0]!, 0, 1) : 0,
        window: [Math.min(c[0]!, d[0]!), Math.min(c[1]!, d[1]!), Math.max(c[2]!, d[2]!), Math.max(c[3]!, d[3]!)],
        scale,
        offset: [layer.offset[0](-1), layer.offset[1](-1)],
      };
    }
    const by = this.each(layer.by.scale, i, key) || 1;
    const angle = (layer.turn(-1) * this.each(layer.by.turn, i, key + 3) * Math.PI) / 180;
    return {
      turn: [Math.cos(angle), Math.sin(angle)],
      scale: [scale[0] * by, scale[1] * by],
      offset: [
        // Going around at whole numbers would tear a ribbon where one particle is past it and the next is not.
        (ribbon ? layer.offset[0](-1) * this.each(layer.by.u, i, key + 1) + 0.5 : part(layer.offset[0](-1) * this.each(layer.by.u, i, key + 1) + 0.5)) + anywhere(7),
        (ribbon ? layer.offset[1](-1) * this.each(layer.by.v, i, key + 2) + 0.5 : part(layer.offset[1](-1) * this.each(layer.by.v, i, key + 2) + 0.5)) + anywhere(8),
      ],
    };
  }

  /** Writes the picture's place of a corner for all layers. */
  private write(to: Float32Array, at: number, laid: Laid[], u: number, v: number, u0: number, v0: number, weight: number) {
    for (let n = 0; n < laid.length; n++) {
      const l = laid[n]!;
      const o = at + 9 + n * 4;
      if (l.ramp) {
        for (let k = 0; k < 4; k++) to[o + k] = l.ramp[k]!;
      } else if (l.tiles) {
        const [x, y] = [u / l.scale![0] + l.offset![0], v / l.scale![1] + l.offset![1]];
        for (let k = 0; k < 2; k++) {
          const tile = l.tiles[k]!;
          to[o + k * 2] = mix(tile[0]!, tile[2]!, x) * weight;
          to[o + k * 2 + 1] = mix(tile[1]!, tile[3]!, y);
        }
        if (n < 2) to[at + 7 + n] = l.between!;
      } else {
        const [x, y] = [u0 - 0.5, v0 - 0.5];
        const [c, s] = l.turn!;
        to[o] = to[o + 2] = ((x * c - y * s) / l.scale![0] + l.offset![0]) * weight;
        to[o + 1] = to[o + 3] = (x * s + y * c) / l.scale![1] + l.offset![1];
        if (n < 2) to[at + 7 + n] = 0;
      }
    }
    to[at + 29] = weight;
  }

  /** The color and opacity of a particle, as it goes into the drawing program. */
  private tint(i: number, out: number[]): number {
    const { flock } = this.run;
    const [color, by] = [flock.list(FIELD.color), [1, 1, 1] as Vec];
    this.color(-1, by);
    for (let k = 0; k < 3; k++) out[k] = clamp(color[i * 3 + k]! * by[k]!, 0, 1);
    const second = this.second < 0 || this.second === 19 || isTriple(this.second) ? 1 : flock.list(this.second)[i]!;
    return (out[3] = clamp(flock.list(FIELD.alpha)[i]! * second * this.alpha(-1), 0, 1));
  }

  /** How large something is drawn at a place, and how much of it is left where it would fill the view. */
  private sized(camera: Camera, x: number, y: number, z: number, radius: number): [number, number] {
    const away = Math.max(1e-3, Math.hypot(camera.eye[0] - x, camera.eye[1] - y, camera.eye[2] - z));
    const [least, start, end, most] = this.bounds.map((b) => b(-1) * away) as [number, number, number, number];
    return [Math.min(Math.max(radius, least), most), radius <= start ? 1 : radius >= end ? 0 : 1 - (radius - start) / (end - start)];
  }

  /** The number a particle is cut off at, how far from there on it is seen, and how much a layer bends the one before it. */
  private cutAt(i: number): [number, number, number] {
    const bends = this.layers.findIndex((l) => l.kind === KIND.warp || l.kind === KIND.warpZoom);
    const warp = bends < 0 ? 1 : this.each(this.layers[bends]!.by.warp, i, bends * 10 + 5);
    return this.cut ? [1 - this.each(this.cut.by, i, 91), this.each(this.cut.window, i, 92), warp] : [0, 1, warp];
  }

  /** Adds what there is to be seen of the effect now. */
  build(cards: Cards, camera: Camera) {
    const first = cards.count;
    if (this.layers.length === 0 || this.run.flock.count === 0) return;
    if (this.kind === "Sprites") this.sprites(cards, camera);
    else if (this.kind === "Trails") this.trails(cards, camera);
    else this.ropes(cards, camera);
    if (cards.count > first) cards.batches.push({ look: this, first: (first / 4) * 6, count: ((cards.count - first) / 4) * 6 });
  }

  /** From the farthest to the nearest, so that what covers does so in the right order. */
  private order(camera: Camera): number[] {
    const place = this.run.flock.list(FIELD.place);
    const all = Array.from({ length: this.run.flock.count }, (_, i) => i);
    if (this.cover === 0) return all;
    const far = all.map((i) => place[i * 3]! * camera.from[0] + place[i * 3 + 1]! * camera.from[1] + place[i * 3 + 2]! * camera.from[2]);
    return all.sort((a, b) => far[a]! - far[b]!);
  }

  private sprites(cards: Cards, camera: Camera) {
    const { flock } = this.run;
    const [place, radius, rolls, yaws, pitches, normals] = [FIELD.place, FIELD.radius, FIELD.roll, FIELD.yaw, FIELD.pitch, FIELD.normal].map((f) => flock.list(f)) as [Float32Array, Float32Array, Float32Array, Float32Array, Float32Array, Float32Array];
    const [size, spin] = [this.size(-1), this.rolls(-1)];
    const straight = this.orientation.endsWith("PARTICLE_NORMAL") && !this.flag("m_bUseYawWithNormalAligned", false);
    const [dx, dy] = [this.num("m_flCenterXOffset", 0)(-1), this.num("m_flCenterYOffset", 0)(-1)];
    const color = [1, 1, 1, 1];
    for (const i of this.order(camera)) {
      const at0: Vec = [place[i * 3]!, place[i * 3 + 1]!, place[i * 3 + 2]!];
      const [r, left] = this.sized(camera, ...at0, radius[i]! * size);
      if (this.tint(i, color) * left < 1 / 255 || !(Math.abs(r) > 1e-4)) continue;
      const [right, up] = this.axes(camera, [normals[i * 3]!, normals[i * 3 + 1]!, normals[i * 3 + 2]!], rolls[i]! * spin, straight ? 0 : yaws[i]!, pitches[i]!);
      let share = left;
      if (this.front) {
        const facing = unit(cross(right, up));
        const seen = Math.abs(facing[0] * (camera.eye[0] - at0[0]) + facing[1] * (camera.eye[1] - at0[1]) + facing[2] * (camera.eye[2] - at0[2])) / Math.max(1e-6, Math.hypot(camera.eye[0] - at0[0], camera.eye[1] - at0[1], camera.eye[2] - at0[2]));
        const t = clamp((seen - this.front[0]) / (this.front[1] - this.front[0]), 0, 1);
        share *= 1 - t * t * (3 - 2 * t);
      }
      if (share < 1) for (let k = 0; k < 4; k++) color[k] = color[k]! * share;
      const laid = this.layers.map((_, n) => this.laid(n, i));
      const window = this.crops ? (laid[0]!.window ?? [0, 0, 1, 1]) : [0, 0, 1, 1];
      const cut = this.cutAt(i);
      let at = cards.room();
      for (const [cu, cv] of [[0, 0], [1, 0], [0, 1], [1, 1]] as const) {
        const [u, v] = [window[cu * 2]!, window[cv * 2 + 1]!];
        const [x, y] = [(u * 2 - 1 + dx) * r, (1 - v * 2 + dy) * r];
        for (let k = 0; k < 3; k++) cards.corners[at + k] = at0[k]! + right[k]! * x + up[k]! * y;
        cards.corners.set(color, at + 3);
        this.write(cards.corners, at, laid, u, v, u, v, 1);
        cards.corners.set(cut, at + 30);
        at += CORNER;
      }
    }
  }

  /** What is right and up on a card. */
  private axes(camera: Camera, normal: Vec, roll: number, yaw: number, pitch: number): [Vec, Vec] {
    let [right, up]: [Vec, Vec] = [camera.right, camera.up];
    switch (this.orientation) {
      case "SCREEN_Z_ALIGNED":
        up = [0, 0, 1];
        right = unit(cross(up, camera.from));
        break;
      case "WORLD_Z_ALIGNED":
        [right, up] = [[0, -1, 0], [1, 0, 0]];
        break;
      case "ALIGN_TO_PARTICLE_NORMAL": {
        const n = unit(normal, [0, 0, 1]);
        up = unit(cross(n, Math.abs(n[2]) > 0.9 ? [1, 0, 0] : [0, 0, 1]));
        right = cross(n, up);
        break;
      }
      case "SCREENALIGN_TO_PARTICLE_NORMAL": {
        const n = unit(normal, [0, 0, 1]);
        const w = cross(n, [-camera.from[0], -camera.from[1], -camera.from[2]]);
        if (Math.hypot(...w) > 1e-6) [right, up] = [n, unit(w)];
        break;
      }
      case "FULL_3AXIS_ROTATION": {
        const [sp, cp, sy, cy, sr, cr] = [Math.sin(pitch), Math.cos(pitch), Math.sin(yaw), Math.cos(yaw), Math.sin(roll), Math.cos(roll)];
        return [[cp * cy, cp * sy, -sp], [sr * sp * cy - cr * sy, sr * sp * sy + cr * cy, sr * cp]];
      }
    }
    if (roll !== 0) {
      const [c, s] = [Math.cos(roll), Math.sin(roll)];
      const [a, b] = [right, up];
      right = [a[0] * c + b[0] * s, a[1] * c + b[1] * s, a[2] * c + b[2] * s];
      up = [b[0] * c - a[0] * s, b[1] * c - a[1] * s, b[2] * c - a[2] * s];
    }
    if (yaw !== 0) {
      // Around what is up: a half turn is the picture seen from behind.
      const [c, s] = [Math.cos(yaw), Math.sin(yaw)];
      const side = cross(up, right);
      right = [right[0] * c + side[0] * s, right[1] * c + side[1] * s, right[2] * c + side[2] * s];
    }
    return [right, up];
  }

  private trails(cards: Cards, camera: Camera) {
    const { run } = this;
    const { flock } = run;
    const from = this.fixed("m_nPrevPntSource", FIELD.was);
    const [place, was, trail, radius, born, normals] = [FIELD.place, isTriple(from) ? from : FIELD.was, FIELD.trail, FIELD.radius, FIELD.born, FIELD.normal].map((f) => flock.list(f)) as [Float32Array, Float32Array, Float32Array, Float32Array, Float32Array, Float32Array];
    const [most, least, scale, fade, thin, shift] = [this.fixed("m_flMaxLength", 2000), this.fixed("m_flMinLength", 0), this.fixed("m_flLengthScale", 1), this.fixed("m_flLengthFadeInTime", 0), this.fixed("m_flConstrainRadiusToLengthRatio", 1), this.fixed("m_flForwardShift", 0)];
    const speed = this.flag("m_bIgnoreDT", false) || from !== FIELD.was || run.step <= 0 ? 1 : 1 / run.step;
    const [head, tail] = [this.num("m_flRadiusHeadTaper", 1), this.num("m_flRadiusTaper", 1)];
    const [headAlpha, tailAlpha] = [this.num("m_flHeadAlphaScale", 1), this.num("m_flTailAlphaScale", 1)];
    const [headColor, tailColor]: [Vec, Vec] = [[1, 1, 1], [1, 1, 1]];
    run.triple(this.step.m_vecHeadColorScale, [1, 1, 1])(-1, headColor);
    run.triple(this.step.m_vecTailColorScale, [1, 1, 1])(-1, tailColor);
    const size = this.size(-1);
    const color = [1, 1, 1, 1];
    for (const i of this.order(camera)) {
      if (this.tint(i, color) < 1 / 255) continue;
      const at0: Vec = [place[i * 3]!, place[i * 3 + 1]!, place[i * 3 + 2]!];
      const gone: Vec = [was[i * 3]! - at0[0], was[i * 3 + 1]! - at0[1], was[i * 3 + 2]! - at0[2]];
      const far = Math.max(1e-9, Math.hypot(...gone));
      const way = unit(gone);
      const length = clamp(scale * trail[i]! * far * speed * Math.min(1, (run.age - born[i]!) / Math.max(fade, 1e-9)), least, most);
      const [r, left] = this.sized(camera, ...at0, Math.min(radius[i]! * size, thin * length));
      if (!(r > 1e-4) || left === 0) continue;
      const facing: Vec = this.orientation === "ALIGN_TO_PARTICLE_NORMAL" ? [normals[i * 3]!, normals[i * 3 + 1]!, normals[i * 3 + 2]!] : this.orientation === "WORLD_Z_ALIGNED" ? [0, 0, 1] : [camera.eye[0] - at0[0], camera.eye[1] - at0[1], camera.eye[2] - at0[2]];
      const wide = across(way, facing);
      const laid = this.layers.map((_, n) => this.laid(n, i));
      const cut = this.cutAt(i);
      let at = cards.room();
      for (const [cu, cv] of [[0, 0], [1, 0], [0, 1], [1, 1]] as const) {
        const [width, much, tint] = cv === 0 ? [r * head(i), headAlpha(i), headColor] : [r * tail(i), tailAlpha(i), tailColor];
        const along = length * (cv - shift);
        for (let k = 0; k < 3; k++) {
          cards.corners[at + k] = at0[k]! + way[k]! * along + wide[k]! * (cu * 2 - 1) * width;
          cards.corners[at + 3 + k] = clamp(color[k]! * tint[k]!, 0, 1) * left;
        }
        cards.corners[at + 6] = clamp(color[3]! * much, 0, 1) * left;
        this.write(cards.corners, at, laid, cu, cv, cu, cv, Math.max(1e-3, width));
        cards.corners.set(cut, at + 30);
        at += CORNER;
      }
    }
  }

  private ropes(cards: Cards, camera: Camera) {
    const { run } = this;
    const { flock } = run;
    const [place, radius, normals] = [FIELD.place, FIELD.radius, this.fixed("m_nVectorFieldForOrientation", FIELD.normal)].map((f) => flock.list(f)) as [Float32Array, Float32Array, Float32Array];
    const count = flock.count;
    const loop = this.flag("m_bClosedLoop", false);
    const back = this.flag("m_bReverseOrder", false);
    if (count < 2) return;
    const size = this.size(-1);
    const world = Math.max(1e-3, this.num("m_flTextureVWorldSize", 10)(-1));
    const [scroll, offset] = [this.num("m_flTextureVScrollRate", 0)(-1), this.num("m_flTextureVOffset", 0)(-1)];
    const [byField, times] = [this.flag("m_bUseScalarForTextureCoordinate", false) ? flock.list(this.fixed("m_nScalarFieldForTextureCoordinate", FIELD.born)) : null, this.fixed("m_flScalarAttributeTextureCoordScale", 1)];
    const clampV = this.flag("m_bClampV", false);
    // As many pieces between two particles as the game takes for a rope this large, but not more than are seen.
    const parts = clamp(Math.min(this.fixed("m_nMaxTesselation", 128), Math.max(this.fixed("m_nMinTesselation", 1), Math.ceil(96 / count))), 1, 32);
    const index = (n: number) => {
      const at = loop ? (n + count) % count : clamp(n, 0, count - 1);
      return back ? count - 1 - at : at;
    };
    const tints = Array.from({ length: count }, (_, i) => {
      const color = [1, 1, 1, 1];
      this.tint(i, color);
      return color;
    });
    let passed = scroll * run.age;
    let last: Vec | null = null;
    const varies = this.cut !== null || this.layers.some((l) => Object.values(l.by).some((by) => by > 0));
    const other = new Float32Array(CORNER);
    for (let n = 0; n < (loop ? count : count - 1); n++) {
      const [a, b, c, d] = [index(n - 1), index(n), index(n + 1), index(n + 2)];
      const length = Math.hypot(place[c * 3]! - place[b * 3]!, place[c * 3 + 1]! - place[b * 3 + 1]!, place[c * 3 + 2]! - place[b * 3 + 2]!);
      const [v0, v1] = byField ? [byField[b]! * times, byField[c]! * times] : [passed, passed + length];
      passed += length;
      if (!(length > 1e-6)) {
        last = null;
        continue;
      }
      const laid = this.layers.map((_, l) => this.laid(l, b, true));
      const cut = this.cutAt(b);
      const next = varies ? { laid: this.layers.map((_, l) => this.laid(l, c, true)), cut: this.cutAt(c) } : null;
      const ends = [0, 1].map(() => ({ at: [0, 0, 0] as Vec, wide: [0, 0, 0] as Vec, r: 0, t: 0, left: 1 }));
      const point = (t: number, out: (typeof ends)[number]) => {
        const way: Vec = [0, 0, 0];
        for (let k = 0; k < 3; k++) {
          const four = [place[a * 3 + k]!, place[b * 3 + k]!, place[c * 3 + k]!, place[d * 3 + k]!] as const;
          out.at[k] = line(...four, t);
          way[k] = slope(...four, t);
        }
        const facing: Vec = this.orientation === "ALIGN_TO_PARTICLE_NORMAL" ? ([0, 1, 2].map((k) => mix(normals[b * 3 + k]!, normals[c * 3 + k]!, t)) as Vec) : this.orientation === "WORLD_Z_ALIGNED" ? [0, 0, 1] : [camera.eye[0] - out.at[0], camera.eye[1] - out.at[1], camera.eye[2] - out.at[2]];
        out.wide = across(unit(way), facing);
        if (last && out.wide[0] * last[0] + out.wide[1] * last[1] + out.wide[2] * last[2] < 0) out.wide = [-out.wide[0], -out.wide[1], -out.wide[2]];
        last = out.wide;
        [out.r, out.left] = this.sized(camera, ...out.at, Math.max(0, line(radius[a]!, radius[b]!, radius[c]!, radius[d]!, t)) * size);
        out.t = t;
      };
      point(0, ends[1]!);
      for (let p = 1; p <= parts; p++) {
        [ends[0], ends[1]] = [ends[1]!, ends[0]!];
        point(p / parts, ends[1]);
        let at = cards.room();
        for (const [cu, cv] of [[0, 0], [1, 0], [0, 1], [1, 1]] as const) {
          const end = ends[cv]!;
          for (let k = 0; k < 3; k++) cards.corners[at + k] = end.at[k]! + end.wide[k]! * (1 - cu * 2) * end.r;
          for (let k = 0; k < 4; k++) cards.corners[at + 3 + k] = mix(tints[b]![k]!, tints[c]![k]!, end.t) * end.left;
          const v = (mix(v0, v1, end.t) + offset) / world;
          const along = clampV ? clamp(v, 0, 1) : v;
          this.write(cards.corners, at, laid, cu, end.t, cu, along, Math.max(1e-3, end.r));
          cards.corners.set(cut, at + 30);
          if (next) {
            // From how it lies at one particle to how it lies at the next; which frame is shown does not blend.
            this.write(other, 0, next.laid, cu, end.t, cu, along, Math.max(1e-3, end.r));
            other.set(next.cut, 30);
            for (let l = 0; l < laid.length; l++) if (!laid[l]!.tiles) for (let k = 9 + l * 4; k < 13 + l * 4; k++) cards.corners[at + k] = mix(cards.corners[at + k]!, other[k]!, end.t);
            for (let k = 30; k < CORNER; k++) cards.corners[at + k] = mix(cards.corners[at + k]!, other[k]!, end.t);
          }
          at += CORNER;
        }
      }
    }
  }
}

/** How a layer's picture lies on a card: a tile of it, the whole of it turned and moved, or colors to look up. */
interface Laid {
  ramp?: number[];
  tiles?: number[][];
  between?: number;
  window?: number[];
  turn?: [number, number];
  scale?: [number, number];
  offset?: [number, number];
}
