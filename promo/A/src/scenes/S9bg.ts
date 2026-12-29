import { Ctx, cloud, rgrad, stars, vgrad } from "../pixel/paint";

// Sunrise over layered hills with a lake in front: the end-card world.
export const S9_PALETTE = [
  "#140a2e", "#2a1452", "#4a1f7a", "#7a2d8f", "#b63f8a", "#ef5f7a", "#ff8f5a", "#ffb84a",
  "#ffe08a", "#fff6d6", "#ffffff",
  "#0e2a2a", "#12423a", "#1a6b4c", "#27935a", "#4fc06a", "#9be38a",
  "#3a2466", "#5a3a8f", "#26164a",
];
export const W9 = 480;
export const H9 = 270;
export const HORIZON = 168;
export const WATER = 212;

const hill = (ctx: Ctx, base: number, amp: number, f: number, ph: number, color: string, top: string) => {
  ctx.fillStyle = color;
  ctx.beginPath();
  ctx.moveTo(0, WATER);
  for (let x = 0; x <= W9; x += 2) {
    const y = base - amp * (0.6 * Math.sin(x * f + ph) + 0.4 * Math.sin(x * f * 2.3 + ph * 1.7));
    ctx.lineTo(x, Math.round(y));
  }
  ctx.lineTo(W9, WATER);
  ctx.closePath();
  ctx.fill();
  // rim light on the crest
  ctx.fillStyle = top;
  for (let x = 0; x <= W9; x += 1) {
    const y = base - amp * (0.6 * Math.sin(x * f + ph) + 0.4 * Math.sin(x * f * 2.3 + ph * 1.7));
    ctx.fillRect(x, Math.round(y), 1, 1);
  }
};

export const drawSunrise = (frame: number, rise: number) => (ctx: Ctx, g: Ctx) => {
  const t = frame;
  ctx.fillStyle = vgrad(ctx, 0, HORIZON, [
    [0, "#140a2e"],
    [0.35, "#4a1f7a"],
    [0.6, "#b63f8a"],
    [0.82, "#ff8f5a"],
    [1, "#ffe08a"],
  ]);
  ctx.fillRect(0, 0, W9, WATER);
  stars(ctx, 3, 60, 0, 0, W9, 60, t);
  // sun with banded cut-outs
  const sx = 240;
  const sy = HORIZON - 6 - rise * 26;
  g.fillStyle = rgrad(g, sx, sy, 10, 150, [
    [0, "rgba(255,224,138,0.8)"],
    [1, "rgba(255,143,90,0)"],
  ]);
  g.fillRect(0, 0, W9, WATER);
  ctx.fillStyle = vgrad(ctx, sy - 44, sy + 44, [
    [0, "#fff6d6"],
    [1, "#ffb84a"],
  ]);
  ctx.beginPath();
  ctx.arc(sx, sy, 44, 0, Math.PI * 2);
  ctx.fill();
  for (let i = 0; i < 5; i++) {
    ctx.fillStyle = "#ff8f5a";
    ctx.fillRect(sx - 46, Math.round(sy + 10 + i * 7), 92, 1 + Math.floor(i / 2));
  }
  cloud(ctx, 5, 90 + t * 0.03, 70, 110, 18, "#ef5f7a", "#b63f8a", "#7a2d8f");
  cloud(ctx, 8, 400 - t * 0.02, 52, 130, 16, "#ef5f7a", "#b63f8a", "#7a2d8f");
  cloud(ctx, 2, 330 + t * 0.04, 116, 90, 12, "#ffb84a", "#ef5f7a", "#b63f8a");
  // hills, far to near
  hill(ctx, HORIZON + 4, 10, 0.03, 1.2, "#5a3a8f", "#ef5f7a");
  hill(ctx, HORIZON + 18, 16, 0.022, 3.1, "#3a2466", "#b63f8a");
  hill(ctx, HORIZON + 30, 12, 0.018, 0.4, "#1a6b4c", "#ffb84a");
  hill(ctx, HORIZON + 40, 8, 0.014, 2.2, "#12423a", "#4fc06a");
  // lake with sun reflection streaks
  ctx.fillStyle = vgrad(ctx, WATER, H9, [
    [0, "#3a2466"],
    [1, "#140a2e"],
  ]);
  ctx.fillRect(0, WATER, W9, H9 - WATER);
  for (let y = WATER + 2; y < H9; y += 2) {
    const k = (y - WATER) / (H9 - WATER);
    const w = Math.round(lerpW(k));
    const j = Math.round(Math.sin(y * 1.9 + t * 0.12) * 5);
    ctx.fillStyle = y % 4 ? "#ffb84a" : "#fff6d6";
    ctx.fillRect(sx - w / 2 + j, y, w, 1);
    ctx.fillStyle = "rgba(239,95,122,0.5)";
    ctx.fillRect(sx - w + j * 2, y, Math.round(w * 0.3), 1);
    ctx.fillRect(sx + w * 0.7 - j, y, Math.round(w * 0.3), 1);
  }
};

const lerpW = (k: number) => 90 - 50 * k + Math.sin(k * 40) * 10;
