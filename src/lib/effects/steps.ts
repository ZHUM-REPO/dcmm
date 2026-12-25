// What the steps of an effect do, by the names the game has for them. Each
// takes its settings once and gives back what it does from then on. Steps that
// need the game's world (walls, other players, sounds) are left out.

import type { Asked, Maker, Point, Pusher, Run, Starter, Worker } from "./run";
import { bent, chance, clamp, DEGREE, FIELD, isAngle, isShare, isTriple, looksBack, mix, noise, putter, smooth, swirl, type Vec } from "./values";

type Make<T> = (run: Run, s: Asked) => T;

const lengthOf = (v: ArrayLike<number>) => Math.hypot(v[0]!, v[1]!, v[2]!);
function unit(v: Vec): Vec {
  const l = lengthOf(v);
  if (l > 1e-9) for (let k = 0; k < 3; k++) v[k] = v[k]! / l;
  return v;
}

/** Any place in a ball around nothing, as far out as `share` says. */
function inBall(any: () => number, out: Vec): number {
  const z = any() * 2 - 1;
  const around = any() * Math.PI * 2;
  const share = Math.cbrt(any());
  const flat = Math.sqrt(1 - z * z);
  out[0] = Math.cos(around) * flat;
  out[1] = Math.sin(around) * flat;
  out[2] = z;
  return share;
}

/** Chance for a step: another number each time, the same row of them each time. */
function dice(run: Run): () => number {
  const seed = run.stage.seed();
  let count = 0;
  return () => chance(count++, seed);
}

/** Where a point was when a particle came, between where it is and where it was. */
function when(run: Run, point: Point, born: number, k: number): number {
  const share = run.step > 0 ? clamp((born - run.from) / run.step, 0, 1) : 1;
  return mix(point.was[k]!, point.at[k]!, share);
}

/** Turns a direction around another, by an angle. */
function around(v: Float32Array | Vec, at: number, axis: Vec, angle: number, middle: ArrayLike<number> = [0, 0, 0], much = 1) {
  const [c, s] = [Math.cos(angle), Math.sin(angle)];
  const [x, y, z] = [v[at]! - middle[0]!, v[at + 1]! - middle[1]!, v[at + 2]! - middle[2]!];
  const along = (axis[0] * x + axis[1] * y + axis[2] * z) * (1 - c);
  const to = [
    x * c + (axis[1] * z - axis[2] * y) * s + axis[0] * along,
    y * c + (axis[2] * x - axis[0] * z) * s + axis[1] * along,
    z * c + (axis[0] * y - axis[1] * x) * s + axis[2] * along,
  ];
  for (let k = 0; k < 3; k++) v[at + k] = mix(v[at + k]!, to[k]! + middle[k]!, much);
}

/** Pitch, yaw and roll in degrees as three directions. */
function facing([pitch, yaw, roll]: Vec): number[] {
  const [sp, cp, sy, cy, sr, cr] = [pitch, yaw, roll].flatMap((a) => [Math.sin(a * DEGREE), Math.cos(a * DEGREE)]) as [number, number, number, number, number, number];
  return [cp * cy, cp * sy, -sp, sr * sp * cy - cr * sy, sr * sp * sy + cr * cy, sr * cp, cr * sp * cy + sr * sy, cr * sp * sy - sr * cy, cr * cp];
}

/** What makes particles. */
export const MAKES: Record<string, Make<Maker>> = {
  ContinuousEmitter(run, s) {
    const rate = s.num("m_flEmitRate", 100);
    const lasts = s.num("m_flEmissionDuration", 0);
    const starts = s.num("m_flStartTime", 0);
    const each = s.fixed("m_flScalePerParentParticle", 0);
    const most = s.fixed("m_nLimitPerUpdate", 0);
    const atOnce = s.flag("m_bForceEmitOnFirstUpdate");
    let owed = 0;
    let given = 0;
    return (come) => {
      const start = starts(-1);
      const end = lasts(-1) > 0 ? start + lasts(-1) : Infinity;
      const [a, b] = [Math.max(run.from, start), Math.min(run.age, end)];
      if (b <= a) return;
      owed += Math.max(0, rate(-1)) * (each > 0 ? (run.parent?.flock.count ?? 1) * each : 1) * (b - a);
      let count = Math.floor(owed + 0.001) - given;
      if (atOnce && run.from === 0) count = Math.max(1, count);
      if (most > 0) count = Math.min(count, most);
      if (count <= 0) return;
      given += count;
      count = Math.min(count, run.flock.room - run.flock.count);
      come(Array.from({ length: Math.max(0, count) }, (_, k) => a + ((b - a) * (k + 1)) / count));
    };
  },
  InstantaneousEmitter(run, s) {
    const count = s.num("m_nParticlesToEmit", 100);
    const starts = s.num("m_flStartTime", 0);
    const each = s.num("m_flParentParticleScale", -1);
    const fromLost = s.fixed("m_flInitFromKilledParentParticles", 0);
    let done = false;
    return (come) => {
      const { parent } = run;
      if (fromLost > 0) {
        if (parent && parent.lost > 0) come(new Array<number>(clamp(Math.floor(parent.lost * count(-1) * fromLost), 0, run.flock.room)).fill(run.age));
        return;
      }
      const start = starts(-1);
      if (done || run.age < start) return;
      done = true;
      const times = parent && each(-1) !== -1 ? parent.flock.count * each(-1) : 1;
      come(new Array<number>(clamp(Math.floor(count(-1) * times), 0, run.flock.room)).fill(Math.max(start, run.from)));
    };
  },
  NoiseEmitter(run, s) {
    const [low, high] = [s.num("m_flOutputMin", 0), s.num("m_flOutputMax", 100)];
    const speed = s.num("m_flNoiseScale", 0.1);
    const lasts = s.num("m_flEmissionDuration", 0);
    const starts = s.num("m_flStartTime", 0);
    const shift = s.fixed("m_flOffset", 0);
    const [whole, upside] = [s.flag("m_bAbsVal"), s.flag("m_bAbsValInv")];
    let owed = 1;
    let given = 0;
    return (come) => {
      const start = starts(-1);
      const end = lasts(-1) > 0 ? start + lasts(-1) : Infinity;
      const [a, b] = [Math.max(run.from, start), Math.min(run.age, end)];
      if (b <= a) return;
      const at = (shift + run.age) * speed(-1);
      let v = noise(at, at, at);
      if (whole) v = Math.abs(v);
      if (upside) v = 1 - v;
      const [from, range] = [low(-1), high(-1) - low(-1)];
      owed += Math.max(0, whole ? from + range * v : from + range * (v / 2 + 0.5)) * (b - a);
      const count = Math.min(Math.max(0, Math.floor(owed) - given), run.flock.room - run.flock.count);
      given = Math.floor(owed);
      come(Array.from({ length: Math.max(0, count) }, (_, k) => a + ((b - a) * (k + 1)) / count));
    };
  },
  MaintainEmitter(run, s) {
    const count = s.num("m_nParticlesToMaintain", 100);
    const starts = s.num("m_flStartTime", 0);
    return (come) => {
      if (run.age < starts(-1)) return;
      come(new Array<number>(Math.max(0, Math.min(run.flock.room, Math.floor(count(-1))) - run.flock.count)).fill(run.age));
    };
  },
};

/** Gives new particles a number between two, as the older steps do. */
const between = (field: number, low: string, high: string, other: [number, number], unitOf = 1): Make<Starter> => (run, s) => {
  const list = run.flock.list(field);
  const [a, b] = [s.fixed(low, other[0]), s.fixed(high, other[1])];
  const any = dice(run);
  return (from, to) => {
    for (let i = from; i < to; i++) list[i] = mix(a, b, any()) * unitOf;
  };
};

/** How far a new particle is moved back to have a speed. */
const back = (run: Run, whole: boolean) => (whole ? 1 : run.before);

