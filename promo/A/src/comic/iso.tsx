import React from "react";

export const INK = "#0b0b12";
export type Pt = [number, number];

export const pts = (p: Pt[]) => p.map((q) => `${q[0].toFixed(1)},${q[1].toFixed(1)}`).join(" ");

// Bilinear point inside a quad (a=top-left, b=top-right, c=bottom-right, d=bottom-left).
export const quadAt = (q: [Pt, Pt, Pt, Pt], u: number, v: number): Pt => {
  const [a, b, c, d] = q;
  const top: Pt = [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
  const bot: Pt = [d[0] + (c[0] - d[0]) * u, d[1] + (c[1] - d[1]) * u];
  return [top[0] + (bot[0] - top[0]) * v, top[1] + (bot[1] - top[1]) * v];
};

export const subQuad = (q: [Pt, Pt, Pt, Pt], u0: number, v0: number, u1: number, v1: number): Pt[] => [
  quadAt(q, u0, v0),
  quadAt(q, u1, v0),
  quadAt(q, u1, v1),
  quadAt(q, u0, v1),
];

// Rounded rectangle path.
export const rr = (x: number, y: number, w: number, h: number, r: number) =>
  `M${x + r},${y} H${x + w - r} Q${x + w},${y} ${x + w},${y + r} V${y + h - r} Q${x + w},${y + h} ${x + w - r},${y + h} H${x + r} Q${x},${y + h} ${x},${y + h - r} V${y + r} Q${x},${y} ${x + r},${y} Z`;

// An oblique box: front face is axis-aligned, depth goes along (ddx, ddy).
// Draws side (right) and top faces behind the front. Thick ink outlines.
export const Box: React.FC<{
  x: number;
  y: number;
  w: number;
  h: number;
  ddx: number;
  ddy: number;
  front?: string;
  side?: string;
  top?: string;
  r?: number;
  sw?: number;
  children?: React.ReactNode; // drawn on top of the front face
}> = ({ x, y, w, h, ddx, ddy, front = "#ffffff", side = INK, top = "#cfc6ff", r = 10, sw = 7, children }) => {
  const sidePts: Pt[] = [
    [x + w - r * 0.3, y + r * 0.3],
    [x + w + ddx, y + ddy],
    [x + w + ddx, y + h + ddy],
    [x + w - r * 0.3, y + h - r * 0.3],
  ];
  const topPts: Pt[] = [
    [x + r * 0.3, y + r * 0.2],
    [x + ddx, y + ddy],
    [x + w + ddx, y + ddy],
    [x + w - r * 0.3, y + r * 0.3],
  ];
  return (
    <g strokeLinejoin="round" strokeLinecap="round">
      <polygon points={pts(topPts)} fill={top} stroke={INK} strokeWidth={sw} />
      <polygon points={pts(sidePts)} fill={side} stroke={INK} strokeWidth={sw} />
      <path d={rr(x, y, w, h, r)} fill={front} stroke={INK} strokeWidth={sw} />
      {children}
    </g>
  );
};
