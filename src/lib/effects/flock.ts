// The particles of an effect: a list for each number they have. A list is
// only made once a step asks for it, filled with what every particle has.

import { FIELD, isTriple, type Settings } from "./values";

export class Flock {
  count = 0;
  private lists: (Float32Array | undefined)[] = [];
  /** What particles had when they came, for the fields somebody asks for. */
  private firsts: (Float32Array | undefined)[] = [];
  private plain: Map<number, number[]>;
  private made = 0;

  constructor(readonly room: number, settings: Settings) {
    const number = (name: string, other: number) => (typeof settings[name] === "number" ? (settings[name] as number) : other);
    const color = Array.isArray(settings.m_ConstantColor) ? (settings.m_ConstantColor as number[]) : [255, 255, 255, 255];
    const normal = Array.isArray(settings.m_ConstantNormal) ? (settings.m_ConstantNormal as number[]) : [0, 0, 1];
    this.plain = new Map<number, number[]>([
      [FIELD.life, [number("m_flConstantLifespan", 1)]],
      [FIELD.radius, [number("m_flConstantRadius", 5)]],
      [FIELD.roll, [number("m_flConstantRotation", 0)]],
      [FIELD.rollSpeed, [number("m_flConstantRotationSpeed", 0)]],
      [FIELD.color, [0, 1, 2].map((k) => (color[k] ?? 255) / 255)],
      [FIELD.alpha, [(color[3] ?? 255) / 255]],
      [FIELD.run, [number("m_nConstantSequenceNumber", 0)]],
      [FIELD.secondRun, [number("m_nConstantSequenceNumber1", 0)]],
      [FIELD.trail, [0.1]],
      [FIELD.alpha2, [1]],
      [FIELD.normal, normal],
      [FIELD.force, [1]],
      [FIELD.extra1, [1]],
      [FIELD.extra2, [1]],
      [22, [1, 1, 1]],
      [23, [1]],
    ]);
  }

  private fill(field: number, list: Float32Array, from: number, to: number) {
    const size = isTriple(field) ? 3 : 1;
    const plain = this.plain.get(field);
    for (let i = from * size; i < to * size; i++) list[i] = plain?.[i % size] ?? 0;
  }

  /** A field of all particles: one number for each, or three. */
  list(field: number): Float32Array {
    let list = this.lists[field];
    if (!list) {
      list = this.lists[field] = new Float32Array(this.room * (isTriple(field) ? 3 : 1));
      this.fill(field, list, 0, this.room);
    }
    return list;
  }

  /** What it was when each particle had just come. Has to be asked for before there are any. */
  first(field: number): Float32Array {
    return (this.firsts[field] ??= this.list(field).slice());
  }

  /** Room for another particle; its place in the list, or -1. */
  add(born: number): number {
    if (this.count >= this.room) return -1;
    const i = this.count++;
    this.lists.forEach((list, field) => this.fill(field, list!, i, i + 1));
    this.list(FIELD.born)[i] = born;
    this.list(FIELD.id)[i] = this.made++ & 0xffff;
    return i;
  }

  /** Remembers what new particles have, from this place on. */
  remember(from: number) {
    this.firsts.forEach((first, field) => {
      const size = isTriple(field) ? 3 : 1;
      first!.set(this.lists[field]!.subarray(from * size, this.count * size), from * size);
    });
  }

  /** Takes the marked particles out; the others stay in their order. */
  drop(gone: Uint8Array) {
    let left = 0;
    for (let i = 0; i < this.count; i++) {
      if (gone[i]) continue;
      if (left !== i) {
        for (const lists of [this.lists, this.firsts]) {
          lists.forEach((list, field) => {
            if (isTriple(field)) list!.copyWithin(left * 3, i * 3, i * 3 + 3);
            else list![left] = list![i]!;
          });
        }
      }
      left++;
    }
    this.count = left;
  }
}
