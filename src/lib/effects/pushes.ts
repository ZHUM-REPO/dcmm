// What pushes particles, and what holds them back.

import type { Pusher, Worker } from "./run";
import { clamp, FIELD, mix, swirl, type Vec } from "./values";
import { dice, lengthOf, unit, type Make } from "./tools";
import { WORLD_HOLDS } from "./world";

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
  ...WORLD_HOLDS,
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
