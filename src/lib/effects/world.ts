// Steps that need more than the particles themselves: the shapes that stand
// for the model's body, the ground it stands on, a path between two points.

import type { Asked, Run, Starter, Worker } from "./run";
import { clamp, FIELD, isShare, isTriple, mix, noise, putter, type Vec } from "./values";
import { dice, inBall, lengthOf, lived, ROW, unit, type Make } from "./tools";

/** A shape of the model's body, as it was made: a bar with round ends on a bone. */
export interface Limb {
  bone: number;
  from: Vec;
  to: Vec;
  radius: number;
}

const MATRIX = 12;
/** Where on the model a particle came, before anything moved. */
const SPOT = 15;

/** Puts a place of the model as it was made where its bone is now. */
function moved(pose: Float32Array, bone: number, v: ArrayLike<number>, out: Vec) {
  const at = bone * MATRIX;
  const known = bone >= 0 && at + MATRIX <= pose.length;
  for (let k = 0; k < 3; k++) {
    const r = at + k * 4;
    out[k] = known ? pose[r]! * v[0]! + pose[r + 1]! * v[1]! + pose[r + 2]! * v[2]! + pose[r + 3]! : v[k]!;
  }
}

/** The other way round: from where the bone is now to where the place was made. */
function made(pose: ArrayLike<number>, at: number, v: ArrayLike<number>, out: Vec) {
  const m = (row: number, column: number) => pose[at + row * 4 + column]!;
  const [x, y, z] = [v[0]! - m(0, 3), v[1]! - m(1, 3), v[2]! - m(2, 3)];
  const c = [m(1, 1) * m(2, 2) - m(1, 2) * m(2, 1), m(1, 2) * m(2, 0) - m(1, 0) * m(2, 2), m(1, 0) * m(2, 1) - m(1, 1) * m(2, 0)];
  const whole = m(0, 0) * c[0]! + m(0, 1) * c[1]! + m(0, 2) * c[2]! || 1;
  out[0] = (c[0]! * x + (m(0, 2) * m(2, 1) - m(0, 1) * m(2, 2)) * y + (m(0, 1) * m(1, 2) - m(0, 2) * m(1, 1)) * z) / whole;
  out[1] = (c[1]! * x + (m(0, 0) * m(2, 2) - m(0, 2) * m(2, 0)) * y + (m(0, 2) * m(1, 0) - m(0, 0) * m(1, 2)) * z) / whole;
  out[2] = (c[2]! * x + (m(0, 1) * m(2, 0) - m(0, 0) * m(2, 1)) * y + (m(0, 0) * m(1, 1) - m(0, 1) * m(1, 0)) * z) / whole;
}

const limbs = (run: Run, s: Asked): Limb[] => {
  const { body } = run.stage;
  return body[s.text("m_HitboxSetName", "default")] ?? body.default ?? [];
};

/** The way from one point to another, bent in the middle; `before`: where it was at the last step. */
class Way {
  private ends: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
  private last: [Vec, Vec] | null = null;
  private middle: number;
  private off: number[];
  constructor(private run: Run, readonly path: { m_nStartControlPointNumber?: number; m_nEndControlPointNumber?: number; m_flMidPoint?: number; m_vMidPointOffset?: number[] }) {
    this.middle = path.m_flMidPoint ?? 0.5;
    this.off = path.m_vMidPointOffset ?? [0, 0, 0];
  }

  /** Looks where the two points are now. */
  look() {
    const now: [Vec, Vec] = [[...this.run.point(this.path.m_nStartControlPointNumber ?? 0).at], [...this.run.point(this.path.m_nEndControlPointNumber ?? 0).at]];
    this.last = this.last ? this.ends : now;
    this.ends = now;
  }

  at(t: number, k: number, before = false): number {
    const [a, b] = (before ? this.last : null) ?? this.ends;
    const mid = mix(a[k]!, b[k]!, this.middle) + (this.off[k] ?? 0);
    return (1 - t) * (1 - t) * a[k]! + 2 * t * (1 - t) * mid + t * t * b[k]!;
  }
}
const wayOf = (run: Run, value: unknown) => new Way(run, (value && typeof value === "object" ? value : {}) as Way["path"]);

/** What comes to lie on the ground: up or down to it when it is within reach. The ground is where the model stands. */
function grounded(z: number, over: number, reach: number, off: number, miss: string): number | null {
  if (z + over >= 0 && z - reach <= 0) return off;
  if (z + over < 0) return off;
  return miss.endsWith("NONE") ? null : z - reach + off;
}