/** What new particles start with. */
export const STARTS: Record<string, Make<Starter>> = {
  InitFloat(run, s) {
    const field = s.fixed("m_nOutputField", FIELD.radius);
    const value = s.num("m_InputValue", 0);
    const much = s.num("m_InputStrength", 1);
    const how = s.text("m_nSetMethod");
    const put = putter(how);
    const list = run.flock.list(field);
    const [size, unitOf] = [isTriple(field) ? 3 : 1, isAngle(field) && !how.includes("SCALE") ? DEGREE : 1];
    return (from, to) => {
      for (let i = from; i < to; i++) {
        const now = list[i * size]!;
        list[i * size] = mix(now, put(now, now, value(i) * unitOf, run.step), much(i));
      }
    };
  },
  InitVec(run, s) {
    const field = s.fixed("m_nOutputField", FIELD.color);
    if (!isTriple(field)) return () => {};
    const value = s.tri("m_InputValue", [0, 0, 0]);
    const put = putter(s.text("m_nSetMethod"));
    const [list, was] = [run.flock.list(field), s.flag("m_bWritePreviousPosition") && field === FIELD.place ? run.flock.list(FIELD.was) : null];
    const even = s.flag("m_bNormalizedOutput");
    const v: Vec = [0, 0, 0];
    return (from, to) => {
      for (let i = from; i < to; i++) {
        value(i, v);
        for (let k = 0; k < 3; k++) v[k] = put(list[i * 3 + k]!, list[i * 3 + k]!, v[k]!, run.step);
        if (even) unit(v);
        list.set(v, i * 3);
        was?.set(v, i * 3);
      }
    };
  },
  CreateWithinSphereTransform(run, s) {
    const point = s.point();
    const [near, far] = [s.num("m_fRadiusMin", 0), s.num("m_fRadiusMax", 0)];
    const [slow, fast] = [s.num("m_fSpeedMin", 0), s.num("m_fSpeedMax", 0)];
    const [least, most] = [s.tri("m_LocalCoordinateSystemSpeedMin", [0, 0, 0]), s.tri("m_LocalCoordinateSystemSpeedMax", [0, 0, 0])];
    const lean = s.tri("m_vecDistanceBias", [1, 1, 1]);
    const sides = s.vec("m_vecDistanceBiasAbs", [0, 0, 0]);
    const own = s.flag("m_bLocalCoords");
    const power = s.fixed("m_fSpeedRandExp", 1);
    const [place, was, born] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.born)];
    const any = dice(run);
    const [way, by, low, high, speed]: Vec[] = [[0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0]] as [Vec, Vec, Vec, Vec, Vec];
    return (from, to) => {
      const p = point();
      for (let i = from; i < to; i++) {
        const share = inBall(any, way!);
        lean(i, by!);
        for (let k = 0; k < 3; k++) way![k] = (sides[k] ? Math.abs(way![k]!) : way![k]!) * by![k]!;
        unit(way!);
        if (own) p.way([...way!], way!);
        const far0 = mix(near(i), far(i), share);
        const quick = mix(slow(i), fast(i), Math.pow(any(), power));
        least(i, low!);
        most(i, high!);
        for (let k = 0; k < 3; k++) low![k] = mix(low![k]!, high![k]!, any());
        p.way(low!, speed!);
        for (let k = 0; k < 3; k++) {
          const at = when(run, p, born[i]!, k) + way![k]! * far0;
          place[i * 3 + k] = at;
          was[i * 3 + k] = at - (way![k]! * quick + speed![k]!) * run.before;
        }
      }
    };
  },
  CreateWithinBox(run, s) {
    const [least, most] = [s.tri("m_vecMin", [0, 0, 0]), s.tri("m_vecMax", [0, 0, 0])];
    const number = s.fixed("m_nControlPointNumber", 0);
    const own = s.flag("m_bLocalSpace");
    const [place, was, born] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.born)];
    const any = dice(run);
    const [a, b]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    return (from, to) => {
      const p = run.point(number);
      for (let i = from; i < to; i++) {
        least(i, a);
        most(i, b);
        for (let k = 0; k < 3; k++) a[k] = mix(a[k]!, b[k]!, any());
        if (own) p.way([...a], a);
        for (let k = 0; k < 3; k++) was[i * 3 + k] = place[i * 3 + k] = when(run, p, born[i]!, k) + a[k]!;
      }
    };
  },
  PositionOffset(run, s) {
    const [least, most] = [s.tri("m_OffsetMin", [0, 0, 0]), s.tri("m_OffsetMax", [0, 0, 0])];
    const point = s.point();
    const [own, wide] = [s.flag("m_bLocalCoords"), s.flag("m_bProportional")];
    const [place, was, radius] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.radius)];
    const any = dice(run);
    const [a, b]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    return (from, to) => {
      for (let i = from; i < to; i++) {
        least(i, a);
        most(i, b);
        for (let k = 0; k < 3; k++) a[k] = mix(a[k]!, b[k]!, any()) * (wide ? radius[i]! : 1);
        if (own) point().way([...a], a);
        for (let k = 0; k < 3; k++) {
          place[i * 3 + k] = place[i * 3 + k]! + a[k]!;
          was[i * 3 + k] = was[i * 3 + k]! + a[k]!;
        }
      }
    };
  },
  RingWave(run, s) {
    const point = s.point();
    const [even, each] = [s.flag("m_bEvenDistribution"), s.num("m_flParticlesPerOrbit", -1)];
    const [radius, thick] = [s.num("m_flInitialRadius", 0), s.num("m_flThickness", 0)];
    const [slow, fast] = [s.num("m_flInitialSpeedMin", 0), s.num("m_flInitialSpeedMax", 0)];
    const flat = s.flag("m_bXYVelocityOnly", true);
    const [pitch, yaw, roll] = [s.num("m_flPitch", 0), s.num("m_flYaw", 0), s.num("m_flRoll", 0)];
    const [place, was, born] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.born)];
    const any = dice(run);
    const [v, way]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    let count = 0;
    return (from, to) => {
      const p = point();
      for (let i = from; i < to; i++) {
        count++;
        const angle = even ? (count * Math.PI * 2) / Math.max(1, each(-1) === -1 ? run.flock.count : each(-1)) : any() * Math.PI * 2;
        const share = inBall(any, way) * thick(i);
        const turn = facing([pitch(i), yaw(i), roll(i)]);
        const [x, y] = [Math.cos(angle) * radius(i), Math.sin(angle) * radius(i)];
        for (let k = 0; k < 3; k++) v[k] = turn[k]! * x + turn[k + 3]! * y + way[k]! * share;
        p.way([...v], v);
        const speed = mix(slow(i), fast(i), any()) * run.before;
        const l = lengthOf(v) || 1;
        for (let k = 0; k < 3; k++) {
          const at = when(run, p, born[i]!, k) + v[k]!;
          place[i * 3 + k] = at;
          was[i * 3 + k] = at - (flat && k === 2 ? 0 : (v[k]! / l) * speed);
        }
      }
    };
  },
  RandomColor(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.color);
    if (!isTriple(field)) return () => {};
    const [a, b] = [s.vec("m_ColorMin", [255, 255, 255]), s.vec("m_ColorMax", [255, 255, 255])];
    const list = run.flock.list(field);
    const any = dice(run);
    return (from, to) => {
      for (let i = from; i < to; i++) {
        const share = any();
        for (let k = 0; k < 3; k++) list[i * 3 + k] = mix(a[k]!, b[k]!, share) / 255;
      }
    };
  },
  RandomSequence(run, s) {
    const list = run.flock.list(FIELD.run);
    const [low, high] = [s.fixed("m_nSequenceMin", 0), s.fixed("m_nSequenceMax", 0)];
    const chosen = Array.isArray(s.all.m_WeightedList) ? (s.all.m_WeightedList as { m_nSequence?: number; m_flRelativeWeight?: number }[]) : [];
    const whole = chosen.reduce((sum, c) => sum + Math.max(0, c.m_flRelativeWeight ?? 1), 0);
    const [inRow, any] = [s.flag("m_bLinear"), dice(run)];
    let next = 0;
    return (from, to) => {
      for (let i = from; i < to; i++) {
        if (whole > 0) {
          let pick = any() * whole;
          list[i] = (chosen.find((c) => (pick -= Math.max(0, c.m_flRelativeWeight ?? 1)) < 0) ?? chosen[0])?.m_nSequence ?? 0;
        } else {
          const count = Math.max(1, high - low + 1);
          list[i] = low + (inRow ? next++ % count : Math.floor(any() * count));
        }
      }
    };
  },
  RandomSecondSequence: (run, s) => {
    const list = run.flock.list(FIELD.secondRun);
    const [low, high] = [s.fixed("m_nSequenceMin", 0), s.fixed("m_nSequenceMax", 0)];
    const any = dice(run);
    return (from, to) => {
      for (let i = from; i < to; i++) list[i] = low + Math.floor(any() * Math.max(1, high - low + 1));
    };
  },
  RandomYawFlip(run, s) {
    const list = run.flock.list(FIELD.yaw);
    const much = s.fixed("m_flPercent", 0.5);
    const any = dice(run);
    return (from, to) => {
      for (let i = from; i < to; i++) if (any() < much) list[i] = (list[i]! % Math.PI) + Math.PI;
    };
  },
  InitialVelocityNoise(run, s) {
    const [least, most] = [s.tri("m_vecOutputMin", [0, 0, 0]), s.tri("m_vecOutputMax", [1, 1, 1])];
    const [inTime, inPlace, shift] = [s.num("m_flNoiseScale", 1), s.num("m_flNoiseScaleLoc", 0.01), s.num("m_flOffset", 0)];
    const away = s.tri("m_vecOffsetLoc", [0, 0, 0]);
    const whole = s.vec("m_vecAbsVal", [0, 0, 0]);
    const point = s.all.m_TransformInput === undefined ? null : s.point();
    const alone = s.flag("m_bIgnoreDt");
    const [place, was, born] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.born)];
    const [a, b, o]: [Vec, Vec, Vec] = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
    return (from, to) => {
      for (let i = from; i < to; i++) {
        least(i, a);
        most(i, b);
        away(i, o);
        const time = (born[i]! + shift(i)) * inTime(i);
        const [x, y, z] = [0, 1, 2].map((k) => (place[i * 3 + k]! + o[k]!) * inPlace(i) + time) as Vec;
        for (let k = 0; k < 3; k++) {
          const v = noise(x + k * 311.7, y - k * 173.3, z + k * 97.1);
          a[k] = mix(a[k]!, b[k]!, whole[k] ? Math.abs(v) : v / 2 + 0.5);
        }
        if (point) point().way([...a], a);
        for (let k = 0; k < 3; k++) was[i * 3 + k] = was[i * 3 + k]! - a[k]! * back(run, alone);
      }
    };
  },
  VelocityRandom(run, s) {
    const [least, most] = [s.tri("m_LocalCoordinateSystemSpeedMin", [0, 0, 0]), s.tri("m_LocalCoordinateSystemSpeedMax", [0, 0, 0])];
    const [slow, fast] = [s.num("m_fSpeedMin", 0), s.num("m_fSpeedMax", 0)];
    const number = s.fixed("m_nControlPointNumber", 0);
    const alone = s.flag("m_bIgnoreDT");
    const was = run.flock.list(FIELD.was);
    const any = dice(run);
    const [a, b, way]: [Vec, Vec, Vec] = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
    return (from, to) => {
      for (let i = from; i < to; i++) {
        least(i, a);
        most(i, b);
        for (let k = 0; k < 3; k++) a[k] = mix(a[k]!, b[k]!, any());
        run.point(number).way([...a], a);
        inBall(any, way);
        const speed = mix(slow(i), fast(i), any());
        for (let k = 0; k < 3; k++) was[i * 3 + k] = was[i * 3 + k]! - (a[k]! + way[k]! * speed) * back(run, alone);
      }
    };
  },
  NormalAlignToCP(run, s) {
    const point = s.point("m_transformInput");
    const axis = s.text("m_nControlPointAxis", "PARTICLE_CP_AXIS_X");
    const v: Vec = [0, 0, 0];
    v["XYZ".indexOf(axis.slice(-1))] = axis.includes("NEGATIVE") ? -1 : 1;
    const list = run.flock.list(FIELD.normal);
    const out: Vec = [0, 0, 0];
    return (from, to) => {
      point().way(v, out);
      for (let i = from; i < to; i++) list.set(out, i * 3);
    };
  },
  NormalOffset(run, s) {
    const [a, b] = [s.vec("m_OffsetMin", [0, 0, 0]), s.vec("m_OffsetMax", [0, 0, 0])];
    const [own, even, number] = [s.flag("m_bLocalCoords"), s.flag("m_bNormalize"), s.fixed("m_nControlPointNumber", 0)];
    const list = run.flock.list(FIELD.normal);
    const any = dice(run);
    const v: Vec = [0, 0, 0];
    return (from, to) => {
      for (let i = from; i < to; i++) {
        for (let k = 0; k < 3; k++) v[k] = mix(a[k]!, b[k]!, any());
        if (own) run.point(number).way([...v], v);
        for (let k = 0; k < 3; k++) v[k] = v[k]! + list[i * 3 + k]!;
        list.set(even ? unit(v) : v, i * 3);
      }
    };
  },
  InheritVelocity(run, s) {
    const [number, much] = [s.fixed("m_nControlPointNumber", 0), s.fixed("m_flVelocityScale", 1)];
    const was = run.flock.list(FIELD.was);
    return (from, to) => {
      const p = run.point(number);
      const step = [0, 1, 2].map((k) => (run.step > 0 ? ((p.at[k]! - p.was[k]!) * run.before) / run.step : 0)) as Vec;
      if (lengthOf(step) >= 100) return;
      for (let i = from; i < to; i++) for (let k = 0; k < 3; k++) was[i * 3 + k] = was[i * 3 + k]! - step[k]! * much;
    };
  },
  RemapInitialDirectionToTransformToVector(run, s) {
    const point = s.point();
    const field = s.fixed("m_nFieldOutput", FIELD.place);
    if (!isTriple(field)) return () => {};
    const [much, turn, axis, even] = [s.fixed("m_flScale", 1), s.fixed("m_flOffsetRot", 0) * DEGREE, unit(s.vec("m_vecOffsetAxis", [0, 0, 0])), s.flag("m_bNormalize")];
    const [place, list] = [run.flock.list(FIELD.place), run.flock.list(field)];
    const v: Vec = [0, 0, 0];
    return (from, to) => {
      const { at } = point();
      for (let i = from; i < to; i++) {
        for (let k = 0; k < 3; k++) v[k] = place[i * 3 + k]! - at[k]!;
        if (turn) around(v, 0, axis, turn);
        if (even) unit(v);
        for (let k = 0; k < 3; k++) list[i * 3 + k] = v[k]! * much;
      }
    };
  },
  RemapTransformOrientationToRotations: (run, s) => {
    const work = facesPoint(run, s);
    return (from, to) => work(from, to);
  },
  RemapInitialTransformDirectionToRotation(run, s) {
    const point = s.point();
    const field = s.fixed("m_nFieldOutput", FIELD.roll);
    if (isTriple(field)) return () => {};
    const [more, part] = [s.fixed("m_flOffsetRot", 0) * DEGREE, s.fixed("m_nComponent", 0)];
    const list = run.flock.list(field);
    return (from, to) => {
      const { turn } = point();
      const v = Math.atan2(turn[part * 3 + 1] ?? 0, turn[part * 3] ?? 1) + more;
      for (let i = from; i < to; i++) list[i] = v;
    };
  },
  RemapParticleCountToScalar(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.radius);
    if (isTriple(field)) return () => {};
    const [a, b, low, high] = [s.fixed("m_nInputMin", 0), s.fixed("m_nInputMax", 10), s.fixed("m_flOutputMin", 0), s.fixed("m_flOutputMax", 1)];
    const [inside, times, wraps, lean] = [s.flag("m_bActiveRange"), s.flag("m_bScaleInitialRange"), s.flag("m_bWrap"), s.fixed("m_flRemapBias", 0.5)];
    const put = putter(s.text("m_nSetMethod"));
    const [scaleBy, part] = [s.fixed("m_nScaleControlPoint", -1), s.fixed("m_nScaleControlPointField", -1)];
    const list = run.flock.list(field);
    let count = 0;
    return (from, to) => {
      const more = scaleBy >= 0 && part >= 0 ? (run.point(scaleBy).at[part] ?? 1) : 1;
      const [first, last] = [a * more, b * more];
      for (let i = from; i < to; i++, count = wraps && count >= last ? 0 : count + 1) {
        if (inside && (count < first || count > last)) continue;
        const v = mix(low, high, bent(clamp(last === first ? 1 : (count - first) / (last - first), 0, 1), lean));
        const now = list[i]!;
        list[i] = times ? now * v : put(now, now, v, run.step);
      }
    };
  },
  InitSkinnedPositionFromCPSnapshot: (run, s) => fromCloud(run, s, true),
  InitFromCPSnapshot: (run, s) => fromCloud(run, s, false),
  CreateSequentialPathV2: (run, s) => onPath(run, s),
  CreateSequentialPath: (run, s) => onPath(run, s),
  CreateFromParentParticles(run, s) {
    const much = s.fixed("m_flVelocityScale", 0);
    const row = run.flock.list(33);
    const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    const any = dice(run);
    const chanceful = s.flag("m_bRandomDistribution");
    let next = 0;
    return (from, to) => {
      const { parent } = run;
      if (!parent || parent.flock.count === 0) return;
      const [there, before] = [parent.flock.list(FIELD.place), parent.flock.list(FIELD.was)];
      for (let i = from; i < to; i++) {
        const of = chanceful ? Math.floor(any() * parent.flock.count) : next++ % parent.flock.count;
        row[i] = of;
        for (let k = 0; k < 3; k++) {
          const at = there[of * 3 + k]!;
          place[i * 3 + k] = at;
          was[i * 3 + k] = at - (parent.step > 0 ? (((at - before[of * 3 + k]!) * run.before) / parent.step) * much : 0);
        }
      }
    };
  },
  InheritFromParentParticles(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.radius);
    const much = s.fixed("m_flScale", 1);
    const [list, row, size] = [run.flock.list(field), run.flock.list(33), isTriple(field) ? 3 : 1];
    let next = 0;
    return (from, to) => {
      const { parent } = run;
      if (!parent || parent.flock.count === 0) return;
      const there = parent.flock.list(field);
      for (let i = from; i < to; i++) {
        const of = Math.min(parent.flock.count - 1, row[i]! > 0 ? row[i]! : next++ % parent.flock.count);
        for (let k = 0; k < size; k++) list[i * size + k] = there[of * size + k]! * much;
      }
    };
  },
  RandomRadius: between(FIELD.radius, "m_flRadiusMin", "m_flRadiusMax", [1, 1]),
  RandomLifeTime: between(FIELD.life, "m_fLifetimeMin", "m_fLifetimeMax", [0, 0]),
  RandomAlpha: between(FIELD.alpha, "m_nAlphaMin", "m_nAlphaMax", [255, 255], 1 / 255),
  RandomRotation: (run, s) => turnedBy(run, s, s.fixed("m_nFieldOutput", FIELD.roll)),
  RandomRotationSpeed: (run, s) => turnedBy(run, s, FIELD.rollSpeed),
  RandomYaw: (run, s) => turnedBy(run, s, FIELD.yaw),
  RandomTrailLength: between(FIELD.trail, "m_flMinLength", "m_flMaxLength", [0.1, 0.1]),
};

