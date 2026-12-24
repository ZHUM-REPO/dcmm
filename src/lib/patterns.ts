// Patterns in place of one new color, for the preview's drawing program. The
// saved textures get theirs from crates/dcmm-core/src/pattern.rs, and both
// have to put the same color in the same place: whatever changes here changes
// there. An interface check compares them (tests/fixtures/recolor.json).

export type PatternKind = "fade" | "stripes" | "tiger" | "camo" | "spots" | "dots" | "marble" | "liquid" | "galaxy" | "cracks" | "checks" | "pixels";

export interface Pattern {
  kind: PatternKind;
  /** Its colors after the first one: one to three. */
  colors: string[];
  /** How large its pieces are; 1 as usual. */
  size: number;
}

/** The most colors a pattern has, with the first one. */
export const MAX_COLORS = 4;

/** In the order of their numbers in the drawing program. `shown`: how much of
 *  a model a small picture of it has room for, in the units of a model. */
export const PATTERNS: { kind: PatternKind; label: string; shown: number }[] = [
  { kind: "fade", label: "Fade", shown: 20 },
  { kind: "stripes", label: "Stripes", shown: 16 },
  { kind: "tiger", label: "Tiger", shown: 26 },
  { kind: "camo", label: "Camouflage", shown: 28 },
  { kind: "spots", label: "Leopard", shown: 18 },
  { kind: "dots", label: "Dots", shown: 14 },
  { kind: "marble", label: "Marble", shown: 26 },
  { kind: "liquid", label: "Liquid", shown: 32 },
  { kind: "galaxy", label: "Galaxy", shown: 24 },
  { kind: "cracks", label: "Cracks", shown: 20 },
  { kind: "checks", label: "Checks", shown: 18 },
  { kind: "pixels", label: "Pixels", shown: 18 },
];

export const patternName = (kind: PatternKind) => PATTERNS.find((p) => p.kind === kind)?.label ?? kind;

/** Its number in the drawing program. */
export const patternNumber = (kind: PatternKind) => PATTERNS.findIndex((p) => p.kind === kind);

/** `patternAt`: which two of a pattern's `n` colors are in a place of the
 *  model, and how far it is from the first to the second. */