/** What new particles begin with. */
export const WORLD_STARTS: Record<string, Make<Starter>> = {
  CreateOnModel(run, s) {
    const all = limbs(run, s);
    const [wanted, shell, scale, bias, even] = [s.num("m_nDesiredHitbox", -1), s.num("m_flShellSize", 1), s.tri("m_vecHitBoxScale", [1, 1, 1]), s.tri("m_vecDirectionBias", [0, 0, 0]), s.flag("m_bScaleToVolume")];
    const [place, was, row, spot] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(ROW), run.flock.list(SPOT)];
    const point = s.point("m_transformInput");
    const any = dice(run);
    const sizes = all.map((l) => l.radius * l.radius * (Math.hypot(l.to[0] - l.from[0], l.to[1] - l.from[1], l.to[2] - l.from[2]) + (4 / 3) * l.radius));
    const whole = sizes.reduce((a, b) => a + b, 0);
    const [way, large, lean, v]: [Vec, Vec, Vec, Vec] = [[0, 0, 0], [1, 1, 1], [0, 0, 0], [0, 0, 0]];
    return (from, to) => {
      scale(-1, large);
      bias(-1, lean);
      for (let i = from; i < to; i++) {
        if (all.length === 0) {
          for (let k = 0; k < 3; k++) place[i * 3 + k] = was[i * 3 + k] = point().at[k]!;
          row[i] = -1;
          continue;
        }
        let at = Math.floor(wanted(-1));
        if (at < 0 || at >= all.length) {
          at = Math.floor(any() * all.length);
          if (even && whole > 0) {
            let left = any() * whole;
            for (at = 0; at < all.length - 1 && left > sizes[at]!; at++) left -= sizes[at]!;
          }
        }
        const limb = all[at]!;
        const inside = inBall(any, way);
        for (let k = 0; k < 3; k++) way[k] = way[k]! + lean[k]!;
        unit(way);
        const far = limb.radius * mix(1, inside, clamp(shell(-1), 0, 1));
        const along = any();
        for (let k = 0; k < 3; k++) spot[i * 3 + k] = mix(limb.from[k]!, limb.to[k]!, along) + way[k]! * far * large[k]!;
        moved(run.stage.pose, limb.bone, spot.subarray(i * 3, i * 3 + 3), v);
        row[i] = at;
        place.set(v, i * 3);
        was.set(v, i * 3);
      }
    };
  },
  PositionPlaceOnGround(run, s) {
    const [off, reach, miss, raised] = [s.num("m_flOffset", 0), s.num("m_flMaxTraceLength", 128), s.text("m_nTraceMissBehavior", "TRACE_END"), s.flag("m_bSetNormal")];
    const field = s.fixed("m_nAttribute", FIELD.place);
    if (!isTriple(field)) return () => {};
    const [list, was, life] = [run.flock.list(field), run.flock.list(FIELD.was), run.flock.list(FIELD.life)];
    const normal = raised ? run.flock.list(s.fixed("m_nGroundNormalAttribute", FIELD.normal)) : null;
    return (from, to) => {
      for (let i = from; i < to; i++) {
        const z = list[i * 3 + 2]!;
        if (miss.endsWith("KILL") && z > reach(i)) life[i] = -1;
        const to = grounded(z, 0, reach(i), off(i), miss);
        if (to !== null) list[i * 3 + 2] = to;
        if (to !== null && field === FIELD.place) was[i * 3 + 2] = to;
        normal?.set([0, 0, 1], i * 3);
      }
    };
  },
  PositionWarp(run, s) {
    const [low, high] = [s.tri("m_vecWarpMin", [1, 1, 1]), s.tri("m_vecWarpMax", [1, 1, 1])];
    return warps(run, s, (t, out) => {
      const [a, b]: [Vec, Vec] = [[1, 1, 1], [1, 1, 1]];
      low(-1, a);
      high(-1, b);
      for (let k = 0; k < 3; k++) out[k] = mix(a[k]!, b[k]!, t);
    }, false);
  },
  PositionWarpScalar(run, s) {
    const [low, high] = [s.vec("m_vecWarpMin", [1, 1, 1]), s.vec("m_vecWarpMax", [1, 1, 1])];
    return warps(run, s, (t, out) => {
      for (let k = 0; k < 3; k++) out[k] = mix(low[k]!, high[k]!, t);
    }, true);
  },
  DistanceToCPInit(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.radius);
    if (isTriple(field)) return () => {};
    const [a, b, low, high] = [s.num("m_flInputMin", 0), s.num("m_flInputMax", 128), s.num("m_flOutputMin", 0), s.num("m_flOutputMax", 1)];
    const [number, scale, inside, put] = [s.fixed("m_nStartCP", 0), s.vec("m_vecDistanceScale", [1, 1, 1]), s.flag("m_bActiveRange"), putter(s.text("m_nSetMethod"))];
    const [list, first, place] = [run.flock.list(field), run.flock.first(field), run.flock.list(FIELD.place)];
    return (from, to) => {
      const { at } = run.point(number);
      for (let i = from; i < to; i++) {
        const far = Math.hypot(...([0, 1, 2].map((k) => (place[i * 3 + k]! - at[k]!) * scale[k]!) as Vec));
        const [p, q] = [a(i), b(i)];
        if (inside && (far < Math.min(p, q) || far > Math.max(p, q))) continue;
        const v = put(list[i]!, first[i]!, mix(low(i), high(i), p === q ? 1 : clamp((far - p) / (q - p), 0, 1)), 0);
        list[i] = isShare(field) ? clamp(v, 0, 1) : v;
      }
    };
  },
  CreationNoise(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.radius);
    if (isTriple(field)) return () => {};
    const [low, high, size, speed, off] = [s.fixed("m_flOutputMin", 0), s.fixed("m_flOutputMax", 1), s.fixed("m_flNoiseScaleLoc", 0.001), s.fixed("m_flNoiseScale", 0.1), s.fixed("m_flOffset", 0)];
    const [list, place, born] = [run.flock.list(field), run.flock.list(FIELD.place), run.flock.list(FIELD.born)];
    return (from, to) => {
      for (let i = from; i < to; i++) {
        const t = born[i]! * speed + off;
        list[i] = mix(low, high, noise(place[i * 3]! * size + t, place[i * 3 + 1]! * size + t, place[i * 3 + 2]! * size + t) / 2 + 0.5);
      }
    };
  },
};

