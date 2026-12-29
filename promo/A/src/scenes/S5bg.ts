import { rng } from "../lib/util";
import { Ctx, rgrad, vgrad } from "../pixel/paint";

// Night alley wall coated in fake-green paint; a scrubbed window shows the
// red neon finding underneath. Wet floor reflects it.
export const S5_PALETTE = [
  "#040308", "#0c0a18", "#16122a", "#221b3e", "#2f2654", "#40346e", "#56478c",
  "#062814", "#0b4222", "#11612f", "#1a8a40", "#26b556", "#4fe07a", "#a8ffc2",
  "#3a0610", "#6e0c1c", "#b0142c", "#ff2d4a", "#ff7a8a", "#ffd0d6",
  "#ff8f2e", "#ffffff",
];
export const W5 = 480;
export const H5 = 270;
export const FLOOR = 214;
// scrubbed window in canvas px (matches the SVG sign, which is 4x)
export const WIN = { x: 70, y: 66, w: 300, h: 124 };

export const drawAlley = (frame: number, scrub: number) => (ctx: Ctx, g: Ctx) => {
  const t = frame;
  // bricks
  ctx.fillStyle = "#16122a";
  ctx.fillRect(0, 0, W5, FLOOR);
  const r = rng(9);
  for (let row = 0; row * 9 < FLOOR; row++) {
    for (let col = -1; col * 22 < W5 + 22; col++) {
      const x = col * 22 + (row % 2 ? 11 : 0);
      const y = row * 9;
      const v = r();
      ctx.fillStyle = v > 0.8 ? "#2f2654" : v > 0.4 ? "#221b3e" : "#1b1633";
      ctx.fillRect(x + 1, y + 1, 20, 7);
      ctx.fillStyle = "#40346e";
      ctx.fillRect(x + 1, y + 1, 20, 1);
    }
  }
  // the green coat: a rough rectangle, rolled on in horizontal bands
  const gx0 = 20;
  const gx1 = 460;
  const gy0 = 30;
  const gy1 = 206;
  ctx.fillStyle = vgrad(ctx, gy0, gy1, [
    [0, "#4fe07a"],
    [0.5, "#26b556"],
    [1, "#11612f"],
  ]);
  ctx.beginPath();
  ctx.moveTo(gx0, gy0 + 4);
  for (let x = gx0; x <= gx1; x += 8) ctx.lineTo(x, gy0 + Math.sin(x * 0.2) * 3);
  for (let y = gy0; y <= gy1; y += 8) ctx.lineTo(gx1 + Math.sin(y * 0.3) * 4, y);
  for (let x = gx1; x >= gx0; x -= 6) ctx.lineTo(x, gy1 + (Math.sin(x * 0.7) > 0.6 ? 8 + Math.sin(x) * 4 : 0));
  ctx.closePath();
  ctx.fill();
  // roller bands
  for (let y = gy0 + 6; y < gy1; y += 14) {
    ctx.fillStyle = "rgba(168,255,194,0.25)";
    ctx.fillRect(gx0 + 4, y, gx1 - gx0 - 8, 2);
  }
  // drips
  for (let i = 0; i < 18; i++) {
    const x = gx0 + 10 + r() * (gx1 - gx0 - 20);
    const len = 6 + r() * 20 + Math.min(10, t * 0.05);
    ctx.fillStyle = "#1a8a40";
    ctx.fillRect(Math.round(x), gy1 - 2, 3, Math.round(len));
    ctx.fillRect(Math.round(x) - 1, gy1 + Math.round(len) - 2, 5, 3);
  }
  // scrubbed window: wet dark glass with red glow (sign drawn in SVG on top)
  const wx = WIN.x;
  const ww = WIN.w * scrub;
  ctx.fillStyle = "#0c0a18";
  ctx.fillRect(wx, WIN.y, ww, WIN.h);
  ctx.fillStyle = rgrad(ctx, wx + ww / 2, WIN.y + WIN.h / 2, 4, WIN.w * 0.7, [
    [0, "rgba(110,12,28,0.6)"],
    [1, "rgba(58,6,16,0)"],
  ]);
  ctx.fillRect(wx, WIN.y, ww, WIN.h);
  // ragged scrub edge + foam left behind
  for (let y = WIN.y - 4; y < WIN.y + WIN.h + 4; y += 3) {
    const e = wx + ww + Math.round(Math.sin(y * 0.9 + t * 0.2) * 3);
    ctx.fillStyle = "#a8ffc2";
    ctx.fillRect(e, y, 3, 2);
  }
  g.fillStyle = "rgba(255,45,74,0.35)";
  g.fillRect(wx - 4, WIN.y - 4, ww + 8, 6);
  g.fillRect(wx - 4, WIN.y + WIN.h - 2, ww + 8, 6);

  // wet floor: dark, with stretched reflections of the window and paint
  ctx.fillStyle = vgrad(ctx, FLOOR, H5, [
    [0, "#221b3e"],
    [1, "#040308"],
  ]);
  ctx.fillRect(0, FLOOR, W5, H5 - FLOOR);
  ctx.fillStyle = "#40346e";
  ctx.fillRect(0, FLOOR, W5, 1);
  for (let y = FLOOR + 3; y < H5; y += 2) {
    const k = (y - FLOOR) / (H5 - FLOOR);
    const jitter = Math.round(Math.sin(y * 1.7 + t * 0.15) * 3);
    ctx.fillStyle = `rgba(255,45,74,${0.45 * (1 - k)})`;
    ctx.fillRect(wx + jitter, y, ww, 1);
    ctx.fillStyle = `rgba(38,181,86,${0.35 * (1 - k)})`;
    ctx.fillRect(wx + ww + 6 + jitter, y, gx1 - wx - ww - 6, 1);
    ctx.fillRect(gx0 + jitter, y, wx - gx0 - 4, 1);
  }
  // puddle streaks
  for (let i = 0; i < 30; i++) {
    ctx.fillStyle = i % 4 ? "rgba(255,208,214,0.35)" : "rgba(255,143,46,0.5)";
    ctx.fillRect(Math.round(r() * W5), Math.round(FLOOR + 6 + r() * 50), 6 + Math.round(r() * 18), 1);
  }
};
