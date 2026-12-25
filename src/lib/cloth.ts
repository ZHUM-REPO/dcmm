// What hangs on a model and swings: coats, hair, straps. The game throws
// points about that are tied to each other and to the body; `cloth.rs` reads
// which. Here they are thrown about for the 3D preview, near enough to look
// right, not as the game does it to the number: points fall, are drawn to
// where the animation would have them, keep their distances, stay out of the
// body's shapes and above the ground, and the bones of the cloth are put where
// the points are.

/** The cloth of a model, as `cloth.rs` reads it. Places are where the model was made. */
export interface SceneCloth {
  nodes: number;
  /** The first so many go where the animation has them, */
  fixed: number;
  /** and the first so many of those turn with it too. */
  steady: number;
  /** From here on a node is put where others are. */
  led: number;
  /** The bone a node is, or -1. */
  bone: number[];
  rest: [number, number, number][];
  /** For a node no animation moves: node, bone, share. */
  follows: [number, number, number][];
  spring: number[];
  tie: number[];
  fall: number[];
  damp: number[];
  radius: number[];
  mask: number[];
  /** Two nodes, the least and the most they are apart, the part of the way the first gives. */
  rods: [number, number, number, number, number][];
  ropes: number[][];
  /** A node, the one whose place in the animation it stays near, how near. */
  strays: [number, number, number][];
  /** A node, and the two lines by which it turns. */
  bases: [number, number, number, number, number][];
  /** A node that is placed from another, or points at it. */
  aims: [number, number][];
  /** A node and the next one of its chain. */
  locks: [number, number][];
  held: number[];
  fits: { node: number; members: [number, number][] }[];
  capsules: { bone: number; mask: number; ends: [[number, number, number, number], [number, number, number, number]] }[];
  balls: { bone: number; mask: number; at: [number, number, number, number] }[];
  blocks: { bone: number; mask: number; middle: [number, number, number]; along: [[number, number, number], [number, number, number], [number, number, number]]; half: [number, number, number] }[];
  ground: number[];
  groundRadius: number;
}

/** The numbers kept for a rod. */
const RODS = 6;
/** A matrix of a bone: three rows of four. */
const MATRIX = 12;
/** One step of the cloth, in seconds. */
export const STEP = 1 / 60;
/** How often the ties are put right in a step. */
const ROUNDS = 6;
/**
 * How much of the way a rod takes its ends when it only keeps two others in a
 * line (it is as long as two rods in a row that it spans). Such rods make a
 * chain or a braid stiff. Taken as hard as the others, a chain that hangs
 * slack between two hands could not hang at all, and would never come to rest.
 */
const BEND = 0.12;
/** Rounds of the rods alone after those. */
const LAST = 4;
/** Rounds of the rods alone when the cloth starts or is carried along. */
const SETTLE = 12;
/** Steps the cloth gets to fall into place before it is first shown: so many for each node there is, */
const FIRST = 30000;
/** but not fewer or more than these. */
const FIRST_LEAST = 60;
const FIRST_MOST = 300;
/** The longest time made up at once: after a pause the cloth does not fall through it all. */
const LONGEST = 0.1;
/** How hard a node drawn with all force is pulled, for each unit it is off. */
const PULL = 30;
/** What a node keeps of its speed in a step. */
const AIR = 0.985;
/** The farthest a node goes in a step of full length. */
const FASTEST = 24;
/**
 * How much faster than by itself a node may be after a step of full length.
 * Rods and shapes put a node where it has to be at once; the speed it keeps
 * from that is held back, or a stiff braid that is in the body's way for a
 * moment is flung about like a whip.
 */
const KICK = 1.2;
/** What a node that lies against the body or the ground keeps of its speed along it, each time it is put right. */
const SLIDES = 0.9;
/** A node that moves less than this in a step is at rest; */
const CALM = 0.004;
/** after so many such steps the cloth sleeps. */
const SLEEPY = 40;

type V3 = [number, number, number];

function cross(a: V3, b: V3): V3 {
  return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
}

/** Three axes at right angles, the first along `a`, the second towards `b`; as columns of nine numbers. */
function frame(a: V3, b: V3, out: Float32Array, at: number): boolean {
  const la = Math.hypot(a[0], a[1], a[2]);
  if (!(la > 1e-6)) return false;
  const x: V3 = [a[0] / la, a[1] / la, a[2] / la];
  const z = cross(x, b);
  const lz = Math.hypot(z[0], z[1], z[2]);
  if (!(lz > 1e-6 * Math.max(1, Math.hypot(b[0], b[1], b[2])))) return false;
  z[0] /= lz;
  z[1] /= lz;
  z[2] /= lz;
  const y = cross(z, x);
  for (let r = 0; r < 3; r++) {
    out[at + r * 3] = x[r]!;
    out[at + r * 3 + 1] = y[r]!;
    out[at + r * 3 + 2] = z[r]!;
  }
  return true;
}

