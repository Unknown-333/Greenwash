import React, { useMemo } from "react";
import { useSvgId } from "../lib/util";
import { BX, BY, H, PH, W, bodyPath, makeFibres, makePores, padPath } from "./shape";

export type Mood = "smile" | "grin" | "shock" | "worry" | "determined" | "sly";

type Props = {
  env?: string; // rim light colour from the world
  squash?: number; // >0 squash, <0 stretch
  look?: [number, number];
  blink?: number;
  shadow?: boolean;
  tilt?: number;
  outline?: boolean;
  mood?: Mood;
  arms?: [number, number] | null; // degrees from straight down, outward positive (left, right)
};

const INK = "#2a1606";

const Mouth: React.FC<{ mood: Mood; y: number }> = ({ mood, y }) => {
  const s = { fill: "none", stroke: INK, strokeWidth: 8, strokeLinecap: "round" as const, strokeLinejoin: "round" as const };
  if (mood === "grin")
    return (
      <g transform={`translate(0 ${y}) scale(0.82)`}>
        <path d="M-40,-8 Q0,-2 40,-8 Q36,40 0,42 Q-36,40 -40,-8Z" fill="#5a1606" stroke={INK} strokeWidth={6} strokeLinejoin="round" />
        <path d="M-34,-5 Q0,0 34,-5 L32,6 Q0,10 -32,6Z" fill="#fff" />
        <ellipse cx={4} cy={30} rx={20} ry={10} fill="#ff6b7a" />
      </g>
    );
  if (mood === "shock")
    return <ellipse cx={0} cy={y + 8} rx={17} ry={23} fill="#5a1606" stroke={INK} strokeWidth={6} />;
  if (mood === "worry") return <path d={`M-30,${y + 8} q7.5,-10 15,0 q7.5,10 15,0 q7.5,-10 15,0 q7.5,10 15,0`} {...s} />;
  if (mood === "determined") return <path d={`M-26,${y + 6} Q0,${y - 2} 26,${y + 6}`} {...s} />;
  if (mood === "sly") return <path d={`M-28,${y + 2} Q4,${y + 18} 30,${y - 8}`} {...s} />;
  return <path d={`M-30,${y - 4} Q0,${y + 28} 30,${y - 4}`} {...s} />;
};

const Brows: React.FC<{ mood: Mood; y: number; lx: number }> = ({ mood, y, lx }) => {
  const tilt: Record<Mood, [number, number, number]> = {
    smile: [0, 0, 0], grin: [0, 0, -4], shock: [-8, 8, -14], worry: [-16, 16, -2], determined: [18, -18, 4], sly: [10, -4, 0],
  };
  const [a, b, dy] = tilt[mood];
  if (mood === "smile" || mood === "grin") return null;
  return (
    <g stroke={INK} strokeWidth={8} strokeLinecap="round">
      <line x1={-64 + lx} y1={y + dy} x2={-30 + lx} y2={y + dy} transform={`rotate(${a} ${-47 + lx} ${y + dy})`} />
      <line x1={30 + lx} y1={y + dy + (mood === "sly" ? -8 : 0)} x2={64 + lx} y2={y + dy + (mood === "sly" ? -8 : 0)} transform={`rotate(${b} ${47 + lx} ${y + dy})`} />
    </g>
  );
};

// Where a hand ends up (sponge-local coords, before squash/tilt), for props held in a hand.
export const spongeHand = (side: -1 | 1, deg: number): [number, number] => {
  const a = (deg * Math.PI) / 180;
  return [side * (W / 2 - 8) + side * Math.sin(a) * 86, -78 + Math.cos(a) * 86];
};

const Arm: React.FC<{ side: -1 | 1; deg: number; id: string }> = ({ side, deg, id }) => {
  const sx = side * (W / 2 - 8);
  const sy = -78;
  const a = (deg * Math.PI) / 180;
  const dir = [side * Math.sin(a), Math.cos(a)];
  const ex = sx + dir[0] * 44 + side * 6;
  const ey = sy + dir[1] * 44;
  const hx = sx + dir[0] * 86;
  const hy = sy + dir[1] * 86;
  const d = `M${sx},${sy} Q${ex},${ey} ${hx},${hy}`;
  return (
    <g>
      <path d={d} fill="none" stroke={INK} strokeWidth={30} strokeLinecap="round" />
      <path d={d} fill="none" stroke={`url(#${id}arm)`} strokeWidth={18} strokeLinecap="round" />
      <circle cx={hx} cy={hy} r={23} fill={`url(#${id}arm)`} stroke={INK} strokeWidth={6} />
      <circle cx={hx + side * 14 - dir[1] * side * 6} cy={hy - 12} r={10} fill="#ffd34a" stroke={INK} strokeWidth={5} />
      <circle cx={hx - 6} cy={hy - 8} r={7} fill="#fff6c4" opacity={0.7} />
    </g>
  );
};

