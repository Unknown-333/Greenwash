import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { BOUNCY, clamp, ease, lerp, sp } from '../anim';
import { C, FONT } from '../theme';
import { Check, LightCard } from '../ui/Bits';
import { moodAt } from '../ui/Face';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';
import { Typed } from '../ui/Type';
import { useSq } from '../layout';

export const AGENTS_LEN = 180;

// Agents greenwash sets itself up for (README: `greenwash init`, `--agent codex|copilot|cursor|gemini`).
// Plain text only, no logos.
const NAMES_W = [
  { t: 'Claude Code', x: 470, y: 520 },
  { t: 'Codex', x: 1460, y: 500 },
  { t: 'Cursor', x: 400, y: 790 },
  { t: 'GitHub Copilot', x: 1500, y: 790 },
  { t: 'Gemini CLI', x: 960, y: 900 },
];
const NAMES_SQ = [
  { t: 'Claude Code', x: 650, y: 450 },
  { t: 'Codex', x: 1300, y: 440 },
  { t: 'Cursor', x: 610, y: 740 },
  { t: 'GitHub Copilot', x: 1250, y: 760 },
  { t: 'Gemini CLI', x: 960, y: 900 },
];
const NAMES = NAMES_W;
const T0 = 44; // first chip (after the sponge has landed here)
const GAP = 12;
const CX = 960;
const CY = 620;

const hopY = (f: number) => {
  let y = 0;
  NAMES.forEach((_, i) => {
    const t = (f - (T0 + i * GAP - 6)) / 14;
    if (t > 0 && t < 1) y -= 46 * Math.sin(Math.PI * t);
  });
  return y;
};

export const agentsSponge = (f: number, sq = false) => ({ x: CX, y: (sq ? 600 : CY) + hopY(f) + Math.sin(f / 19) * 4, size: sq ? 200 : 220 });

export const Agents: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const s = agentsSponge(f, sq);
  const names = sq ? NAMES_SQ : NAMES_W;
  const cy = sq ? 600 : CY;
  // squash on every landing between hops
  let squash = 1;
  NAMES.forEach((_, i) => {
    const t = f - (T0 + i * GAP + 8);
    if (t >= 0) squash += 0.16 * Math.exp(-t / 5) * Math.cos(t * 0.6);
  });
  const cur = Math.min(NAMES.length - 1, Math.max(0, Math.floor((f - T0 + 6) / GAP)));
  const look = clamp((f - T0 + 6) / 8);
  const tx = (names[cur].x - CX) / 700;
  const ty = (names[cur].y - cy) / 400;
  const mood = moodAt(f, [
    [0, 'happy'],
    [T0 + NAMES.length * GAP + 20, 'neutral'],
  ]);

  return (
    <AbsoluteFill style={{ overflow: 'hidden' }}>
      <Ground seed="agents" glow={{ x: CX, y: CY, r: 760, color: 'rgba(20,184,102,0.13)', opacity: 1 }} />
      <div style={{ position: 'absolute', left: 0, width: 1920, top: 150, display: 'flex', justifyContent: 'center' }}>
        <Typed text="Works with your agent" frame={f} start={4} rate={2.4} size={sq ? 92 : 116} weight={600} tracking={-0.035} accent={C.green} sweepHold={3} />
      </div>
      <svg width={1920} height={1080} style={{ position: 'absolute', inset: 0 }}>
        {names.map((n, i) => {
          const p = ease(f, T0 + i * GAP - 4, 14);
          const d = `M${CX} ${cy} L ${lerp(CX, n.x, p)} ${lerp(cy, n.y, p)}`;
          return <path key={i} d={d} stroke="#1B1C19" strokeWidth={2.4} strokeDasharray="2 10" strokeLinecap="round" opacity={0.55} />;
        })}
      </svg>
      {names.map((n, i) => {
        const p = sp(f, T0 + i * GAP, BOUNCY);
        const fl = Math.sin(f / 23 + i * 1.7) * 6;
        return (
          <div key={i} style={{ position: 'absolute', left: n.x, top: n.y + fl, transform: `translate(-50%, -50%) scale(${p}) rotate(${(1 - p) * (i % 2 ? 10 : -10)}deg)`, opacity: clamp(p * 4) }}>
            <LightCard radius={48} pad="18px 34px 18px 22px" style={{ display: 'flex', alignItems: 'center', gap: 18, whiteSpace: 'nowrap' }}>
              <Check size={52} />
              <span style={{ fontFamily: FONT, fontWeight: 600, fontSize: 48, color: C.ink, letterSpacing: '-0.02em' }}>{n.t}</span>
            </LightCard>
          </div>
        );
      })}
      <Sponge size={s.size} x={s.x} y={s.y} squash={squash} lookX={tx * look} lookY={ty * look} lift={Math.max(0, cy - s.y) * 0.8} shadow={0.55} mood={mood} id="agents" />
    </AbsoluteFill>
  );
};