/** The shortest turn that takes the direction `from` to `to`, as nine numbers row by row. */
function arc(from: V3, to: V3, out: Float32Array): boolean {
  const [lf, lt] = [Math.hypot(from[0], from[1], from[2]), Math.hypot(to[0], to[1], to[2])];
  if (!(lf > 1e-6) || !(lt > 1e-6)) return false;
  const u: V3 = [from[0] / lf, from[1] / lf, from[2] / lf];
  const v: V3 = [to[0] / lt, to[1] / lt, to[2] / lt];
  const c = u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
  if (c < -0.9999) {
    // Half a turn, about anything across: twice the axis times itself, less one.
    const axis = cross(u, Math.abs(u[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0]);
    const l2 = axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2];
    for (let r = 0; r < 3; r++) for (let s = 0; s < 3; s++) out[r * 3 + s] = (2 * axis[r]! * axis[s]!) / l2 - (r === s ? 1 : 0);
    return true;
  }
  const w = cross(u, v);
  const k = 1 / (1 + c);
  // I + [w] + [w]^2 / (1 + c)
  out[0] = 1 - k * (w[1] * w[1] + w[2] * w[2]);
  out[1] = -w[2] + k * w[0] * w[1];
  out[2] = w[1] + k * w[0] * w[2];
  out[3] = w[2] + k * w[0] * w[1];
  out[4] = 1 - k * (w[0] * w[0] + w[2] * w[2]);
  out[5] = -w[0] + k * w[1] * w[2];
  out[6] = -w[1] + k * w[0] * w[2];
  out[7] = w[0] + k * w[1] * w[2];
  out[8] = 1 - k * (w[0] * w[0] + w[1] * w[1]);
  return true;
}

/** The turn nearest to the matrix `a` (nine numbers, row by row), starting from the turn `q`. */
function nearestTurn(a: Float32Array, q: Float32Array, out: Float32Array) {
  for (let round = 0; round < 12; round++) {
    const [x, y, z, w] = [q[0]!, q[1]!, q[2]!, q[3]!];
    // The turn's columns.
    const c0: V3 = [1 - 2 * (y * y + z * z), 2 * (x * y + z * w), 2 * (x * z - y * w)];
    const c1: V3 = [2 * (x * y - z * w), 1 - 2 * (x * x + z * z), 2 * (y * z + x * w)];
    const c2: V3 = [2 * (x * z + y * w), 2 * (y * z - x * w), 1 - 2 * (x * x + y * y)];
    const a0: V3 = [a[0]!, a[3]!, a[6]!];
    const a1: V3 = [a[1]!, a[4]!, a[7]!];
    const a2: V3 = [a[2]!, a[5]!, a[8]!];
    const [t0, t1, t2] = [cross(c0, a0), cross(c1, a1), cross(c2, a2)];
    const along = Math.abs(c0[0] * a0[0] + c0[1] * a0[1] + c0[2] * a0[2] + c1[0] * a1[0] + c1[1] * a1[1] + c1[2] * a1[2] + c2[0] * a2[0] + c2[1] * a2[1] + c2[2] * a2[2]) + 1e-9;
    const o: V3 = [(t0[0] + t1[0] + t2[0]) / along, (t0[1] + t1[1] + t2[1]) / along, (t0[2] + t1[2] + t2[2]) / along];
    const angle = Math.hypot(o[0], o[1], o[2]);
    if (!(angle > 1e-7)) break;
    const s = Math.sin(angle / 2) / angle;
    const [dx, dy, dz, dw] = [o[0] * s, o[1] * s, o[2] * s, Math.cos(angle / 2)];
    // q = d * q
    const nx = dw * x + dx * w + dy * z - dz * y;
    const ny = dw * y - dx * z + dy * w + dz * x;
    const nz = dw * z + dx * y - dy * x + dz * w;
    const nw = dw * w - dx * x - dy * y - dz * z;
    const l = Math.hypot(nx, ny, nz, nw) || 1;
    q[0] = nx / l;
    q[1] = ny / l;
    q[2] = nz / l;
    q[3] = nw / l;
  }
  const [x, y, z, w] = [q[0]!, q[1]!, q[2]!, q[3]!];
  out[0] = 1 - 2 * (y * y + z * z);
  out[1] = 2 * (x * y - z * w);
  out[2] = 2 * (x * z + y * w);
  out[3] = 2 * (x * y + z * w);
  out[4] = 1 - 2 * (x * x + z * z);
  out[5] = 2 * (y * z - x * w);
  out[6] = 2 * (x * z - y * w);
  out[7] = 2 * (y * z + x * w);
  out[8] = 1 - 2 * (x * x + y * y);
}

/** How a bone of the cloth gets its turn. */
// biome-ignore lint/suspicious/noConstEnum: read for every point of a cloth, many times a second
const enum Turn {
  /** As the animation has it. */
  None,
  /** From the lines between four nodes. */
  Base,
  /** By pointing at another node. */
  Aim,
  /** As the node before it in its chain. */
  Like,
  /** As a handful of nodes lie together. */
  Fit,
}

export class Swing {
  private readonly count: number;
  /** Where the nodes are, where they were a step ago, and where the animation alone has them. */
  private readonly now: Float32Array;
  private readonly before: Float32Array;
  /**
   * Where the animation alone has the nodes and the shapes of the body, all
   * in one row: as of this moment, as of the step before, and where the frame
   * that is drawn has them. `goal`, `capsules`, `balls` and `blocks` are the
   * parts of the first.
   */
  private readonly body: Float32Array;
  private readonly bodyWas: Float32Array;
  private readonly bodyTo: Float32Array;
  private readonly goal: Float32Array;
  /** Where the animation alone had the nodes a step ago. */
  private readonly gone: Float32Array;
  /** How far each node went in this step by itself, before anything held it. */
  private readonly sped: Float32Array;
  /** The way a node was last put out of a shape or off the ground in this step; nothing where it was not. */
  private readonly pushed: Float32Array;
  /** The rods, those nearest to what holds the cloth first: two nodes, least, most, what the first gives, how hard it holds. */
  private readonly rods: Float32Array;
  /** 1: the node is thrown about. */
  private readonly free: Uint8Array;
  /** Where each node's bones to go with start in the two lists after it. */
  private readonly followFrom: Int32Array;
  private readonly followBone: Int32Array;
  private readonly followShare: Float32Array;
  private readonly turn: Uint8Array;
  /** For `Turn.Base`: its number among the bases. For `Aim`: the node pointed at. For `Like`: the node before. For `Fit`: its number among the fits. */
  private readonly by: Int32Array;
  /** For a node placed from another: that one, else -1. */
  private readonly from: Int32Array;
  /** For each base, how it lay when the model was made (columns). */
  private readonly lay: Float32Array;
  private readonly layOk: Uint8Array;
  /** The turns of the fits so far. */
  private readonly fitTurn: Float32Array;
  /** The turn each node was given this time, for those that take it over. */
  private readonly arcs: Float32Array;
  private readonly arced: Uint8Array;
  /** The bones as the animation alone has them. */
  private anim = new Float32Array(0);
  /** The shapes of the body as they stand now. */
  private readonly capsules: Float32Array;
  private readonly balls: Float32Array;
  private readonly blocks: Float32Array;
  /** Which nodes each shape is for: the capsules, then the balls, then the boxes. */
  private readonly shapeMasks: Uint32Array;
  private started = false;
  /** How long the step before took. */
  private lasted = 0;
  private quiet = 0;
  /** The farthest any node is from where the animation has it, after the last step. */
  off = 0;

