// For the interface checks: a recolor worked out twice, by `recolor.ts` and
// by the preview's drawing program, to compare both with the Rust side.

import { PAINTER, paintColor, painterValues, toLight, type Recolor } from "./recolor";

type Rgb = [number, number, number];

const EVERYWHERE = `#version 300 es
void main() { gl_Position = vec4(vec2[3](vec2(-1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0))[gl_VertexID], 0.0, 1.0); }`;

const FRAGMENT = `#version 300 es
precision highp float;
uniform sampler2D uColors;
out vec4 result;
${PAINTER}
void main() {
  float mark;
  vec3 c = painted(texelFetch(uColors, ivec2(gl_FragCoord.xy), 0).rgb, mark);
  result = vec4(mix(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, vec3(lessThanEqual(c, vec3(0.0031308)))), 1.0);
}`;

export function paintBoth(recolor: Recolor, colors: Rgb[]): { here: Rgb[]; card: Rgb[] } {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [colors.length, 1];
  const gl = canvas.getContext("webgl2")!;
  const program = gl.createProgram()!;
  for (const [kind, source] of [
    [gl.VERTEX_SHADER, EVERYWHERE],
    [gl.FRAGMENT_SHADER, FRAGMENT],
  ] as const) {
    const shader = gl.createShader(kind)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "it does not compile");
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  gl.useProgram(program);
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  // As light, exactly: how a card reads a texture's numbers is not what is tested.
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, colors.length, 1, 0, gl.RGBA, gl.FLOAT, new Float32Array(colors.flatMap((c) => [...c.map(toLight), 1])));
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  const values = painterValues(recolor, "x.vtex_c", null);
  const at = (name: string) => gl.getUniformLocation(program, name);
  gl.uniform1i(at("uPainted"), values.on ? 1 : 0);
  gl.uniform1i(at("uShifted"), values.shifted ? 1 : 0);
  gl.uniform1i(at("uOne"), values.one ? 1 : 0);
  gl.uniform1i(at("uChanges"), values.count);
  gl.uniform1i(at("uShown"), -1);
  gl.uniform4fv(at("uShift"), values.shift);
  gl.uniform4fv(at("uFrom"), values.from);
  gl.uniform4fv(at("uTo"), values.to);
  gl.uniform4fv(at("uTurn"), values.turn);
  gl.viewport(0, 0, colors.length, 1);
  gl.bindVertexArray(gl.createVertexArray());
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  const pixels = new Uint8Array(colors.length * 4);
  gl.readPixels(0, 0, colors.length, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
  return { here: colors.map((c) => paintColor(recolor, c, "x.vtex_c").color), card: colors.map((_, i): Rgb => [pixels[i * 4]!, pixels[i * 4 + 1]!, pixels[i * 4 + 2]!]) };
}
