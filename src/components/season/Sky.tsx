// What a season puts behind the pages: a scene that stands still, and what is
// in the air. One canvas, drawn 30 times a second at most, and only while
// somebody can see it.

import { useEffect, useRef } from "react";
import { isCalm } from "../../lib/motion";
import type { SeasonId } from "../../lib/seasons";
import { useApp } from "../../store/app";

type Ctx = CanvasRenderingContext2D;
const TURN = Math.PI * 2;
const FRAME = 1000 / 30;

/** The same numbers in the same order each time, so that a scene stays as it is. */
function dice(seed: number): () => number {
  let state = seed;
  return () => {
    state = (state * 1664525 + 1013904223) % 4294967296;
    return state / 4294967296;
  };
}

function picture(width: number, height: number, draw: (c: Ctx) => void): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = Math.ceil(width);
  canvas.height = Math.ceil(height);
  const c = canvas.getContext("2d");
  if (c) draw(c);
  return canvas;
}

/** A soft round light of a color ("255, 150, 60"). */
const glow = (radius: number, color: string, strength: number) =>
  picture(radius * 2, radius * 2, (c) => {
    const light = c.createRadialGradient(radius, radius, 0, radius, radius, radius);
    light.addColorStop(0, `rgba(${color}, ${strength})`);
    // "transparent" would be black without strength, and gray on the way there.
    light.addColorStop(1, `rgba(${color}, 0)`);
    c.fillStyle = light;
    c.fillRect(0, 0, radius * 2, radius * 2);
  });

/** Houses along the lower edge, with some windows lit. */
function city(c: Ctx, width: number, height: number, wall: string, lamp: string) {
  const roll = dice(7);
  for (let x = -20; x < width; ) {
    const wide = 46 + roll() * 78;
    const tall = 70 + roll() * height * 0.24;
    c.fillStyle = wall;
    c.fillRect(x, height - tall, wide, tall);
    // A water tank or a step in the roof, now and then.
    if (roll() < 0.35) c.fillRect(x + wide * 0.3, height - tall - 16, wide * 0.28, 16);
    c.fillStyle = lamp;
    for (let wx = x + 9; wx < x + wide - 12; wx += 15) {
      for (let wy = height - tall + 12; wy < height - 14; wy += 21) if (roll() < 0.24) c.fillRect(wx, wy, 6, 10);
    }
    x += wide + 3;
  }
}

/** A wire along the top with bulbs on it. Returns where the bulbs hang. */
function bulbs(c: Ctx, width: number, top: number, wire: string): { x: number; y: number }[] {
  const at: { x: number; y: number }[] = [];
  const span = 190;
  c.strokeStyle = wire;
  c.lineWidth = 1.5;
  c.beginPath();
  for (let x = 0; x < width; x += span) {
    c.moveTo(x, top);
    c.quadraticCurveTo(x + span / 2, top + 34, x + span, top);
    for (let t = 0.12; t < 1; t += 0.19) at.push({ x: x + span * t, y: top + 4 * 17 * t * (1 - t) + 6 });
  }
  c.stroke();
  return at;
}

function lanternPicture(size: number): HTMLCanvasElement {
  return picture(size * 2, size * 3.4, (c) => {
    c.translate(size, size * 1.2);
    const body = c.createRadialGradient(0, 0, size * 0.1, 0, 0, size * 0.95);
    body.addColorStop(0, "#ffd36b");
    body.addColorStop(0.55, "#f0592f");
    body.addColorStop(1, "#b32420");
    c.fillStyle = body;
    c.beginPath();
    c.ellipse(0, 0, size * 0.8, size * 0.68, 0, 0, TURN);
    c.fill();
    c.strokeStyle = "rgba(120, 20, 16, 0.5)";
    c.lineWidth = Math.max(1, size * 0.04);
    for (const wide of [0.28, 0.56]) {
      c.beginPath();
      c.ellipse(0, 0, size * wide, size * 0.68, 0, 0, TURN);
      c.stroke();
    }
    c.fillStyle = "#e7b548";
    c.fillRect(-size * 0.34, -size * 0.8, size * 0.68, size * 0.16);
    c.fillRect(-size * 0.34, size * 0.64, size * 0.68, size * 0.16);
    c.fillStyle = "#d8402c";
    for (const x of [-0.16, 0, 0.16]) c.fillRect(size * x - size * 0.03, size * 0.8, size * 0.06, size * 0.75);
  });
}