function turnedBy(run: Run, s: Asked, field: number): Starter {
  if (isTriple(field)) return () => {};
  const list = run.flock.list(field);
  const [always, low, high] = [s.fixed("m_flDegrees", 0), s.fixed("m_flDegreesMin", 0), s.fixed("m_flDegreesMax", 360)];
  const either = s.flag("m_bRandomlyFlipDirection", field === FIELD.rollSpeed);
  const any = dice(run);
  return (from, to) => {
    for (let i = from; i < to; i++) {
      const v = (always + mix(low, high, any())) * DEGREE;
      list[i] = either && any() < 0.5 ? -v : v;
    }
  };
}

/** Particles stand as a point does. */
function facesPoint(run: Run, s: Asked): (from: number, to: number) => void {
  const point = s.point();
  const more = s.vec("m_vecRotation", [0, 0, 0]);
  const asNormal = s.flag("m_bWriteNormal");
  const [normal, pitch, yaw, roll] = [asNormal ? run.flock.list(FIELD.normal) : null, run.flock.list(FIELD.pitch), run.flock.list(FIELD.yaw), run.flock.list(FIELD.roll)];
  const own = facing(more);
  const turn = new Float32Array(9);
  const v: Vec = [0, 0, 0];
  return (from, to) => {
    const p = point();
    for (let a = 0; a < 3; a++) turn.set(p.way(own.slice(a * 3, a * 3 + 3), v), a * 3);
    const flat = Math.hypot(turn[0]!, turn[1]!);
    const angles = [Math.atan2(-turn[2]!, flat), flat > 1e-3 ? Math.atan2(turn[1]!, turn[0]!) : Math.atan2(-turn[3]!, turn[4]!), flat > 1e-3 ? Math.atan2(turn[5]!, turn[8]!) : 0];
    for (let i = from; i < to; i++) {
      if (normal) normal.set(turn.subarray(0, 3), i * 3);
      else [pitch[i], yaw[i], roll[i]] = angles as Vec;
    }
  };
}

/** Which place of a cloud a particle has, and where that is before anything moves. */
const ROW = 14;

/** Puts a place of the model where its bones are now. */
export function hung(run: Run, bones: number[], shares: number[], row: number, v: ArrayLike<number>, out: Vec, way = false) {
  const { pose } = run.stage;
  out[0] = out[1] = out[2] = 0;
  let whole = 0;
  for (let j = 0; j < 4; j++) {
    const [bone, share] = [bones[row * 4 + j] ?? -1, shares[row * 4 + j] ?? 0];
    if (share <= 0) continue;
    whole += share;
    const at = bone * 12;
    const known = bone >= 0 && at + 12 <= pose.length;
    for (let k = 0; k < 3; k++) {
      const r = at + k * 4;
      out[k] = out[k]! + share * (known ? pose[r]! * v[0]! + pose[r + 1]! * v[1]! + pose[r + 2]! * v[2]! + (way ? 0 : pose[r + 3]!) : v[k]!);
    }
  }
  if (whole <= 0) for (let k = 0; k < 3; k++) out[k] = v[k]!;
}

