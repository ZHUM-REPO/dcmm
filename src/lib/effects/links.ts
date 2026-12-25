// Steps that make one thing of a particle out of others: of where it is, of a
// point of the effect, of two numbers. Many of them can be a particle's start
// as well as something that happens to it all the time.

import type { Asked, Starter, Worker } from "./run";
import { biased, chance, clamp, DEGREE, FIELD, isAngle, isShare, isTriple, mix, putter, type Vec } from "./values";
import { combine, dice, unit, type Make } from "./tools";

/** Does something with the particles from one place in the list to another. */
type Part = (from: number, to: number, seconds: number, much: number) => void;

const asStart = (make: Make<Part>): Make<Starter> => (run, s) => {
  const part = make(run, s);
  return (from, to) => part(from, to, run.step, 1);
};
const asWork = (make: Make<Part>): Make<Worker> => (run, s) => {
  const part = make(run, s);
  return (seconds, much) => part(0, run.flock.count, seconds, much);
};
const NOTHING: Part = () => {};

/** A number out of two others. */
const scalarOf = (what: string, a: number, b: number): number => {
  switch (what) {
    case "EQUAL":
      return a === b ? 1 : 0;
    case "GT":
      return a > b ? 1 : 0;
    case "LT":
      return a < b ? 1 : 0;
    default:
      return combine(what, [a, 0, 0], [b, 0, 0], 0)[0];
  }
};

/** A number out of two vectors. */
const measured = (what: string, a: Vec, b: Vec): number => {
  const between = Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
  switch (what) {
    case "DISTANCE":
      return between;
    case "DISTANCESQR":
      return between * between;
    case "INPUT1_LENGTH":
      return Math.hypot(...a);
    case "INPUT1_LENGTHSQR":
      return Math.hypot(...a) ** 2;
    case "INPUT1_NOISE":
      return 0;
    default:
      return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  }
};

/** Where a number lies between two others, in the same place between two more. */
const mapped = (v: number, [a, b]: [number, number], [low, high]: [number, number]) => (a === b ? (v >= b ? high : low) : mix(low, high, clamp((v - a) / (b - a), 0, 1)));
const range = (s: Asked, name: string, other: [number, number]): [number, number] => [s.fixed(`m_fl${name}Min`, other[0]), s.fixed(`m_fl${name}Max`, other[1])];
const within = (field: number, v: number) => (isShare(field) ? clamp(v, 0, 1) : v);

/** Turns flat cards towards a point, or away from it. */
const orient: Make<Part> = (run, s) => {
  const field = s.fixed("m_nFieldOutput", FIELD.roll);
  if (isTriple(field)) return NOTHING;
  const [more, strength, number] = [s.fixed("m_flRotOffset", 0) * DEGREE, s.fixed("m_flSpinStrength", 1), s.fixed("m_nCP", 0)];
  const [out, place] = [run.flock.list(field), run.flock.list(FIELD.place)];
  return (from, to) => {
    const { at } = run.point(number);
    for (let i = from; i < to; i++) {
      const [x, y] = [place[i * 3]! - at[0], place[i * 3 + 1]! - at[1]];
      if (x !== 0 || y !== 0) out[i] = mix(out[i]!, Math.atan2(y, x) + more, strength);
    }
  };
};

const numberOfTwo: Make<Part> = (run, s) => {
  const field = s.fixed("m_nOutputField", FIELD.radius);
  if (isTriple(field)) return NOTHING;
  const [a, b, what, put, list, first] = [s.num("m_flInput1", 0), s.num("m_flInput2", 0), s.text("m_nExpression").replace("SCALAR_EXPRESSION_", ""), putter(s.text("m_nSetMethod")), run.flock.list(field), run.flock.first(field)];
  return (from, to, seconds, much) => {
    for (let i = from; i < to; i++) list[i] = within(field, put(list[i]!, first[i]!, scalarOf(what, a(i), b(i)) * much, seconds));
  };
};

const vectorOfTwo: Make<Part> = (run, s) => {
  const field = s.fixed("m_nOutputField", FIELD.normal);
  if (!isTriple(field)) return NOTHING;
  const [a, b, share, what, put, whole] = [s.tri("m_vInput1", [0, 0, 0]), s.tri("m_vInput2", [0, 0, 0]), s.num("m_flLerp", 0), s.text("m_nExpression").replace("VECTOR_EXPRESSION_", ""), putter(s.text("m_nSetMethod")), s.flag("m_bNormalizedOutput")];
  const [list, first] = [run.flock.list(field), run.flock.first(field)];
  const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
  return (from, to, seconds, much) => {
    for (let i = from; i < to; i++) {
      a(i, v);
      b(i, w);
      const out = combine(what, v, w, share(i)).map((x, k) => {
        const y = put(list[i * 3 + k]!, first[i * 3 + k]!, x * much, seconds);
        return field === FIELD.color ? clamp(y, 0, 1) : y;
      }) as Vec;
      list.set(whole ? unit(out) : out, i * 3);
    }
  };
};