function meadow(c: Ctx, width: number, height: number, green: string) {
  const roll = dice(21);
  c.lineCap = "round";
  for (let x = 0; x < width; x += 5) {
    const tall = 14 + roll() * 34;
    c.strokeStyle = green;
    c.lineWidth = 1.5 + roll() * 1.5;
    c.beginPath();
    c.moveTo(x, height + 2);
    c.quadraticCurveTo(x + (roll() - 0.5) * 8, height - tall * 0.6, x + (roll() - 0.5) * 22, height - tall);
    c.stroke();
  }
  for (let i = 0; i < width / 95; i += 1) {
    const x = roll() * width;
    const y = height - 24 - roll() * 26;
    const petal = ["#f7a8c4", "#ffe07a", "#cbb8ff", "#ffffff"][Math.floor(roll() * 4)];
    c.fillStyle = petal;
    for (let p = 0; p < 5; p += 1) {
      const angle = (p / 5) * TURN;
      c.beginPath();
      c.arc(x + Math.cos(angle) * 4, y + Math.sin(angle) * 4, 3.2, 0, TURN);
      c.fill();
    }
    c.fillStyle = "#e79b2d";
    c.beginPath();
    c.arc(x, y, 2.4, 0, TURN);
    c.fill();
  }
}

/** One thing in the air. */
interface Mote {
  x: number;
  y: number;
  /** 0 to 1: how near it is, which makes it larger and faster. */
  near: number;
  phase: number;
}

interface Scene {
  /** What moves, `seconds` after the frame before; `clock` counts on. */
  draw: (c: Ctx, seconds: number, clock: number) => void;
}

const motes = (count: number, width: number, height: number): Mote[] => Array.from({ length: count }, () => ({ x: Math.random() * width, y: Math.random() * height, near: Math.random(), phase: Math.random() * TURN }));

