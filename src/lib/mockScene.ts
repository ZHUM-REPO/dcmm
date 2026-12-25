// A small made-up model for the preview in the browser: a figure of boxes
// with a "gun" that can be in the hand or on the hip. Its color says where it
// comes from, so a check can tell the mod's from the game's.

import { paintColor, type Recolor } from "./recolor";
import type { SceneCloth } from "./cloth";
import type { EffectsInfo } from "./effects/player";
import type { SceneInfo } from "./viewer/scene";

interface MockLook {
  name: string;
  body: [number, number, number];
  own: boolean;
  look: number;
  choices: boolean;
  missing: string[];
  /** The gun's texture is one the game shares, so its colors stay. */
  shared?: boolean;
  /** All of it wears one material. */
  onePiece?: boolean;
  /** Painted already, as a saved skin is. */
  recolor?: Recolor;
  /** Parts that are not in it any more. */
  hidden?: string[];
  /** It has bones: one for the body, one for the head and one for the gun. */
  bones?: boolean;
  /** The piece at the hip is cloth, with a bone of its own: made sticking out sideways, it hangs down when it may swing. */
  cloth?: boolean;
}

export function mockScene({ name, body, own, look, choices, missing, shared = false, onePiece = false, recolor, hidden = [], bones = false, cloth = false }: MockLook): ArrayBuffer {
  const parts: number[][] = [];
  let length = 0;
  const place = (bytes: Uint8Array) => {
    const at = length;
    const padded = Math.ceil(bytes.length / 4) * 4;
    const block = new Uint8Array(padded);
    block.set(bytes);
    parts.push(Array.from(block));
    length += padded;
    return at;
  };
  /** A box: the middle of its floor, and its size. */
  const box = (x: number, y: number, z: number, w: number, d: number, h: number) => {
    const vertices = new DataView(new ArrayBuffer(24 * 28));
    const indices: number[] = [];
    const sides: [number, number][] = [
      [0, 1],
      [0, -1],
      [1, 1],
      [1, -1],
      [2, 1],
      [2, -1],
    ];
    const size = [w / 2, d / 2, h / 2];
    const middle = [x, y, z + h / 2];
    sides.forEach(([axis, sign], side) => {
      const [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
      [
        [-1, -1],
        [1, -1],
        [1, 1],
        [-1, 1],
      ].forEach(([a, b], corner) => {
        const at = (side * 4 + corner) * 28;
        const p = [0, 0, 0];
        p[axis] = sign * size[axis]!;
        p[u] = a! * size[u]!;
        p[v] = b! * size[v]!;
        for (let i = 0; i < 3; i++) {
          vertices.setFloat32(at + i * 4, middle[i]! + p[i]!, true);
          vertices.setInt8(at + 12 + i, i === axis ? sign * 127 : 0);
        }
        vertices.setFloat32(at + 16, (a! + 1) / 2, true);
        vertices.setFloat32(at + 20, (b! + 1) / 2, true);
        vertices.setUint32(at + 24, 0xffffffff, true);
      });
      const first = side * 4;
      indices.push(...(sign > 0 ? [0, 1, 2, 0, 2, 3] : [0, 2, 1, 0, 3, 2]).map((i) => first + i));
    });
    return { vertices: new Uint8Array(vertices.buffer), indices: new Uint8Array(new Uint32Array(indices).buffer) };
  };
  /** Its parts are named by the material they wear, each with some of the boxes. */
  const mesh = (label: string, options: number[] | null, material: number, pieces: [string, ReturnType<typeof box>[]][]) => {
    const boxes = pieces.flatMap((p) => p[1]);
    const hung = new DataView(new ArrayBuffer(boxes.length * 24 * 12));
    pieces.flatMap(([wears, own]) => own.map(() => (wears === "mock_body" ? 0 : wears === "mock_head" ? 1 : wears === "mock_holster" && cloth ? 3 : 2))).forEach((bone, i) => {
      for (let v = i * 24; v < (i + 1) * 24; v++) {
        hung.setUint16(v * 12, bone, true);
        hung.setUint8(v * 12 + 8, 255);
      }
    });
    let first = 0;
    const vertices = new Uint8Array(boxes.length * 24 * 28);
    const indices = new Uint32Array(boxes.length * 36);
    boxes.forEach((b, i) => {
      vertices.set(b.vertices, i * 24 * 28);
      new Uint32Array(b.indices.buffer).forEach((n, k) => (indices[i * 36 + k] = n + i * 24));
    });
    return {
      name: label,
      options,
      vertices: boxes.length * 24,
      verticesAt: place(vertices),
      groundsAt: null,
      bonesAt: bones ? place(new Uint8Array(hung.buffer)) : null,
      indices: indices.length,
      indicesAt: place(new Uint8Array(indices.buffer)),
      parts: pieces
        .map(([wears, own]) => {
          const part = { material, wears: `models/mock/${onePiece ? "mock_body" : wears}.vmat`, first, count: own.length * 36, tint: [1, 1, 1, 1] as [number, number, number, number] };
          first += part.count;
          return part;
        })
        .filter((p) => !hidden.includes(p.wears)),
    };
  };
  const plain = {
    normal: null,
    occlusion: null,
    glow: null,
    tintMask: null,
    tint: [1, 1, 1] as [number, number, number],
    adjust: [1, 1, 1] as [number, number, number],
    average: [0.2, 0.2, 0.2] as [number, number, number],
    glowTint: [1, 1, 1] as [number, number, number],
    glowScale: 0,
    glowColor: 1,
    cut: null,
    blend: "solid" as const,
    opacity: 1,
    twoSided: false,
    unlit: false,
    paint: 0,
  };
  const skin: [number, number, number] = look === 1 ? [235, 190, 60] : body;
  const picture = (label: string, plain: [number, number, number], paint: boolean) => {
    const color = recolor && paint ? paintColor(recolor, plain, label).color : plain;
    return { name: label, own, paint, sheet: null, width: 2, height: 2, channels: 4, at: place(new Uint8Array([...color, 255, ...color, 255, ...color, 255, ...color, 255])) };
  };
  const pictures = [picture("skin.vtex_c", skin, true), picture("gun.vtex_c", [90, 90, 95], !shared)];
  const meshes = [
    mesh("body", null, 0, [
      ["mock_body", [box(0, -8, 0, 11, 11, 42), box(0, 8, 0, 11, 11, 42), box(0, 0, 42, 16, 30, 32)]],
      ["mock_head", [box(0, 0, 76, 14, 14, 16)]],
    ]),
    mesh("gun", choices ? [1] : null, 1, [["mock_gun", [box(16, 22, 44, 26, 5, 8)]]]),
    ...(choices ? [mesh("hip", [2], 1, [["mock_holster", [box(0, 18, 26, 6, 5, 24)]]])] : []),
  ];
  const info: SceneInfo = {
    name,
    own,
    triangles: meshes.reduce((n, m) => n + m.indices / 3, 0),
    span: [0, 92],
    mirrored: false,
    bones: bones ? (cloth ? 4 : 3) : 0,
    cloth: bones && cloth ? STRAP : null,
    meshes,
    choices: choices
      ? [
          {
            name: "gun",
            options: [
              { name: "in_hand", number: 1, on: true },
              { name: "on_hip", number: 2, on: false },
            ],
          },
        ]
      : [],
    looks: choices
      ? [
          [0, "default"],
          [1, "gold"],
        ]
      : [[0, "default"]],
    look,
    materials: [
      { ...plain, name: "skin.vmat", own, color: 0 },
      { ...plain, name: "gun.vmat", own, color: 1 },
    ],
    pictures,
    missing,
  };
  let json = new TextEncoder().encode(JSON.stringify(info));
  const padded = new Uint8Array(Math.ceil(json.length / 4) * 4).fill(32);
  padded.set(json);
  json = padded;
  const out = new Uint8Array(8 + json.length + length);
  out.set(new TextEncoder().encode("DCM3"));
  new DataView(out.buffer).setUint32(4, json.length, true);
  out.set(json, 8);
  let at = 8 + json.length;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out.buffer;
}

/** The cloth of the figure: a point on the body, and the piece at the hip a rod's length away from it. */
const STRAP: SceneCloth = {
  nodes: 2,
  fixed: 1,
  steady: 1,
  led: 2,
  bone: [0, 3],
  rest: [
    [0, 18, 50],
    [0, 30, 50],
  ],
  follows: [[1, 0, 1]],
  spring: [0, 0],
  tie: [0, 0],
  fall: [360, 360],
  damp: [0, 0],
  radius: [0, 1],
  mask: [0xffff, 0xffff],
  rods: [[0, 1, 12, 12, 0]],
  ropes: [],
  strays: [],
  bases: [],
  aims: [],
  locks: [],
  held: [],
  fits: [],
  capsules: [],
  balls: [],
  blocks: [],
  ground: [],
  groundRadius: 0,
};

/** What the figure can do: for each frame how far each bone is moved sideways and up. */
const MOVES: Record<string, { seconds: number; frames: [number, number][][] }> = {
  // Standing still, with the head up in the air.
  ui_hero_select: { seconds: 0.3, frames: [[[0, 0], [0, 18], [0, 0]]] },
  // From one side to the other, the gun ahead.
  weapon_run_n: { seconds: 1, frames: [[[-30, 0], [-30, 0], [-20, 0]], [[30, 0], [30, 0], [40, 0]]] },
  weapon_run_ne: { seconds: 1, frames: [[[0, 0], [0, 0], [0, 0]]] },
  ability_sleep_dagger: { seconds: 0.5, frames: [[[0, 0], [0, 0], [0, 0]], [[0, 0], [0, 0], [0, 30]]] },
  turn_left: { seconds: 0.5, frames: [[[0, 0], [0, 0], [0, 0]]] },
};

/** `named`: with the ability they belong to. */
export const mockMoves = (named = false) => Object.keys(MOVES).sort().map((name) => ({ path: `models/mock/clips/${name}.vnmclip_c`, name, ...(named && name.startsWith("ability_") ? { ability: "Sleep Dagger" } : {}) }));

/** `cloth`: for the figure with a piece of cloth, whose bone no animation moves. */
export function mockMotion(path: string, cloth = false): ArrayBuffer {
  const { seconds, frames } = MOVES[path.split("/").at(-1)!.replace(".vnmclip_c", "")]!;
  const bones = cloth ? 4 : 3;
  const out = new DataView(new ArrayBuffer(16 + frames.length * bones * 48));
  [..."DCMA"].forEach((c, i) => out.setUint8(i, c.charCodeAt(0)));
  out.setUint32(4, frames.length, true);
  out.setUint32(8, bones, true);
  out.setFloat32(12, seconds, true);
  frames
    .flatMap((frame) => (cloth ? [...frame, [0, 0] as [number, number]] : frame))
    .forEach(([side, up], i) => [1, 0, 0, 0, 0, 1, 0, side, 0, 0, 1, up].forEach((v, k) => out.setFloat32(16 + i * 48 + k * 4, v, true)));
  return out.buffer as ArrayBuffer;
}

/** What of effects the figure shows: those it has by itself, those that go with a movement, a chosen one, or none. */
type MockEffects = "none" | "own" | "along" | "chosen";

/** Dots that rise from the figure's hand: green ones, blue ones a moment after a movement began, or gold ones. */
export function mockEffects(what: MockEffects): ArrayBuffer {
  const side = 4;
  const some = what !== "none";
  const color = { none: [], own: [40, 230, 60, 255], along: [30, 70, 255, 255], chosen: [250, 200, 20, 255] }[what];
  const path = { none: "", own: "particles/mock/dots.vpcf_c", along: "particles/mock/dagger_cast.vpcf_c", chosen: "particles/mock/shield.vpcf_c" }[what];
  const info: EffectsInfo = {
    roots: [{ effect: 0, points: [{ number: 0, bone: 1, place: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 100] }], ...(what === "along" ? { start: 0.1, again: true } : {}) }],
    effects: [
      {
        path,
        own: true,
        settings: { m_nMaxParticles: 16, m_ConstantColor: color, m_flConstantRadius: 6, m_flConstantLifespan: 1 },
        steps: {
          make: [{ _class: "C_OP_ContinuousEmitter", m_flEmitRate: 4 }],
          start: [{ _class: "C_INIT_CreateWithinSphereTransform", m_LocalCoordinateSystemSpeedMin: [0, 0, 20], m_LocalCoordinateSystemSpeedMax: [0, 0, 20] }],
          // The last one is not in any list: it is logged, and the rest plays all the same.
          work: [{ _class: "C_OP_Decay" }, { _class: "C_OP_BasicMovement" }, { _class: "C_OP_MadeUp" }],
          draw: [{ _class: "C_OP_RenderSprites", m_flSelfIllumAmount: 1, m_flDiffuseAmount: 0, m_vecTexturesInput: [{ picture: 0 }] }],
        },
        children: [],
        kept: null,
      },
    ],
    pictures: [{ name: "materials/mock/dot.vtex_c", own: true, width: side, height: side, at: 0 }],
    kept: [],
    missing: [],
  };
  const text = new TextEncoder().encode(JSON.stringify(some ? info : { roots: [], effects: [], pictures: [], kept: [], missing: [] }));
  const length = Math.ceil(text.length / 4) * 4;
  const out = new Uint8Array(8 + length + (some ? side * side * 4 : 0)).fill(32, 8, 8 + length).fill(255, 8 + length);
  out.set([..."DCME"].map((c) => c.charCodeAt(0)));
  new DataView(out.buffer).setUint32(4, length, true);
  out.set(text, 8);
  return out.buffer;
}