  constructor(private readonly cloth: SceneCloth) {
    const n = (this.count = cloth.nodes);
    this.now = new Float32Array(n * 3);
    this.before = new Float32Array(n * 3);
    const [c, b] = [cloth.capsules.length * 8, cloth.balls.length * 4];
    this.body = new Float32Array(n * 3 + c + b + cloth.blocks.length * 15);
    this.bodyWas = new Float32Array(this.body.length);
    this.bodyTo = new Float32Array(this.body.length);
    this.goal = this.body.subarray(0, n * 3);
    this.gone = new Float32Array(n * 3);
    this.sped = new Float32Array(n * 3);
    this.pushed = new Float32Array(n * 3);
    this.capsules = this.body.subarray(n * 3, n * 3 + c);
    this.balls = this.body.subarray(n * 3 + c, n * 3 + c + b);
    this.blocks = this.body.subarray(n * 3 + c + b);
    this.free = new Uint8Array(n);
    for (let i = cloth.fixed; i < Math.min(cloth.led, n); i++) this.free[i] = 1;
    for (const i of cloth.held) this.free[i] = 0;

    // How many rods a node is from one that is held. Put right in this
    // order, one round takes a pull from where the cloth hangs to its hem.
    const depth = new Int32Array(n).fill(-1);
    let rim: number[] = [];
    for (let i = 0; i < n; i++) {
      if (!this.free[i]) {
        depth[i] = 0;
        rim.push(i);
      }
    }
    const tied: number[][] = Array.from({ length: n }, () => []);
    for (const [a, b] of cloth.rods) {
      tied[a]!.push(b);
      tied[b]!.push(a);
    }
    while (rim.length > 0) {
      const next: number[] = [];
      for (const i of rim) {
        for (const j of tied[i]!) {
          if (depth[j]! < 0) {
            depth[j] = depth[i]! + 1;
            next.push(j);
          }
        }
      }
      rim = next;
    }
    const near = (rod: SceneCloth["rods"][number]) => {
      const [a, b] = [depth[rod[0]]!, depth[rod[1]]!];
      return a < 0 || b < 0 ? n * 2 : Math.min(a, b) * 2 + (a === b ? 1 : 0);
    };
    const ordered = cloth.rods.map((rod, k) => [near(rod), k] as const).sort((x, y) => x[0] - y[0] || x[1] - y[1]);
    // The longest rod between each two nodes, to tell which rods span two others.
    const long = new Map<number, number>();
    for (const [a, b, , most] of cloth.rods) {
      const key = Math.min(a, b) * n + Math.max(a, b);
      long.set(key, Math.max(long.get(key) ?? 0, most));
    }
    const spans = (a: number, c: number, most: number) => tied[a]!.some((b) => b !== c && Math.abs((long.get(Math.min(a, b) * n + Math.max(a, b)) ?? Infinity) + (long.get(Math.min(b, c) * n + Math.max(b, c)) ?? Infinity) - most) < most * 0.03);
    this.rods = new Float32Array(ordered.length * RODS);
    ordered.forEach(([, k], at) => {
      const [a, b, least, most, give] = cloth.rods[k]!;
      // A rod from the hem towards where the cloth hangs is turned round.
      const turn = depth[a]! > depth[b]! && depth[b]! >= 0;
      const hard = least > 0 && spans(a, b, most) ? BEND : 1;
      this.rods.set(turn ? [b, a, least, most, 1 - give, hard] : [a, b, least, most, give, hard], at * RODS);
    });

    this.followFrom = new Int32Array(n + 1);
    for (const [node] of cloth.follows) this.followFrom[node + 1]! += 1;
    for (let i = 0; i < n; i++) this.followFrom[i + 1]! += this.followFrom[i]!;
    this.followBone = new Int32Array(cloth.follows.length);
    this.followShare = new Float32Array(cloth.follows.length);
    const filled = new Int32Array(n);
    for (const [node, bone, share] of cloth.follows) {
      const at = this.followFrom[node]! + filled[node]!++;
      this.followBone[at] = bone;
      this.followShare[at] = share;
    }

    this.turn = new Uint8Array(n);
    this.by = new Int32Array(n).fill(-1);
    this.from = new Int32Array(n).fill(-1);
    this.lay = new Float32Array(cloth.bases.length * 9);
    this.layOk = new Uint8Array(cloth.bases.length);
    const rest = (i: number): V3 => cloth.rest[i]!;
    const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    cloth.bases.forEach(([node, x0, x1, y0, y1], k) => {
      this.layOk[k] = frame(sub(rest(x1), rest(x0)), sub(rest(y1), rest(y0)), this.lay, k * 9) ? 1 : 0;
      if (this.layOk[k] && node >= cloth.steady) {
        this.turn[node] = Turn.Base;
        this.by[node] = k;
      }
    });
    // A chain's node points at the next one; the last one turns as the one before.
    const chain = (a: number, b: number) => {
      if (a >= cloth.steady && this.turn[a] === Turn.None) {
        this.turn[a] = Turn.Aim;
        this.by[a] = b;
      }
    };
    for (const [node, target] of cloth.aims) {
      if (node >= cloth.led) this.from[node] = target;
      else chain(node, target);
    }
    for (const [parent, child] of cloth.locks) chain(parent, child);
    for (const rope of cloth.ropes) for (let k = 0; k + 1 < rope.length; k++) chain(rope[k]!, rope[k + 1]!);
    const last = (a: number, b: number) => {
      if (b >= cloth.steady && this.turn[b] === Turn.None) {
        this.turn[b] = Turn.Like;
        this.by[b] = a;
      }
    };
    for (const [parent, child] of cloth.locks) last(parent, child);
    for (const rope of cloth.ropes) if (rope.length > 1) last(rope[rope.length - 2]!, rope[rope.length - 1]!);
    cloth.fits.forEach((fit, k) => {
      this.turn[fit.node] = Turn.Fit;
      this.by[fit.node] = k;
    });
    this.fitTurn = new Float32Array(cloth.fits.length * 4);
    for (let k = 0; k < cloth.fits.length; k++) this.fitTurn[k * 4 + 3] = 1;
    this.arcs = new Float32Array(n * 9);
    this.arced = new Uint8Array(n);
    this.shapeMasks = Uint32Array.from([...cloth.capsules, ...cloth.balls, ...cloth.blocks].map((s) => s.mask));
  }