function scene(id: SeasonId, still: Ctx, width: number, height: number, top: number, dark: boolean): Scene {
  const wall = dark ? "rgba(255, 255, 255, 0.045)" : "rgba(40, 30, 60, 0.07)";
  const share = (width * height) / 1_000_000;
  if (id === "halloween") {
    const moon = glow(150, dark ? "255, 214, 140" : "255, 170, 70", 0.32);
    still.drawImage(moon, width - 300, top - 30);
    still.fillStyle = dark ? "rgba(255, 232, 190, 0.5)" : "rgba(255, 190, 110, 0.6)";
    still.beginPath();
    still.arc(width - 150, top + 120, 46, 0, TURN);
    still.fill();
    city(still, width, height, wall, "rgba(255, 160, 60, 0.28)");
    const lights = [glow(26, "255, 150, 60", 0.5), glow(18, dark ? "170, 240, 120" : "110, 190, 70", 0.45)];
    const air = motes(Math.round(12 * share) + 5, width, height);
    return {
      draw: (c, seconds, clock) => {
        for (const m of air) {
          m.x += Math.cos(clock * 0.4 + m.phase * 3) * 16 * seconds;
          m.y += (Math.sin(clock * 0.55 + m.phase) * 14 - 3) * seconds;
          if (m.y < top - 40) m.y = height;
          c.globalAlpha = 0.45 + 0.45 * Math.sin(clock * 1.3 + m.phase);
          const light = lights[m.near > 0.6 ? 1 : 0];
          c.drawImage(light, m.x - light.width / 2, m.y - light.height / 2);
        }
        c.globalAlpha = 1;
      },
    };
  }
  if (id === "christmas") {
    const where = bulbs(still, width, top + 1, dark ? "rgba(255, 255, 255, 0.2)" : "rgba(30, 60, 50, 0.35)");
    const colors = dark ? ["255, 111, 97", "244, 216, 143", "120, 214, 160", "125, 190, 255"] : ["226, 70, 58", "224, 164, 46", "64, 168, 110", "70, 140, 220"];
    const shine = colors.map((color) => glow(16, color, 0.5));
    // Snow that has settled.
    still.fillStyle = dark ? "rgba(255, 255, 255, 0.07)" : "rgba(255, 255, 255, 0.9)";
    still.beginPath();
    still.moveTo(0, height);
    for (let x = 0; x <= width; x += 24) still.lineTo(x, height - 20 - Math.sin(x / 170) * 11 - Math.sin(x / 61) * 4);
    still.lineTo(width, height);
    still.fill();
    const flakes = motes(Math.round(62 * share) + 16, width, height);
    return {
      draw: (c, seconds, clock) => {
        c.fillStyle = dark ? "#ffffff" : "#9fb8c9";
        for (const m of flakes) {
          m.y += (16 + m.near * 30) * seconds;
          m.x += Math.sin(clock * 0.8 + m.phase) * 9 * seconds;
          if (m.y > height + 6) Object.assign(m, { y: top - 6, x: Math.random() * width });
          c.globalAlpha = 0.25 + m.near * 0.5;
          c.beginPath();
          c.arc(m.x, m.y, 1 + m.near * 2, 0, TURN);
          c.fill();
        }
        where.forEach((b, i) => {
          const on = 0.62 + 0.38 * Math.sin(clock * 1.6 + i * 1.9);
          c.globalAlpha = on;
          c.drawImage(shine[i % 4], b.x - 16, b.y - 12);
          c.fillStyle = `rgb(${colors[i % 4]})`;
          c.beginPath();
          c.ellipse(b.x, b.y + 4, 3.4, 5, 0, 0, TURN);
          c.fill();
        });
        c.globalAlpha = 1;
      },
    };
  }
  if (id === "newYear") {
    city(still, width, height, wall, "rgba(245, 207, 109, 0.3)");
    const hues = ["245, 207, 109", "205, 189, 255", "125, 200, 255", "255, 140, 150"];
    let rockets: { x: number; y: number; age: number; hue: string; rays: number }[] = [];
    let wait = 0.4;
    return {
      draw: (c, seconds) => {
        wait -= seconds;
        if (wait <= 0) {
          rockets.push({ x: width * (0.2 + Math.random() * 0.75), y: top + 40 + Math.random() * height * 0.38, age: 0, hue: hues[Math.floor(Math.random() * hues.length)], rays: 22 + Math.floor(Math.random() * 12) });
          wait = 1.6 + Math.random() * 2.6;
        }
        rockets = rockets.filter((r) => r.age < 2.2);
        for (const r of rockets) {
          r.age += seconds;
          // Quick at first, then it hangs and falls.
          const reach = 104 * (1 - Math.exp(-r.age * 2.6));
          for (let ray = 0; ray < r.rays; ray += 1) {
            const angle = (ray / r.rays) * TURN;
            for (const [part, faint] of [[1, 1], [0.86, 0.5], [0.72, 0.25]]) {
              c.fillStyle = `rgba(${r.hue}, ${Math.max(0, (1 - r.age / 2.2) * 0.75 * faint)})`;
              c.fillRect(r.x + Math.cos(angle) * reach * part - 1.2, r.y + Math.sin(angle) * reach * part + r.age * r.age * 16 - 1.2, 2.4, 2.4);
            }
          }
        }
      },
    };
  }
  if (id === "lunarNewYear") {
    city(still, width, height, wall, "rgba(245, 186, 69, 0.26)");
    const sizes = [15, 21, 28].map(lanternPicture);
    const halo = glow(60, "255, 150, 60", 0.22);
    const air = motes(Math.round(7 * share) + 4, width, height);
    return {
      draw: (c, seconds, clock) => {
        for (const m of air) {
          m.y -= (7 + m.near * 13) * seconds;
          m.x += Math.sin(clock * 0.5 + m.phase) * 5 * seconds;
          if (m.y < top - 90) Object.assign(m, { y: height + 60, x: Math.random() * width });
          const lantern = sizes[Math.min(2, Math.floor(m.near * 3))];
          c.globalAlpha = 0.45 + m.near * 0.45;
          c.drawImage(halo, m.x - 60, m.y - 60);
          c.drawImage(lantern, m.x - lantern.width / 2, m.y - lantern.height * 0.36);
        }
        c.globalAlpha = 1;
      },
    };
  }
  meadow(still, width, height, dark ? "rgba(140, 200, 120, 0.3)" : "rgba(90, 150, 70, 0.45)");
  const petals = motes(Math.round(20 * share) + 8, width, height);
  return {
    draw: (c, seconds, clock) => {
      for (const m of petals) {
        m.y += (12 + m.near * 18) * seconds;
        m.x += (14 + Math.sin(clock * 0.9 + m.phase) * 16) * seconds;
        if (m.y > height + 8 || m.x > width + 8) Object.assign(m, { y: top - 8, x: Math.random() * width });
        c.save();
        c.translate(m.x, m.y);
        c.rotate(clock * (0.4 + m.near) + m.phase);
        c.globalAlpha = 0.35 + m.near * 0.4;
        c.fillStyle = m.phase > 3 ? "#f7a8c4" : "#ffd3e2";
        c.beginPath();
        c.ellipse(0, 0, 3 + m.near * 3.4, 1.8 + m.near * 1.8, 0, 0, TURN);
        c.fill();
        c.restore();
      }
    },
  };
}

