import { rng } from "../lib/util";
import { Ctx, rgrad, vgrad } from "../pixel/paint";

// Pixel subway station in one-point perspective: tiled back wall, ceiling
// lights, two tracks with trains rushing in, glossy floor with reflections.
export const S6_PALETTE = [
  "#0a0418", "#160a2e", "#24104a", "#3a1a6e", "#4e2690", "#6a3cb8", "#8a5ae0", "#b48cff",
  "#4a1640", "#7a2450", "#c8501e", "#ff8f2e", "#ffd0a0",
  "#ffd23f", "#ff8f2e", "#ff4d66", "#ffe9a8", "#ffffff", "#f0e0ff",
];
export const W6 = 480;
export const H6 = 270;
export const VP = { x: 240, y: 112 };
export const FLOOR6 = 150;

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;

// a train face coming down a track (k: 0 far .. 1 near), side -1 left / 1 right
const train = (ctx: Ctx, g: Ctx, k: number, side: number) => {
  const s = lerp(0.12, 1.25, k * k);
  const cx = VP.x + side * lerp(30, 250, k * k);
  const w = 150 * s;
  const h = 120 * s;
  const x = cx - w / 2;
  const y = FLOOR6 + 14 * s - h;
  // side body receding to the vanishing point
  const ex = side < 0 ? x + w : x;
  ctx.fillStyle = "#8a5ae0";
  ctx.beginPath();
  ctx.moveTo(ex, y);
  ctx.lineTo(lerp(ex, VP.x, 0.85), lerp(y, VP.y, 0.85));
  ctx.lineTo(lerp(ex, VP.x, 0.85), lerp(y + h, VP.y, 0.85));
  ctx.lineTo(ex, y + h);
  ctx.closePath();
  ctx.fill();
  for (let i = 1; i < 6; i++) {
    const a = 1 - Math.pow(0.72, i);
    const b = 1 - Math.pow(0.72, i + 0.6);
    ctx.fillStyle = "#ffe9a8";
    ctx.beginPath();
    ctx.moveTo(lerp(ex, VP.x, a), lerp(y + h * 0.18, VP.y, a));
    ctx.lineTo(lerp(ex, VP.x, b), lerp(y + h * 0.18, VP.y, b));
    ctx.lineTo(lerp(ex, VP.x, b), lerp(y + h * 0.5, VP.y, b));
    ctx.lineTo(lerp(ex, VP.x, a), lerp(y + h * 0.5, VP.y, a));
    ctx.fill();
  }
  ctx.fillStyle = "#f0e0ff";
  ctx.fillRect(Math.round(x), Math.round(y), Math.round(w), Math.round(h));
  ctx.fillStyle = "#0a0418";
  ctx.fillRect(Math.round(x), Math.round(y), Math.round(w), 1);
  ctx.fillRect(Math.round(x), Math.round(y), 1, Math.round(h));
  ctx.fillRect(Math.round(x + w) - 1, Math.round(y), 1, Math.round(h));
  ctx.fillStyle = "#b48cff";
  ctx.fillRect(Math.round(x), Math.round(y + h * 0.82), Math.round(w), Math.round(h * 0.18));
  ctx.fillStyle = "#ffd23f";
  ctx.fillRect(Math.round(x), Math.round(y + h * 0.62), Math.round(w), Math.max(1, Math.round(h * 0.06)));
  // windscreen
  ctx.fillStyle = "#160a2e";
  ctx.fillRect(Math.round(x + w * 0.12), Math.round(y + h * 0.14), Math.round(w * 0.76), Math.round(h * 0.38));
  ctx.fillStyle = "#8a5ae0";
  ctx.fillRect(Math.round(x + w * 0.16), Math.round(y + h * 0.18), Math.round(w * 0.2), Math.max(1, Math.round(h * 0.05)));
  // headlights
  ctx.fillStyle = "#ffe9a8";
  const hr = Math.max(1, Math.round(w * 0.07));
  ctx.fillRect(Math.round(x + w * 0.12), Math.round(y + h * 0.68), hr, hr);
  ctx.fillRect(Math.round(x + w * 0.88 - hr), Math.round(y + h * 0.68), hr, hr);
  g.fillStyle = rgrad(g, cx, y + h * 0.7, 1, w * 0.9, [
    [0, "rgba(255,233,168,0.55)"],
    [1, "rgba(255,233,168,0)"],
  ]);
  g.fillRect(x - w, y - h * 0.2, w * 3, h * 1.6);
};

