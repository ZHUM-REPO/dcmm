// Sounds for a hero: reading the ones a player chose, making them as loud as
// the game's, and packing them up for the backend.

import type { SoundChoice, SoundsRequest } from "./types";

/** Samples a second in every sound of the game. */
export const RATE = 44100;
/** Longer ones are refused: an hour of music would fill the memory. */
const MAX_SECONDS = 15 * 60;
/** Nothing gets louder than this: a tenth below the loudest there is. */
const CEILING = 0.891;

/** A sound, decoded: one or two channels of numbers from -1 to 1. */
export interface Clip {
  name: string;
  channels: Float32Array<ArrayBuffer>[];
  /** The file itself when it is an MP3: unchanged, it can go in as it is. */
  mp3: Uint8Array<ArrayBuffer> | null;
}

export const secondsOf = (clip: Clip) => (clip.channels[0]?.length ?? 0) / RATE;

export async function decode(bytes: ArrayBuffer, name: string): Promise<Clip> {
  const head = new Uint8Array(bytes.slice(0, 3));
  const tagged = String.fromCharCode(...head) === "ID3";
  const mp3 = tagged || (head[0] === 0xff && (head[1]! & 0xe6) === 0xe2) ? new Uint8Array(bytes.slice(0)) : null;
  let sound = await new OfflineAudioContext(1, 1, RATE).decodeAudioData(bytes);
  if (sound.length === 0) throw new Error("There is nothing to hear in this file.");
  if (sound.duration > MAX_SECONDS) throw new Error("This sound is longer than 15 minutes.");
  if (sound.numberOfChannels > 2) {
    const mix = new OfflineAudioContext(2, sound.length, RATE);
    const source = mix.createBufferSource();
    source.buffer = sound;
    source.connect(mix.destination);
    source.start();
    sound = await mix.startRendering();
  }
  return { name, channels: Array.from({ length: sound.numberOfChannels }, (_, c) => new Float32Array(sound.getChannelData(c))), mp3 };
}

/** The sound with so many channels; two become one as their mean. */
export function withChannels(channels: Float32Array<ArrayBuffer>[], count: number): Float32Array<ArrayBuffer>[] {
  if (channels.length === count) return channels;
  const [left, right] = [channels[0]!, channels[1] ?? channels[0]!];
  return count === 1 ? [left.map((v, i) => (v + right[i]!) / 2)] : [left, right];
}

/** The two filters of ITU-R BS.1770, which weigh a sound the way ears do:
 *  three numbers for what goes in and two for what came out before. */
function filters(): [number, number, number, number, number][] {
  const shelf = Math.tan((Math.PI * 1681.974450955533) / RATE);
  const [q, high] = [0.7071752369554196, 10 ** (3.999843853973347 / 20)];
  const middle = high ** 0.4996667741545416;
  const s = 1 + shelf / q + shelf * shelf;
  const low = Math.tan((Math.PI * 38.13547087602444) / RATE);
  const p = 0.5003270373238773;
  const l = 1 + low / p + low * low;
  return [
    [(high + (middle * shelf) / q + shelf * shelf) / s, (2 * (shelf * shelf - high)) / s, (high - (middle * shelf) / q + shelf * shelf) / s, (2 * (shelf * shelf - 1)) / s, (1 - shelf / q + shelf * shelf) / s],
    [1, -2, 1, (2 * (low * low - 1)) / l, (1 - low / p + low * low) / l],
  ];
}