export function Sky({ id, dark }: { id: SeasonId; dark: boolean }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const running = useApp((s) => s.gameRunning);
  useEffect(() => {
    const canvas = canvasRef.current;
    const c = canvas?.getContext("2d");
    if (!canvas || !c) return;
    let current: Scene | null = null;
    let behind: HTMLCanvasElement | null = null;
    let request = 0;
    let last = 0;
    let clock = 3;

    const paint = (seconds: number) => {
      clock += seconds;
      c.clearRect(0, 0, canvas.width, canvas.height);
      if (behind) c.drawImage(behind, 0, 0);
      current?.draw(c, seconds, clock);
    };
    const step = (time: number) => {
      request = requestAnimationFrame(step);
      if (time - last < FRAME - 2) return;
      paint(Math.min(0.1, (time - last) / 1000));
      last = time;
    };
    // Nothing moves in a window nobody looks at, beside a running game, or for
    // those who asked for less movement.
    const go = () => {
      cancelAnimationFrame(request);
      if (!document.hidden && document.hasFocus() && !running && !isCalm()) request = requestAnimationFrame(step);
    };
    const build = () => {
      const { innerWidth: width, innerHeight: height } = window;
      canvas.width = width;
      canvas.height = height;
      // It begins below the title bar and what may stand under it.
      const top = document.querySelector(".app-body")?.getBoundingClientRect().top ?? 0;
      behind = picture(width, height, (still) => {
        current = scene(id, still, width, height, top, dark);
      });
      paint(0.01);
      go();
    };
    build();
    window.addEventListener("resize", build);
    window.addEventListener("focus", go);
    window.addEventListener("blur", go);
    document.addEventListener("visibilitychange", go);
    return () => {
      cancelAnimationFrame(request);
      window.removeEventListener("resize", build);
      window.removeEventListener("focus", go);
      window.removeEventListener("blur", go);
      document.removeEventListener("visibilitychange", go);
    };
  }, [id, dark, running]);
  return <canvas ref={canvasRef} className="season-sky" data-season={id} aria-hidden />;
}