export const drawStation = (frame: number) => (ctx: Ctx, g: Ctx) => {
  const t = frame;
  const r = rng(4);
  // back wall + ceiling gradient
  ctx.fillStyle = vgrad(ctx, 0, FLOOR6, [
    [0, "#0a0418"],
    [0.55, "#24104a"],
    [1, "#3a1a6e"],
  ]);
  ctx.fillRect(0, 0, W6, FLOOR6);
  // ceiling beams converging on VP
  for (let i = 0; i < 9; i++) {
    const k = i / 8;
    const y = lerp(0, VP.y - 36, Math.pow(k, 0.55));
    const half = lerp(W6 * 0.7, 40, Math.pow(k, 0.55));
    ctx.fillStyle = i % 2 ? "#160a2e" : "#24104a";
    ctx.fillRect(Math.round(VP.x - half), Math.round(y), Math.round(half * 2), 3);
    // strip light
    ctx.fillStyle = "#ffe9a8";
    ctx.fillRect(Math.round(VP.x - half * 0.3), Math.round(y + 3), Math.round(half * 0.6), 1);
    g.fillStyle = "rgba(255,233,168,0.25)";
    g.fillRect(Math.round(VP.x - half * 0.35), Math.round(y + 1), Math.round(half * 0.7), 5);
  }
  // tiled back wall (where billboards hang, drawn in SVG)
  for (let y = 40; y < FLOOR6 - 4; y += 6) {
    for (let x = 0; x < W6; x += 10) {
      const v = r();
      ctx.fillStyle = v > 0.85 ? "#c8501e" : v > 0.5 ? "#7a2450" : "#4a1640";
      ctx.fillRect(x + 1, y + 1, 8, 4);
    }
  }
  ctx.fillStyle = vgrad(ctx, 40, FLOOR6, [
    [0, "rgba(10,4,24,0.75)"],
    [0.6, "rgba(10,4,24,0.1)"],
    [1, "rgba(10,4,24,0.4)"],
  ]);
  ctx.fillRect(0, 40, W6, FLOOR6 - 40);
  ctx.fillStyle = "#ffd23f";
  ctx.fillRect(0, FLOOR6 - 4, W6, 2);

  // glossy floor
  ctx.fillStyle = vgrad(ctx, FLOOR6, H6, [
    [0, "#4e2690"],
    [1, "#0a0418"],
  ]);
  ctx.fillRect(0, FLOOR6, W6, H6 - FLOOR6);
  // floor lines to VP
  ctx.fillStyle = "#6a3cb8";
  for (let i = -8; i <= 8; i++) {
    for (let y = FLOOR6; y < H6; y += 2) {
      const k = (y - FLOOR6) / (H6 - FLOOR6);
      ctx.fillRect(Math.round(VP.x + i * lerp(14, 70, k)), y, 1, 1);
    }
  }
  // two trains rushing in on a loop
  const k1 = 0.05 + 0.4 * ((t * 0.006) % 1);
  const k2 = 0.05 + 0.4 * ((t * 0.006 + 0.5) % 1);
  train(ctx, g, k1, -1);
  train(ctx, g, k2, 1);
  // reflections: horizontal streaks of the lights and trains
  for (let y = FLOOR6 + 2; y < H6; y += 2) {
    const k = (y - FLOOR6) / (H6 - FLOOR6);
    const j = Math.round(Math.sin(y * 1.3 + t * 0.2) * 4);
    ctx.fillStyle = `rgba(255,233,168,${0.28 * (1 - k)})`;
    ctx.fillRect(VP.x - 60 + j, y, 120, 1);
    ctx.fillStyle = `rgba(255,143,46,${0.22 * (1 - k)})`;
    ctx.fillRect(j, y, W6, 1);
  }
  for (let i = 0; i < 26; i++) {
    ctx.fillStyle = i % 3 ? "rgba(240,224,255,0.35)" : "rgba(255,210,63,0.5)";
    ctx.fillRect(Math.round(r() * W6), Math.round(FLOOR6 + 4 + r() * 110), 4 + Math.round(r() * 22), 1);
  }
};