// Wash, the mascot: a wobbly kitchen sponge with a rough green scouring pad,
// deep pores, pill eyes, a mouth and stubby arms. Origin = bottom centre, ~250 px tall.
export const Sponge: React.FC<Props> = ({ env = "#8f6bff", squash = 0, look = [0, 0], blink = 0, shadow = true, tilt = 0, outline = true, mood = "smile", arms = [28, 28] }) => {
  const id = useSvgId("sp");
  const body = useMemo(() => bodyPath(7), []);
  const pad = useMemo(() => padPath(3), []);
  const pores = useMemo(() => makePores(404), []);
  const fibres = useMemo(() => makeFibres(9), []);
  const sx = 1 + squash * 0.22;
  const sy = 1 - squash * 0.25;
  const eyeY = -102;
  const eh = 64 * (1 - blink * 0.9);
  const ew = 32;
  const lx = look[0] * 14;
  const ly = look[1] * 8;
  return (
    <g>
      <defs>
        <linearGradient id={`${id}b`} x1="0" y1="0" x2="0.25" y2="1">
          <stop offset="0" stopColor="#ffe45e" />
          <stop offset="0.55" stopColor="#ffc22a" />
          <stop offset="1" stopColor="#ee8f10" />
        </linearGradient>
        <linearGradient id={`${id}arm`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#ffe45e" />
          <stop offset="1" stopColor="#f2a21a" />
        </linearGradient>
        <linearGradient id={`${id}p`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#3fcf6a" />
          <stop offset="1" stopColor="#0f6a32" />
        </linearGradient>
        <clipPath id={`${id}cb`}><path d={body} /></clipPath>
        <clipPath id={`${id}cp`}><path d={pad} /></clipPath>
        <filter id={`${id}f6`} x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="7" /></filter>
        <filter id={`${id}f14`} x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="14" /></filter>
      </defs>
      {shadow ? <ellipse cx={0} cy={4} rx={W * 0.56 * sx} ry={22} fill="#000" opacity={0.42} filter={`url(#${id}f6)`} /> : null}
      <g transform={`rotate(${tilt}) scale(${sx} ${sy})`}>
        {arms ? <><Arm side={-1} deg={arms[0]} id={id} /><Arm side={1} deg={arms[1]} id={id} /></> : null}
        {outline ? <g fill={INK} stroke={INK} strokeWidth={14} strokeLinejoin="round"><path d={body} /><path d={pad} /></g> : null}
        <path d={body} fill={`url(#${id}b)`} />
        <g clipPath={`url(#${id}cb)`}>
          <path d={body} fill="none" stroke="#b65a04" strokeWidth={60} opacity={0.55} filter={`url(#${id}f14)`} />
          <path d={body} fill="none" stroke={env} strokeWidth={26} opacity={0.5} filter={`url(#${id}f14)`} transform="translate(-14 10)" />
          <ellipse cx={-70} cy={-130} rx={120} ry={50} fill="#fff6c8" opacity={0.35} filter={`url(#${id}f14)`} />
          {pores.map((p, i) => (
            <g key={i} transform={`rotate(${p.a.toFixed(1)} ${p.x.toFixed(1)} ${p.y.toFixed(1)})`}>
              <ellipse cx={p.x} cy={p.y + p.ry * 0.45} rx={p.rx * 1.12} ry={p.ry * 0.9} fill="#fff0a8" opacity={0.75} />
              <ellipse cx={p.x} cy={p.y} rx={p.rx} ry={p.ry} fill="#b8670a" />
              <ellipse cx={p.x} cy={p.y - p.ry * 0.25} rx={p.rx * 0.75} ry={p.ry * 0.68} fill="#6e3304" />
              <ellipse cx={p.x - p.rx * 0.1} cy={p.y - p.ry * 0.38} rx={p.rx * 0.4} ry={p.ry * 0.36} fill="#3c1a02" />
            </g>
          ))}
          <rect x={BX} y={BY} width={W} height={60} fill="#8a4204" opacity={0.6} filter={`url(#${id}f6)`} />
        </g>
        <path d={pad} fill={`url(#${id}p)`} />
        <g clipPath={`url(#${id}cp)`}>
          {fibres.map((f, i) => (
            <path key={i} d={f.d} fill="none" stroke={f.c > 0.7 ? "#b5ffc6" : f.c > 0.35 ? "#0a5527" : "#26a650"} strokeWidth={f.w} strokeLinecap="round" opacity={0.85} />
          ))}
          <path d={pad} fill="none" stroke="#063d1a" strokeWidth={22} opacity={0.5} filter={`url(#${id}f6)`} />
          <path d={pad} fill="none" stroke={env} strokeWidth={14} opacity={0.35} filter={`url(#${id}f6)`} transform="translate(-8 6)" />
        </g>
        <Brows mood={mood} y={eyeY - 44 + ly} lx={lx} />
        {[-46, 46].map((ex, i) => (
          <g key={i}>
            <rect x={ex + lx - ew / 2 - 4} y={eyeY + ly - eh / 2 - 4} width={ew + 8} height={eh + 8} rx={(ew + 8) / 2} fill={INK} opacity={0.85} />
            <rect x={ex + lx - ew / 2} y={eyeY + ly - eh / 2} width={ew} height={eh} rx={ew / 2} fill="#fff" />
            <rect x={ex + lx - ew / 2 + 5} y={eyeY + ly + eh / 2 - 16} width={ew - 10} height={9} rx={4.5} fill="#d9deff" />
          </g>
        ))}
        <Mouth mood={mood} y={-48 + ly * 0.5} />
      </g>
    </g>
  );
};