/** How loud the loudest fifth of a second is, in decibels; silence is -Infinity. */
export function loudness(channels: Float32Array[]): number {
  const step = RATE / 20;
  const count = channels[0]?.length ?? 0;
  const [[a0, a1, a2, a3, a4], [b0, b1, b2, b3, b4]] = filters() as [[number, number, number, number, number], [number, number, number, number, number]];
  // The energy of each twentieth of a second, all channels together.
  const energy = new Float64Array(Math.floor(count / step) + 1);
  for (const channel of channels) {
    let x1 = 0;
    let x2 = 0;
    let y1 = 0;
    let y2 = 0;
    let z1 = 0;
    let z2 = 0;
    for (let part = 0; part < energy.length; part++) {
      let sum = 0;
      const end = Math.min(count, (part + 1) * step);
      for (let i = part * step; i < end; i++) {
        const x = channel[i]!;
        const y = a0 * x + a1 * x1 + a2 * x2 - a3 * y1 - a4 * y2;
        const z = b0 * y + b1 * y1 + b2 * y2 - b3 * z1 - b4 * z2;
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
        z2 = z1;
        z1 = z;
        sum += z * z;
      }
      energy[part]! += sum;
    }
  }
  let most = 0;
  for (let i = 0; i < energy.length; i++) most = Math.max(most, energy.subarray(i, i + 4).reduce((a, b) => a + b, 0));
  return most > 0 ? 10 * Math.log10(most / (step * 4)) : -Infinity;
}

const measured = new WeakMap<Clip, Map<number, number>>();

/** The same for a clip, as it is heard with so many channels. */
function loudnessOf(clip: Clip, channels: number): number {
  const known = measured.get(clip) ?? new Map<number, number>();
  measured.set(clip, known);
  if (!known.has(channels)) known.set(channels, loudness(withChannels(clip.channels, channels)));
  return known.get(channels)!;
}

function peak(channels: Float32Array[]): number {
  let most = 0;
  for (const channel of channels) for (let i = 0; i < channel.length; i++) most = Math.max(most, Math.abs(channel[i]!));
  return most;
}

/** Louder or quieter by `gain` (1 is unchanged). Where it would get louder
 *  than a sound can be, it is turned down for that moment, not cut off. */
export function louder(channels: Float32Array<ArrayBuffer>[], gain: number): Float32Array<ArrayBuffer>[] {
  if (gain === 1) return channels;
  if (peak(channels) * gain <= CEILING) return channels.map((c) => c.map((v) => v * gain));
  const count = channels[0]!.length;
  const around = RATE / 100;
  // What each moment may be turned up by, then the least of a hundredth of
  // a second before and after it, then the mean of that over the same time.
  const may = new Float32Array(count);
  for (let i = 0; i < count; i++) {
    let most = 0;
    for (const c of channels) most = Math.max(most, Math.abs(c[i]!));
    may[i] = Math.min(gain, CEILING / Math.max(most, 1e-9));
  }
  const least = new Float32Array(count);
  const line = new Int32Array(count);
  let [first, last] = [0, 0];
  for (let i = 0; i < count + around; i++) {
    if (i < count) {
      while (last > first && may[line[last - 1]!]! >= may[i]!) last--;
      line[last++] = i;
    }
    if (i < around) continue;
    while (line[first]! < i - 2 * around) first++;
    least[i - around] = may[line[first]!]!;
  }
  const at = (i: number) => least[Math.max(0, Math.min(count - 1, i))]!;
  let sum = 0;
  for (let i = -around; i <= around; i++) sum += at(i);
  for (let i = 0; i < count; i++) {
    may[i] = sum / (2 * around + 1);
    sum += at(i + around + 1) - at(i - around);
  }
  return channels.map((c) => c.map((v, i) => v * may[i]!));
}

/** What a chosen sound is turned up by. `reference`: how loud the game's is. */
export function gainOf(choice: Extract<SoundChoice, { kind: "own" }>): number {
  let decibels = choice.volume;
  if (choice.match && choice.reference !== null) {
    const own = loudnessOf(choice.clip, choice.places);
    if (Number.isFinite(own)) decibels += choice.reference - own;
  }
  return decibels === 0 ? 1 : 10 ** (Math.max(-60, Math.min(40, decibels)) / 20);
}

function plain(channels: Float32Array[]): Int16Array<ArrayBuffer> {
  const out = new Int16Array(channels.length * (channels[0]?.length ?? 0));
  channels.forEach((channel, n) => {
    for (let i = 0; i < channel.length; i++) out[i * channels.length + n] = Math.round(Math.max(-1, Math.min(1, channel[i]!)) * 32767);
  });
  return out;
}