  /** Whether the cloth is of a model with so many bones. */
  suits(bones: number) {
    const within = (b: number) => b < bones;
    const c = this.cloth;
    return c.bone.every(within) && c.follows.every((f) => within(f[1])) && c.capsules.every((s) => within(s.bone)) && c.balls.every((s) => within(s.bone)) && c.blocks.every((s) => within(s.bone));
  }

  /** Lets the cloth start anew from where the animation has it. */
  reset() {
    this.started = false;
  }

  /** Where the animation alone has the nodes and the shapes of the body with the bones as in `pose`, into `out`. */
  private aim(pose: Float32Array, out: Float32Array) {
    const { cloth, followFrom, followBone, followShare, count } = this;
    const put = (bone: number, p: readonly number[], share: number, at: number) => {
      const m = bone * MATRIX;
      out[at] = out[at]! + share * (pose[m]! * p[0]! + pose[m + 1]! * p[1]! + pose[m + 2]! * p[2]! + pose[m + 3]!);
      out[at + 1] = out[at + 1]! + share * (pose[m + 4]! * p[0]! + pose[m + 5]! * p[1]! + pose[m + 6]! * p[2]! + pose[m + 7]!);
      out[at + 2] = out[at + 2]! + share * (pose[m + 8]! * p[0]! + pose[m + 9]! * p[1]! + pose[m + 10]! * p[2]! + pose[m + 11]!);
    };
    out.fill(0);
    for (let i = 0; i < count; i++) {
      const p = cloth.rest[i]!;
      const [from, to] = [followFrom[i]!, followFrom[i + 1]!];
      if (to > from) for (let k = from; k < to; k++) put(followBone[k]!, p, followShare[k]!, i * 3);
      else if (cloth.bone[i]! >= 0) put(cloth.bone[i]!, p, 1, i * 3);
      else out.set(p, i * 3);
    }
    let at = count * 3;
    for (const s of cloth.capsules) {
      for (const end of s.ends) {
        put(s.bone, end, 1, at);
        out[at + 3] = end[3];
        at += 4;
      }
    }
    for (const s of cloth.balls) {
      put(s.bone, s.at, 1, at);
      out[at + 3] = s.at[3];
      at += 4;
    }
    for (const s of cloth.blocks) {
      put(s.bone, s.middle, 1, at);
      const m = s.bone * MATRIX;
      for (let a = 0; a < 3; a++) {
        const v = s.along[a]!;
        for (let r = 0; r < 3; r++) out[at + 3 + a * 3 + r] = pose[m + r * 4]! * v[0] + pose[m + r * 4 + 1]! * v[1] + pose[m + r * 4 + 2]! * v[2];
      }
      out.set(s.half, at + 12);
      at += 15;
    }
  }