/** New particles take the places that were saved in a file. */
function fromCloud(run: Run, s: Asked, onBones: boolean): Starter {
  const [place, was, row] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(ROW)];
  const [chanceful, first, step] = [s.flag("m_bRandom"), s.fixed("m_nSnapShotStartPoint", 0), s.fixed("m_flIncrement", s.fixed("m_nIncrement", 1))];
  const normal = s.flag("m_bSetNormal") ? run.flock.list(FIELD.normal) : null;
  const [from0, to0] = [s.fixed("m_nAttributeToRead", FIELD.place), s.fixed("m_nAttributeToWrite", FIELD.place)];
  const names: Record<number, string> = { 0: "position", 1: "lifespan", 3: "radius", 4: "rotation", 6: "color", 7: "opacity", 10: "trail_length", 12: "yaw", 20: "pitch", 21: "normal" };
  const other = !onBones && to0 !== FIELD.place ? run.flock.list(to0) : null;
  const own = s.point("m_nLocalSpaceCP", s.fixed("m_nLocalSpaceCP", s.fixed("m_nControlPointNumber", 0)));
  const any = dice(run);
  const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
  let next = first;
  return (from, to) => {
    const cloud = run.cloud();
    const places = cloud?.position as number[] | undefined;
    if (!cloud || !places || cloud.count === 0) return;
    for (let i = from; i < to; i++) {
      const at = chanceful ? Math.floor(any() * cloud.count) : ((Math.floor(next) % cloud.count) + cloud.count) % cloud.count;
      next += step;
      row[i] = at;
      if (other) {
        const [list, size] = [cloud[names[from0] ?? ""] as number[] | undefined, isTriple(to0) ? 3 : 1];
        if (list) for (let k = 0; k < size; k++) other[i * size + k] = list[at * size + k] ?? 0;
        continue;
      }
      const spot = places.slice(at * 3, at * 3 + 3);
      if (cloud.bones && cloud.shares) hung(run, cloud.bones, cloud.shares, at, spot, v);
      else {
        own().way(spot, v);
        for (let k = 0; k < 3; k++) v[k] = v[k]! + own().at[k]!;
      }
      place.set(v, i * 3);
      was.set(v, i * 3);
      const facing0 = cloud.normal as number[] | undefined;
      if (normal && facing0) {
        const way = facing0.slice(at * 3, at * 3 + 3);
        if (cloud.bones && cloud.shares) hung(run, cloud.bones, cloud.shares, at, way, w, true);
        else own().way(way, w);
        normal.set(unit(w), i * 3);
      }
    }
  };
}

/** New particles take their places one after the other on the way between two points. */
function onPath(run: Run, s: Asked): Starter {
  const path = (s.all.m_PathParams ?? {}) as { m_nStartControlPointNumber?: number; m_nEndControlPointNumber?: number; m_flBulge?: number; m_flMidPoint?: number; m_vMidPointOffset?: number[] };
  const [a, b] = [path.m_nStartControlPointNumber ?? 0, path.m_nEndControlPointNumber ?? 0];
  const middle = path.m_flMidPoint ?? 0.5;
  const off = path.m_vMidPointOffset ?? [0, 0, 0];
  const [apart, count, loops, pairs] = [s.num("m_fMaxDistance", 0), s.num("m_flNumToAssign", 100), s.flag("m_bLoop", true), s.flag("m_bCPPairs")];
  const [place, was, kept] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(15)];
  const any = dice(run);
  let at = 0;
  let step = 1;
  return (from, to) => {
    const all = count(-1);
    const parts = pairs ? Math.max(1, Math.abs(b - a)) : 1;
    const wide = all > 1 ? parts / (all - 1) : 0;
    for (let i = from; i < to; i++) {
      const part = Math.min(parts - 1, Math.floor(at));
      const [p, q] = pairs ? [run.point(a + part * Math.sign(b - a)), run.point(a + (part + 1) * Math.sign(b - a))] : [run.point(a), run.point(b)];
      const t = at - part;
      const far = apart(i);
      for (let k = 0; k < 3; k++) {
        const mid = mix(p.at[k]!, q.at[k]!, middle) + (off[k] ?? 0);
        const v = (1 - t) * (1 - t) * p.at[k]! + 2 * t * (1 - t) * mid + t * t * q.at[k]! + (any() * 2 - 1) * far;
        was[i * 3 + k] = place[i * 3 + k] = v;
      }
      kept[i * 3] = t;
      at += wide * step;
      if (at > parts + 1e-5) {
        if (loops) at = 0;
        else {
          at = parts - wide;
          step = -1;
        }
      } else if (at < 0) {
        at = wide;
        step = 1;
      }
    }
  };
}

/** The share of its life a particle has behind it. */
const lived = (run: Run) => {
  const [born, life] = [run.flock.list(FIELD.born), run.flock.list(FIELD.life)];
  return (i: number) => (life[i]! > 0 ? (run.age - born[i]!) / life[i]! : 1);
};

/** Changes one number of each particle; nothing for fields that have three. */
function each(run: Run, field: number, first: boolean, change: (i: number, now: number, first: number, much: number, seconds: number) => number): Worker {
  if (isTriple(field)) return () => {};
  const list = run.flock.list(field);
  const begun = first ? run.flock.first(field) : list;
  return (seconds, much) => {
    for (let i = 0; i < run.flock.count; i++) {
      const v = change(i, list[i]!, begun[i]!, much, seconds);
      list[i] = isShare(field) ? clamp(v, 0, 1) : v;
    }
  };
}

const spins = (field: number): Make<Worker> => (run, s) => {
  const list = run.flock.list(field);
  const [rate, least] = [s.fixed("m_nSpinRateDegrees", 0) * DEGREE, s.fixed("m_nSpinRateMinDegrees", 0) * DEGREE];
  const until = s.fixed("m_fSpinRateStopTime", 0);
  const share = lived(run);
  return (seconds, much) => {
    for (let i = 0; i < run.flock.count; i++) {
      const left = until > 0 ? Math.max(0, 1 - share(i) / until) : 1;
      list[i] = list[i]! + Math.sign(rate) * Math.max(Math.abs(rate) * left, least) * Math.PI * 2 * seconds * much;
    }
  };
};

/** Fades particles in, or out, over a time that is not the same for all. */
const fades = (inwards: boolean): Make<Worker> => (run, s) => {
  const word = inwards ? "In" : "Out";
  const [low, high, power] = [s.fixed(`m_flFade${word}TimeMin`, 0.25), s.fixed(`m_flFade${word}TimeMax`, 0.25), s.fixed(`m_flFade${word}TimeExp`, 1)];
  const whole = s.flag("m_bProportional", true);
  const [born, life, id, seed] = [run.flock.list(FIELD.born), run.flock.list(FIELD.life), run.flock.list(FIELD.id), run.stage.seed()];
  return each(run, FIELD.alpha, true, (i, now, first) => {
    const time = mix(low, high, Math.pow(chance(id[i]!, seed), power)) * (whole ? life[i]! : 1);
    const age = run.age - born[i]!;
    if (inwards) return age < time ? first * smooth(0, time, age) : now;
    const start = life[i]! - time;
    return age > start ? Math.min(now, first * (1 - smooth(start, life[i]!, age))) : now;
  });
};

const swings = (many: boolean): Make<Worker> => (run, s) => {
  const field = s.fixed("m_nField", FIELD.alpha);
  const id = run.flock.list(FIELD.id);
  const share = lived(run);
  const [seedA, seedB] = [run.stage.seed(), run.stage.seed()];
  const rate = many ? [s.fixed("m_RateMin", 0), s.fixed("m_RateMax", 0)] : [s.fixed("m_Rate", 0), s.fixed("m_Rate", 0)];
  const often = many ? [s.fixed("m_FrequencyMin", 1), s.fixed("m_FrequencyMax", 1)] : [s.fixed("m_Frequency", 1), s.fixed("m_Frequency", 1)];
  const [times, more, whole] = [s.num("m_flOscMult", 2), s.num("m_flOscAdd", 0.5), many && s.flag("m_bProportional", true)];
  const [from, to] = [s.fixed("m_flStartTime_min", 0), s.fixed("m_flEndTime_min", 1)];
  const unitOf = isAngle(field) ? DEGREE : 1;
  return each(run, field, false, (i, now, _first, much, seconds) => {
    if (many && (share(i) < from || share(i) >= to)) return now;
    const quick = mix(often[0]!, often[1]!, chance(id[i]!, seedA));
    const phase = whole ? share(i) * quick * times(i) + more(i) : quick * (times(i) * run.age + more(i));
    return now + mix(rate[0]!, rate[1]!, chance(id[i]!, seedB)) * unitOf * Math.sin(phase * Math.PI) * seconds * much;
  });
};

const swaysIn3 = (many: boolean): Make<Worker> => (run, s) => {
  const field = s.fixed("m_nField", FIELD.place);
  if (!isTriple(field)) return () => {};
  const id = run.flock.list(FIELD.id);
  const share = lived(run);
  const seeds = Array.from({ length: 6 }, () => run.stage.seed());
  const pair = (name: string, other: Vec): [Vec, Vec] => (many ? [s.vec(`${name}Min`, other), s.vec(`${name}Max`, other)] : [s.vec(name, other), s.vec(name, other)]);
  const [rate, often] = [pair("m_Rate", [0, 0, 0]), pair("m_Frequency", [1, 1, 1])];
  const [times, more, scale] = [s.num("m_flOscMult", 2), s.num("m_flOscAdd", 0.5), s.num("m_flRateScale", 1)];
  const whole = many && s.flag("m_bProportional", true);
  const list = run.flock.list(field);
  const was = s.flag("m_bOffset") && field === FIELD.place ? run.flock.list(FIELD.was) : null;
  return (seconds, much) => {
    for (let i = 0; i < run.flock.count; i++) {
      for (let k = 0; k < 3; k++) {
        const quick = mix(often[0][k]!, often[1][k]!, chance(id[i]!, seeds[k]!));
        const phase = whole ? share(i) * quick * times(i) + more(i) : quick * (times(i) * run.age + more(i));
        const by = mix(rate[0][k]!, rate[1][k]!, chance(id[i]!, seeds[k + 3]!)) * scale(i) * Math.sin(phase * Math.PI) * seconds * much;
        list[i * 3 + k] = field === FIELD.color ? clamp(list[i * 3 + k]! + by, 0, 1) : list[i * 3 + k]! + by;
        if (was) was[i * 3 + k] = was[i * 3 + k]! + by;
      }
    }
  };
};

