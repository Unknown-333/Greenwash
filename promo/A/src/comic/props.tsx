import React from "react";
import { useSvgId } from "../lib/util";
import { INK, Pt, pts, rr } from "./iso";

// ---------- pixel pointing hand (classic cursor, redrawn) ----------
const HAND = [
  "......kk...........",
  ".....kwwk..........",
  ".....kwwk..........",
  ".....kwwk..........",
  ".....kwwk..........",
  ".....kwwkkk........",
  ".....kwwkwwkkk.....",
  ".....kwwkwwkwwkk...",
  "..kk.kwwkwwkwwkwk..",
  ".kwwkkwwwwwwwwkwgk.",
  ".kwwwkwwwwwwwwwwgk.",
  "..kwwwwwwwwwwwwwgk.",
  "..kwwwwwwwwwwwwggk.",
  "...kwwwwwwwwwwwgk..",
  "...kwwwwwwwwwwwgk..",
  "....kwwwwwwwwwggk..",
  "....kwwwwwwwwwgk...",
  "....kkkkkkkkkkkk...",
  "....koooooooooek...",
  "....koooooooooek...",
  "....kkkkkkkkkkkk...",
];
const HAND_COL: Record<string, string> = { k: INK, w: "#ffffff", g: "#c7bdf7", o: "#ff6a1a", e: "#c2410c", b: "#2f6bff" };

export const PixelHand: React.FC<{ px?: number; cuff?: string; depth?: number }> = ({ px = 8, cuff, depth = 2 }) => {
  const cells: React.ReactNode[] = [];
  const back: React.ReactNode[] = [];
  HAND.forEach((row, y) =>
    [...row].forEach((c, x) => {
      if (c === ".") return;
      let fill = HAND_COL[c];
      if (cuff && c === "o") fill = cuff;
      cells.push(<rect key={`${x}_${y}`} x={x * px} y={y * px} width={px + 0.6} height={px + 0.6} fill={fill} />);
      back.push(<rect key={`b${x}_${y}`} x={(x + depth) * px} y={(y + depth * 0.5) * px} width={px + 0.6} height={px + 0.6} fill={INK} />);
    }),
  );
  // origin = fingertip
  return (
    <g transform={`translate(${-6.5 * px} 0)`} shapeRendering="crispEdges">
      {back}
      {cells}
    </g>
  );
};

