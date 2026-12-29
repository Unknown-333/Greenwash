import { clamp } from '../anim';

export const W = 1920;
export const H = 1080;

// A slow, always-moving camera inside every shot: a push-in plus a small drift.
export type Cam = { s: number; tx: number; ty: number };
export const drift = (lf: number, len: number, seed: number, push = 0.035): Cam => {
  const t = clamp(lf / Math.max(1, len));
  const s = 1 + push * (1 - Math.pow(1 - t, 1.6));
  const tx = Math.sin(lf / 70 + seed) * 7;
  const ty = Math.cos(lf / 83 + seed * 1.7) * 5;
  return { s, tx, ty };
};

// Where a point of the scene lands on screen under the camera and a pan offset.
export const toScreen = (p: { x: number; y: number }, c: Cam, ox = 0, oy = 0) => ({
  x: W / 2 + (p.x - W / 2) * c.s + c.tx + ox,
  y: H / 2 + (p.y - H / 2) * c.s + c.ty + oy,
});

export const camCss = (c: Cam, ox: number, oy: number) =>
  `translate(${ox + c.tx}px, ${oy + c.ty}px) scale(${c.s})`;

// The whip between shots: slow start, fast middle, soft landing.
export const whip = (t: number) => {
  const k = clamp(t);
  // smootherstep pushed toward a fast centre
  const s = k * k * k * (k * (k * 6 - 15) + 10);
  return s;
};