  /**
   * Puts a node outside the shapes of the body, and notes which way it was
   * put. Where the animation itself has the node inside a shape, it may be in
   * it that far: a braid that the animation lays across the back is not
   * thrown out of the back.
   */
  private clear(i: number) {
    const { now, goal, cloth, shapeMasks, pushed } = this;
    const mask = cloth.mask[i]!;
    const r = cloth.radius[i]!;
    const at = i * 3;
    let px = now[at]!;
    let py = now[at + 1]!;
    let pz = now[at + 2]!;
    const gx = goal[at]!;
    const gy = goal[at + 1]!;
    const gz = goal[at + 2]!;
    let nx = 0;
    let ny = 0;
    let nz = 0;
    let c = this.capsules;
    let m = 0;
    for (let o = 0; o < c.length; o += 8, m++) {
      if ((shapeMasks[m]! & mask) === 0) continue;
      const ax = c[o]!;
      const ay = c[o + 1]!;
      const az = c[o + 2]!;
      const bx = c[o + 4]! - ax;
      const by = c[o + 5]! - ay;
      const bz = c[o + 6]! - az;
      const long = bx * bx + by * by + bz * bz;
      let t = long > 1e-9 ? ((px - ax) * bx + (py - ay) * by + (pz - az) * bz) / long : 0;
      t = t < 0 ? 0 : t > 1 ? 1 : t;
      let wide = c[o + 3]! + (c[o + 7]! - c[o + 3]!) * t + r;
      let dx = px - ax - bx * t;
      let dy = py - ay - by * t;
      let dz = pz - az - bz * t;
      const d2 = dx * dx + dy * dy + dz * dz;
      if (d2 >= wide * wide) continue;
      // How far the animation has it from the shape's middle line.
      let u = long > 1e-9 ? ((gx - ax) * bx + (gy - ay) * by + (gz - az) * bz) / long : 0;
      u = u < 0 ? 0 : u > 1 ? 1 : u;
      const ex = gx - ax - bx * u;
      const ey = gy - ay - by * u;
      const ez = gz - az - bz * u;
      const far = Math.sqrt(ex * ex + ey * ey + ez * ez);
      const allowed = c[o + 3]! + (c[o + 7]! - c[o + 3]!) * u + r - far;
      if (allowed > 0) wide -= allowed;
      if (d2 >= wide * wide) continue;
      if (d2 > 1e-12) {
        const d = Math.sqrt(d2);
        dx /= d;
        dy /= d;
        dz /= d;
      } else if (far > 1e-6) {
        // On the middle line: out the way the animation has it.
        dx = ex / far;
        dy = ey / far;
        dz = ez / far;
      } else continue;
      px = ax + bx * t + dx * wide;
      py = ay + by * t + dy * wide;
      pz = az + bz * t + dz * wide;
      nx = dx;
      ny = dy;
      nz = dz;
    }
    c = this.balls;
    for (let o = 0; o < c.length; o += 4, m++) {
      if ((shapeMasks[m]! & mask) === 0) continue;
      let dx = px - c[o]!;
      let dy = py - c[o + 1]!;
      let dz = pz - c[o + 2]!;
      let wide = c[o + 3]! + r;
      const d2 = dx * dx + dy * dy + dz * dz;
      if (d2 >= wide * wide) continue;
      const ex = gx - c[o]!;
      const ey = gy - c[o + 1]!;
      const ez = gz - c[o + 2]!;
      const far = Math.sqrt(ex * ex + ey * ey + ez * ez);
      if (far < wide) wide = far;
      if (d2 >= wide * wide) continue;
      if (d2 > 1e-12) {
        const d = Math.sqrt(d2);
        dx /= d;
        dy /= d;
        dz /= d;
      } else if (far > 1e-6) {
        dx = ex / far;
        dy = ey / far;
        dz = ez / far;
      } else continue;
      px = c[o]! + dx * wide;
      py = c[o + 1]! + dy * wide;
      pz = c[o + 2]! + dz * wide;
      nx = dx;
      ny = dy;
      nz = dz;
    }
    c = this.blocks;
    for (let o = 0; o < c.length; o += 15, m++) {
      if ((shapeMasks[m]! & mask) === 0) continue;
      const dx = px - c[o]!;
      const dy = py - c[o + 1]!;
      const dz = pz - c[o + 2]!;
      const ex = gx - c[o]!;
      const ey = gy - c[o + 1]!;
      const ez = gz - c[o + 2]!;
      let least = Infinity;
      let way = -1;
      let side = 0;
      // How deep the animation has it in the box: the least of the three ways.
      let allowed = Infinity;
      for (let a = 0; a < 3; a++) {
        const along = dx * c[o + 3 + a * 3]! + dy * c[o + 4 + a * 3]! + dz * c[o + 5 + a * 3]!;
        const inside = c[o + 12 + a]! + r - Math.abs(along);
        if (inside <= 0) {
          way = -1;
          break;
        }
        if (inside < least) {
          least = inside;
          way = a;
          side = along < 0 ? -1 : 1;
        }
        allowed = Math.min(allowed, c[o + 12 + a]! + r - Math.abs(ex * c[o + 3 + a * 3]! + ey * c[o + 4 + a * 3]! + ez * c[o + 5 + a * 3]!));
      }
      if (way < 0) continue;
      if (allowed > 0) least -= allowed;
      if (least <= 0) continue;
      nx = c[o + 3 + way * 3]! * side;
      ny = c[o + 4 + way * 3]! * side;
      nz = c[o + 5 + way * 3]! * side;
      px += nx * least;
      py += ny * least;
      pz += nz * least;
    }
    if (nx === 0 && ny === 0 && nz === 0) return;
    now[at] = px;
    now[at + 1] = py;
    now[at + 2] = pz;
    pushed[at] = nx;
    pushed[at + 1] = ny;
    pushed[at + 2] = nz;
  }