/** What particles do from step to step. */
export const WORKS: Record<string, Make<Worker>> = {
  Decay(run, s) {
    const share = lived(run);
    const rope = s.flag("m_bRopeDecay");
    return () => {
      const { count } = run.flock;
      const over = (i: number) => share(Math.min(i, count - 1)) >= 1;
      for (let i = 0; i < count; i++) if (rope ? over(i) && over(i + 1) && over(i + 2) : over(i)) run.gone[i] = 1;
    };
  },
  BasicMovement(run, s) {
    const falls = s.tri("m_Gravity", [0, 0, 0]);
    const drag = s.num("m_fDrag", 0);
    const passes = clamp(s.fixed("m_nMaxConstraintPasses", 3), 0, 8);
    const [place, was, scale] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.force)];
    const force = new Float32Array(place.length);
    const down: Vec = [0, 0, 0];
    return (seconds) => {
      const { count } = run.flock;
      falls(-1, down);
      force.fill(0, 0, count * 3);
      for (const push of run.pushes) {
        const much = push.strength();
        if (much > 0) push.run(force, much);
      }
      const keeps = (seconds / run.before) * Math.pow(1 - clamp(drag(-1), 0, 1), seconds * 30);
      for (let i = 0; i < count; i++) {
        for (let k = 0; k < 3; k++) {
          const at = i * 3 + k;
          const now = place[at]!;
          place[at] = now + (now - was[at]!) * keeps + (down[k]! + force[at]!) * scale[i]! * seconds * seconds;
          was[at] = now;
        }
      }
      for (let pass = 0; pass < passes && run.holds.length > 0; pass++) {
        for (const hold of run.holds) {
          const much = hold.strength();
          if (much > 0) hold.run(seconds, much);
        }
      }
    };
  },
  PositionLock(run, s) {
    const point = s.point();
    const [field, before] = [s.fixed("m_nFieldOutput", FIELD.place), s.fixed("m_nFieldOutputPrev", FIELD.was)];
    if (!isTriple(field)) return () => {};
    const [startA, startB, endA, endB] = ["m_flStartTime_min", "m_flStartTime_max", "m_flEndTime_min", "m_flEndTime_max"].map((n) => s.fixed(n, 1)) as [number, number, number, number];
    const [range, lean, jump, much0, turns] = [s.fixed("m_flRange", 0), s.num("m_flRangeBias", 0.2), s.fixed("m_flJumpThreshold", 512), s.fixed("m_flPrevPosScale", 1), s.flag("m_bLockRot")];
    const scale = s.tri("m_vecScale", [1, 1, 1]);
    const [list, prev, born, id, seed] = [run.flock.list(field), isTriple(before) ? run.flock.list(before) : null, run.flock.list(FIELD.born), run.flock.list(FIELD.id), run.stage.seed()];
    const share = lived(run);
    const [by, v, w]: [Vec, Vec, Vec] = [[1, 1, 1], [0, 0, 0], [0, 0, 0]];
    let last: { at: Vec; turn: number[] } | null = null;
    return (seconds, much) => {
      const p = point();
      const old = last ?? { at: [...p.was] as Vec, turn: [...p.turn] };
      last = { at: [...p.at], turn: [...p.turn] };
      const move = [0, 1, 2].map((k) => p.at[k]! - old.at[k]!) as Vec;
      const jumped = jump > 0 && lengthOf(move) > jump;
      const turned = turns && old.turn.some((v, i) => Math.abs(v - p.turn[i]!) > 1e-6);
      if (!turned && move[0] === 0 && move[1] === 0 && move[2] === 0) return;
      scale(-1, by);
      for (let i = 0; i < run.flock.count; i++) {
        let hold = 1;
        if (startA < 1 && !jumped) {
          const [a, b] = [mix(startA, startB, chance(id[i]!, seed)), mix(endA, endB, chance(id[i]!, seed + 11))];
          hold = 1 - clamp((share(i) - a) / Math.max(1e-6, b - a), 0, 1);
          if (hold <= 0) continue;
        }
        hold *= much * Math.min(1, (run.age - born[i]!) / seconds);
        if (range > 0) {
          const away = Math.hypot(list[i * 3]! + move[0] - p.at[0], list[i * 3 + 1]! + move[1] - p.at[1], list[i * 3 + 2]! + move[2] - p.at[2]);
          hold *= 1 - bent(Math.min(1, away / range), lean(-1));
        }
        const carry = (to: Float32Array, at: number, times: number) => {
          if (turned) {
            // Seen from where the point was, put where it is.
            for (let k = 0; k < 3; k++) v[k] = to[at + k]! - old.at[k]!;
            for (let a = 0; a < 3; a++) w[a] = v[0] * old.turn[a * 3]! + v[1] * old.turn[a * 3 + 1]! + v[2] * old.turn[a * 3 + 2]!;
            p.way(w, v);
            for (let k = 0; k < 3; k++) to[at + k] = mix(to[at + k]!, v[k]! + p.at[k]!, hold * by[k]! * times);
          } else for (let k = 0; k < 3; k++) to[at + k] = to[at + k]! + move[k]! * hold * by[k]! * times;
        };
        carry(list, i * 3, 1);
        if (prev && much0 !== 0) carry(prev, i * 3, much0);
      }
    };
  },
  SetFloat(run, s) {
    const field = s.fixed("m_nOutputField", FIELD.radius);
    const value = s.num("m_InputValue", 0);
    const share = s.num("m_Lerp", 1);
    const how = s.text("m_nSetMethod");
    const put = putter(how);
    const unitOf = isAngle(field) && !how.includes("SCALE") ? DEGREE : 1;
    const ramp = how.includes("RAMP");
    return each(run, field, true, (i, now, first, much, seconds) => {
      const much1 = clamp(share(i), 0, 1);
      if (ramp) return now + value(i) * unitOf * much1 * much * seconds;
      return mix(looksBack(how) && much < 1 ? first : now, mix(now, put(now, first, value(i) * unitOf, seconds), much1), Math.min(1, much));
    });
  },
  SetVec(run, s) {
    const field = s.fixed("m_nOutputField", FIELD.color);
    if (!isTriple(field)) return () => {};
    const value = s.tri("m_InputValue", [0, 0, 0]);
    const share = s.num("m_Lerp", 1);
    const put = putter(s.text("m_nSetMethod"));
    const [list, first] = [run.flock.list(field), run.flock.first(field)];
    const [even, color] = [s.flag("m_bNormalizedOutput"), field === FIELD.color || field === 22];
    const v: Vec = [0, 0, 0];
    return (seconds, much) => {
      for (let i = 0; i < run.flock.count; i++) {
        value(i, v);
        const t = clamp(share(i) * much, 0, 1);
        for (let k = 0; k < 3; k++) {
          const at = i * 3 + k;
          const to = put(list[at]!, first[at]!, v[k]!, seconds);
          v[k] = mix(list[at]!, color ? clamp(to, 0, 1) : to, t);
        }
        list.set(even ? unit(v) : v, i * 3);
      }
    };
  },
  SpinUpdate(run) {
    const [roll, speed, born] = [run.flock.list(FIELD.roll), run.flock.list(FIELD.rollSpeed), run.flock.list(FIELD.born)];
    return (seconds, much) => {
      for (let i = 0; i < run.flock.count; i++) roll[i] = roll[i]! + speed[i]! * Math.min(seconds, run.age - born[i]!) * much;
    };
  },
  Spin: spins(FIELD.roll),
  SpinYaw: spins(FIELD.yaw),
  OrientTo2dDirection(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.roll);
    const [more, strength] = [s.fixed("m_flRotOffset", 0) * DEGREE, s.fixed("m_flSpinStrength", 1)];
    if (isTriple(field)) return () => {};
    const [out, at, was] = [run.flock.list(field), run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    const given = "m_vecInput" in s.all ? s.tri("m_vecInput", [0, 0, 0]) : null;
    const way: Vec = [0, 0, 0];
    return () => {
      for (let i = 0; i < run.flock.count; i++) {
        if (given) given(i, way);
        else for (let k = 0; k < 2; k++) way[k] = at[i * 3 + k]! - was[i * 3 + k]!;
        if (way[0] !== 0 || way[1] !== 0) out[i] = mix(out[i]!, Math.atan2(way[1], way[0]) + more, strength);
      }
    };
  },
  RampScalarLinearSimple(run, s) {
    const field = s.fixed("m_nField", FIELD.radius);
    const rate = s.fixed("m_Rate", 0) * (isAngle(field) ? DEGREE : 1);
    const [from, to] = [s.fixed("m_flStartTime", 0), s.fixed("m_flEndTime", 1)];
    const share = lived(run);
    return each(run, field, false, (i, now, _first, much, seconds) => (share(i) >= from && share(i) < to ? now + rate * much * seconds : now));
  },
  RampScalarLinear(run, s) {
    const field = s.fixed("m_nField", FIELD.radius);
    const unitOf = isAngle(field) ? DEGREE : 1;
    const [low, high, from, to] = [s.fixed("m_RateMin", 0) * unitOf, s.fixed("m_RateMax", 0) * unitOf, s.fixed("m_flStartTime_min", 0), s.fixed("m_flEndTime_min", 1)];
    const [share, id, seed] = [lived(run), run.flock.list(FIELD.id), run.stage.seed()];
    return each(run, field, false, (i, now, _first, much, seconds) => (share(i) >= from && share(i) < to ? now + mix(low, high, chance(id[i]!, seed)) * much * seconds : now));
  },
  FadeInSimple(run, s) {
    const time = s.fixed("m_flFadeInTime", 0.25);
    const share = lived(run);
    return each(run, s.fixed("m_nFieldOutput", FIELD.alpha), true, (i, now, first) => (share(i) < time ? first * smooth(0, time, share(i)) : now));
  },
  FadeOutSimple(run, s) {
    const time = s.fixed("m_flFadeOutTime", 0.25);
    const share = lived(run);
    return each(run, s.fixed("m_nFieldOutput", FIELD.alpha), true, (i, now, first) => (share(i) > 1 - time ? Math.min(now, first * (1 - smooth(1 - time, 1, share(i)))) : now));
  },
  FadeIn: fades(true),
  FadeOut: fades(false),
  FadeAndKill(run, s) {
    const [inA, inB, outA, outB] = [s.fixed("m_flStartFadeInTime", 0), s.fixed("m_flEndFadeInTime", 0.5), s.fixed("m_flStartFadeOutTime", 0.5), s.fixed("m_flEndFadeOutTime", 1)];
    const [from, to] = [s.fixed("m_flStartAlpha", 1), s.fixed("m_flEndAlpha", 0)];
    const share = lived(run);
    return each(run, FIELD.alpha, true, (i, now, first, much) => {
      const t = share(i);
      if (t > 1) run.gone[i] = 1;
      const v = t >= outA && t < outB ? first * mix(1, to, smooth(outA, outB, t)) : t >= inA && t < inB ? first * mix(from, 1, smooth(inA, inB, t)) : now;
      return mix(now, v, much);
    });
  },
  AlphaDecay(run, s) {
    const least = s.fixed("m_flMinAlpha", 0);
    const list = run.flock.list(FIELD.alpha);
    return () => {
      for (let i = 0; i < run.flock.count; i++) if (list[i]! <= least) run.gone[i] = 1;
    };
  },
  RadiusDecay(run, s) {
    const least = s.fixed("m_flMinRadius", 1);
    const list = run.flock.list(FIELD.radius);
    return () => {
      for (let i = 0; i < run.flock.count; i++) if (list[i]! <= least) run.gone[i] = 1;
    };
  },
  InterpolateRadius(run, s) {
    const [from, to] = [s.fixed("m_flStartTime", 0), s.fixed("m_flEndTime", 1)];
    const [a, b] = [s.num("m_flStartScale", 1), s.num("m_flEndScale", 1)];
    const [ease, lean] = [s.flag("m_bEaseInAndOut"), s.fixed("m_flBias", 0.5) || 0.5];
    const [share, life] = [lived(run), run.flock.list(FIELD.life)];
    return each(run, FIELD.radius, true, (i, now, first, _much, seconds) => {
      const t = share(i);
      if (t < from || t > to + seconds / Math.max(1e-6, life[i]!) || to <= from) return now;
      const at = clamp((t - from) / (to - from), 0, 1);
      return first * mix(a(i), b(i), ease ? smooth(0, 1, at) : bent(at, lean));
    });
  },
  LerpScalar(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.radius);
    const value = s.num("m_flOutput", 1);
    const [from, to, share] = [s.fixed("m_flStartTime", 0), s.fixed("m_flEndTime", 1), lived(run)];
    return each(run, field, true, (i, now, first, much) => {
      const t = share(i);
      return t < from || t > to ? now : mix(now, mix(first, value(i), to > from ? (t - from) / (to - from) : 1), much);
    });
  },
  ColorInterpolate(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.color);
    if (!isTriple(field)) return () => {};
    const color = s.vec("m_ColorFade", [255, 255, 255]).map((v) => v / 255) as Vec;
    const [from, to, ease] = [s.fixed("m_flFadeStartTime", 0), s.fixed("m_flFadeEndTime", 1), s.flag("m_bEaseInOut", true)];
    const [list, first, share] = [run.flock.list(field), run.flock.first(field), lived(run)];
    return (_, much) => {
      if (to === from) return;
      for (let i = 0; i < run.flock.count; i++) {
        const t = clamp((share(i) - from) / (to - from), 0, 1);
        const at = (ease ? smooth(0, 1, t) : t) * much;
        for (let k = 0; k < 3; k++) list[i * 3 + k] = mix(first[i * 3 + k]!, color[k]!, at);
      }
    };
  },
  MaxVelocity(run, s) {
    const [most, least] = [s.num("m_flMaxVelocity", 0), s.num("m_flMinVelocity", 0)];
    const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    return (seconds) => {
      for (let i = 0; i < run.flock.count; i++) {
        const v = [0, 1, 2].map((k) => place[i * 3 + k]! - was[i * 3 + k]!) as Vec;
        const l = lengthOf(v);
        if (l <= 1e-9) continue;
        const to = clamp(l, least(i) * seconds, Math.max(least(i), most(i)) * seconds);
        if (to !== l) for (let k = 0; k < 3; k++) place[i * 3 + k] = was[i * 3 + k]! + (v[k]! * to) / l;
      }
    };
  },
  Noise(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.radius);
    const unitOf = isAngle(field) ? DEGREE : 1;
    const [low, high, size, speed, more] = [s.num("m_flOutputMin", 0), s.num("m_flOutputMax", 1), s.fixed("m_fl4NoiseScale", 0.1), s.fixed("m_flNoiseAnimationTimeScale", 0), s.flag("m_bAdditive")];
    const place = run.flock.list(FIELD.place);
    return each(run, field, false, (i, now, _first, much, seconds) => {
      const v = mix(low(-1), high(-1), noise(place[i * 3]! * size + speed * run.age, place[i * 3 + 1]! * size, place[i * 3 + 2]! * size) / 2 + 0.5) * unitOf;
      return more ? now + v * seconds * much : mix(now, v, much);
    });
  },
  VectorNoise(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.color);
    if (!isTriple(field)) return () => {};
    const [low, high] = [s.vec("m_vecOutputMin", [0, 0, 0]), s.vec("m_vecOutputMax", [1, 1, 1])];
    const [size, speed, more] = [s.fixed("m_fl4NoiseScale", 0.1), s.fixed("m_flNoiseAnimationTimeScale", 0), s.flag("m_bAdditive")];
    const [list, place, was] = [run.flock.list(field), run.flock.list(FIELD.place), more && field === FIELD.place ? run.flock.list(FIELD.was) : null];
    return (seconds, much) => {
      for (let i = 0; i < run.flock.count; i++) {
        const [x, y, z] = [place[i * 3]! * size + speed * run.age, place[i * 3 + 1]! * size, place[i * 3 + 2]! * size];
        for (let k = 0; k < 3; k++) {
          const v = mix(low[k]!, high[k]!, noise(x + k * 311.7, y - k * 173.3, z + k * 97.1) / 2 + 0.5);
          const by = v * seconds * much;
          list[i * 3 + k] = more ? list[i * 3 + k]! + by : mix(list[i * 3 + k]!, v, much);
          if (was) was[i * 3 + k] = was[i * 3 + k]! + by;
        }
      }
    };
  },
  OscillateScalar: swings(true),
  OscillateScalarSimple: swings(false),
  OscillateVector: swaysIn3(true),
  OscillateVectorSimple: swaysIn3(false),
  CycleScalar(run, s) {
    const [from, to, time] = [s.fixed("m_flStartValue", 0), s.fixed("m_flEndValue", 1), Math.max(1e-6, s.fixed("m_flCycleTime", 1))];
    const [once, together, put, born] = [s.flag("m_bDoNotRepeatCycle"), s.flag("m_bSynchronizeParticles"), putter(s.text("m_nSetMethod")), run.flock.list(FIELD.born)];
    return each(run, s.fixed("m_nDestField", FIELD.alpha), true, (i, now, first, _much, seconds) => {
      const age = together ? run.age : run.age - born[i]!;
      const phase = once ? Math.min(age, time) / time / 2 : (age / time) % 1;
      return put(now, first, mix(from, to, 2 * Math.min(phase, 1 - phase)), seconds);
    });
  },
  ClampScalar(run, s) {
    const [low, high] = [s.num("m_flOutputMin", 0), s.num("m_flOutputMax", 1)];
    return each(run, s.fixed("m_nFieldOutput", FIELD.radius), false, (i, now) => clamp(now, low(i), high(i)));
  },
  DistanceToTransform(run, s) {
    const point = s.point("m_TransformStart");
    const [a, b, low, high] = [s.num("m_flInputMin", 0), s.num("m_flInputMax", 128), s.num("m_flOutputMin", 0), s.num("m_flOutputMax", 1)];
    const [inside, put, scale] = [s.flag("m_bActiveRange"), putter(s.text("m_nSetMethod")), s.tri("m_vecComponentScale", [1, 1, 1])];
    const place = run.flock.list(FIELD.place);
    const by: Vec = [1, 1, 1];
    return each(run, s.fixed("m_nFieldOutput", FIELD.radius), true, (i, now, first, much, seconds) => {
      const { at } = point();
      scale(i, by);
      const far = Math.hypot((place[i * 3]! - at[0]) * by[0], (place[i * 3 + 1]! - at[1]) * by[1], (place[i * 3 + 2]! - at[2]) * by[2]);
      const [near, away] = [a(i), b(i)];
      if (inside && (far < near || far > away)) return now;
      const t = away === near ? 1 : clamp((far * far - near * near) / (away * away - near * near), 0, 1);
      return mix(now, put(now, first, mix(low(i), high(i), t), seconds), much);
    });
  },
  RemapSpeed(run, s) {
    const [a, b, low, high] = [s.fixed("m_flInputMin", 0), s.fixed("m_flInputMax", 1), s.fixed("m_flOutputMin", 0), s.fixed("m_flOutputMax", 1)];
    const [put, alone] = [putter(s.text("m_nSetMethod")), s.flag("m_bIgnoreDelta")];
    const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    return each(run, s.fixed("m_nFieldOutput", FIELD.radius), true, (i, now, first, much, seconds) => {
      const speed = Math.hypot(place[i * 3]! - was[i * 3]!, place[i * 3 + 1]! - was[i * 3 + 1]!, place[i * 3 + 2]! - was[i * 3 + 2]!) / (alone ? 1 : seconds);
      return mix(now, put(now, first, mix(low, high, b === a ? 1 : clamp((speed - a) / (b - a), 0, 1)), seconds), much);
    });
  },
  RemapVelocityToVector(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.normal);
    if (!isTriple(field)) return () => {};
    const [much, even] = [s.fixed("m_flScale", 1), s.flag("m_bNormalize")];
    const [list, place, was] = [run.flock.list(field), run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    const v: Vec = [0, 0, 0];
    return (seconds) => {
      for (let i = 0; i < run.flock.count; i++) {
        for (let k = 0; k < 3; k++) v[k] = (place[i * 3 + k]! - was[i * 3 + k]!) / seconds;
        if (lengthOf(v) < 1e-9) continue;
        if (even) unit(v);
        for (let k = 0; k < 3; k++) list[i * 3 + k] = v[k]! * much;
      }
    };
  },
  RemapTransformOrientationToRotations(run, s) {
    const work = facesPoint(run, s);
    return () => work(0, run.flock.count);
  },
  NormalLock(run, s) {
    const number = s.fixed("m_nControlPointNumber", 0);
    const list = run.flock.list(FIELD.normal);
    let old: number[] | null = null;
    const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    return () => {
      const p = run.point(number);
      const was = old ?? p.turn;
      old = [...p.turn];
      if (was.every((x, i) => Math.abs(x - p.turn[i]!) < 1e-6)) return;
      for (let i = 0; i < run.flock.count; i++) {
        for (let a = 0; a < 3; a++) w[a] = list[i * 3]! * was[a * 3]! + list[i * 3 + 1]! * was[a * 3 + 1]! + list[i * 3 + 2]! * was[a * 3 + 2]!;
        list.set(p.way(w, v), i * 3);
      }
    };
  },
  RotateVector(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.normal);
    if (!isTriple(field)) return () => {};
    const [a, b] = [unit(s.vec("m_vecRotAxisMin", [0, 0, 1])), unit(s.vec("m_vecRotAxisMax", [0, 0, 1]))];
    const [slow, fast, scale] = [s.fixed("m_flRotRateMin", 180), s.fixed("m_flRotRateMax", 180), s.num("m_flScale", 1)];
    const [list, id, seed] = [run.flock.list(field), run.flock.list(FIELD.id), run.stage.seed()];
    return (seconds, much) => {
      for (let i = 0; i < run.flock.count; i++) {
        const share = chance(id[i]!, seed);
        const axis = unit([0, 1, 2].map((k) => mix(a[k]!, b[k]!, share)) as Vec);
        around(list, i * 3, axis, mix(slow, fast, share) * DEGREE * scale(i) * seconds, undefined, much);
      }
    };
  },
  MovementRotateParticleAroundAxis(run, s) {
    const axis = s.tri("m_vecRotAxis", [0, 0, 1]);
    const rate = s.num("m_flRotRate", 180);
    const [point, own] = [s.point(), s.flag("m_bLocalSpace")];
    const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    const v: Vec = [0, 0, 1];
    return (seconds, much) => {
      const p = point();
      axis(-1, v);
      unit(v);
      if (own) p.way([...v], v);
      const angle = rate(-1) * DEGREE * seconds;
      for (let i = 0; i < run.flock.count; i++) {
        around(place, i * 3, v, angle, p.at, much);
        around(was, i * 3, v, angle, p.at, much);
      }
    };
  },
  SetToCP(run, s) {
    const [number, off, own] = [s.fixed("m_nControlPointNumber", 0), s.vec("m_vecOffset", [0, 0, 0]), s.flag("m_bOffsetLocal")];
    const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    const v: Vec = [0, 0, 0];
    return () => {
      const p = run.point(number);
      if (own) p.way(off, v);
      else for (let k = 0; k < 3; k++) v[k] = off[k]!;
      for (let k = 0; k < 3; k++) v[k] = v[k]! + p.at[k]!;
      for (let i = 0; i < run.flock.count; i++) {
        place.set(v, i * 3);
        was.set(v, i * 3);
      }
    };
  },
  DampenToCP(run, s) {
    const [number, range, power] = [s.fixed("m_nControlPointNumber", 0), s.fixed("m_flRange", 100), s.fixed("m_flScale", 1)];
    const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    return (_, much) => {
      const { at } = run.point(number);
      for (let i = 0; i < run.flock.count; i++) {
        const far = Math.hypot(place[i * 3]! - at[0], place[i * 3 + 1]! - at[1], place[i * 3 + 2]! - at[2]);
        if (range <= 0 || far > range) continue;
        for (let k = 0; k < 3; k++) place[i * 3 + k] = mix(place[i * 3 + k]!, mix(was[i * 3 + k]!, place[i * 3 + k]!, Math.pow(far / range, power)), much);
      }
    };
  },
  SnapshotRigidSkinToBones(run, s) {
    const [place, was, row] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(ROW)];
    const normal = s.flag("m_bTransformNormals") ? run.flock.list(FIELD.normal) : null;
    const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    return () => {
      const cloud = run.cloud();
      const places = cloud?.position as number[] | undefined;
      if (!cloud?.bones || !cloud.shares || !places) return;
      const facing0 = cloud.normal as number[] | undefined;
      for (let i = 0; i < run.flock.count; i++) {
        const at = row[i]!;
        hung(run, cloud.bones, cloud.shares, at, places.slice(at * 3, at * 3 + 3), v);
        place.set(v, i * 3);
        was.set(v, i * 3);
        if (!normal || !facing0) continue;
        hung(run, cloud.bones, cloud.shares, at, facing0.slice(at * 3, at * 3 + 3), w, true);
        normal.set(unit(w), i * 3);
      }
    };
  },
  SetChildControlPoints(run, s) {
    const [group, first, count, source, back0] = [s.fixed("m_nChildGroupID", 0), s.fixed("m_nFirstControlPoint", 0), s.fixed("m_nNumControlPoints", 1), s.num("m_nFirstSourcePoint", 0), s.flag("m_bReverse")];
    const place = run.flock.list(FIELD.place);
    return () => {
      for (const child of run.children) {
        if (child.group !== group) continue;
        for (let n = 0; n < count; n++) {
          const i = Math.floor(source(-1)) + n;
          const at = back0 ? run.flock.count - 1 - i : i;
          if (at < 0 || at >= run.flock.count) break;
          child.own(first + n).at = [place[at * 3]!, place[at * 3 + 1]!, place[at * 3 + 2]!];
        }
      }
    };
  },
  SetPerChildControlPoint(run, s) {
    const [group, first, count, source] = [s.fixed("m_nChildGroupID", 0), s.fixed("m_nFirstControlPoint", 0), s.fixed("m_nNumControlPoints", 1), s.num("m_nFirstSourcePoint", 0)];
    const [step, all] = [s.num("m_nParticleIncrement", 1), s.flag("m_bNumBasedOnParticleCount")];
    const place = run.flock.list(FIELD.place);
    return () => {
      let i = Math.floor(source(-1));
      let left = all ? run.flock.count : count;
      for (const child of run.children) {
        if (left <= 0 || i < 0 || i >= run.flock.count) return;
        if (child.group !== group) continue;
        child.own(first).at = [place[i * 3]!, place[i * 3 + 1]!, place[i * 3 + 2]!];
        i += Math.floor(step(-1));
        left--;
      }
    };
  },
  // Only at the end of an effect, for sounds, or where nothing is to be seen of it here.
  EndCapTimedDecay: () => () => {},
  EndCapDecay: () => () => {},
  LerpEndCapScalar: () => () => {},
  LerpEndCapVector: () => () => {},
  SetUserEvent: () => () => {},
};