/** Particles are moved nearer to a point or farther from it, not the same in each of its directions. */
function warps(run: Run, s: Asked, how: (t: number, out: Vec) => void, asked: boolean): Starter {
  const [value, speed, number, times] = [s.num("m_InputValue", 0), s.fixed("m_flPrevPosScale", 1), s.fixed("m_nControlPointNumber", 0), s.fixed("m_nScaleControlPointNumber", -1)];
  const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
  const any = dice(run);
  const w: Vec = [1, 1, 1];
  return (from, to) => {
    const { at, turn } = run.point(number);
    const more = times >= 0 ? run.point(times).at : [1, 1, 1];
    for (let i = from; i < to; i++) {
      how(asked ? value(i) : any(), w);
      for (const [list, much] of [[place, 1], [was, speed]] as const) {
        const v = [0, 1, 2].map((k) => list[i * 3 + k]! - at[k]!);
        const own = [0, 1, 2].map((a) => (v[0]! * turn[a * 3]! + v[1]! * turn[a * 3 + 1]! + v[2]! * turn[a * 3 + 2]!) * w[a]! * more[a]! * much);
        for (let k = 0; k < 3; k++) list[i * 3 + k] = at[k]! + own[0]! * turn[k]! + own[1]! * turn[k + 3]! + own[2]! * turn[k + 6]!;
      }
    }
  };
}

