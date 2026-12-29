import React from "react";

// Diagonal hatch lines (the reference's drop-shadow texture).
export const HatchPattern: React.FC<{ id: string; color: string; gap?: number; width?: number; angle?: number; bg?: string }> = ({
  id,
  color,
  gap = 11,
  width = 4.5,
  angle = -45,
  bg,
}) => (
  <pattern id={id} patternUnits="userSpaceOnUse" width={gap} height={gap} patternTransform={`rotate(${angle})`}>
    {bg ? <rect width={gap} height={gap} fill={bg} /> : null}
    <rect x={0} y={0} width={width} height={gap} fill={color} />
  </pattern>
);

// Uniform halftone dots on a 45-degree grid.
export const DotPattern: React.FC<{ id: string; color: string; gap?: number; r?: number; bg?: string; angle?: number }> = ({
  id,
  color,
  gap = 16,
  r = 2.2,
  bg,
  angle = 0,
}) => (
  <pattern id={id} patternUnits="userSpaceOnUse" width={gap} height={gap} patternTransform={`rotate(${angle})`}>
    {bg ? <rect width={gap} height={gap} fill={bg} /> : null}
    <circle cx={gap / 4} cy={gap / 4} r={r} fill={color} />
    <circle cx={(gap * 3) / 4} cy={(gap * 3) / 4} r={r} fill={color} />
  </pattern>
);

// Halftone gradient: dot radius ramps from r0 (at y0) to r1 (at y0+span) along
// the pattern's y axis. The tile is one tall strip, so the ramp never repeats
// inside the span; outside it the dots keep the end radius (by padding).
export const HalftoneRamp: React.FC<{
  id: string;
  color: string;
  x0?: number;
  y0: number;
  span: number;
  gap?: number;
  r0: number;
  r1: number;
  angle?: number;
  curve?: number; // >1 keeps dots small longer
}> = ({ id, color, x0 = 0, y0, span, gap = 12, r0, r1, angle = 0, curve = 1 }) => {
  const pad = 2000;
  const total = span + pad * 2;
  const rows = Math.ceil(total / (gap / 2));
  const dots: React.ReactNode[] = [];
  for (let k = 0; k < rows; k++) {
    const y = k * (gap / 2) + gap / 4;
    const t = Math.min(1, Math.max(0, (y - pad) / span));
    const r = r0 + (r1 - r0) * Math.pow(t, curve);
    if (r <= 0.05) continue;
    const cx = k % 2 === 0 ? gap / 4 : (gap * 3) / 4;
    dots.push(<circle key={k} cx={cx} cy={y} r={r} fill={color} />);
  }
  return (
    <pattern
      id={id}
      patternUnits="userSpaceOnUse"
      x={x0}
      y={y0 - pad}
      width={gap}
      height={total}
      patternTransform={angle ? `rotate(${angle} ${x0} ${y0})` : undefined}
    >
      {dots}
    </pattern>
  );
};

// Radial halftone: dots grow from r0 at the centre to r1 at radius R. Drawn
// as real circles (no pattern), clipped by the caller if needed.
export const RadialHalftone: React.FC<{
  cx: number;
  cy: number;
  R: number;
  r0: number;
  r1: number;
  gap?: number;
  color: string;
  inner?: number; // fraction of R with no dots
}> = ({ cx, cy, R, r0, r1, gap = 14, color, inner = 0 }) => {
  const out: React.ReactNode[] = [];
  const n = Math.ceil(R / gap) + 1;
  for (let j = -n; j <= n; j++) {
    for (let i = -n; i <= n; i++) {
      const x = cx + i * gap + (j % 2 ? gap / 2 : 0);
      const y = cy + j * gap * 0.866;
      const d = Math.hypot(x - cx, y - cy) / R;
      if (d > 1 || d < inner) continue;
      const t = (d - inner) / (1 - inner);
      const r = r0 + (r1 - r0) * t;
      if (r < 0.2) continue;
      out.push(<circle key={`${i}_${j}`} cx={x} cy={y} r={r} fill={color} />);
    }
  }
  return <g>{out}</g>;
};
