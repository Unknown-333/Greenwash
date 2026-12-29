import React, { useMemo } from 'react';
import { AbsoluteFill, random, useCurrentFrame } from 'remotion';
import { C } from '../theme';

type Block = { x: number; y: number; w: number; h: number; tint: boolean; phase: number };

const STEP = 12.5;

const makeBlocks = (seed: string, cols: number, rows: number, count: number): Block[] => {
  const out: Block[] = [];
  for (let i = 0; i < count; i++) {
    const r = (k: string) => random(`${seed}-${i}-${k}`);
    const w = 2 + Math.floor(r('w') * 6);
    const h = 2 + Math.floor(r('h') * 4);
    out.push({
      x: Math.floor(r('x') * cols),
      y: Math.floor(r('y') * rows),
      w,
      h,
      tint: r('t') < 0.22,
      phase: r('p') * Math.PI * 2,
    });
  }
  return out;
};

// The film's ground: a warm off-white gradient with patches of a fine dot grid that drift
// and shimmer. `tone` picks the light ground, the green panel, or the night ground.
export const Ground: React.FC<{
  tone?: 'light' | 'green' | 'night';
  width?: number;
  height?: number;
  seed?: string;
  drift?: number;
  glow?: { x: number; y: number; r: number; color: string; opacity: number };
  density?: number;
}> = ({ tone = 'light', width = 1920, height = 1080, seed = 'g', drift = 1, glow, density = 1 }) => {
  const frame = useCurrentFrame();
  const cols = Math.ceil(width / STEP) + 8;
  const rows = Math.ceil(height / STEP) + 8;
  const blocks = useMemo(
    () => makeBlocks(seed, cols, rows, Math.round((width * height) / 6200 * density)),
    [seed, cols, rows, width, height, density],
  );
  const dx = -(frame * 0.18 * drift) % STEP;
  const dy = -(frame * 0.08 * drift) % STEP;

  const bg =
    tone === 'light'
      ? `linear-gradient(180deg, ${C.groundTop} 0%, #F4F0EA 45%, ${C.groundBottom} 100%)`
      : tone === 'green'
        ? `linear-gradient(180deg, ${C.greenPanelTop} 0%, ${C.greenPanelBottom} 100%)`
        : `radial-gradient(120% 90% at 50% 40%, #171815 0%, ${C.night} 60%, #0A0B09 100%)`;
  const dot =
    tone === 'night' ? 'rgba(255, 250, 240, 0.16)' : tone === 'green' ? 'rgba(20, 70, 40, 0.22)' : 'rgba(58, 44, 30, 0.30)';
  const tint = tone === 'night' ? 'rgba(40, 210, 120, 0.42)' : 'rgba(18, 170, 96, 0.42)';
  const pid = `dot-${seed}-${tone}`;

  return (
    <AbsoluteFill style={{ background: bg, width, height, overflow: 'hidden' }}>
      {glow ? (
        <div
          style={{
            position: 'absolute',
            left: glow.x - glow.r,
            top: glow.y - glow.r,
            width: glow.r * 2,
            height: glow.r * 2,
            borderRadius: '50%',
            background: `radial-gradient(circle, ${glow.color} 0%, transparent 68%)`,
            opacity: glow.opacity,
          }}
        />
      ) : null}
      <svg width={width} height={height} style={{ position: 'absolute', inset: 0 }}>
        <defs>
          <pattern id={`${pid}-a`} width={STEP} height={STEP} patternUnits="userSpaceOnUse">
            <circle cx={STEP / 2} cy={STEP / 2} r={1.25} fill={dot} />
          </pattern>
          <pattern id={`${pid}-b`} width={STEP} height={STEP} patternUnits="userSpaceOnUse">
            <circle cx={STEP / 2} cy={STEP / 2} r={1.35} fill={tint} />
          </pattern>
        </defs>
        <g transform={`translate(${dx - 4 * STEP} ${dy - 4 * STEP})`}>
          {blocks.map((b, i) => {
            const o = 0.55 + 0.45 * Math.sin(frame / 40 + b.phase);
            return (
              <rect
                key={i}
                x={b.x * STEP}
                y={b.y * STEP}
                width={b.w * STEP}
                height={b.h * STEP}
                fill={`url(#${pid}-${b.tint ? 'b' : 'a'})`}
                opacity={o}
              />
            );
          })}
        </g>
      </svg>
    </AbsoluteFill>
  );
};