const numberOfVectors: Make<Part> = (run, s) => {
  const field = s.fixed("m_nOutputField", FIELD.radius);
  if (isTriple(field)) return NOTHING;
  const [a, b, what, put] = [s.tri("m_vInput1", [0, 0, 0]), s.tri("m_vInput2", [0, 0, 0]), s.text("m_nExpression").replace("VECTOR_FLOAT_EXPRESSION_", ""), putter(s.text("m_nSetMethod"))];
  const [list, first] = [run.flock.list(field), run.flock.first(field)];
  const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
  return (from, to, seconds, much) => {
    for (let i = from; i < to; i++) {
      a(i, v);
      b(i, w);
      list[i] = within(field, put(list[i]!, first[i]!, measured(what, v, w) * much, seconds));
    }
  };
};

/** Goes to the nearest whole step: 0.3 with steps of 0.25 becomes 0.25. */
const stepped: Make<Part> = (run, s) => {
  const field = s.fixed("m_nOutputField", FIELD.radius);
  if (isTriple(field)) return NOTHING;
  const [size, unit, list] = [s.num("m_InputValue", 0), isAngle(field) ? DEGREE : 1, run.flock.list(field)];
  return (from, to) => {
    for (let i = from; i < to; i++) {
      const one = size(i) * unit;
      if (one !== 0) list[i] = Math.floor(list[i]! / one + 0.5) * one;
    }
  };
};

export const LINK_STARTS: Record<string, Make<Starter>> = {
  Orient2DRelToCP: asStart(orient),
  SetAttributeToScalarExpression: asStart(numberOfTwo),
  SetVectorAttributeToVectorExpression: asStart(vectorOfTwo),
  SetFloatAttributeToVectorExpression: asStart(numberOfVectors),
  QuantizeFloat: asStart(stepped),
  VelocityRadialRandom(run, s) {
    const [slow, fast, number, whole] = [s.num("m_fSpeedMin", 0), s.num("m_fSpeedMax", 0), s.fixed("m_nControlPointNumber", 0), s.flag("m_bIgnoreDelta")];
    const [middle, own] = [s.tri("m_vecPosition", [0, 0, 0]), s.flag("m_bPerParticleCenter")];
    const scale = s.vec("m_vecLocalCoordinateSystemSpeedScale", [1, 1, 1]);
    const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    const any = dice(run);
    const v: Vec = [0, 0, 0];
    return (from, to) => {
      for (let i = from; i < to; i++) {
        if (own) middle(i, v);
        else [v[0], v[1], v[2]] = run.point(number).at;
        for (let k = 0; k < 3; k++) v[k] = place[i * 3 + k]! - v[k]!;
        unit(v);
        const speed = mix(slow(i), fast(i), any()) * (whole ? 1 : run.before);
        for (let k = 0; k < 3; k++) was[i * 3 + k] = was[i * 3 + k]! - v[k]! * scale[k]! * speed;
      }
    };
  },
  VelocityFromNormal(run, s) {
    const [slow, fast, whole] = [s.fixed("m_fSpeedMin", 0), s.fixed("m_fSpeedMax", 0), s.flag("m_bIgnoreDt")];
    const [normal, was] = [run.flock.list(FIELD.normal), run.flock.list(FIELD.was)];
    const any = dice(run);
    return (from, to) => {
      for (let i = from; i < to; i++) {
        const speed = mix(slow, fast, any()) * (whole ? 1 : run.before);
        for (let k = 0; k < 3; k++) was[i * 3 + k] = was[i * 3 + k]! - normal[i * 3 + k]! * speed;
      }
    };
  },
  CreateAlongPath(run, s) {
    const path = (s.all.m_PathParams ?? {}) as { m_nStartControlPointNumber?: number; m_nEndControlPointNumber?: number; m_flMidPoint?: number; m_vMidPointOffset?: number[] };
    const [first, last] = [path.m_nStartControlPointNumber ?? 0, path.m_nEndControlPointNumber ?? 0];
    const [far, each] = [s.num("m_fMaxDistance", 0), s.flag("m_bUseRandomCPs")];
    const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
    const any = dice(run);
    return (from, to) => {
      for (let i = from; i < to; i++) {
        // From the first point to the last, or between two that follow each other.
        const end = each ? first + 1 + Math.floor(any() * Math.max(1, last - first)) : last;
        const [a, b] = [run.point(each ? end - 1 : first).at, run.point(end).at];
        const [t, wide] = [any(), far(i)];
        for (let k = 0; k < 3; k++) {
          const middle = mix(a[k]!, b[k]!, path.m_flMidPoint ?? 0.5) + (path.m_vMidPointOffset?.[k] ?? 0);
          place[i * 3 + k] = was[i * 3 + k] = (1 - t) * (1 - t) * a[k]! + 2 * t * (1 - t) * middle + t * t * b[k]! + (any() * 2 - 1) * wide;
        }
      }
    };
  },
};

