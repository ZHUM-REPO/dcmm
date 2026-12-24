// Small pictures of the patterns, for choosing one: drawn by the same program
// that puts them on the model.

import { logger } from "./log";
import { PATTERNS, patternNumber, type PatternKind } from "./patterns";
import { PAINTER, painterValues, setPainter } from "./recolor";

const SIDE = 72;

const EVERYWHERE = `#version 300 es
void main() { gl_Position = vec4(vec2[3](vec2(-1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0))[gl_VertexID], 0.0, 1.0); }`;

const FRAGMENT = `#version 300 es
precision highp float;
uniform float uWide;
out vec4 result;
${PAINTER}
void main() {
  vec2 p = gl_FragCoord.xy / ${SIDE.toFixed(1)} * uWide;
  vec3 at = patternAt(int(uPattern[0].x), vec3(2.0, p.x + 2.0, p.y), uPattern[0].y, uPattern[0].z, vec2(0.0, uWide));
  vec3 c = fromLab(mix(uPalette[int(at.x)], uPalette[int(at.y)], at.z));
  result = vec4(mix(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, vec3(lessThanEqual(c, vec3(0.0031308)))), 1.0);
}`;

interface Pen {
  canvas: HTMLCanvasElement;
  gl: WebGL2RenderingContext;
  at: (name: string) => WebGLUniformLocation | null;
}

/** `null`: this window can't draw. */
let pen: Pen | null | undefined;
const kept = new Map<string, string>();

function makePen(): Pen | null {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIDE;
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: false });
  if (!gl) return null;
  const program = gl.createProgram()!;
  for (const [kind, source] of [
    [gl.VERTEX_SHADER, EVERYWHERE],
    [gl.FRAGMENT_SHADER, FRAGMENT],
  ] as const) {
    const shader = gl.createShader(kind)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    logger.warn("The pictures of the patterns can't be drawn", gl.getProgramInfoLog(program));
    return null;
  }
  gl.useProgram(program);
  gl.bindVertexArray(gl.createVertexArray());
  gl.viewport(0, 0, SIDE, SIDE);
  return { canvas, gl, at: (name) => gl.getUniformLocation(program, name) };
}

/** A pattern in its colors as the address of a picture, or `null` if none can be drawn. */
export function patternPicture(kind: PatternKind, colors: string[]): string | null {
  const key = `${kind} ${colors.join(" ")}`;
  const known = kept.get(key);
  if (known) return known;
  if (pen?.gl.isContextLost()) pen = undefined;
  if (pen === undefined) pen = makePen();
  if (!pen) return null;
  const { gl, at, canvas } = pen;
  const [to, ...rest] = colors;
  setPainter(gl, at, painterValues({ all: { hue: 0, strength: 1, light: 1 }, changes: [{ from: "#808080", to: to!, reach: 1, only: null, pattern: { kind, colors: rest, size: 1 } }] }, "", null), [0, 1]);
  gl.uniform1f(at("uWide"), PATTERNS[patternNumber(kind)]?.shown ?? 20);
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  const picture = canvas.toDataURL();
  if (kept.size > 300) kept.clear();
  kept.set(key, picture);
  return picture;
}