/** What moves particles while they fly. */
export const PUSHES: Record<string, Make<Pusher>> = {
  RandomForce(run, s) {
    const [a, b] = [s.vec("m_MinForce", [0, 0, 0]), s.vec("m_MaxForce", [0, 0, 0])];
    const any = dice(run);
    return (force, much) => {
      for (let i = 0; i < run.flock.count * 3; i++) force[i] = force[i]! + mix(a[i % 3]!, b[i % 3]!, any()) * much;
    };
  },
  CurlNoiseForce(run, s) {
    const [often, scale, off, rate] = [s.tri("m_vecNoiseFreq", [0.02, 0.02, 0.02]), s.tri("m_vecNoiseScale", [1000, 1000, 1000]), s.tri("m_vecOffset", [0, 0, 0]), s.tri("m_vecOffsetRate", [0, 0, 0])];
    const place = run.flock.list(FIELD.place);
    const [f, by, o, r, v]: Vec[] = [[0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0], [0, 0, 0]];
    return (force, much) => {
      for (let i = 0; i < run.flock.count; i++) {
        often(i, f!);
        scale(i, by!);
        off(i, o!);
        rate(i, r!);
        const at = (k: number) => o![k]! + run.age * r![k]! + place[i * 3 + k]! * f![k]!;
        swirl(at(0), at(1), at(2), v!);
        for (let k = 0; k < 3; k++) force[i * 3 + k] = force[i * 3 + k]! + v![k]! * by![k]! * much;
      }
    };
  },
  AttractToControlPoint(run, s) {
    const point = s.point();
    const [amount, near, power] = [s.num("m_fForceAmount", 100), s.num("m_fMinimumDistance", 0), s.fixed("m_fFalloffPower", 2)];
    const by = s.vec("m_vecComponentScale", [1, 1, 1]);
    const place = run.flock.list(FIELD.place);
    return (force, much) => {
      const { at } = point();
      for (let i = 0; i < run.flock.count; i++) {
        const v = [0, 1, 2].map((k) => place[i * 3 + k]! - at[k]!) as Vec;
        let far = lengthOf(v);
        if (far < near(i)) far = 1;
        if (far < 1e-6) continue;
        const pull = (amount(i) / far) * Math.pow(far, -power) * much;
        for (let k = 0; k < 3; k++) force[i * 3 + k] = force[i * 3 + k]! - v[k]! * pull * by[k]!;
      }
    };
  },
  TwistAroundAxis(run, s) {
    const [amount, axis, own, number] = [s.fixed("m_fForceAmount", 0), s.vec("m_TwistAxis", [0, 0, 1]), s.flag("m_bLocalSpace"), s.fixed("m_nControlPointNumber", 0)];
    const place = run.flock.list(FIELD.place);
    const a: Vec = [0, 0, 1];
    return (force, much) => {
      const p = run.point(number);
      if (own) p.way(axis, a);
      else for (let k = 0; k < 3; k++) a[k] = axis[k]!;
      unit(a);
      for (let i = 0; i < run.flock.count; i++) {
        const v = unit([0, 1, 2].map((k) => place[i * 3 + k]! - p.at[k]!) as Vec);
        const by = [v[1] * a[2] - v[2] * a[1], v[2] * a[0] - v[0] * a[2], v[0] * a[1] - v[1] * a[0]];
        for (let k = 0; k < 3; k++) force[i * 3 + k] = force[i * 3 + k]! + by[k]! * amount * much;
      }
    };
  },
  LocalAccelerationForce(run, s) {
    const [number, by] = [s.fixed("m_nCP", 0), s.tri("m_vecAccel", [0, 0, 0])];
    const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    return (force, much) => {
      by(-1, v);
      run.point(number).way(v, w);
      for (let i = 0; i < run.flock.count * 3; i++) force[i] = force[i]! + w[i % 3]! * much;
    };
  },
};

