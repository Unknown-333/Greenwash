import { useId } from "react";
import { Easing, interpolate } from "remotion";

// Deterministic PRNG so every frame and every render is identical.
export const rng = (seed: number) => {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
};

// SVG-safe unique id for defs (React 19 ids contain characters url(#) dislikes).
export const useSvgId = (prefix: string) => prefix + useId().replace(/[^a-zA-Z0-9]/g, "");

export const clamp = (v: number, a = 0, b = 1) => Math.min(b, Math.max(a, v));
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;

// Damped spring from 0 to 1, starting at frame `start` (frames are scene frames).
export const springT = (frame: number, start: number, fps: number, stiffness = 180, damping = 12) => {
  const t = (frame - start) / fps;
  if (t <= 0) return 0;
  const w = Math.sqrt(stiffness);
  const z = damping / (2 * w);
  if (z < 1) {
    const wd = w * Math.sqrt(1 - z * z);
    return 1 - Math.exp(-z * w * t) * (Math.cos(wd * t) + ((z * w) / wd) * Math.sin(wd * t));
  }
  return 1 - Math.exp(-w * t) * (1 + w * t);
};

export const ease = (frame: number, a: number, b: number, from = 0, to = 1, fn = Easing.inOut(Easing.cubic)) =>
  interpolate(frame, [a, b], [from, to], { extrapolateLeft: "clamp", extrapolateRight: "clamp", easing: fn });

// Points of a rounded polygon path (for chunky shapes with soft corners).
export const roundedPoly = (pts: [number, number][], r: number) => {
  const n = pts.length;
  let d = "";
  for (let i = 0; i < n; i++) {
    const p0 = pts[(i - 1 + n) % n];
    const p1 = pts[i];
    const p2 = pts[(i + 1) % n];
    const v1 = [p0[0] - p1[0], p0[1] - p1[1]];
    const v2 = [p2[0] - p1[0], p2[1] - p1[1]];
    const l1 = Math.hypot(v1[0], v1[1]);
    const l2 = Math.hypot(v2[0], v2[1]);
    const rr = Math.min(r, l1 / 2, l2 / 2);
    const a = [p1[0] + (v1[0] / l1) * rr, p1[1] + (v1[1] / l1) * rr];
    const b = [p1[0] + (v2[0] / l2) * rr, p1[1] + (v2[1] / l2) * rr];
    d += `${i === 0 ? "M" : "L"}${a[0].toFixed(1)},${a[1].toFixed(1)} Q${p1[0].toFixed(1)},${p1[1].toFixed(1)} ${b[0].toFixed(1)},${b[1].toFixed(1)} `;
  }
  return d + "Z";
};

// Smallest scale for a camera `translate(tx,ty) scale(s) rotate(rot)` about origin (ox, oy)
// that still covers the whole 1920x1080 frame, so no black edge ever shows.
export const coverScale = (rotDeg: number, tx: number, ty: number, ox = 960, oy = 540, W = 1920, H = 1080) => {
  const a = (-rotDeg * Math.PI) / 180;
  let s = 1;
  for (const [px, py] of [[0, 0], [W, 0], [0, H], [W, H]]) {
    const dx = px - ox - tx;
    const dy = py - oy - ty;
    const vx = dx * Math.cos(a) - dy * Math.sin(a);
    const vy = dx * Math.sin(a) + dy * Math.cos(a);
    s = Math.max(s, vx < 0 ? -vx / ox : vx / (W - ox), vy < 0 ? -vy / oy : vy / (H - oy));
  }
  return s * 1.004;
};