// What makes particles, and how many of them.

import type { Maker } from "./run";
import { clamp, noise } from "./values";
import { type Make } from "./tools";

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