/** The line that a point of a wheel draws while it rolls around another. */
LINK_STARTS.CreateInEpitrochoid = (run, s) => {
  const [across, up] = [s.fixed("m_nComponent1", 0), s.fixed("m_nComponent2", 1)];
  const [point, step, pen, still, wheel] = [s.point(), s.num("m_flParticleDensity", 10), s.num("m_flOffset", 4), s.num("m_flRadius1", 40), s.num("m_flRadius2", 24)];
  const [counts, turned, onTop] = [s.flag("m_bUseCount"), s.flag("m_bUseLocalCoords"), s.flag("m_bOffsetExistingPos")];
  const [place, was, born] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was), run.flock.list(FIELD.born)];
  let made = 0;
  return (from, to) => {
    const p = point();
    for (let i = from; i < to; i++) {
      const roll = wheel(i) || 1e-6;
      const [out, far, t] = [still(i) + roll, pen(i), step(i) * (counts ? made++ : born[i]!)];
      const turn = (t / roll) * out;
      const v: Vec = [0, 0, 0];
      if (across >= 0 && across < 3) v[across] = Math.cos(t) * out + Math.cos(turn) * far;
      if (up >= 0 && up < 3) v[up] = Math.sin(t) * out + Math.sin(turn) * far;
      if (turned) p.way([...v], v);
      for (let k = 0; k < 3; k++) {
        const at = v[k]! + (onTop ? place[i * 3 + k]! : p.at[k]!);
        was[i * 3 + k] = onTop ? was[i * 3 + k]! + v[k]! : at;
        place[i * 3 + k] = at;
      }
    }
  };
};

/** Puts points of the effect where its particles are. */
const pointsToParticles: Make<Worker> = (run, s) => {
  const [first, source, count, back, turns] = [s.fixed("m_nFirstControlPoint", 0), s.fixed("m_nFirstSourcePoint", 0), s.fixed("m_nNumControlPoints", 1), s.flag("m_bReverse"), s.flag("m_bSetOrientation")];
  const from = s.text("m_nOrientationMode").endsWith("NORMAL") ? run.flock.list(FIELD.normal) : null;
  const [place, was] = [run.flock.list(FIELD.place), run.flock.list(FIELD.was)];
  const v: Vec = [0, 0, 0];
  return () => {
    const n = run.flock.count;
    for (let k = 0; k < Math.min(count, n - source, 64); k++) {
      const i = back ? n - 1 - k - source : k + source;
      const point = run.own(first + k);
      point.at = [place[i * 3]!, place[i * 3 + 1]!, place[i * 3 + 2]!];
      if (!turns) continue;
      for (let a = 0; a < 3; a++) v[a] = from ? from[i * 3 + a]! : place[i * 3 + a]! - was[i * 3 + a]!;
      if (Math.hypot(...v) > 1e-6) point.face(v);
    }
  };
};

