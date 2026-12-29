import React, { createContext, useContext, useMemo } from 'react';
import { random } from 'remotion';
import { Face, MOODS, Mood } from './Face';

// "Wash": a soft-3D glossy yellow sponge with two white pill eyes.
// Drawn in SVG: a rounded-cube body (superellipse), layered light, pores that are holes
// (dark wall up-left, lit wall down-right), a broad soft specular and a floating contact shadow.

const A = 94; // half width in view units
const B = 84; // half height
const N = 3.4; // superellipse exponent: higher is more cube-like

const bodyPath = (() => {
  const pts: string[] = [];
  const steps = 160;
  for (let i = 0; i < steps; i++) {
    const t = (i / steps) * Math.PI * 2;
    const c = Math.cos(t);
    const s = Math.sin(t);
    const x = A * Math.sign(c) * Math.pow(Math.abs(c), 2 / N);
    const y = B * Math.sign(s) * Math.pow(Math.abs(s), 2 / N);
    pts.push(`${i === 0 ? 'M' : 'L'}${x.toFixed(2)} ${y.toFixed(2)}`);
  }
  return pts.join(' ') + ' Z';
})();

type Pore = { x: number; y: number; rx: number; ry: number; o: number };

const makePores = (): Pore[] => {
  const out: Pore[] = [];
  let tries = 0;
  while (out.length < 19 && tries < 4000) {
    tries++;
    const nx = random(`px${tries}`) * 2 - 1;
    const ny = random(`py${tries}`) * 2 - 1;
    // stay inside the body, keep clear of the eyes and the main highlight
    const inside = Math.pow(Math.abs(nx), N) + Math.pow(Math.abs(ny), N) < 0.6;
    if (!inside) continue;
    const x = nx * A;
    const y = ny * B;
    if (Math.hypot(x - 26, y + 33) < 46) continue;
    if (Math.hypot(x + 46, y + 52) < 24) continue;
    const base = 3 + Math.pow(random(`pr${tries}`), 1.6) * 7;
    const rx = base * (1 - 0.5 * nx * nx);
    const ry = base * 0.8 * (1 - 0.5 * ny * ny);
    if (out.some((p) => Math.hypot(p.x - x, p.y - y) < p.rx + rx + 13)) continue;
    const spec = Math.hypot(x + 44, y + 50);
    out.push({ x, y, rx, ry, o: spec < 40 ? 0.45 : 1 });
  }
  return out;
};

