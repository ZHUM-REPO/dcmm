// How a model is drawn: the programs for the graphics card.

import { PAINTER } from "../recolor";

export const VERTEX = `#version 300 es
layout(location=0) in vec3 aPlace;
layout(location=1) in vec3 aFacing;
layout(location=2) in vec2 aTexture;
layout(location=3) in vec4 aPaint;
layout(location=4) in vec3 aGround;
layout(location=5) in uvec4 aBones;
layout(location=6) in vec4 aShares;
uniform mat4 uView;
// The matrices of the bones as they are now, a row in each pixel.
uniform highp sampler2D uBones;
uniform bool uMoved;
out vec3 vPlace;
out vec3 vGround;
out vec3 vFacing;
out vec2 vTexture;
out vec4 vPaint;
void main() {
  vPlace = aPlace;
  vFacing = aFacing;
  if (uMoved) {
    vec4 x = vec4(0.0), y = vec4(0.0), z = vec4(0.0);
    for (int i = 0; i < 4; i++) {
      int bone = int(aBones[i]);
      x += texelFetch(uBones, ivec2(0, bone), 0) * aShares[i];
      y += texelFetch(uBones, ivec2(1, bone), 0) * aShares[i];
      z += texelFetch(uBones, ivec2(2, bone), 0) * aShares[i];
    }
    vec4 place = vec4(aPlace, 1.0);
    vPlace = vec3(dot(x, place), dot(y, place), dot(z, place));
    vFacing = vec3(dot(x.xyz, aFacing), dot(y.xyz, aFacing), dot(z.xyz, aFacing));
  }
  vGround = aGround;
  vTexture = aTexture;
  vPaint = aPaint;
  gl_Position = uView * vec4(vPlace, 1.0);
}`;

