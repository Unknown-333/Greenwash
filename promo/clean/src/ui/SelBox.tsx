import React from 'react';
import { clamp } from '../anim';

// A design-tool selection box: thin frame, square handles at the corners and mid-edges,
// a soft tinted fill. `p` 0..1 draws it in (frame grows from the centre, handles pop).
export const SelBox: React.FC<{
  w: number;
  h: number;
  color: string;
  fill?: string;
  p?: number;
  handle?: number;
  label?: string;
  labelBg?: string;
  children?: React.ReactNode;
  style?: React.CSSProperties;
}> = ({ w, h, color, fill = 'transparent', p = 1, handle = 14, label, labelBg, children, style }) => {
  const k = clamp(p);
  const pts = [
    [0, 0], [0.5, 0], [1, 0],
    [0, 0.5], [1, 0.5],
    [0, 1], [0.5, 1], [1, 1],
  ];
  return (
    <div style={{ position: 'relative', width: w, height: h, ...style }}>
      <div
        style={{
          position: 'absolute',
          inset: 0,
          border: `2.5px solid ${color}`,
          background: fill,
          transform: `scale(${0.92 + 0.08 * k})`,
          opacity: clamp(k * 2),
          borderRadius: 4,
        }}
      />
      {pts.map(([px, py], i) => {
        const hp = clamp(k * 1.6 - i * 0.06);
        return (
          <div
            key={i}
            style={{
              position: 'absolute',
              left: px * w - handle / 2,
              top: py * h - handle / 2,
              width: handle,
              height: handle,
              background: '#FFFFFF',
              border: `2.5px solid ${color}`,
              boxSizing: 'border-box',
              borderRadius: 3,
              transform: `scale(${hp})`,
              boxShadow: '0 2px 4px rgba(40,30,20,0.12)',
            }}
          />
        );
      })}
      {label ? (
        <div
          style={{
            position: 'absolute',
            left: -2,
            top: -62,
            height: 52,
            padding: '0 18px',
            display: 'flex',
            alignItems: 'center',
            borderRadius: '10px 10px 10px 2px',
            background: labelBg ?? color,
            color: '#fff',
            fontFamily: `'Inter Tight', sans-serif`,
            fontWeight: 600,
            fontSize: 32,
            letterSpacing: '-0.01em',
            opacity: clamp(k * 2 - 0.6),
            whiteSpace: 'nowrap',
          }}
        >
          {label}
        </div>
      ) : null}
      <div style={{ position: 'absolute', inset: 0, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>{children}</div>
    </div>
  );
};
