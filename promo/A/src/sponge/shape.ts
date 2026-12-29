import { rng } from "../lib/util";

// Geometry for Wash the sponge: wobbly outlines, rough pad edge, deep pores.
export const W = 340;
export const H = 200;
export const PH = 62; // scouring pad height
export const BX = -W / 2;
export const BY = -H;

type P = [number, number];

// Perimeter of a rounded rect, sampled at n points (clockwise from top-left).
const rrPoints = (x: number, y: number, w: number, h: number, r: number, n: number): { p: P; nrm: P }[] => {
  const segs: { len: number; at: (t: number) => { p: P; nrm: P } }[] = [];
  const line = (a: P, b: P, nrm: P) => segs.push({ len: Math.hypot(b[0] - a[0], b[1] - a[1]), at: (t) => ({ p: [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], nrm }) });
  const arc = (cx: number, cy: number, a0: number) =>
    segs.push({ len: (Math.PI / 2) * r, at: (t) => { const a = a0 + t * (Math.PI / 2); return { p: [cx + Math.cos(a) * r, cy + Math.sin(a) * r], nrm: [Math.cos(a), Math.sin(a)] }; } });
  line([x + r, y], [x + w - r, y], [0, -1]);
  arc(x + w - r, y + r, -Math.PI / 2);
  line([x + w, y + r], [x + w, y + h - r], [1, 0]);
  arc(x + w - r, y + h - r, 0);
  line([x + w - r, y + h], [x + r, y + h], [0, 1]);
  arc(x + r, y + h - r, Math.PI / 2);
  line([x, y + h - r], [x, y + r], [-1, 0]);
  arc(x + r, y + r, Math.PI);
  const total = segs.reduce((s, g) => s + g.len, 0);
  const out: { p: P; nrm: P }[] = [];
  for (let i = 0; i < n; i++) {
    let d = (i / n) * total;
    for (const g of segs) {
      if (d <= g.len) { out.push(g.at(d / g.len)); break; }
      d -= g.len;
    }
  }
  return out;
};

// Smooth closed path through points (midpoint quadratic).
export const smoothClosed = (pts: P[]) => {
  const n = pts.length;
  const mid = (a: P, b: P): P => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  let m = mid(pts[n - 1], pts[0]);
  let d = `M${m[0].toFixed(1)},${m[1].toFixed(1)}`;
  for (let i = 0; i < n; i++) {
    const p = pts[i];
    m = mid(p, pts[(i + 1) % n]);
    d += ` Q${p[0].toFixed(1)},${p[1].toFixed(1)} ${m[0].toFixed(1)},${m[1].toFixed(1)}`;
  }
  return d + "Z";
};

// Wavy body: rounded rect pushed in and out by a few sines plus small bites.
export const bodyPath = (seed = 1) => {
  const r = rng(seed);
  const ph = [r() * 6, r() * 6, r() * 6];
  const pts = rrPoints(BX, BY + 20, W, H - 20, 54, 120).map(({ p, nrm }, i) => {
    const t = (i / 120) * Math.PI * 2;
    const k = 5 * Math.sin(t * 5 + ph[0]) + 3 * Math.sin(t * 11 + ph[1]) + 2.2 * Math.sin(t * 23 + ph[2]) - (r() < 0.12 ? 4 + r() * 4 : 0);
    return [p[0] + nrm[0] * k, p[1] + nrm[1] * k] as P;
  });
  return smoothClosed(pts);
};

// Rough scouring pad: lumpy, with frayed tufts along its outline.
export const padPath = (seed = 2) => {
  const r = rng(seed);
  const pts = rrPoints(BX + 6, BY - PH + 24, W - 12, PH + 22, 30, 160).map(({ p, nrm }, i) => {
    const t = (i / 160) * Math.PI * 2;
    const k = 3.5 * Math.sin(t * 9 + 1) + 2.5 * Math.sin(t * 27) + (r() - 0.5) * 7 + (i % 4 === 0 ? 3 : 0);
    return [p[0] + nrm[0] * k, p[1] + nrm[1] * k] as P;
  });
  return smoothClosed(pts);
};

export type Pore = { x: number; y: number; rx: number; ry: number; a: number };

// Deep pores; keeps the face area clear.
export const makePores = (seed = 404, count = 120): Pore[] => {
  const r = rng(seed);
  const out: Pore[] = [];
  for (let tries = 0; out.length < count && tries < 9000; tries++) {
    const x = BX + 8 + r() * (W - 16);
    const y = BY + 44 + r() * (H - 52);
    if (Math.abs(x) < 106 && y > BY + 40 && y < BY + 196) continue;
    const big = r() > 0.85;
    const base = big ? 9 + r() * 9 : 3 + r() * r() * 8;
    const edge = 1 - 0.55 * Math.pow(Math.abs(x / (W / 2)), 4);
    const rx = base * edge;
    const ry = base * (0.65 + r() * 0.5);
    if (out.some((p) => Math.hypot(p.x - x, p.y - y) < p.rx + rx + 3)) continue;
    out.push({ x, y, rx, ry, a: (r() - 0.5) * 60 });
  }
  return out;
};

// Fibre strokes for the scouring pad.
export const makeFibres = (seed = 9, count = 420) => {
  const r = rng(seed);
  const out: { d: string; c: number; w: number }[] = [];
  for (let i = 0; i < count; i++) {
    const x = BX + 4 + r() * (W - 8);
    const y = BY - PH + 18 + r() * (PH + 30);
    const l = 6 + r() * 16;
    const a = r() * Math.PI * 2;
    const c1 = [Math.cos(a) * l * 0.5 + (r() - 0.5) * 10, Math.sin(a) * l * 0.5 + (r() - 0.5) * 10];
    out.push({ d: `M${x.toFixed(1)},${y.toFixed(1)} q${c1[0].toFixed(1)},${c1[1].toFixed(1)} ${(Math.cos(a) * l).toFixed(1)},${(Math.sin(a) * l * 0.6).toFixed(1)}`, c: r(), w: 1.6 + r() * 2 });
  }
  return out;
};