export const LINK_WORKS: Record<string, Make<Worker>> = {
  Orient2DRelToCP: asWork(orient),
  SetAttributeToScalarExpression: asWork(numberOfTwo),
  SetVectorAttributeToVectorExpression: asWork(vectorOfTwo),
  SetFloatAttributeToVectorExpression: asWork(numberOfVectors),
  QuantizeFloat: asWork(stepped),
  RemapCPtoScalar(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.radius);
    if (isTriple(field)) return () => {};
    const [number, part, ins, outs, put] = [s.fixed("m_nCPInput", 0), clamp(s.fixed("m_nField", 0), 0, 2), range(s, "Input", [0, 1]), range(s, "Output", [0, 1]), putter(s.text("m_nSetMethod"))];
    const [list, first] = [run.flock.list(field), run.flock.first(field)];
    return (seconds) => {
      const v = mapped(run.point(number).at[part]!, ins, outs);
      for (let i = 0; i < run.flock.count; i++) list[i] = within(field, put(list[i]!, first[i]!, v, seconds));
    };
  },
  RemapScalar(run, s) {
    const [from, field] = [s.fixed("m_nFieldInput", FIELD.alpha), s.fixed("m_nFieldOutput", FIELD.radius)];
    if (isTriple(from) || isTriple(field)) return () => {};
    const [ins, outs, input, list] = [range(s, "Input", [0, 1]), range(s, "Output", [0, 1]), run.flock.list(from), run.flock.list(field)];
    return (_, much) => {
      for (let i = 0; i < run.flock.count; i++) list[i] = within(field, mix(list[i]!, mapped(input[i]!, ins, outs), clamp(much, 0, 1)));
    };
  },
  RemapControlPointOrientationToRotation(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.roll);
    if (isTriple(field)) return () => {};
    const [number, part, more, list] = [s.fixed("m_nCP", 0), s.fixed("m_nComponent", 1), s.fixed("m_flOffsetRot", 0) * DEGREE, run.flock.list(field)];
    return () => {
      // Pitch, yaw and roll of the point.
      const { turn } = run.point(number);
      const angles = [Math.asin(clamp(-turn[2]!, -1, 1)), Math.atan2(turn[1]!, turn[0]!), Math.atan2(turn[5]!, turn[8]!)];
      list.fill(more - (angles[part] ?? 0), 0, run.flock.count);
    };
  },
  RemapTransformOrientationToYaw(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.yaw);
    if (isTriple(field)) return () => {};
    const [point, more, strength, list] = [s.point(), s.fixed("m_flRotOffset", 0) * DEGREE, s.fixed("m_flSpinStrength", 1), run.flock.list(field)];
    return (_, much) => {
      const { turn } = point();
      const yaw = Math.atan2(turn[1]!, turn[0]!) + more;
      for (let i = 0; i < run.flock.count; i++) list[i] = mix(list[i]!, yaw, strength * much);
    };
  },
  RemapDirectionToCPToVector(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.place);
    if (!isTriple(field)) return () => {};
    const [number, scale, whole, by] = [s.fixed("m_nCP", 0), s.fixed("m_flScale", 1), s.flag("m_bNormalize"), s.fixed("m_nFieldStrength", -1)];
    const [place, list] = [run.flock.list(FIELD.place), run.flock.list(field)];
    const share = by >= 0 && !isTriple(by) ? run.flock.list(by) : null;
    const v: Vec = [0, 0, 0];
    return () => {
      const { at } = run.point(number);
      const much = whole ? scale : scale / (run.step || 1);
      for (let i = 0; i < run.flock.count; i++) {
        for (let k = 0; k < 3; k++) v[k] = place[i * 3 + k]! - at[k]!;
        if (whole) unit(v);
        for (let k = 0; k < 3; k++) list[i * 3 + k] = mix(list[i * 3 + k]!, v[k]! * much, share ? clamp(share[i]!, 0, 1) : 1);
      }
    };
  },
  RemapCrossProductOfTwoVectorsToVector(run, s) {
    const field = s.fixed("m_nFieldOutput", FIELD.place);
    if (!isTriple(field)) return () => {};
    const [a, b, whole, list] = [s.tri("m_InputVec1", [0, 0, 0]), s.tri("m_InputVec2", [0, 0, 0]), s.flag("m_bNormalize"), run.flock.list(field)];
    const [v, w]: [Vec, Vec] = [[0, 0, 0], [0, 0, 0]];
    return () => {
      for (let i = 0; i < run.flock.count; i++) {
        a(i, v);
        b(i, w);
        const out = combine("CROSSPRODUCT", v, w, 0);
        list.set(whole ? unit(out) : out, i * 3);
      }
    };
  },
  RampScalarSpline(run, s) {
    const field = s.fixed("m_nField", FIELD.radius);
    if (isTriple(field)) return () => {};
    const between = (name: string, other: number): [number, number] => [s.fixed(`${name}in`, other), s.fixed(`${name}ax`, other)];
    const [rate, begin, end] = [between("m_RateM", 0), between("m_flStartTime_m", 0), between("m_flEndTime_m", 1)];
    const [lean, shares, there] = [s.fixed("m_flBias", 0.5), s.flag("m_bProportionalOp", true), s.flag("m_bEaseOut")];
    const [list, born, life, id] = [run.flock.list(field), run.flock.list(FIELD.born), run.flock.list(FIELD.life), run.flock.list(FIELD.id)];
    const seeds = [run.stage.seed(), run.stage.seed(), run.stage.seed()];
    if (lean <= 0) return () => {};
    return (seconds, much) => {
      for (let i = 0; i < run.flock.count; i++) {
        if (life[i]! <= 0) continue;
        const of = ([a, b]: [number, number], k: number) => mix(a, b, chance(id[i]!, seeds[k]!));
        const age = run.age - born[i]!;
        const time = shares ? age / life[i]! : age;
        const [from, to] = [of(begin, 0), of(end, 1)];
        if (time < from || time >= to) continue;
        let t = clamp((time - from) / (to - from), 0, 1);
        if (there) t = (t > 0.5 ? 1 - t : t) * 2;
        list[i] = within(field, list[i]! + biased(t, ["STANDARD", lean * 2 - 1]) * of(rate, 2) * seconds * much);
      }
    };
  },
  SetControlPointsToParticle: pointsToParticles,
  // Models that an effect brings along aren't drawn, so a point that hangs on one of them stays in its middle.
  SetControlPointsToModelParticles: pointsToParticles,
};
