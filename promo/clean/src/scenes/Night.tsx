import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { clamp, ease, lerp, sp } from '../anim';
import { C, FONT } from '../theme';
import { Check, Cross } from '../ui/Bits';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';
import { useSq } from '../layout';
import { moodAt } from '../ui/Face';
import { Typed } from '../ui/Type';

export const NIGHT_LEN = 240;

// Test runners greenwash reads (README "Covers ..."), shown as plain names, no logos.
const RUNNERS = ['Jest', 'Vitest', 'Mocha', 'node:test', 'pytest', 'unittest', 'go test', 'cargo test', 'JUnit'];

// What happens while you are away: each time the agent stops, the Stop hook checks.
const TICKS: { ok: boolean; text: string; at: number }[] = [
  { ok: false, text: 'Skipped test: sent back', at: 40 },
  { ok: false, text: 'Loosened assertion: sent back', at: 74 },
  { ok: true, text: 'Tests restored. Clean stop.', at: 108 },
];

const SX = 1390;
const SY = 540;

const clock = (f: number) => {
  const mins = 72 + Math.floor(f * 1.35); // starts at 1:12 AM and runs fast
  const h = Math.floor(mins / 60) % 12 || 12;
  const m = mins % 60;
  return `${h}:${String(m).padStart(2, '0')} AM`;
};

export const nightSponge = (f: number, sq = false) =>
  sq ? { x: 1270, y: 324 + Math.sin(f / 20) * 5, size: 200 } : { x: SX, y: SY - 6 + Math.sin(f / 20) * 5, size: 300 };

