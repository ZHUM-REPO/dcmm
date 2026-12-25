// What happens to particles with every step.

import type { Worker } from "./run";
import { bent, chance, clamp, DEGREE, FIELD, isAngle, isTriple, looksBack, mix, noise, putter, smooth, type Vec } from "./values";
import { around, each, hung, lengthOf, lived, ROW, unit, type Make } from "./tools";
import { LINK_WORKS } from "./links";
import { WORLD_WORKS } from "./world";
import { facesPoint } from "./starts";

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
  ...WORLD_WORKS,
  ...LINK_WORKS,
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
