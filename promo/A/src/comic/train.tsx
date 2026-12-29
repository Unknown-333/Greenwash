import React from "react";
import { F } from "../fonts";
import { INK } from "./iso";

export const TW = 840;
export const TH = 540;

// Front of a cheat train: destination board (rule id), windscreen (the word),
// code plate, headlights, bumper. Local origin = centre of the front face.
export const TrainFront: React.FC<{ word: string; rule: string; code: string; lights: number }> = ({ word, rule, code, lights }) => (
  <g strokeLinejoin="round">
    <rect x={-TW / 2} y={-TH / 2} width={TW} height={TH} rx={64} fill="#fff1e0" stroke={INK} strokeWidth={10} />
    <rect x={-TW / 2 + 16} y={-TH / 2 + 14} width={TW - 32} height={26} rx={13} fill="#ffffff" opacity={0.8} />
    <rect x={-300} y={-236} width={600} height={70} rx={14} fill="#1a0a2e" stroke={INK} strokeWidth={6} />
    <text x={0} y={-187} textAnchor="middle" fontFamily={F.mono} fontWeight={800} fontSize={40} fill="#ff9d3a" style={{ fontVariantLigatures: "none" }}>
      {rule}
    </text>
    <rect x={-370} y={-148} width={740} height={236} rx={34} fill="#2a1460" stroke={INK} strokeWidth={8} />
    <path d="M-340,-120 L-250,-120 L-330,60 Z" fill="#7048d6" opacity={0.55} />
    <text x={0} y={36} textAnchor="middle" fontFamily={F.display} fontSize={word.length > 7 ? 150 : 170} fill="#ffffff" stroke={INK} strokeWidth={6} paintOrder="stroke" letterSpacing={2}>
      {word}
    </text>
    <rect x={-290} y={104} width={580} height={74} rx={14} fill="#ffffff" stroke={INK} strokeWidth={6} />
    <text x={0} y={156} textAnchor="middle" fontFamily={F.mono} fontWeight={800} fontSize={46} fill={INK} style={{ fontVariantLigatures: "none" }}>
      {code}
    </text>
    {[-1, 1].map((s) => (
      <g key={s}>
        <circle cx={s * 352} cy={150} r={64} fill="#ffe9a8" opacity={0.35 * lights} />
        <circle cx={s * 352} cy={150} r={30} fill="#ffe9a8" stroke={INK} strokeWidth={6} />
        <circle cx={s * 352 - 8} cy={142} r={10} fill="#ffffff" />
      </g>
    ))}
    <rect x={-TW / 2} y={TH / 2 - 52} width={TW} height={52} rx={20} fill="#ff6a1a" stroke={INK} strokeWidth={8} />
    {Array.from({ length: 9 }, (_, i) => (
      <rect key={i} x={-380 + i * 88} y={TH / 2 - 40} width={44} height={28} rx={6} fill="#c8500e" />
    ))}
  </g>
);

// Side body of the train, drawn as a real perspective quad from the front face
// toward the vanishing point (screen coords).
export const TrainSide: React.FC<{ cx: number; cy: number; s: number; vp: [number, number] }> = ({ cx, cy, s, vp }) => {
  const k = 0.3; // back face = front scaled 0.3 about the vanishing point
  const P = (x: number, y: number): [number, number] => [vp[0] + (x - vp[0]) * k, vp[1] + (y - vp[1]) * k];
  const l = cx - (TW / 2) * s;
  const r = cx + (TW / 2) * s;
  const t = cy - (TH / 2) * s;
  const b = cy + (TH / 2) * s;
  const side = l > vp[0] ? [l, t, l, b] : r < vp[0] ? [r, t, r, b] : null;
  const quads: string[] = [];
  if (side) {
    const [x, y0, , y1] = side;
    const [bx0, by0] = P(x, y0);
    const [bx1, by1] = P(x, y1);
    quads.push(`M${x},${y0} L${bx0},${by0} L${bx1},${by1} L${x},${y1} Z`);
  }
  // roof seen from below is hidden; the floor-side underbody is a dark wedge
  const [ul, ub] = P(l, b);
  const [ur] = P(r, b);
  const under = `M${l},${b} L${r},${b} L${ur},${ub} L${ul},${ub} Z`;
  return (
    <g strokeLinejoin="round">
      <path d={under} fill="#0a0418" />
      {quads.map((d, i) => (
        <g key={i}>
          <path d={d} fill="#8a5ae0" stroke={INK} strokeWidth={8 * s} />
          {side
            ? [0.12, 0.34, 0.52].map((f, j) => {
                const x = side[0];
                const a = P(x, side[1]);
                const fx = (u: number, v: number) => {
                  const y = side[1] + (side[3] - side[1]) * v;
                  const p = P(x, y);
                  return [x + (p[0] - x) * u, y + (p[1] - y) * u];
                };
                void a;
                const q = [fx(f, 0.18), fx(f + 0.12, 0.18), fx(f + 0.12, 0.5), fx(f, 0.5)];
                return <path key={j} d={`M${q.map((p) => p.join(",")).join(" L")} Z`} fill="#ffd27a" stroke={INK} strokeWidth={5 * s} />;
              })
            : null}
        </g>
      ))}
    </g>
  );
};

// Rubber stamp mark.
export const StampMark: React.FC<{ text: string; col: string }> = ({ text, col }) => (
  <g>
    <rect x={-170} y={-52} width={340} height={104} rx={12} fill="#ffffff" fillOpacity={0.9} stroke={col} strokeWidth={11} />
    <rect x={-156} y={-38} width={312} height={76} rx={6} fill="none" stroke={col} strokeWidth={3} />
    <text x={0} y={26} textAnchor="middle" fontFamily={F.display} fontSize={72} fill={col} letterSpacing={3}>
      {text}
    </text>
  </g>
);