export const FRAGMENT = `#version 300 es
precision highp float;
in vec3 vPlace;
in vec3 vGround;
in vec3 vFacing;
in vec2 vTexture;
in vec4 vPaint;
uniform sampler2D uColor, uNormal, uOcclusion, uGlow, uTintMask;
uniform bool uHasNormal, uUnlit, uSolid, uGlass;
uniform vec3 uEye, uTint, uAdjust, uAverage, uGlowTint;
uniform vec3 uKey, uKeyColor, uSky, uGround, uRim;
uniform vec4 uPart;
uniform float uGlowScale, uGlowColor, uCut, uOpacity, uPaint;
// What is drawn: 0 the model, 1 the plain colors of its textures, 2 a number
// for each of its parts, 3 the model with one change of color lit up, 5 only
// how far away it is.
uniform int uDraw, uNumber;
// The part pointed at: 1 it is lit up, 2 it is hidden and drawn as a shade,
// 3 what is in front of it lets it shine through.
uniform int uMark;
uniform vec3 uMarkColor;
// Where patterns lie: on the model, or flat on the texture (see SceneInfo).
uniform bool uMirrored;
uniform vec4 uSheet;
out vec4 result;
${PAINTER}
vec3 ground() {
  if (uSheet.w > 0.0) {
    vec2 at = (fract(vTexture) - 0.5) * uSheet.w;
    return vec3(uSheet.x, uSheet.y + at.x, uSheet.z - at.y);
  }
  return uMirrored ? vec3(vGround.x, abs(vGround.y), vGround.z) : vGround;
}

vec3 linear(vec3 c) { return pow(max(c, 0.0), vec3(2.2)); }

// The normal map stores a direction on half an octahedron. The model carries
// no tangents, so the texture's directions come from how it changes on screen.
vec3 bumped(vec3 n) {
  vec2 e = texture(uNormal, vTexture).rg * 2.0 - 1.0;
  vec2 t = vec2(e.x + e.y, e.x - e.y) * 0.5;
  vec3 bump = normalize(vec3(t, 1.0 - abs(t.x) - abs(t.y)));
  vec3 px = dFdx(vPlace), py = dFdy(vPlace);
  vec2 tx = dFdx(vTexture), ty = dFdy(vTexture);
  vec3 a = cross(py, n), b = cross(n, px);
  vec3 tangent = a * tx.x + b * ty.x, bitangent = a * tx.y + b * ty.y;
  float size = max(dot(tangent, tangent), dot(bitangent, bitangent));
  if (!(size > 0.0)) return n;
  float scale = inversesqrt(size);
  return normalize(tangent * scale * bump.x + bitangent * scale * bump.y + n * bump.z);
}

void main() {
  vec4 color = texture(uColor, vTexture);
  float opacity = uSolid ? 1.0 : color.a * uOpacity * uPart.a * mix(1.0, vPaint.a, uPaint);
  if (uCut >= 0.0 && color.a < uCut) discard;
  if (uDraw == 5) return;
  if (uDraw == 1 || uDraw == 2) {
    if (opacity < 0.5) discard;
    vec3 plain = mix(1.055 * pow(color.rgb, vec3(1.0 / 2.4)) - 0.055, color.rgb * 12.92, vec3(lessThanEqual(color.rgb, vec3(0.0031308))));
    result = uDraw == 1 ? vec4(plain, 1.0) : vec4(float(uNumber & 255) / 255.0, float(uNumber >> 8) / 255.0, 0.0, 1.0);
    return;
  }

  float mark = 0.0;
  vec3 albedo = uPainted ? painted(color.rgb, ground(), mark) : color.rgb;
  albedo = ((albedo - uAverage) * uAdjust.x + uAverage) * uAdjust.z;
  float gray = dot(albedo, vec3(0.2126, 0.7152, 0.0722));
  albedo = max(mix(vec3(gray), albedo, uAdjust.y), 0.0);
  albedo = mix(albedo, albedo * linear(uTint), texture(uTintMask, vTexture).r);
  albedo *= mix(vec3(1.0), linear(vPaint.rgb), uPaint) * linear(uPart.rgb);

  vec3 toEye = normalize(uEye - vPlace);
  vec3 n = normalize(vFacing);
  if (!gl_FrontFacing) n = -n;
  if (uHasNormal) n = bumped(n);

  float glow = texture(uGlow, vTexture).r * uGlowScale;
  vec3 light;
  if (uUnlit) {
    light = albedo;
  } else {
    float occlusion = texture(uOcclusion, vTexture).r;
    float key = dot(n, uKey) * 0.5 + 0.5;
    vec3 around = mix(uGround, uSky, n.z * 0.5 + 0.5) * occlusion;
    float edge = pow(1.0 - max(dot(n, toEye), 0.0), 3.0);
    light = albedo * (uKeyColor * key * key * mix(0.6, 1.0, occlusion) + around) * 0.62;
    light += uRim * edge * (n.z * 0.4 + 0.6) * 0.16 * occlusion;
  }
  vec3 shine = mix(linear(uGlowTint), linear(uGlowTint) * albedo, uGlowColor);
  light = mix(light, shine, clamp(glow, 0.0, 1.0)) + shine * glow * 0.5;
  if (uGlass) {
    // Its color takes from what shines through it, more so where one looks along it.
    float facing = max(abs(dot(n, toEye)), 0.05);
    vec3 through = min(pow(clamp(albedo, 0.01, 1.0), vec3(1.0 / facing)), 1.0) * uOpacity;
    float clear = dot(through, vec3(0.2126, 0.7152, 0.0722));
    float edge = pow(1.0 - facing, 3.0);
    float spot = pow(max(dot(n, normalize(uKey + toEye)), 0.0), 160.0);
    light = light * (1.0 - uOpacity) + (through - clear) * 0.35 + (uSky * 0.02 + uRim * edge * 0.12) + uKeyColor * spot * 0.35;
    if (uMark == 0) opacity = 1.0 - pow(clear, 1.0 / 2.2);
  }
  // Bright parts fade towards white instead of being cut off.
  light = light * (1.0 + light / 9.0) / (1.0 + light);
  if (uDraw == 3) light = mix(vec3(dot(light, vec3(0.2126, 0.7152, 0.0722)) * 0.12 + 0.01), light, mark);
  if (uMark > 0) {
    float edge = pow(1.0 - abs(dot(n, toEye)), 2.0);
    light = uMark == 1 ? light * 0.5 + linear(uMarkColor) * (0.22 + 0.7 * edge) : linear(uMarkColor) * (0.6 + 0.4 * edge);
    if (uMark == 2) opacity = 0.3 + 0.5 * edge;
    if (uMark == 3) opacity = 0.22 + 0.45 * edge;
  }
  // Times its opacity, so that hair has no dark rim where nothing is behind it. What glass throws back is there in full.
  result = vec4(pow(max(light, 0.0) * 1.25, vec3(1.0 / 2.2)) * (uGlass && uMark == 0 ? 1.0 : opacity), opacity);
}`;