export const PATTERN = `
precision highp int;

// Mixes up a cell's numbers so that nothing regular is left of them.
float chance(ivec3 cell, uint seed) {
  uvec3 c = uvec3(cell);
  uint h = c.x * 0x9E3779B1u ^ c.y * 0x85EBCA77u ^ c.z * 0xC2B2AE3Du ^ seed * 0x27D4EB2Fu;
  h = (h ^ (h >> 15)) * 0x2C1B3C6Du;
  h = (h ^ (h >> 12)) * 0x297A2D39u;
  return float((h ^ (h >> 15)) >> 8) / 16777216.0;
}

float noise(vec3 p, uint seed) {
  vec3 low = floor(p);
  vec3 t = p - low;
  t = t * t * (3.0 - 2.0 * t);
  ivec3 c = ivec3(low);
  vec4 front = vec4(chance(c, seed), chance(c + ivec3(1, 0, 0), seed), chance(c + ivec3(0, 1, 0), seed), chance(c + ivec3(1, 1, 0), seed));
  vec4 back = vec4(chance(c + ivec3(0, 0, 1), seed), chance(c + ivec3(1, 0, 1), seed), chance(c + ivec3(0, 1, 1), seed), chance(c + ivec3(1, 1, 1), seed));
  vec4 v = mix(front, back, t.z);
  vec2 w = mix(v.xz, v.yw, t.x);
  return mix(w.x, w.y, t.y);
}

float clouds(vec3 p, uint seed) {
  return noise(p, seed) * 0.55 + noise(p * 2.03 + 7.3, seed + 1u) * 0.3 + noise(p * 4.01 + 3.1, seed + 2u) * 0.15;
}

// Points strewn about, one for each cell: how far the nearest and the second
// nearest are, and a number that belongs to the nearest.
vec3 points(vec3 p, uint seed) {
  vec3 low = floor(p);
  vec3 t = p - low;
  float near = 9.0, next = 9.0, whose = 0.0;
  for (int i = 0; i < 27; i++) {
    ivec3 step = ivec3(i % 3, (i / 3) % 3, i / 9) - 1;
    ivec3 cell = ivec3(low) + step;
    vec3 d = vec3(step) + vec3(chance(cell, seed), chance(cell, seed + 1u), chance(cell, seed + 2u)) - t;
    float far = dot(d, d);
    if (far < near) {
      next = near;
      near = far;
      whose = chance(cell, seed + 3u);
    } else if (far < next) next = far;
  }
  return vec3(sqrt(near), sqrt(next), whose);
}

vec3 turned(vec3 p) {
  float z = p.z * 0.8 - p.x * 0.6;
  return vec3(p.x * 0.8 + p.z * 0.6, p.y * 0.96 + z * 0.28, z * 0.96 - p.y * 0.28);
}

// One color after the other, again and again.
vec3 cycle(float s, float n, float soft) {
  float k = floor(s);
  float a = min(k - floor(k / n + 0.001) * n, n - 1.0);
  return vec3(a, a + 1.5 > n ? 0.0 : a + 1.0, smoothstep(1.0 - soft, 1.0, s - k));
}

float pick(float chance, float n) { return min(floor(chance * n), n - 1.0); }

vec3 patternAt(int kind, vec3 place, float n, float size, vec2 span) {
  if (n < 1.5) return vec3(0.0);
  if (kind == 0) {
    float t = clamp((place.z - span.x) / max(span.y - span.x, 1.0), 0.0, 1.0) / size;
    float v = (1.0 - abs(t - floor(t / 2.0) * 2.0 - 1.0)) * (n - 1.0);
    float a = min(floor(v), n - 2.0);
    return vec3(a, a + 1.0, v - a);
  }
  float[12] units = float[12](1.0, 9.0, 7.0, 9.0, 5.0, 4.0, 12.0, 12.0, 10.0, 7.0, 6.0, 3.0);
  vec3 p = place / (units[kind] * size);
  if (kind == 1) return cycle((p.z + p.x * 0.35 + p.y * 0.35) * n, n, 0.06);
  if (kind == 2) {
    float s = p.z + p.x * 0.3 + (noise(p * 0.7, 1u) * 2.0 - 1.0) * 1.1;
    float k = floor(s);
    float f = abs(s - k - 0.5) * 2.0;
    float thick = 0.2 + 0.5 * noise(p * 0.5 + 9.0, 2u);
    return vec3(0.0, 1.0 + pick(chance(ivec3(int(k), 0, 0), 3u), n - 1.0), 1.0 - smoothstep(thick - 0.06, thick + 0.06, f));
  }
  if (kind == 3) {
    // Each color lies on those before it, and all get the same share.
    vec3 m = vec3(0.0);
    for (int i = 1; i < int(n + 0.5); i++) {
      float edge = i == 1 ? 0.5 : i == 2 ? 0.554 : 0.583;
      float w = smoothstep(edge - 0.01, edge + 0.01, clouds(p + float(i) * 17.0, uint(i * 8)));
      if (w > 0.0) m = vec3(m.z > 0.5 ? m.y : m.x, float(i), w);
    }
    return m;
  }
  if (kind == 4) {
    vec3 q = points(p, 4u);
    float r = 0.3 + 0.2 * q.z;
    if (n < 2.5) return vec3(0.0, 1.0, 1.0 - smoothstep(r - 0.03, r + 0.03, q.x));
    if (q.x < r * 0.8) return vec3(2.0, n > 3.5 && q.z > 0.5 ? 3.0 : 1.0, 1.0 - smoothstep(r * 0.6 - 0.03, r * 0.6 + 0.03, q.x));
    return vec3(0.0, 2.0, 1.0 - smoothstep(r - 0.03, r + 0.03, q.x));
  }
  if (kind == 5) {
    vec3 q = turned(p);
    vec3 low = floor(q);
    return vec3(0.0, 1.0 + pick(chance(ivec3(low), 5u), n - 1.0), 1.0 - smoothstep(0.36, 0.42, length(q - low - 0.5)));
  }
  if (kind == 6) {
    float s = p.z * 0.6 + p.x * 0.4 + clouds(p * 0.9, 6u) * 4.0;
    float k = floor(s);
    float vein = 1.0 - smoothstep(0.02, 0.3, min(s - k, 1.0 - (s - k)) * 2.0);
    float band = pick(chance(ivec3(int(k), 1, 0), 7u), n - 1.0);
    return vec3(band < 0.5 ? 0.0 : band + 1.0, 1.0, vein * vein);
  }
  if (kind == 7) return cycle(clouds(p * 0.6, 8u) * n * 2.5 + p.z * 0.3, n, 1.0);
  if (kind == 8) {
    vec3 q = points(p * 3.0, 9u);
    if (q.x < 0.16 && q.z > 0.35) return vec3(n - 1.0, n - 1.0, 0.0);
    if (n < 2.5) return vec3(0.0);
    float v = smoothstep(0.25, 0.75, clouds(p, 10u)) * (n - 2.0);
    float a = min(floor(v), n - 3.0);
    return vec3(a, a + 1.0, v - a);
  }
  if (kind == 9) {
    vec3 q = points(p, 11u);
    float ground = pick(q.z, n - 1.0);
    return vec3(ground < 0.5 ? 0.0 : ground + 1.0, 1.0, 1.0 - smoothstep(0.03, 0.12, q.y - q.x));
  }
  if (kind == 10) {
    vec3 c = floor(turned(p));
    float s = c.x + c.y + c.z;
    float a = min(s - floor(s / n + 0.001) * n, n - 1.0);
    return vec3(a, a, 0.0);
  }
  float a = pick(chance(ivec3(floor(p)), 12u), n);
  return vec3(a, a, 0.0);
}
`;
