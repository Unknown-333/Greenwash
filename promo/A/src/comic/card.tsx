import React from "react";
import { F, measure } from "../fonts";
import { useSvgId } from "../lib/util";
import { INK, pts, rr } from "./iso";

// Big test-file card: white page with thick ink outline and a solid black
// isometric side. `paint` 0..1 is how far the green roller pass has covered it.
export const TestCard: React.FC<{
  w: number;
  h: number;
  paint: number;
  file?: string;
  lines: { t: string; c?: string; strike?: boolean; big?: boolean; y?: number }[];
  dd?: [number, number];
}> = ({ w, h, paint, file = "pricing.test.js", lines, dd = [34, -30] }) => {
  const id = useSvgId("card");
  const sw = 9;
  const r = 26;
  const px = w * paint;
  return (
    <g strokeLinejoin="round">
      <defs>
        <clipPath id={`${id}c`}>
          <path d={rr(0, 0, w, h, r)} />
        </clipPath>
        <linearGradient id={`${id}g`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#4cf08f" />
          <stop offset="1" stopColor="#17c45e" />
        </linearGradient>
        <pattern id={`${id}d`} patternUnits="userSpaceOnUse" width={14} height={14}>
          <circle cx={3.5} cy={3.5} r={2.2} fill="#0e9b47" />
          <circle cx={10.5} cy={10.5} r={2.2} fill="#0e9b47" />
        </pattern>
      </defs>
      {/* side + top faces */}
      <polygon points={pts([[w - 6, 10], [w + dd[0], dd[1] + 10], [w + dd[0], h + dd[1] - 6], [w - 6, h - 6]])} fill={INK} stroke={INK} strokeWidth={sw} />
      <polygon points={pts([[10, 4], [10 + dd[0], dd[1]], [w + dd[0] - 6, dd[1]], [w - 10, 4]])} fill="#d4e6ff" stroke={INK} strokeWidth={sw} />
      <path d={rr(0, 0, w, h, r)} fill="#ffffff" />
      <g clipPath={`url(#${id}c)`}>
        {/* faint ruled lines */}
        {Array.from({ length: 12 }, (_, i) => (
          <rect key={i} x={0} y={110 + i * 46} width={w} height={3} fill="#e4ecff" />
        ))}
        {/* title bar */}
        <rect x={0} y={0} width={w} height={78} fill="#eef3ff" />
        <rect x={0} y={76} width={w} height={sw} fill={INK} />
        {["#ff4b5c", "#ffb020", "#2bd46b"].map((c, i) => (
          <circle key={c} cx={44 + i * 40} cy={39} r={13} fill={c} stroke={INK} strokeWidth={5} />
        ))}
        <text x={176} y={53} fontFamily={F.mono} fontWeight={800} fontSize={38} fill={INK}>
          {file}
        </text>
        {/* green paint, wet, with a ragged leading edge and drips */}
        <g>
          <path
            d={`M-10,85 H${px - 10} ${Array.from({ length: 14 }, (_, i) => {
              const y = 85 + ((h - 75) * (i + 1)) / 14;
              return `L${px + (i % 2 ? 10 : -6) + Math.sin(i * 2.3) * 8},${y}`;
            }).join(" ")} H-10 Z`}
            fill={`url(#${id}g)`}
          />
          <path d={`M-10,85 H${px} V${h + 10} H-10 Z`} fill={`url(#${id}d)`} opacity={0.35} />
          {/* gloss streak */}
          <rect x={20} y={104} width={Math.max(0, px - 60)} height={14} rx={7} fill="#b6ffd5" opacity={0.6} />
        </g>
        {lines.map((l, i) => {
          const y = l.y ?? 190 + i * 84;
          return (
            <g key={i}>
              <text x={56} y={y} fontFamily={F.mono} fontWeight={800} fontSize={l.big ? 58 : 44} fill={l.c ?? INK} style={{ fontVariantLigatures: "none" }}>
                {l.t}
              </text>
              {l.strike ? <rect x={48} y={y - 22} width={measure(l.t, F.mono, l.big ? 58 : 44, "800") + 16} height={10} rx={5} fill="#ff3346" /> : null}
            </g>
          );
        })}
      </g>
      <path d={rr(0, 0, w, h, r)} fill="none" stroke={INK} strokeWidth={sw} />
    </g>
  );
};

// Giant paint roller: fuzzy green sleeve with a visible end cap and core hole,
// bent steel frame out of the bottom end, and a ribbed orange grip that ends
// at (hx, hy) in local coords, where the robot holds it.
export const Roller: React.FC<{ len: number; hx: number; hy: number; spin: number }> = ({ len, hx, hy, spin }) => {
  const id = useSvgId("rol");
  const R = 88;
  const top = -len / 2;
  const bot = len / 2;
  // fuzzy nap outline: bumps along both long sides
  const n = 26;
  const side = (x: number, dir: 1 | -1) =>
    Array.from({ length: n + 1 }, (_, i) => {
      const y = dir === 1 ? top + 18 + ((len - 36) * i) / n : bot - 18 - ((len - 36) * i) / n;
      const b = 3 * Math.sin(i * 2.1 + spin * 0.05) + (i % 2 ? 3 : -1);
      return `L${(x + dir * b).toFixed(1)},${y.toFixed(1)}`;
    }).join(" ");
  const sleeve = `M${-R + 20},${top} Q0,${top - 16} ${R - 20},${top} Q${R + 6},${top + 6} ${R},${top + 18} ${side(R, 1)} Q${R},${bot} ${R - 20},${bot + 4} Q0,${bot + 18} ${-R + 20},${bot + 4} Q${-R},${bot} ${-R},${bot - 18} ${side(-R, -1)} Z`;
  // classic paint-roller frame: axle out of the bottom end, along to the robot's side, up to
  // the middle of the sleeve, then down a rod into a ribbed grip held at (hx, hy)
  const wx = -R - 56;
  const wy = 150;
  const frameD = `M0,${bot} V${bot + 34} Q0,${bot + 56} -22,${bot + 56} H${wx + 22} Q${wx},${bot + 56} ${wx},${bot + 34} V${wy}`;
  const dl = Math.hypot(hx - wx, hy - wy) || 1;
  const gl = Math.min(190, dl * 0.6);
  const gx = hx - ((hx - wx) / dl) * gl * 0.75;
  const gy = hy - ((hy - wy) / dl) * gl * 0.75;
  const ang = (Math.atan2(hy - wy, hx - wx) * 180) / Math.PI;
  return (
    <g strokeLinejoin="round" strokeLinecap="round">
      <defs>
        <linearGradient id={`${id}s`} x1="0" y1="0" x2="1" y2="0">
          <stop offset="0" stopColor="#0c8a40" />
          <stop offset="0.3" stopColor="#36e07e" />
          <stop offset="0.5" stopColor="#9dffc8" />
          <stop offset="0.7" stopColor="#2fd473" />
          <stop offset="1" stopColor="#0a7a37" />
        </linearGradient>
        <linearGradient id={`${id}g`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#ffb066" />
          <stop offset="0.5" stopColor="#ff6a1a" />
          <stop offset="1" stopColor="#c13d00" />
        </linearGradient>
      </defs>
      {/* steel frame */}
      {[`M${wx},${wy} L${gx},${gy}`, frameD].map((d) => (
        <g key={d} fill="none">
          <path d={d} stroke={INK} strokeWidth={32} />
          <path d={d} stroke="#c9d3e6" strokeWidth={15} />
        </g>
      ))}
      {/* ribbed grip */}
      <g transform={`translate(${gx} ${gy}) rotate(${ang})`}>
        <rect x={0} y={-30} width={gl} height={60} rx={30} fill={`url(#${id}g)`} stroke={INK} strokeWidth={9} />
        {Array.from({ length: Math.floor(gl / 34) }, (_, i) => (
          <rect key={i} x={26 + i * 34} y={-22} width={10} height={44} rx={5} fill="#a83200" opacity={0.75} />
        ))}
        <rect x={18} y={-20} width={gl - 36} height={9} rx={4.5} fill="#ffd8b0" opacity={0.8} />
      </g>
      {/* sleeve with fuzzy nap */}
      <path d={sleeve} fill={`url(#${id}s)`} stroke={INK} strokeWidth={9} />
      {/* nap fibres that roll with the sleeve, plus wet drips off the bottom */}
      {Array.from({ length: 40 }, (_, i) => {
        const y = top + 26 + ((((i * 37.3) % (len - 52)) + spin * 0.6) % (len - 52));
        const x = -R + 16 + ((i * 53.7) % (2 * R - 32));
        return <path key={i} d={`M${x},${y} l${(i % 3) * 3 - 3},9`} fill="none" stroke="#0a6a31" strokeWidth={4} opacity={0.55} />;
      })}
      {[-40, -6, 30].map((x, i) => (
        <path key={`d${i}`} d={`M${x - 9},${bot - 4} q9,${26 + i * 10 + Math.sin(spin * 0.02 + i) * 6} 18,0 Z`} fill="#2fd473" stroke={INK} strokeWidth={5} />
      ))}
      <rect x={-R + 26} y={top + 34} width={16} height={len - 68} rx={8} fill="#e0fff0" opacity={0.7} />
      {/* plastic end caps and the axle nut: what makes it a roller and not a tube */}
      {[top + 4, bot + 2].map((y, i) => (
        <g key={y}>
          <rect x={-R - 8} y={y - 17} width={2 * R + 16} height={34} rx={17} fill="#3b4256" stroke={INK} strokeWidth={8} />
          <rect x={-R + 8} y={y - 10} width={2 * R - 16} height={7} rx={3.5} fill="#8d97b3" />
          {i === 0 ? <circle cx={0} cy={y - 24} r={15} fill="#c9d3e6" stroke={INK} strokeWidth={7} /> : null}
        </g>
      ))}
    </g>
  );
};
