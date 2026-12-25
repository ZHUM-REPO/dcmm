// What a new particle starts with: its place, its size, its color, its speed.

import type { Asked, Run, Starter } from "./run";
import { bent, clamp, DEGREE, FIELD, isAngle, isTriple, mix, noise, putter, type Vec } from "./values";
import { around, dice, facing, hung, inBall, lengthOf, ROW, unit, when, type Make } from "./tools";
import { LINK_STARTS } from "./links";
import { WORLD_STARTS } from "./world";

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
  ...WORLD_STARTS,
  ...LINK_STARTS,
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
export function facesPoint(run: Run, s: Asked): (from: number, to: number) => void {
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