/** What happens to particles with every step. */
export const WORLD_WORKS: Record<string, Make<Worker>> = {
  LockToBone(run, s) {
    const all = limbs(run, s);
    const [rigid, late, end] = [s.flag("m_bRigid"), s.fixed("m_flLifeTimeFadeStart", 0), s.fixed("m_flLifeTimeFadeEnd", 0)];
    const turns = s.text("m_nRotationSetType").endsWith("NORMAL");
    const [place, was, row, spot, normal] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(ROW), run.flock.list(SPOT), run.flock.list(FIELD.normal)];
    const share = lived(run);
    // Where the bones were when this was last done.
    let last: Float32Array | null = null;
    const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    return () => {
      const { pose } = run.stage;
      const now = new Float32Array(all.length * MATRIX);
      all.forEach(({ bone }, n) => {
        if (bone >= 0 && (bone + 1) * MATRIX <= pose.length) now.set(pose.subarray(bone * MATRIX, (bone + 1) * MATRIX), n * MATRIX);
        else now.set([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0], n * MATRIX);
      });
      const before = last;
      last = now;
      for (let i = 0; i < run.flock.count; i++) {
        const n = row[i]!;
        if (n < 0 || n >= all.length) continue;
        if (rigid) {
          moved(now, n, spot.subarray(i * 3, i * 3 + 3), v);
          place.set(v, i * 3);
          was.set(v, i * 3);
          continue;
        }
        if (!before) continue;
        const much = end > 0 ? clamp(1 - (share(i) - late) / Math.max(1e-6, end - late), 0, 1) : 1;
        for (const list of [place, was]) {
          made(before, n * MATRIX, list.subarray(i * 3, i * 3 + 3), v);
          moved(now, n, v, w);
          for (let k = 0; k < 3; k++) list[i * 3 + k] = mix(list[i * 3 + k]!, w[k]!, much);
        }
        if (turns) {
          const tip = [0, 1, 2].map((k) => place[i * 3 + k]! + normal[i * 3 + k]!);
          made(before, n * MATRIX, tip, v);
          moved(now, n, v, w);
          normal.set(unit([w[0] - place[i * 3]!, w[1] - place[i * 3 + 1]!, w[2] - place[i * 3 + 2]!]), i * 3);
        }
      }
    };
  },
  MovementPlaceOnGround(run, s) {
    const [off, reach, over, miss, raised] = [s.num("m_flOffset", 0), s.fixed("m_flMaxTraceLength", 128), s.fixed("m_flTraceOffset", 64), s.text("m_nTraceMissBehavior", "TRACE_END"), s.flag("m_bSetNormal")];
    const [place, was, normal] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.normal)];
    return () => {
      for (let i = 0; i < run.flock.count; i++) {
        const to = grounded(place[i * 3 + 2]!, over, reach, off(i), miss);
        if (to !== null) place[i * 3 + 2] = was[i * 3 + 2] = to;
        if (raised) normal.set([0, 0, 1], i * 3);
      }
    };
  },
  MaintainSequentialPath(run, s) {
    const way = wayOf(run, s.all.m_PathParams);
    const [far, count, hold, loops, whole] = [s.num("m_fMaxDistance", 0), s.num("m_flNumToAssign", 100), s.num("m_flCohesionStrength", 1), s.flag("m_bLoop", true), s.flag("m_bUseParticleCount")];
    const lists = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    return () => {
      way.look();
      const n = whole ? run.flock.count : count(-1);
      const wide = n <= 1 ? 0 : 1 / (n - 1);
      const [most, keep] = [far(-1), 1 - hold(-1)];
      let [at, step] = [0, 1];
      for (let i = 0; i < run.flock.count; i++) {
        if (at >= n || at < 0) {
          if (loops) at = 0;
          else {
            step = -step;
            at = Math.max(Math.min(at, n - 1), 1);
          }
        }
        for (const list of lists) {
          const v = [0, 1, 2].map((k) => list[i * 3 + k]! - way.at(at * wide, k)) as Vec;
          const l = lengthOf(v);
          for (let k = 0; k < 3; k++) list[i * 3 + k] = way.at(at * wide, k) + (l > 0 ? (v[k]! / l) * Math.min(l, most) * keep : 0);
        }
        at += step;
      }
    };
  },
  LockToSavedSequentialPathV2(run, s) {
    const way = wayOf(run, s.all.m_PathParams);
    const [place, was, kept] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(SPOT)];
    return () => {
      way.look();
      for (let i = 0; i < run.flock.count; i++) {
        for (let k = 0; k < 3; k++) {
          const by = way.at(kept[i * 3]!, k) - way.at(kept[i * 3]!, k, true);
          place[i * 3 + k] = place[i * 3 + k]! + by;
          was[i * 3 + k] = was[i * 3 + k]! + by;
        }
      }
    };
  },
  CalculateVectorAttribute(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.normal);
    if (!isTriple(field)) return () => {};
    const point = (name: string) => {
      const v = s.all[name];
      return v && typeof v === "object" ? Number((v as { m_controlPointNameString?: unknown }).m_controlPointNameString ?? 0) || 0 : typeof v === "number" ? v : 0;
    };
    const parts: [number[] | Float32Array | null, number, number][] = [
      [null, s.fixed("m_flControlPointScale1", -1), point("m_nControlPointInput1")],
      [null, s.fixed("m_flControlPointScale2", 0), point("m_nControlPointInput2")],
      [run.flock.list(s.fixed("m_nFieldInput1", FIELD.place)), s.fixed("m_flInputScale1", 1), 0],
      [run.flock.list(s.fixed("m_nFieldInput2", FIELD.place)), s.fixed("m_flInputScale2", 0), 0],
    ];
    const [start, last, out] = [s.vec("m_vStartValue", [0, 0, 0]), s.vec("m_vFinalOutputScale", [1, 1, 1]), run.flock.list(field)];
    return () => {
      for (let i = 0; i < run.flock.count; i++) {
        const v: Vec = [...start];
        for (const [list, times, number] of parts) if (times !== 0) for (let k = 0; k < 3; k++) v[k] = v[k]! + times * (list ? list[i * 3 + k]! : run.point(number).at[k]!);
        for (let k = 0; k < 3; k++) v[k] = v[k]! * last[k]!;
        out.set(field === FIELD.normal ? unit(v) : v, i * 3);
      }
    };
  },
  PinParticleToCP(run, s) {
    const [number, off, own, which, count, much] = [s.fixed("m_nControlPointNumber", 0), s.tri("m_vecOffset", [0, 0, 0]), s.flag("m_bOffsetLocal", true), s.text("m_nParticleSelection"), s.num("m_nParticleNumber", 0), s.num("m_flInterpolation", 1)];
    const [until, limit] = [s.text("m_nPinBreakType"), s.num("m_flAge", 0)];
    const [place, was, free] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.force)];
    const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    return () => {
      const n = run.flock.count;
      const i = which.endsWith("LAST") ? n - 1 - Math.floor(count(-1)) : Math.floor(count(-1));
      if (i < 0 || i >= n) return;
      if (until.endsWith("COLLECTION_AGE") && run.age > limit(-1)) {
        free[i] = 1;
        return;
      }
      free[i] = 0;
      const p = run.point(number);
      off(-1, v);
      if (own) p.way(v, w);
      else [w[0], w[1], w[2]] = v;
      for (let k = 0; k < 3; k++) place[i * 3 + k] = was[i * 3 + k] = mix(place[i * 3 + k]!, p.at[k]! + w[k]!, much(i));
    };
  },
  SetFloatCollection(run, s) {
    const field = s.fixed("m_nOutputField", FIELD.radius);
    if (isTriple(field)) return () => {};
    const [value, share, put, list, first] = [s.num("m_InputValue", 0), s.num("m_Lerp", 1), putter(s.text("m_nSetMethod")), run.flock.list(field), run.flock.first(field)];
    return (seconds, much) => {
      const v = value(-1) * much;
      const t = clamp(share(-1) * much, 0, 1);
      for (let i = 0; i < run.flock.count; i++) {
        const to = mix(list[i]!, put(list[i]!, first[i]!, v, seconds), t);
        list[i] = isShare(field) ? clamp(to, 0, 1) : to;
      }
    };
  },
  InheritFromParentParticlesV2(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.radius);
    const [scale, step, share, back, chanceful, miss] = [s.num("m_flScale", 1), s.num("m_nIncrement", 1), s.num("m_flInterpolation", 1), s.flag("m_bReverse"), s.flag("m_bRandomDistribution"), s.text("m_nMissingParentBehavior")];
    const [list, row, size] = [run.flock.list(field), run.flock.list(33), isTriple(field) ? 3 : 1];
    // Which particles have been given one of the others to follow.
    const known = new Set<number>();
    const id = run.flock.list(FIELD.id);
    const any = dice(run);
    return () => {
      const { parent } = run;
      const n = parent?.flock.count ?? 0;
      if (!parent || n === 0) {
        if (miss.endsWith("KILL")) run.gone.fill(1, 0, run.flock.count);
        return;
      }
      const there = parent.flock.list(field);
      let next = back ? n - 1 : 0;
      for (let i = 0; i < run.flock.count; i++) {
        if (!known.has(id[i]!)) {
          known.add(id[i]!);
          row[i] = chanceful ? Math.floor(any() * n) : ((Math.floor(next) % n) + n) % n;
        }
        next += step(i) * (back ? -1 : 1);
        const of = clamp(row[i]!, 0, n - 1);
        for (let k = 0; k < size; k++) list[i * size + k] = mix(list[i * size + k]!, there[of * size + k]! * scale(i), clamp(share(i), 0, 1));
      }
    };
  },
};