/** What particles are held by. */
export const HOLDS: Record<string, Make<Worker>> = {
  ConstrainDistance(run, s) {
    const [least, most, number] = [s.num("m_fMinDistance", 0), s.num("m_fMaxDistance", 100), s.fixed("m_nControlPointNumber", 0)];
    const off = s.vec("m_CenterOffset", [0, 0, 0]);
    const place = run.flock.list(FIELD.place);
    return () => {
      const { at } = run.point(number);
      for (let i = 0; i < run.flock.count; i++) {
        const v = [0, 1, 2].map((k) => place[i * 3 + k]! - at[k]! - off[k]!) as Vec;
        const far = lengthOf(v);
        const to = clamp(far, least(i), Math.max(least(i), most(i)));
        if (far > 1e-6 && to !== far) for (let k = 0; k < 3; k++) place[i * 3 + k] = at[k]! + off[k]! + (v[k]! * to) / far;
      }
    };
  },
};

/** What is done with the points of an effect before anything else. */
export const SETS: Record<string, Make<Worker>> = {
  SetSingleControlPointPosition(run, s) {
    const [number, at, once, head] = [s.fixed("m_nCP1", 1), s.tri("m_vecCP1Pos", [128, 0, 0]), s.flag("m_bSetOnce"), s.point("m_transformInput")];
    const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    let done = false;
    return () => {
      if (once && done) return;
      done = true;
      at(-1, v);
      const p = head();
      p.way(v, w);
      run.own(number).at = [w[0] + p.at[0], w[1] + p.at[1], w[2] + p.at[2]];
    };
  },
  SetControlPointPositions(run, s) {
    const points = ([[128, 0, 0], [0, 128, 0], [-128, 0, 0], [0, -128, 0]] as Vec[]).map((other, i) => [s.fixed(`m_nCP${i + 1}`, i + 1), s.vec(`m_vecCP${i + 1}Pos`, other)] as const);
    const [free, once, head, turns] = [s.flag("m_bUseWorldLocation"), s.flag("m_bSetOnce"), s.fixed("m_nHeadLocation", 0), s.flag("m_bOrient")];
    const w: Vec = [0, 0, 0];
    let done = false;
    return () => {
      if (once && done) return;
      done = true;
      const p = run.point(head);
      for (const [number, at] of points) {
        if (free) run.own(number).at = [...at];
        else {
          p.way(at, w);
          run.own(number).at = [w[0] + p.at[0], w[1] + p.at[1], w[2] + p.at[2]];
          if (turns) run.own(number).turn = [...p.turn];
        }
      }
    };
  },
  SetControlPointOrientation(run, s) {
    const [number, head, free, once] = [s.fixed("m_nCP", 1), s.fixed("m_nHeadLocation", 0), s.flag("m_bUseWorldLocation"), s.flag("m_bSetOnce")];
    const [a, b, any] = [s.vec("m_vecRotation", [0, 0, 0]), s.vec("m_vecRotationB", [0, 0, 0]), dice(run)];
    const turn = facing(s.flag("m_bRandomize") ? ([0, 1, 2].map((k) => mix(a[k]!, b[k]!, any())) as Vec) : a);
    const v: Vec = [0, 0, 0];
    let done = false;
    return () => {
      if (once && done) return;
      done = true;
      const p = run.point(head);
      run.own(number).turn = free ? [...turn] : [0, 1, 2].flatMap((k) => [...p.way(turn.slice(k * 3, k * 3 + 3), v)]);
    };
  },
  SetControlPointRotation(run, s) {
    const [axis, rate, number, own] = [s.tri("m_vecRotAxis", [0, 0, 1]), s.num("m_flRotRate", 180), s.fixed("m_nCP", 0), s.fixed("m_nLocalCP", -1)];
    const v: Vec = [0, 0, 1];
    return (seconds) => {
      axis(-1, v);
      unit(v);
      if (own >= 0) run.point(own).way([...v], v);
      const point = run.own(number);
      for (let k = 0; k < 3; k++) {
        const way = point.turn.slice(k * 3, k * 3 + 3) as Vec;
        around(way, 0, v, rate(-1) * DEGREE * seconds);
        point.turn.splice(k * 3, 3, ...way);
      }
    };
  },
  SetCPOrientationToPointAtCP(run, s) {
    const [to, number, flatly, away] = [s.fixed("m_nInputCP", 1), s.fixed("m_nOutputCP", 0), s.flag("m_b2DOrientation"), s.flag("m_bPointAway")];
    return () => {
      const [a, b] = [run.point(number).at, run.point(to).at];
      const way = unit([b[0] - a[0], b[1] - a[1], flatly ? 0 : b[2] - a[2]]);
      if (to === number || lengthOf(way) < 0.5) return;
      if (away) for (let k = 0; k < 3; k++) way[k] = -way[k]!;
      const flat = Math.hypot(way[0], way[1]);
      const left: Vec = flat > 1e-3 ? [-way[1] / flat, way[0] / flat, 0] : [0, 1, 0];
      run.own(number).turn = [...way, ...left, way[1] * left[2] - way[2] * left[1], way[2] * left[0] - way[0] * left[2], way[0] * left[1] - way[1] * left[0]];
    };
  },
  SetParentControlPointsToChildCP(run, s) {
    const [group, number, count, first, turns] = [s.fixed("m_nChildGroupID", 0), s.fixed("m_nChildControlPoint", 0), s.fixed("m_nNumControlPoints", 1), s.fixed("m_nFirstSourcePoint", 0), s.flag("m_bSetOrientation")];
    return () => {
      let source = first;
      for (const child of run.children) {
        if (source >= first + count) return;
        if (child.group !== group) continue;
        const [from, to] = [run.point(source), child.own(number)];
        to.at = [...from.at];
        if (turns) to.turn = [...from.turn];
        source++;
      }
    };
  },
  SetControlPointToVectorExpression(run, s) {
    const [number, a, b, share, what, even] = [s.fixed("m_nOutputCP", 2), s.tri("m_vInput1", [0, 0, 0]), s.tri("m_vInput2", [0, 0, 0]), s.num("m_flLerp", 0), s.text("m_nExpression").replace("VECTOR_EXPRESSION_", ""), s.flag("m_bNormalizedOutput")];
    const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    return () => {
      a(-1, v);
      b(-1, w);
      const out = combine(what, v, w, share(-1));
      run.own(number).at = even ? unit(out) : out;
    };
  },
  SetControlPointFieldToScalarExpression(run, s) {
    const [number, part, a, b, what, share] = [s.fixed("m_nOutputCP", 2), s.fixed("m_nOutVectorField", 0), s.num("m_flInput1", 0), s.num("m_flInput2", 0), s.text("m_nExpression").replace("SCALAR_EXPRESSION_", ""), s.num("m_flInterpolation", 1)];
    return () => {
      const { at } = run.own(number);
      if (part >= 0 && part < 3) at[part] = mix(at[part]!, combine(what, [a(-1), 0, 0], [b(-1), 0, 0], 0)[0], clamp(share(-1), 0, 1));
    };
  },
  RemapSpeedtoCP(run, s) {
    const [from, to, part] = [s.fixed("m_nInControlPointNumber", 0), s.fixed("m_nOutControlPointNumber", -1), s.fixed("m_nField", 0)];
    const [a, b, low, high] = [s.fixed("m_flInputMin", 0), s.fixed("m_flInputMax", 1), s.fixed("m_flOutputMin", 0), s.fixed("m_flOutputMax", 1)];
    return (seconds) => {
      if (to < 0 || part < 0 || part > 2 || seconds <= 0) return;
      const p = run.point(from);
      const speed = Math.hypot(p.at[0] - p.was[0], p.at[1] - p.was[1], p.at[2] - p.was[2]) / seconds;
      run.own(to).at[part] = mix(low, high, b === a ? 1 : clamp((speed - a) / (b - a), 0, 1));
    };
  },
  DistanceBetweenCPsToCP(run, s) {
    const [from, to, number, part] = [s.fixed("m_nStartCP", 0), s.fixed("m_nEndCP", 1), s.fixed("m_nOutputCP", 2), s.fixed("m_nOutputCPField", 0)];
    const [a, b, low, high] = [s.fixed("m_flInputMin", 0), s.fixed("m_flInputMax", 128), s.fixed("m_flOutputMin", 0), s.fixed("m_flOutputMax", 1)];
    return () => {
      const [p, q] = [run.point(from).at, run.point(to).at];
      const far = Math.hypot(p[0] - q[0], p[1] - q[1], p[2] - q[2]);
      if (part >= 0 && part < 3) run.own(number).at[part] = mix(low, high, b === a ? 1 : clamp((far - a) / (b - a), 0, 1));
    };
  },
  // These effects do not end, and nobody plays them on a real player.
  StopAfterCPDuration: () => () => {},
  HSVShiftToCP: () => () => {},
};

/** Two vectors made into one. */
function combine(what: string, a: Vec, b: Vec, share: number): Vec {
  const by = (f: (x: number, y: number) => number): Vec => [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])];
  switch (what) {
    case "SUBTRACT":
      return by((x, y) => x - y);
    case "MUL":
      return by((x, y) => x * y);
    case "DIVIDE":
      return by((x, y) => (y === 0 ? 0 : x / y));
    case "INPUT_1":
      return [...a];
    case "MIN":
      return by(Math.min);
    case "MAX":
      return by(Math.max);
    case "MOD":
      return by((x, y) => (y === 0 ? 0 : x % y));
    case "LERP":
      return by((x, y) => mix(x, y, share));
    case "CROSSPRODUCT":
      return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    case "ADD":
    case "":
      return by((x, y) => x + y);
    default:
      return [...a];
  }
}

/** The ways of drawing that are known (`cards.ts`). */
export const LOOKS = new Set(["RenderSprites", "RenderTrails", "RenderRopes"]);