// ---------- bug: chunky beetle with thick outline ----------
export const Bug: React.FC<{ color?: string; size?: number; leg?: number }> = ({ color = "#ff3b4a", size = 1, leg = 0 }) => {
  const id = useSvgId("bug");
  const sw = 7;
  const l = (side: number, i: number) => {
    const y = -18 + i * 20;
    const wig = Math.sin(leg + i * 2 + (side > 0 ? 1 : 0)) * 6;
    return <path key={`${side}${i}`} d={`M${side * 30},${y} l${side * 26},${-8 + wig} l${side * 14},${14}`} fill="none" stroke={INK} strokeWidth={8} strokeLinecap="round" strokeLinejoin="round" />;
  };
  return (
    <g transform={`scale(${size})`}>
      <defs>
        <linearGradient id={`${id}g`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#ff7480" />
          <stop offset="0.55" stopColor={color} />
          <stop offset="1" stopColor="#b3122a" />
        </linearGradient>
      </defs>
      {[0, 1, 2].map((i) => l(-1, i))}
      {[0, 1, 2].map((i) => l(1, i))}
      {/* antennae */}
      <path d="M-12,-62 q-10,-26 -30,-30" fill="none" stroke={INK} strokeWidth={7} strokeLinecap="round" />
      <path d="M12,-62 q10,-26 30,-30" fill="none" stroke={INK} strokeWidth={7} strokeLinecap="round" />
      {/* head */}
      <ellipse cx={0} cy={-50} rx={26} ry={20} fill={INK} />
      <ellipse cx={-9} cy={-52} rx={5} ry={7} fill="#fff" />
      <ellipse cx={9} cy={-52} rx={5} ry={7} fill="#fff" />
      {/* shell */}
      <ellipse cx={0} cy={6} rx={42} ry={52} fill={`url(#${id}g)`} stroke={INK} strokeWidth={sw} />
      <path d="M0,-44 L0,56" stroke={INK} strokeWidth={6} />
      <circle cx={-18} cy={-6} r={8} fill={INK} />
      <circle cx={20} cy={14} r={9} fill={INK} />
      <circle cx={-14} cy={30} r={6} fill={INK} />
      <path d="M-30,-20 q4,-18 20,-24" fill="none" stroke="#fff" strokeWidth={7} strokeLinecap="round" opacity={0.85} />
    </g>
  );
};

// ---------- red error tile (2.5D, black side) ----------
export const ErrorTile: React.FC<{ w?: number; h?: number; label?: string; color?: string }> = ({ w = 150, h = 110, label = "✕", color = "#ff3b4a" }) => {
  const sw = 7;
  const d: Pt = [22, -16];
  const side: Pt[] = [
    [w / 2, -h / 2],
    [w / 2 + d[0], -h / 2 + d[1]],
    [w / 2 + d[0], h / 2 + d[1]],
    [w / 2, h / 2],
  ];
  const top: Pt[] = [
    [-w / 2, -h / 2],
    [-w / 2 + d[0], -h / 2 + d[1]],
    [w / 2 + d[0], -h / 2 + d[1]],
    [w / 2, -h / 2],
  ];
  return (
    <g strokeLinejoin="round">
      <polygon points={pts(top)} fill="#ff9aa3" stroke={INK} strokeWidth={sw} />
      <polygon points={pts(side)} fill={INK} stroke={INK} strokeWidth={sw} />
      <path d={rr(-w / 2, -h / 2, w, h, 12)} fill={color} stroke={INK} strokeWidth={sw} />
      <rect x={-w / 2 + 12} y={-h / 2 + 12} width={w - 24} height={16} rx={4} fill="#b3122a" />
      <circle cx={-w / 2 + 22} cy={-h / 2 + 20} r={4} fill="#fff" />
      <circle cx={-w / 2 + 36} cy={-h / 2 + 20} r={4} fill="#fff" />
      {label === "✕" ? (
        <g stroke="#fff" strokeWidth={14} strokeLinecap="round">
          <path d={`M${-18},${-6} L${18},${30}`} />
          <path d={`M${18},${-6} L${-18},${30}`} />
        </g>
      ) : (
        <text x={0} y={h / 2 - 22} fontFamily="Anton" fontSize={h * 0.48} textAnchor="middle" fill="#fff">
          {label}
        </text>
      )}
    </g>
  );
};

// ---------- lightning bolt ----------
export const Bolt: React.FC<{ color?: string; side?: string; s?: number }> = ({ color = "#ff6a1a", side = INK, s = 1 }) => {
  const p: Pt[] = [
    [10, -70],
    [-34, 6],
    [-4, 6],
    [-18, 70],
    [34, -14],
    [4, -14],
    [22, -70],
  ];
  const back = p.map(([x, y]) => [x + 10, y + 6] as Pt);
  return (
    <g transform={`scale(${s})`} strokeLinejoin="round">
      <polygon points={pts(back)} fill={side} stroke={INK} strokeWidth={7} />
      <polygon points={pts(p)} fill={color} stroke={INK} strokeWidth={7} />
    </g>
  );
};

// ---------- small 2.5D cube ----------
export const Cube: React.FC<{ s?: number; color?: string; top?: string }> = ({ s = 24, color = "#1fd1a5", top = "#9af5dc" }) => {
  const d = s * 0.45;
  return (
    <g strokeLinejoin="round">
      <polygon points={pts([[-s / 2, -s / 2], [-s / 2 + d, -s / 2 - d * 0.7], [s / 2 + d, -s / 2 - d * 0.7], [s / 2, -s / 2]])} fill={top} stroke={INK} strokeWidth={4} />
      <polygon points={pts([[s / 2, -s / 2], [s / 2 + d, -s / 2 - d * 0.7], [s / 2 + d, s / 2 - d * 0.7], [s / 2, s / 2]])} fill={INK} stroke={INK} strokeWidth={4} />
      <rect x={-s / 2} y={-s / 2} width={s} height={s} fill={color} stroke={INK} strokeWidth={4} />
    </g>
  );
};

// ---------- test-file card (FAIL) small floating chip ----------
export const FailChip: React.FC<{ text?: string }> = ({ text = "FAIL" }) => {
  const w = 190;
  const h = 76;
  return (
    <g strokeLinejoin="round">
      <path d={rr(-w / 2 + 14, -h / 2 + 10, w, h, 38)} fill={INK} />
      <path d={rr(-w / 2, -h / 2, w, h, 38)} fill="#fff" stroke={INK} strokeWidth={7} />
      <circle cx={-w / 2 + 38} cy={0} r={22} fill="#ff3b4a" stroke={INK} strokeWidth={5} />
      <g stroke="#fff" strokeWidth={7} strokeLinecap="round">
        <path d={`M${-w / 2 + 29},-9 l18,18`} />
        <path d={`M${-w / 2 + 47},-9 l-18,18`} />
      </g>
      <text x={22} y={17} fontFamily="Anton" fontSize={50} textAnchor="middle" fill={INK}>
        {text}
      </text>
    </g>
  );
};

// ---------- hatched cast shadow of arbitrary children ----------
export const HatchShadow: React.FC<{ dx: number; dy: number; color: string; gap?: number; width?: number; children: React.ReactNode }> = ({
  dx,
  dy,
  color,
  gap = 12,
  width = 4.5,
  children,
}) => {
  const id = useSvgId("hs");
  return (
    <g>
      <defs>
        <pattern id={`${id}p`} patternUnits="userSpaceOnUse" width={gap} height={gap} patternTransform="rotate(-45)">
          <rect width={width} height={gap} fill={color} />
        </pattern>
        <filter id={`${id}w`} x="-50%" y="-50%" width="200%" height="200%">
          <feColorMatrix type="matrix" values="0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 1 0" />
        </filter>
        <mask id={`${id}m`} maskUnits="userSpaceOnUse" x={-4000} y={-4000} width={10000} height={10000}>
          <g transform={`translate(${dx} ${dy})`} filter={`url(#${id}w)`}>
            {children}
          </g>
        </mask>
      </defs>
      <rect x={-4000} y={-4000} width={10000} height={10000} fill={`url(#${id}p)`} mask={`url(#${id}m)`} />
    </g>
  );
};