  /**
   * Puts the rods right once: no two nodes farther apart or nearer than they
   * may be. The chains have rods of their own; pulling each of their nodes
   * after the one before it as well sets them spinning.
   */
  private hold(all = true) {
    const { now, free, rods } = this;
    for (let k = 0; k < rods.length; k += RODS) {
      const a = rods[k]!;
      const b = rods[k + 1]!;
      const fa = free[a]!;
      const fb = free[b]!;
      if (fa + fb === 0) continue;
      const a3 = a * 3;
      const b3 = b * 3;
      const x = now[b3]! - now[a3]!;
      const y = now[b3 + 1]! - now[a3 + 1]!;
      const z = now[b3 + 2]! - now[a3 + 2]!;
      const d = Math.sqrt(x * x + y * y + z * z);
      const least = rods[k + 2]!;
      const longest = rods[k + 3]!;
      if ((d >= least && d <= longest) || !(d > 1e-9)) continue;
      // One that only keeps others in a line holds softly, and has no last word.
      const hard = rods[k + 5]!;
      if (hard < 1 && !all) continue;
      const move = ((d - (d < least ? least : longest)) / d) * hard;
      // Where one end is held, the other takes all of the way.
      const wa = fb === 0 ? 1 : fa === 0 ? 0 : rods[k + 4]!;
      const ma = move * wa;
      const mb = move * (1 - wa);
      now[a3] = now[a3]! + x * ma;
      now[a3 + 1] = now[a3 + 1]! + y * ma;
      now[a3 + 2] = now[a3 + 2]! + z * ma;
      now[b3] = now[b3]! - x * mb;
      now[b3 + 1] = now[b3 + 1]! - y * mb;
      now[b3 + 2] = now[b3 + 2]! - z * mb;
    }
  }

  /** A step of the cloth that takes `dt` seconds. Returns how far the node that moved most went. */
  private tick(dt: number): number {
    const { cloth, now, before, goal, gone, sped, pushed, free, count } = this;
    // A step is as long as the frame it belongs to: what a node had of speed counts for that long.
    const longer = this.lasted > 0 ? dt / this.lasted : 1;
    this.lasted = dt;
    const steps = dt / STEP;
    const air = Math.pow(AIR, steps) * longer;
    const fastest = FASTEST * Math.max(1, steps);
    const kick = KICK * steps * steps;
    let most = 0;
    for (let i = 0; i < count; i++) {
      const at = i * 3;
      if (!free[i]) {
        for (let s = 0; s < 3; s++) before[at + s] = now[at + s] = goal[at + s]!;
        continue;
      }
      const keep = air * Math.max(0, 1 - cloth.damp[i]! * dt);
      // How much of the way to where the animation has it the node is taken.
      const drawn = Math.min(1, cloth.spring[i]! * PULL * dt * dt + 1 - Math.pow(1 - cloth.tie[i]!, steps));
      // What draws it there must not make it bob: so much of its speed, counted
      // from the speed of the place it is drawn to, is taken away.
      const calmed = 1 - Math.min(1, 2 * Math.sqrt(drawn));
      for (let s = 0; s < 3; s++) {
        const was = now[at + s]!;
        const along = goal[at + s]! - gone[at + s]!;
        let next = was + (along + (was - before[at + s]! - along) * calmed) * keep;
        if (s === 2) next -= cloth.fall[i]! * dt * dt;
        next += (goal[at + s]! - next) * drawn;
        before[at + s] = was;
        now[at + s] = Math.min(was + fastest, Math.max(was - fastest, next));
        sped[at + s] = now[at + s]! - was;
      }
    }
    gone.set(goal);
    const { strays, ground, groundRadius } = cloth;
    const shapes = this.capsules.length + this.balls.length + this.blocks.length > 0;
    // The rods come last in a round, and once more at the end: cloth that
    // dips into the body a little looks better than cloth pulled long.
    for (let round = 0; round < ROUNDS + LAST; round++) {
      if (round < ROUNDS) {
        for (let k = 0; k < strays.length; k++) {
          const [a, b, far] = strays[k]!;
          if (!free[a]) continue;
          const [x, y, z] = [now[a * 3]! - goal[b * 3]!, now[a * 3 + 1]! - goal[b * 3 + 1]!, now[a * 3 + 2]! - goal[b * 3 + 2]!];
          const d = Math.hypot(x, y, z);
          if (d <= far || !(d > 1e-9)) continue;
          const k2 = far / d;
          now[a * 3] = goal[b * 3]! + x * k2;
          now[a * 3 + 1] = goal[b * 3 + 1]! + y * k2;
          now[a * 3 + 2] = goal[b * 3 + 2]! + z * k2;
        }
        if (shapes) for (let i = cloth.fixed; i < count; i++) if (free[i]) this.clear(i);
        for (let k = 0; k < ground.length; k++) {
          const i = ground[k]!;
          const z = i * 3 + 2;
          if (!free[i] || now[z]! >= groundRadius) continue;
          now[z] = groundRadius;
          pushed[z - 2] = 0;
          pushed[z - 1] = 0;
          pushed[z] = 1;
        }
      }
      this.hold(round < ROUNDS);
    }
    for (let i = cloth.fixed; i < count; i++) {
      if (!free[i]) continue;
      const at = i * 3;
      // A number that is none any more would spread to all it is tied to.
      if (!Number.isFinite(now[at]! + now[at + 1]! + now[at + 2]!)) for (let s = 0; s < 3; s++) before[at + s] = now[at + s] = goal[at + s]!;
      // The speed it has after all that: how far it is from where the step began.
      let vx = now[at]! - before[at]!;
      let vy = now[at + 1]! - before[at + 1]!;
      let vz = now[at + 2]! - before[at + 2]!;
      const nx = pushed[at]!;
      const ny = pushed[at + 1]!;
      const nz = pushed[at + 2]!;
      if (nx !== 0 || ny !== 0 || nz !== 0) {
        // It lies against the body or the ground: what it has of speed into
        // it is gone, and some of its speed along it.
        const into = vx * nx + vy * ny + vz * nz;
        if (into < 0) {
          vx -= into * nx;
          vy -= into * ny;
          vz -= into * nz;
        }
        vx *= SLIDES;
        vy *= SLIDES;
        vz *= SLIDES;
        pushed[at] = pushed[at + 1] = pushed[at + 2] = 0;
      }
      // What held it must not have made it much faster than it was by itself.
      const fast = Math.sqrt(vx * vx + vy * vy + vz * vz);
      const may = Math.sqrt(sped[at]! * sped[at]! + sped[at + 1]! * sped[at + 1]! + sped[at + 2]! * sped[at + 2]!) + kick;
      if (fast > may) {
        vx *= may / fast;
        vy *= may / fast;
        vz *= may / fast;
      }
      before[at] = now[at]! - vx;
      before[at + 1] = now[at + 1]! - vy;
      before[at + 2] = now[at + 2]! - vz;
      most = Math.max(most, Math.abs(vx), Math.abs(vy), Math.abs(vz));
    }
    return most;
  }

