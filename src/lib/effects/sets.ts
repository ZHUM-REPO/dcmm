// What an effect does with its points before its particles move.

import type { Worker } from "./run";
import { clamp, DEGREE, mix, type Vec } from "./values";
import { around, combine, dice, facing, lengthOf, unit, type Make } from "./tools";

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
