// What comes in is looked at before it is used. Everything that is not exactly
// what DCMM sends is refused.

/** An answer that says no, and why. */
export class Refusal extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}

const no = (what) => new Refusal(400, what);

/** GameBanana's numbers and those of the game's versions. */
export function whole(value, what) {
  if (!Number.isInteger(value) || value < 1 || value > 4_000_000_000) throw no(`${what} is not a number DCMM sends`);
  return value;
}

/** The sections of GameBanana that have files for Deadlock. */
const MODELS = ["Mod", "Sound", "Wip"];
export function model(value) {
  const at = MODELS.indexOf(value);
  if (at < 0) throw no("there is no such section");
  return at + 1;
}
export const modelName = (number) => MODELS[number - 1] ?? "Mod";

/** A scrambled number: 128 bits, written with 22 letters. */
export function mark(value) {
  if (typeof value !== "string" || !/^[A-Za-z0-9_-]{22}$/.test(value)) throw no("the mark is not one DCMM makes");
  return value;
}

/** A SHA-256 checksum. */
export function print(value) {
  if (typeof value !== "string" || !/^[0-9a-f]{64}$/.test(value)) throw no("that is no checksum");
  return value;
}

export function list(value, most, what) {
  if (!Array.isArray(value) || value.length === 0 || value.length > most) throw no(`1 to ${most} ${what} at a time`);
  return value;
}

/** Numbers in an address: `files=1,2,3`. */
export function numbers(text, most, what) {
  const all = (text ?? "").split(",").filter(Boolean);
  return [...new Set(list(all, most, what).map((n) => whole(/^\d{1,10}$/.test(n) ? Number(n) : Number.NaN, what)))];
}