  /** Puts the bones of the cloth into `pose` as the nodes lie. */
  private write(pose: Float32Array) {
    const { cloth, now, goal, anim, arcs, arced, count } = this;
    const turned = new Float32Array(9);
    const lies = new Float32Array(9);
    const blend = new Float32Array(MATRIX);
    const p = (i: number): V3 => [now[i * 3]!, now[i * 3 + 1]!, now[i * 3 + 2]!];
    const g = (i: number): V3 => [goal[i * 3]!, goal[i * 3 + 1]!, goal[i * 3 + 2]!];
    const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    /** The bone as the animation alone has it. */
    const animated = (i: number): Float32Array => {
      const [from, to] = [this.followFrom[i]!, this.followFrom[i + 1]!];
      if (to === from) return anim.subarray(cloth.bone[i]! * MATRIX, cloth.bone[i]! * MATRIX + MATRIX);
      blend.fill(0);
      for (let k = from; k < to; k++) {
        const m = this.followBone[k]! * MATRIX;
        for (let s = 0; s < MATRIX; s++) blend[s] = blend[s]! + anim[m + s]! * this.followShare[k]!;
      }
      return blend;
    };
    /** The bone turned by `r` about where the animation has the node, and moved to where the node is. */
    const moved = (i: number, r: Float32Array | null, to: V3) => {
      const a = animated(i);
      const at = cloth.bone[i]! * MATRIX;
      const from = g(i);
      for (let row = 0; row < 3; row++) {
        const [r0, r1, r2] = r ? [r[row * 3]!, r[row * 3 + 1]!, r[row * 3 + 2]!] : [row === 0 ? 1 : 0, row === 1 ? 1 : 0, row === 2 ? 1 : 0];
        for (let col = 0; col < 3; col++) pose[at + row * 4 + col] = r0 * a[col]! + r1 * a[4 + col]! + r2 * a[8 + col]!;
        pose[at + row * 4 + 3] = r0 * (a[3]! - from[0]) + r1 * (a[7]! - from[1]) + r2 * (a[11]! - from[2]) + to[row]!;
      }
    };
    /** The bone turned by `r` from how the model was made, the node at `to`. */
    const placed = (i: number, r: Float32Array, to: V3) => {
      const at = cloth.bone[i]! * MATRIX;
      const from = cloth.rest[i]!;
      for (let row = 0; row < 3; row++) {
        for (let col = 0; col < 3; col++) pose[at + row * 4 + col] = r[row * 3 + col]!;
        pose[at + row * 4 + 3] = to[row]! - (r[row * 3]! * from[0] + r[row * 3 + 1]! * from[1] + r[row * 3 + 2]! * from[2]);
      }
    };
    arced.fill(0);

    // What lies as a handful of nodes do, first: others are placed from it.
    cloth.fits.forEach((fit, k) => {
      let total = 0;
      const [mid, was]: [V3, V3] = [[0, 0, 0], [0, 0, 0]];
      for (const [i, w] of fit.members) {
        total += w;
        for (let s = 0; s < 3; s++) {
          mid[s] = mid[s]! + now[i * 3 + s]! * w;
          was[s] = was[s]! + cloth.rest[i]![s]! * w;
        }
      }
      if (!(total > 0)) return;
      for (let s = 0; s < 3; s++) {
        mid[s] = mid[s]! / total;
        was[s] = was[s]! / total;
      }
      lies.fill(0);
      for (const [i, w] of fit.members) for (let r = 0; r < 3; r++) for (let c = 0; c < 3; c++) lies[r * 3 + c] = lies[r * 3 + c]! + w * (now[i * 3 + r]! - mid[r]!) * (cloth.rest[i]![c]! - was[c]!);
      nearestTurn(lies, this.fitTurn.subarray(k * 4, k * 4 + 4), turned);
      arcs.set(turned, fit.node * 9);
      arced[fit.node] = 2;
      const from = cloth.rest[fit.node]!;
      for (let s = 0; s < 3; s++) now[fit.node * 3 + s] = mid[s]! + turned[s * 3]! * (from[0] - was[0]) + turned[s * 3 + 1]! * (from[1] - was[1]) + turned[s * 3 + 2]! * (from[2] - was[2]);
      if (cloth.bone[fit.node]! >= 0) placed(fit.node, turned, p(fit.node));
    });

    // Those that turn like the node before them come after all others.
    for (let pass = 0; pass < 2; pass++) for (let i = 0; i < count; i++) {
      const kind = this.turn[i]!;
      const bone = cloth.bone[i]!;
      if ((kind === Turn.Like) !== (pass === 1)) continue;
      if (kind === Turn.Base) {
        const [, x0, x1, y0, y1] = cloth.bases[this.by[i]!]!;
        const k = this.by[i]! * 9;
        if (frame(sub(p(x1), p(x0)), sub(p(y1), p(y0)), lies, 0)) {
          // How it lies now, times how it lay turned back.
          for (let r = 0; r < 3; r++) for (let c = 0; c < 3; c++) turned[r * 3 + c] = lies[r * 3]! * this.lay[k + c * 3]! + lies[r * 3 + 1]! * this.lay[k + c * 3 + 1]! + lies[r * 3 + 2]! * this.lay[k + c * 3 + 2]!;
          const target = this.from[i]!;
          if (target >= 0) {
            // Placed from another node: as far from it as when the model was made, turned along.
            const d = sub(cloth.rest[i]!, cloth.rest[target]!);
            for (let s = 0; s < 3; s++) now[i * 3 + s] = now[target * 3 + s]! + turned[s * 3]! * d[0] + turned[s * 3 + 1]! * d[1] + turned[s * 3 + 2]! * d[2];
          }
          arcs.set(turned, i * 9);
          arced[i] = 2;
          if (bone >= 0) placed(i, turned, p(i));
          continue;
        }
      }
      if (kind === Turn.Fit) continue;
      if (bone < 0) continue;
      if (kind === Turn.Aim) {
        const t = this.by[i]!;
        if (arc(sub(g(t), g(i)), sub(p(t), p(i)), turned)) {
          arcs.set(turned, i * 9);
          arced[i] = 1;
          moved(i, turned, p(i));
          continue;
        }
      }
      if (kind === Turn.Like && arced[this.by[i]!]) {
        const before = this.by[i]!;
        const r = arcs.subarray(before * 9, before * 9 + 9);
        if (arced[before] === 2) {
          // The one before lies as it was made, turned: this one is fixed to it.
          if (i >= cloth.led || !this.free[i]) {
            const d = sub(cloth.rest[i]!, cloth.rest[before]!);
            for (let s = 0; s < 3; s++) now[i * 3 + s] = now[before * 3 + s]! + r[s * 3]! * d[0] + r[s * 3 + 1]! * d[1] + r[s * 3 + 2]! * d[2];
          }
          placed(i, r, p(i));
        } else moved(i, r, p(i));
        arcs.set(r, i * 9);
        arced[i] = arced[before]!;
        continue;
      }
      // Only moved along. A bone the animation moves and the cloth leaves alone stays as it is.
      if (this.free[i] || this.followFrom[i + 1]! > this.followFrom[i]!) moved(i, null, p(i));
    }
  }

