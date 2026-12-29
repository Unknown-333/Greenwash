import React from 'react';
import { clamp } from '../anim';
import { FONT } from '../theme';

const hex = (h: string) => {
  const v = h.replace('#', '');
  return [0, 2, 4].map((i) => parseInt(v.slice(i, i + 2), 16));
};

export const mix = (a: string, b: string, t: number) => {
  const x = hex(a);
  const y = hex(b);
  const c = x.map((v, i) => Math.round(v + (y[i] - v) * clamp(t)));
  return `rgb(${c[0]}, ${c[1]}, ${c[2]})`;
};

// A line of text that types in letter by letter. The leading edge is soft, offset and
// tinted with the accent; each letter settles to `color` behind it (the reference's sweep).
export const Typed: React.FC<{
  text: string;
  frame: number; // local frame
  start?: number;
  rate?: number; // frames per letter
  settle?: number; // frames for a letter to settle
  size: number;
  weight?: number;
  color?: string;
  accent?: string;
  tracking?: number; // em
  sweepHold?: number; // letters near the end keep a trace of the accent
  style?: React.CSSProperties;
  font?: string;
}> = ({
  text,
  frame,
  start = 0,
  rate = 2,
  settle = 16,
  size,
  weight = 500,
  color = '#0E0F0C',
  accent = '#14B866',
  tracking = -0.035,
  sweepHold = 0,
  style,
  font = FONT,
}) => {
  const chars = Array.from(text);
  const n = chars.length;
  return (
    <span
      style={{
        fontFamily: font,
        fontSize: size,
        fontWeight: weight,
        letterSpacing: `${tracking}em`,
        whiteSpace: 'pre',
        lineHeight: 1,
        display: 'inline-block',
        ...style,
      }}
    >
      {chars.map((ch, i) => {
        const p = clamp((frame - start - i * rate) / settle);
        const e = 1 - Math.pow(1 - p, 3);
        // letters near the end hold a trace of the accent that fades slowly
        const tail = sweepHold > 0 ? Math.pow(clamp((i - (n - sweepHold) + 1) / sweepHold), 1.3) : 0;
        const hold = clamp((frame - start - n * rate - settle - 20) / 50);
        const colT = clamp(e * 1.15 - 0.15) * (1 - tail * (1 - hold) * 0.95);
        return (
          <span
            key={i}
            style={{
              display: 'inline-block',
              opacity: clamp(p * 2.2),
              color: mix(accent, color, colT),
              filter: p < 1 ? `blur(${(1 - e) * size * 0.07}px)` : undefined,
              transform: `translateX(${(1 - e) * size * 0.12}px)`,
            }}
          >
            {ch}
          </span>
        );
      })}
    </span>
  );
};
