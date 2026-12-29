import React from 'react';
import { C, FONT, MONO, SHADOW_DARK, SHADOW_LIGHT } from '../theme';

// Places a child in 3D: position of its centre, rotation, scale, depth blur and fade.
export const Fly: React.FC<{
  x: number;
  y: number;
  w: number;
  h: number;
  r?: number;
  rx?: number;
  ry?: number;
  s?: number;
  blur?: number;
  o?: number;
  z?: number;
  children: React.ReactNode;
}> = ({ x, y, w, h, r = 0, rx = 0, ry = 0, s = 1, blur = 0, o = 1, z, children }) => (
  <div
    style={{
      position: 'absolute',
      left: x - w / 2,
      top: y - h / 2,
      width: w,
      height: h,
      transform: `perspective(1600px) rotateX(${rx}deg) rotateY(${ry}deg) rotate(${r}deg) scale(${s})`,
      filter: blur > 0.05 ? `blur(${blur}px)` : undefined,
      opacity: o,
      zIndex: z,
    }}
  >
    {children}
  </div>
);

export const LightCard: React.FC<{
  radius?: number;
  pad?: number | string;
  style?: React.CSSProperties;
  children?: React.ReactNode;
}> = ({ radius = 28, pad = 0, style, children }) => (
  <div
    style={{
      width: '100%',
      height: '100%',
      boxSizing: 'border-box',
      borderRadius: radius,
      padding: pad,
      background: 'linear-gradient(180deg, #FFFFFF 0%, #FFFFFF 70%, #FBFAF8 100%)',
      boxShadow: `inset 0 1px 0 rgba(255,255,255,1), inset 0 -2px 0 rgba(120, 100, 80, 0.06), ${SHADOW_LIGHT}`,
      fontFamily: FONT,
      position: 'relative',
      overflow: 'hidden',
      ...style,
    }}
  >
    {children}
  </div>
);

export const DarkCard: React.FC<{
  radius?: number;
  pad?: number | string;
  style?: React.CSSProperties;
  children?: React.ReactNode;
}> = ({ radius = 30, pad = 0, style, children }) => (
  <div
    style={{
      width: '100%',
      height: '100%',
      boxSizing: 'border-box',
      borderRadius: radius,
      padding: pad,
      background: 'linear-gradient(180deg, #1A1B18 0%, #121311 40%, #0F100E 100%)',
      boxShadow: `inset 0 1px 0 rgba(255,255,255,0.10), inset 0 0 0 1px rgba(255,255,255,0.04), ${SHADOW_DARK}`,
      fontFamily: FONT,
      color: '#F4F2EC',
      position: 'relative',
      overflow: 'hidden',
      ...style,
    }}
  >
    {children}
  </div>
);

export const WindowDots: React.FC<{ size?: number; dark?: boolean }> = ({ size = 14, dark }) => (
  <div style={{ display: 'flex', gap: size * 0.6 }}>
    {[dark ? C.green : '#FF6159', dark ? '#55574F' : '#FFBD2E', dark ? '#55574F' : '#28C840'].map((c, i) => (
      <div key={i} style={{ width: size, height: size, borderRadius: size, background: c }} />
    ))}
  </div>
);

export const Check: React.FC<{ size: number; color?: string; stroke?: string; ring?: boolean }> = ({
  size,
  color = C.green,
  stroke = '#FFFFFF',
  ring = true,
}) => (
  <svg width={size} height={size} viewBox="0 0 40 40">
    {ring ? <circle cx="20" cy="20" r="20" fill={color} /> : null}
    <path d="M11.5 20.5 L17.5 26.5 L29 14" fill="none" stroke={ring ? stroke : color} strokeWidth="4.2" strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);

export const Cross: React.FC<{ size: number; color?: string }> = ({ size, color = C.red }) => (
  <svg width={size} height={size} viewBox="0 0 40 40">
    <circle cx="20" cy="20" r="20" fill={color} />
    <path d="M14 14 L26 26 M26 14 L14 26" fill="none" stroke="#FFFFFF" strokeWidth="4.2" strokeLinecap="round" />
  </svg>
);

export const Arrow: React.FC<{ w: number; color?: string; sw?: number }> = ({ w, color = '#8A877F', sw = 3 }) => (
  <svg width={w} height={w * 0.6} viewBox="0 0 30 18" style={{ display: 'block' }}>
    <path d="M2 9 H26 M19 2.5 L26.5 9 L19 15.5" fill="none" stroke={color} strokeWidth={sw} strokeLinecap="round" strokeLinejoin="round" />
  </svg>
);

// macOS-style pointer, drawn as a path so it scales crisply.
export const Cursor: React.FC<{ size: number }> = ({ size }) => (
  <svg width={size} height={size * 1.25} viewBox="0 0 32 40" style={{ overflow: 'visible', filter: 'drop-shadow(0 4px 6px rgba(0,0,0,0.25))' }}>
    <path d="M3 2 L3 32 L10.5 25 L15.5 37 L21 34.6 L16 23 L26.5 23 Z" fill="#0E0F0C" stroke="#FFFFFF" strokeWidth="2.6" strokeLinejoin="round" />
  </svg>
);

export const Chip: React.FC<{
  text: string;
  bg: string;
  fg: string;
  size?: number;
  mono?: boolean;
  style?: React.CSSProperties;
}> = ({ text, bg, fg, size = 26, mono, style }) => (
  <span
    style={{
      display: 'inline-flex',
      alignItems: 'center',
      height: size * 1.7,
      padding: `0 ${size * 0.62}px`,
      borderRadius: size,
      background: bg,
      color: fg,
      fontFamily: mono ? MONO : FONT,
      fontWeight: mono ? 500 : 600,
      fontSize: size,
      letterSpacing: mono ? 0 : '-0.01em',
      whiteSpace: 'nowrap',
      ...style,
    }}
  >
    {text}
  </span>
);

// One diff line: a marker, the code, and a soft row tint.
export const DiffLine: React.FC<{
  kind: '-' | '+' | ' ';
  code: string;
  size: number;
  strike?: boolean;
}> = ({ kind, code, size, strike }) => {
  const red = kind === '-';
  const green = kind === '+';
  return (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: size * 0.4,
        padding: `${size * 0.26}px ${size * 0.36}px`,
        borderRadius: size * 0.36,
        background: red ? 'rgba(229, 72, 77, 0.16)' : green ? 'rgba(20, 184, 102, 0.16)' : 'transparent',
        fontFamily: MONO,
        fontSize: size,
        fontWeight: 500,
        whiteSpace: 'pre',
        fontVariantLigatures: 'none',
        color: red ? '#FF8E8A' : green ? '#5FE39C' : '#C9C6BD',
      }}
    >
      <span style={{ opacity: 0.9, width: size * 0.6, fontWeight: 700 }}>{kind === ' ' ? '' : kind === '-' ? '\u2212' : '+'}</span>
      <span style={{ textDecoration: strike ? 'line-through' : undefined, textDecorationThickness: 2 }}>{code}</span>
    </div>
  );
};