  /** Where the body bends, what goes with its bones is pulled apart: the rods draw it together again, without a push. */
  private settle() {
    const { now, before } = this;
    const from = Float32Array.from(now);
    for (let round = 0; round < SETTLE; round++) this.hold(false);
    for (let i = 0; i < now.length; i++) before[i] = before[i]! + now[i]! - from[i]!;
  }

  /**
   * The animation starts over. What the body does from its last frame
   * (`from`) to its first (`to`) is no movement: the cloth goes with it as it
   * hangs, it is not torn along.
   */
  carry(from: Float32Array, to: Float32Array) {
    if (!this.started) return;
    const { body, bodyWas, bodyTo, now, before } = this;
    this.aim(from, bodyWas);
    this.aim(to, bodyTo);
    let far = 0;
    for (let i = 0; i < body.length; i++) {
      const by = bodyTo[i]! - bodyWas[i]!;
      body[i] = body[i]! + by;
      if (i >= now.length) continue;
      now[i] = now[i]! + by;
      before[i] = before[i]! + by;
      this.gone[i] = this.gone[i]! + by;
      far = Math.max(far, Math.abs(by));
    }
    if (far > 1) this.settle();
  }

  /**
   * Lets `seconds` go by, at the end of which the bones are as in `pose`, and
   * puts the bones of the cloth where it hangs then. `loose`: it swings;
   * otherwise it only goes along with the animation. Returns whether it still
   * moves by itself.
   */
  step(pose: Float32Array, seconds: number, loose: boolean): boolean {
    if (this.anim.length !== pose.length) this.anim = new Float32Array(pose.length);
    this.anim.set(pose);
    const { now, before, goal, body, bodyWas, bodyTo } = this;
    this.aim(pose, bodyTo);
    let awake = false;
    if (!this.started || !loose) {
      body.set(bodyTo);
      now.set(goal);
      before.set(goal);
      this.gone.set(goal);
      this.lasted = 0;
      if (loose) {
        // It starts as it would hang had the body stood like this for a while,
        // not as the bones it goes with hold it.
        this.settle();
        const most = Math.min(FIRST_MOST, Math.max(FIRST_LEAST, Math.round(FIRST / this.count)));
        // What is drawn hard to the animation gets going slowly: a calm start says nothing yet.
        for (let k = 0, calm = 0; k < most && (calm < 8 || k < FIRST_LEAST / 2); k++) calm = this.tick(STEP) < CALM ? calm + 1 : 0;
      }
      this.started = loose;
      this.quiet = 0;
      awake = loose;
    } else {
      const time = Math.min(Math.max(0, seconds), LONGEST);
      // One step for a frame of the usual length, more for a longer one: the
      // body is taken to where it is now bit by bit.
      const steps = time > 1e-4 ? Math.max(1, Math.round(time / STEP)) : 0;
      if (steps > 0) bodyWas.set(body);
      for (let k = 1; k <= steps; k++) {
        const share = k / steps;
        for (let i = 0; i < body.length; i++) body[i] = bodyWas[i]! + (bodyTo[i]! - bodyWas[i]!) * share;
        const dt = time / steps;
        this.quiet = this.tick(dt) < (CALM * dt) / STEP ? this.quiet + 1 : 0;
      }
      awake = this.quiet < SLEEPY;
    }
    this.write(pose);
    let off = 0;
    for (let i = 0; i < now.length; i++) off = Math.max(off, Math.abs(now[i]! - goal[i]!));
    this.off = off;
    return awake;
  }

  /** Where the nodes are, three numbers each. For looking at it from outside. */
  places(): Float32Array {
    return this.now;
  }
}