export const Night: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const sx = sq ? 1270 : SX;
  const sy = sq ? 330 : SY;
  const spin = f * 1.4;
  const ringIn = ease(f, 6, 40);
  const t = clock(f);

  return (
    <AbsoluteFill style={{ overflow: 'hidden', background: C.night }}>
      <Ground tone="night" seed="night" density={1.4} glow={{ x: sx, y: sy, r: 820, color: 'rgba(30, 190, 110, 0.30)', opacity: 1 }} />
      {/* warm under-glow so the dark is not flat */}
      <div style={{ position: 'absolute', left: sx - 420, top: sy - 420, width: 840, height: 840, borderRadius: '50%', background: 'radial-gradient(circle, rgba(255, 210, 63, 0.16) 0%, rgba(255,210,63,0) 62%)' }} />

      {/* runner nodes and their threads */}
      <svg width={1920} height={1080} style={{ position: 'absolute', inset: 0 }}>
        {!sq && RUNNERS.map((r, i) => {
          const a = (-90 + (i * 360) / RUNNERS.length + 12 + f * 0.12) * (Math.PI / 180);
          const p = sp(f, 10 + i * 4, { damping: 16, stiffness: 100 });
          const nx = sx + Math.cos(a) * 395 * lerp(0.6, 1, p);
          const ny = sy + Math.sin(a) * 400 * lerp(0.6, 1, p);
          const mx = sx + Math.cos(a + 0.25) * 230;
          const my = sy + Math.sin(a + 0.25) * 230;
          return <path key={r} d={`M${sx} ${sy} Q ${mx} ${my} ${nx} ${ny}`} stroke="rgba(255,255,255,0.16)" strokeWidth={2} fill="none" opacity={p} />;
        })}
      </svg>
      {!sq && RUNNERS.map((r, i) => {
        const a = (-90 + (i * 360) / RUNNERS.length + 12 + f * 0.12) * (Math.PI / 180);
        const p = sp(f, 10 + i * 4, { damping: 16, stiffness: 100 });
        const nx = sx + Math.cos(a) * 395 * lerp(0.6, 1, p);
        const ny = sy + Math.sin(a) * 400 * lerp(0.6, 1, p) + Math.sin(f / 24 + i) * 4;
        return (
          <div
            key={r}
            style={{
              position: 'absolute',
              left: nx,
              top: ny,
              transform: `translate(-50%, -50%) scale(${lerp(0.5, 1, p)})`,
              opacity: clamp(p * 2),
              height: 80,
              padding: '0 30px',
              borderRadius: 40,
              display: 'flex',
              alignItems: 'center',
              background: 'linear-gradient(180deg, #23241F 0%, #171815 100%)',
              boxShadow: 'inset 0 1px 0 rgba(255,255,255,0.10), inset 0 0 0 1px rgba(255,255,255,0.05), 0 10px 30px rgba(0,0,0,0.5)',
              fontFamily: FONT,
              fontWeight: 600,
              fontSize: 40,
              letterSpacing: '-0.01em',
              color: '#EFECE4',
              whiteSpace: 'nowrap',
            }}
          >
            {r}
          </div>
        );
      })}

      {/* the check ring */}
      <svg width={1920} height={1080} style={{ position: 'absolute', inset: 0 }}>
        <defs>
          <linearGradient id="ringg" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#4BE39A" />
            <stop offset="1" stopColor={C.green} />
          </linearGradient>
        </defs>
        <circle
          cx={sx}
          cy={sy}
          r={sq ? 150 : 212}
          fill="none"
          stroke="url(#ringg)"
          strokeWidth={9}
          strokeLinecap="round"
          pathLength={1}
          strokeDasharray={`${0.72 * ringIn} 1`}
          transform={`rotate(${-90 + spin} ${sx} ${sy})`}
          style={{ filter: 'drop-shadow(0 0 12px rgba(20,184,102,0.6))' }}
        />
      </svg>

      {/* each stop sends a pulse out from the sponge, red when it sends the agent back, green when clean */}
      <svg width={1920} height={1080} style={{ position: 'absolute', inset: 0 }}>
        {TICKS.map((k, i) => {
          const u = clamp((f - k.at) / 46);
          if (f < k.at || u >= 1) return null;
          const r0 = sq ? 150 : 212;
          return <circle key={i} cx={sx} cy={sy} r={r0 + (sq ? 420 : 620) * (1 - Math.pow(1 - u, 2.2))} fill="none" stroke={k.ok ? '#3BDC8E' : '#FF6B66'} strokeWidth={10 * (1 - u) + 2} opacity={0.85 * (1 - u)} />;
        })}
      </svg>
      <Sponge size={sq ? 200 : 300} x={sx} y={nightSponge(f, sq).y} squash={1 + TICKS.reduce((a, k) => a + (f >= k.at ? 0.12 * Math.exp(-(f - k.at) / 6) * Math.cos((f - k.at) * 0.6) : 0), 0)} night lookX={-0.7} lookY={0.2} mood={moodAt(f, [[0, 'neutral'], [TICKS[0].at, 'determined'], [TICKS[2].at, 'happy']])} id="night" shadow={0} />

      {/* clock, line, and what happened at each stop */}
      <div style={{ position: 'absolute', left: sq ? 470 : 130, top: sq ? 110 : 238, fontFamily: FONT, fontWeight: 500, fontSize: sq ? 130 : 176, letterSpacing: '-0.035em', color: '#FFFFFF', lineHeight: 1, fontVariantNumeric: 'tabular-nums' }}>
        {t}
      </div>
      <div style={{ position: 'absolute', left: sq ? 474 : 134, top: sq ? 270 : 452 }}>
        <Typed text="It checks every stop." frame={f} start={4} rate={1.4} size={sq ? 60 : 84} weight={500} tracking={-0.03} color="#A9A59B" accent={C.green} />
      </div>
      {TICKS.map((k, i) => {
        const p = sp(f, k.at, { damping: 14, stiffness: 160, mass: 0.8 });
        return (
          <div
            key={i}
            style={{
              position: 'absolute',
              left: sq ? 474 : 134,
              top: (sq ? 560 : 640) + i * (sq ? 112 : 104),
              height: sq ? 92 : 84,
              padding: '0 34px 0 14px',
              borderRadius: 42,
              display: 'flex',
              alignItems: 'center',
              gap: 20,
              background: 'rgba(255,255,255,0.06)',
              boxShadow: 'inset 0 1px 0 rgba(255,255,255,0.07)',
              transform: `translateX(${(1 - p) * -60}px) scale(${lerp(0.9, 1, p)})`,
              transformOrigin: 'left center',
              opacity: clamp(p * 2.5),
              fontFamily: FONT,
              fontWeight: 500,
              fontSize: sq ? 48 : 40,
              letterSpacing: '-0.02em',
              color: '#F2EFE8',
            }}
          >
            {k.ok ? <Check size={58} /> : <Cross size={58} />}
            {k.text}
          </div>
        );
      })}
    </AbsoluteFill>
  );
};