/** One block for the backend: `DCMS`, the length of a JSON text, the text,
 *  and the sounds it points into (crates/dcmm-core/src/herosounds.rs). */
export function packSounds(request: SoundsRequest, choices: Map<string, SoundChoice>): Uint8Array<ArrayBuffer> {
  const parts: Uint8Array[] = [];
  let end = 0;
  const add = (bytes: Uint8Array): [number, number] => {
    parts.push(bytes);
    end += bytes.length;
    return [end - bytes.length, bytes.length];
  };
  // The same sound at the same volume for several places is sent once.
  const sounds: { files: string[]; own: { channels: number; samples: [number, number]; mp3: [number, number] | null } | null }[] = [];
  const made = new Map<Clip, Map<number, (typeof sounds)[number]>>();
  const silent: string[] = [];
  for (const [file, choice] of choices) {
    if (choice.kind === "silent") silent.push(file);
    if (choice.kind !== "own") continue;
    const gain = gainOf(choice);
    const same = made.get(choice.clip) ?? new Map<number, (typeof sounds)[number]>();
    made.set(choice.clip, same);
    const known = same.get(gain);
    if (known) {
      known.files.push(file);
      continue;
    }
    const samples = plain(louder(choice.clip.channels, gain));
    const entry = { files: [file], own: { channels: choice.clip.channels.length, samples: add(new Uint8Array(samples.buffer)), mp3: gain === 1 && choice.clip.mp3 ? add(choice.clip.mp3) : null } };
    same.set(gain, entry);
    sounds.push(entry);
  }
  if (silent.length > 0) sounds.push({ files: silent, own: null });
  const json = new TextEncoder().encode(JSON.stringify({ ...request, sounds }));
  const out = new Uint8Array(8 + json.length + end);
  out.set(new TextEncoder().encode("DCMS"));
  new DataView(out.buffer).setUint32(4, json.length, true);
  out.set(json, 8);
  let at = 8 + json.length;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

/** The highest and lowest points of a sound in so many steps, for drawing it. */
export function outline(clip: Clip, steps: number): Float32Array {
  const channel = withChannels(clip.channels, 1)[0]!;
  const out = new Float32Array(steps);
  for (let s = 0; s < steps; s++) {
    const [from, to] = [Math.floor((s * channel.length) / steps), Math.max(Math.floor(((s + 1) * channel.length) / steps), Math.floor((s * channel.length) / steps) + 1)];
    let most = 0;
    for (let i = from; i < to && i < channel.length; i++) most = Math.max(most, Math.abs(channel[i]!));
    out[s] = most;
  }
  return out;
}

/** Plays one sound at a time. */
export class Player {
  private context: AudioContext | null = null;
  private source: AudioBufferSourceNode | null = null;
  private gain: GainNode | null = null;

  /** `ended` is called when it is over, not when another one starts. */
  async play(channels: Float32Array<ArrayBuffer>[], loop: boolean, volume: number, ended: () => void) {
    this.stop();
    const context = (this.context ??= new AudioContext({ sampleRate: RATE }));
    if (context.state === "suspended") await context.resume();
    const buffer = context.createBuffer(channels.length, channels[0]!.length, RATE);
    channels.forEach((c, n) => buffer.copyToChannel(c, n));
    const source = context.createBufferSource();
    const gain = context.createGain();
    gain.gain.value = volume;
    source.buffer = buffer;
    source.loop = loop;
    source.connect(gain).connect(context.destination);
    source.onended = () => {
      if (this.source !== source) return;
      this.source = null;
      ended();
    };
    [this.source, this.gain] = [source, gain];
    source.start();
  }

  setVolume(volume: number) {
    if (this.gain) this.gain.gain.value = volume;
  }

  stop() {
    const source = this.source;
    this.source = null;
    source?.stop();
  }

  close() {
    this.stop();
    void this.context?.close();
    this.context = null;
  }
}