/** What particles are held by. */
export const WORLD_HOLDS: Record<string, Make<Worker>> = {
  WorldTraceConstraint(run, s) {
    const [size, bounce, slide, ends, raised] = [s.num("m_flRadiusScale", 1), s.num("m_flBounceAmount", 0), s.num("m_flSlideAmount", 0), s.flag("m_bKillonContact"), s.flag("m_bSetNormal")];
    const [place, was, radius, normal] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.radius), run.flock.list(FIELD.normal)];
    return () => {
      for (let i = 0; i < run.flock.count; i++) {
        const least = Math.max(0, radius[i]! * size(i));
        const [z, before] = [place[i * 3 + 2]!, was[i * 3 + 2]!];
        // What comes from below, or began in the ground, is let through.
        if (z >= least || before < least - 1e-3) continue;
        if (ends) run.gone[i] = 1;
        place[i * 3 + 2] = least;
        was[i * 3 + 2] = least + (z - before) * bounce(i);
        for (let k = 0; k < 2; k++) was[i * 3 + k] = place[i * 3 + k]! - (place[i * 3 + k]! - was[i * 3 + k]!) * clamp(slide(i), 0, 1);
        if (raised) normal.set([0, 0, 1], i * 3);
      }
    };
  },
  ConstrainDistanceToPath(run, s) {
    const way = wayOf(run, s.all.m_PathParameters);
    const least = s.fixed("m_fMinDistance", 0);
    const start = Math.max(least, s.fixed("m_flMaxDistance0", 100));
    const [middle, end] = [s.fixed("m_flMaxDistanceMid", -1), s.fixed("m_flMaxDistance1", -1)];
    const mid = middle < 0 ? start : Math.max(least, middle);
    const last = end < 0 ? mid : Math.max(least, end);
    const [time, by, given] = [s.fixed("m_flTravelTime", 10), s.fixed("m_nFieldScale", -1), s.fixed("m_nManualTField", -1)];
    const none = (field: number) => field < 0 || isTriple(field);
    const [times, t0, born, place] = [none(by) ? null : run.flock.list(by), none(given) ? null : run.flock.list(given), run.flock.list(FIELD.born), run.flock.list(FIELD.place)];
    return () => {
      way.look();
      for (let i = 0; i < run.flock.count; i++) {
        const t = t0 ? t0[i]! : Math.min(1, (run.age - born[i]!) / Math.max(1e-6, time * (times ? times[i]! : 1)));
        const v = [0, 1, 2].map((k) => place[i * 3 + k]! - way.at(t, k)) as Vec;
        const far = lengthOf(v);
        const to = clamp(far, least, mix(mix(start, mid, t), mix(mid, last, t), t));
        if (to !== far) for (let k = 0; k < 3; k++) place[i * 3 + k] = way.at(t, k) + (far > 0 ? (v[k]! / far) * to : 0);
      }
    };
  },
  RopeSpringConstraint(run, s) {
    const [rest, least, most, given, hard] = [s.num("m_flRestLength", 1), s.num("m_flMinDistance", 0.9), s.num("m_flMaxDistance", 1.1), s.num("m_flInitialRestingLength", -1), s.fixed("m_flAdjustmentScale", 15)];
    const [place, first, free] = [run.flock.list(FIELD.place), run.flock.first(FIELD.place), run.flock.list(FIELD.force)];
    let made = -1;
    return (seconds) => {
      const n = run.flock.count;
      if (n < 2 || seconds > 0.1) return;
      if (made < 0) {
        made = 0;
        for (let i = 1; i < n; i++) made += Math.hypot(first[i * 3]! - first[i * 3 - 3]!, first[i * 3 + 1]! - first[i * 3 - 2]!, first[i * 3 + 2]! - first[i * 3 - 1]!) / n;
      }
      const long = (given(-1) >= 0 ? given(-1) : made) * rest(-1);
      const [low, high] = [least(-1) * long, most(-1) * long];
      for (let i = 1; i < n; i++) {
        const v = [0, 1, 2].map((k) => place[i * 3 + k]! - place[i * 3 - 3 + k]!) as Vec;
        const far = lengthOf(v);
        const to = clamp(far, low, high);
        if (to === far) continue;
        const by = ((to - far) / Math.max(far, 1e-6)) * Math.min(1, seconds * hard);
        const [a, b] = [free[i - 1] === 0, free[i] === 0];
        const share = a === b ? 0.5 : a ? 0 : 1;
        if (a && b) continue;
        for (let k = 0; k < 3; k++) {
          place[i * 3 - 3 + k] = place[i * 3 - 3 + k]! - v[k]! * by * share;
          place[i * 3 + k] = place[i * 3 + k]! + v[k]! * by * (1 - share);
        }
      }
    };
  },
};