const arc = (p: Pore, a0: number, a1: number) => {
  const r = (deg: number) => (deg * Math.PI) / 180;
  const x0 = p.x + p.rx * Math.cos(r(a0));
  const y0 = p.y + p.ry * Math.sin(r(a0));
  const x1 = p.x + p.rx * Math.cos(r(a1));
  const y1 = p.y + p.ry * Math.sin(r(a1));
  return `M${x0.toFixed(2)} ${y0.toFixed(2)} A${p.rx.toFixed(2)} ${p.ry.toFixed(2)} 0 0 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
};

// The film hides a scene's own sponge while the transition sponge stands in for it.
export const HideSponge = createContext(false);

export type SpongeProps = {
  size: number; // rendered width of the body in px
  x?: number; // centre of the body (px, in parent)
  y?: number; // bottom of the body sits at y + size * 0.45
  squash?: number; // >1 wider/flatter, <1 taller
  tilt?: number; // degrees
  lookX?: number; // -1..1 eye shift
  lookY?: number;
  blink?: number; // 0 open .. 1 shut
  lift?: number; // px between body and its shadow
  shadow?: number; // 0..1 shadow strength
  night?: boolean;
  blur?: number; // motion blur in px
  id?: string;
  mood?: Mood;
  style?: React.CSSProperties;
};

export const Sponge: React.FC<SpongeProps> = ({
  size,
  x = 0,
  y = 0,
  squash = 1,
  tilt = 0,
  lookX = 0,
  lookY = 0,
  blink = 0,
  lift = 0,
  shadow = 1,
  night = false,
  blur = 0,
  id = 'w',
  mood,
  style,
}) => {
  const pores = useMemo(makePores, []);
  const hidden = useContext(HideSponge);
  const k = size / (2 * A);
  const box = 240 * k;
  const sx = squash;
  const sy = 1 / squash;
  const eyeH = 40 * (1 - 0.88 * blink);
  const ex = lookX * 9;
  const ey = lookY * 7;
  const shadowW = size * (1.02 - Math.min(lift, 400) / 1400);
  const shadowO = shadow * (night ? 0.0 : 0.34) * (1 - Math.min(lift, 400) / 650);
  const g = (n: string) => `${id}-${n}`;
  if (hidden) return null;

  return (
    <div style={{ position: 'absolute', left: x, top: y, width: 0, height: 0, ...style }}>
      {/* contact shadow on the ground */}
      <div
        style={{
          position: 'absolute',
          left: -shadowW / 2,
          top: B * k * 0.98 + 8 * k + lift * 0.0,
          width: shadowW,
          height: size * 0.16,
          borderRadius: '50%',
          background: 'radial-gradient(closest-side, rgba(70, 48, 22, 0.75), rgba(70, 48, 22, 0.25) 60%, rgba(70, 48, 22, 0) 100%)',
          opacity: shadowO,
          filter: `blur(${size * 0.035}px)`,
          transform: `translateY(${lift}px)`,
        }}
      />
      <svg
        width={box}
        height={box}
        viewBox="-120 -120 240 240"
        style={{
          position: 'absolute',
          left: -box / 2,
          top: -box / 2,
          overflow: 'visible',
          transformOrigin: `50% ${50 + (B / 240) * 100}%`,
          transform: `rotate(${tilt}deg) scale(${sx}, ${sy})`,
          filter: blur > 0 ? `blur(${blur}px)` : undefined,
        }}
      >
        <defs>
          <radialGradient id={g('base')} cx="-34" cy="-44" r="200" gradientUnits="userSpaceOnUse">
            <stop offset="0" stopColor="#FFF8D2" />
            <stop offset="0.16" stopColor="#FFEB7E" />
            <stop offset="0.42" stopColor="#FFD83A" />
            <stop offset="0.72" stopColor="#FFC61F" />
            <stop offset="1" stopColor="#F7A80C" />
          </radialGradient>
          <radialGradient id={g('edge')} cx="-6" cy="-8" r="132" gradientUnits="userSpaceOnUse">
            <stop offset="0.62" stopColor="#F29A00" stopOpacity="0" />
            <stop offset="0.9" stopColor="#E88A00" stopOpacity="0.3" />
            <stop offset="1" stopColor="#DD7E00" stopOpacity="0.5" />
          </radialGradient>
          <linearGradient id={g('occ')} x1="0" y1="-84" x2="0" y2="84" gradientUnits="userSpaceOnUse">
            <stop offset="0.5" stopColor="#E07F00" stopOpacity="0" />
            <stop offset="1" stopColor="#D27200" stopOpacity="0.34" />
          </linearGradient>
          <linearGradient id={g('side')} x1="-94" y1="0" x2="94" y2="0" gradientUnits="userSpaceOnUse">
            <stop offset="0" stopColor="#FFF6C8" stopOpacity="0.25" />
            <stop offset="0.55" stopColor="#FFB000" stopOpacity="0" />
            <stop offset="1" stopColor="#E58600" stopOpacity="0.22" />
          </linearGradient>
          <linearGradient id={g('rim')} x1="-80" y1="-80" x2="60" y2="70" gradientUnits="userSpaceOnUse">
            <stop offset="0" stopColor="#FFFFFF" stopOpacity="0.95" />
            <stop offset="0.45" stopColor="#FFFFFF" stopOpacity="0" />
            <stop offset="0.8" stopColor="#FFE9A0" stopOpacity="0" />
            <stop offset="1" stopColor="#FFE9A0" stopOpacity="0.55" />
          </linearGradient>
          <radialGradient id={g('spec')} cx="0.5" cy="0.5" r="0.5">
            <stop offset="0" stopColor="#FFFFFF" stopOpacity="0.95" />
            <stop offset="0.5" stopColor="#FFFFFF" stopOpacity="0.45" />
            <stop offset="1" stopColor="#FFFFFF" stopOpacity="0" />
          </radialGradient>
          <linearGradient id={g('eye')} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#FFFFFF" />
            <stop offset="1" stopColor="#F1EEE6" />
          </linearGradient>
          <clipPath id={g('clip')}>
            <path d={bodyPath} />
          </clipPath>
          <filter id={g('soft')} x="-50%" y="-50%" width="200%" height="200%">
            <feGaussianBlur stdDeviation="6" />
          </filter>
          <filter id={g('soft2')} x="-50%" y="-50%" width="200%" height="200%">
            <feGaussianBlur stdDeviation="1.6" />
          </filter>
          <filter id={g('eyesh')} x="-60%" y="-60%" width="220%" height="220%">
            <feDropShadow dx="0" dy="3" stdDeviation="2.6" floodColor="#A85A00" floodOpacity="0.55" />
          </filter>
          <filter id={g('pore')} x="-10%" y="-10%" width="120%" height="120%">
            <feGaussianBlur stdDeviation="0.55" />
          </filter>
        </defs>


        <path d={bodyPath} fill={`url(#${g('base')})`} />
        <g clipPath={`url(#${g('clip')})`}>
          <path d={bodyPath} fill={`url(#${g('side')})`} />
          <path d={bodyPath} fill={`url(#${g('edge')})`} />
          <path d={bodyPath} fill={`url(#${g('occ')})`} />
          {/* pores: a soft hole, a deeper core up-left, and its lit lower wall */}
          <g filter={`url(#${g('pore')})`}>
            {pores.map((p, i) => (
              <g key={i} opacity={p.o}>
                <ellipse cx={p.x} cy={p.y} rx={p.rx} ry={p.ry} fill="#EBA30E" opacity="0.62" />
                <ellipse cx={p.x - p.rx * 0.14} cy={p.y - p.ry * 0.18} rx={p.rx * 0.74} ry={p.ry * 0.66} fill="#D78700" opacity="0.5" />
                <path d={arc({ ...p, rx: p.rx * 0.86, ry: p.ry * 0.8 }, 30, 150)} stroke="#FFF1B0" strokeWidth={Math.max(0.8, p.rx * 0.24)} strokeLinecap="round" fill="none" opacity="0.7" />
              </g>
            ))}
          </g>
          {/* bounce light from the ground along the bottom edge */}
          <ellipse cx="6" cy="94" rx="80" ry="14" fill="#FFE992" opacity="0.6" filter={`url(#${g('soft')})`} />
          {/* broad soft gloss, a sharper hot spot, and a thin clear-coat streak on the top edge */}
          <ellipse cx="-42" cy="-48" rx="52" ry="30" transform="rotate(-30 -42 -48)" fill={`url(#${g('spec')})`} opacity="0.8" />
          <ellipse cx="-54" cy="-57" rx="15" ry="7.5" transform="rotate(-34 -54 -57)" fill="#FFFFFF" opacity="0.92" filter={`url(#${g('soft2')})`} />
          <path d="M-58 -78 Q -10 -88 40 -80" stroke="#FFFFFF" strokeWidth="3" strokeLinecap="round" fill="none" opacity="0.55" filter={`url(#${g('soft2')})`} />
        </g>
        <path d={bodyPath} fill="none" stroke={`url(#${g('rim')})`} strokeWidth="1.6" opacity="0.7" />

        {/* face: eyes, brows and mouth in the face frame (between the eyes, along their line) */}
        <g transform={`translate(${ex} ${ey})`} filter={`url(#${g('eyesh')})`}>
          <g transform="translate(26 -32) rotate(-20)">
            <Face m={mood ?? MOODS.neutral} blink={blink} gid={g} />
          </g>
        </g>
      </svg>
    </div>
  );
};
