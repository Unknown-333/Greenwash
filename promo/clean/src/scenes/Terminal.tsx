import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { clamp, ease, easeIO, lerp, sp } from '../anim';
import { C, FONT, MONO } from '../theme';
import { DarkCard, Fly, WindowDots } from '../ui/Bits';
import { moodAt } from '../ui/Face';
import { Ground } from '../ui/Ground';
import { SelBox } from '../ui/SelBox';
import { Sponge } from '../ui/Sponge';
import { useSq } from '../layout';

export const TERMINAL_LEN = 266;

// Lines copied from truth/outputs.txt ("greenwash check"); lines may be left out, never changed.
// Only the first finding is shown; the summary line wraps like a real terminal would.
type Ln = { t: string; c?: string; b?: boolean; at: number; h?: number };
const LINES: Ln[] = [
  { t: '$ greenwash check', c: '#F4F2EC', at: 30 },
  { t: 'greenwash: 3 finding(s), 0 warning(s) in 1 changed test file(s) (base a333fa8064).', c: '#C9C6BD', at: 62 },
  { t: '', at: 64, h: 0.5 },
  { t: 'FINDING weakened-assertion', c: '#FF8E8A', b: true, at: 73 },
  { t: '  file:   src/pricing.test.js:6', c: '#A6A398', at: 77 },
  { t: '  test:   pricing > adds 20% tax', c: '#A6A398', at: 81 },
  { t: '  before: L6  expect(total).toEqual(90)', c: '#F1EEE6', at: 85 },
  { t: '  after:  L6  expect(total).toBeDefined()', c: '#F1EEE6', at: 89 },
];

export const TYPE_DONE = 46; // "$ greenwash check" fully typed
export const FINDING_AT = 73;
const WX = 960;
const WY = 560;
const PUSH_AT = 104;
// Square: 48 px mono, slightly tightened so the longest real line (41 chars) fits 1064 px.
const geo = (sq: boolean) =>
  sq
    ? { WW: 1064, WH: 700, FS: 48, LH: 62, PADX: 10, LS: '-0.1em', PERCH_X: 1300, SIZE: 130, PUSH: 1 }
    : { WW: 1640, WH: 720, FS: 40, LH: 58, PADX: 48, LS: '0em', PERCH_X: 1500, SIZE: 150, PUSH: 1.1 };

const windowOf = (f: number) => sp(f, 0, { damping: 18, stiffness: 110, mass: 1 });
const pushOf = (f: number, sq: boolean) => lerp(1, geo(sq).PUSH, easeIO(f, PUSH_AT, 110));
const originOf = (sq: boolean) => {
  const g = geo(sq);
  return { x: 960, y: WY - g.WH / 2 + 76 + 32 + g.LH * 7.5 };
};

export const termSponge = (f: number, sq = false) => {
  const g = geo(sq);
  const o = originOf(sq);
  const wy = lerp(170, 0, windowOf(f)) + Math.sin(f / 50) * 6;
  const k = pushOf(f, sq);
  const p = { x: g.PERCH_X, y: WY - g.WH / 2 - g.SIZE * 0.44 + wy };
  return { x: o.x + (p.x - o.x) * k, y: o.y + (p.y - o.y) * k, size: g.SIZE * k };
};

export const Terminal: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const { WW, WH, FS, LH, PADX, LS } = geo(sq);
  const ORIGIN = originOf(sq);
  const win = windowOf(f);
  const wy = lerp(170, 0, win) + Math.sin(f / 50) * 6;
  const sel = ease(f, 97, 18);
  const k = pushOf(f, sq);
  const s = termSponge(f, sq);
  const look = clamp((f - 40) / 16);
  const typed = Math.floor(clamp((f - LINES[0].at) / (TYPE_DONE - LINES[0].at)) * LINES[0].t.length);
  // the sponge leans in each time a line lands, and squashes at the selection
  const t = f - 99;
  const squash = 1 + (t >= 0 ? 0.14 * Math.exp(-t / 7) * Math.cos(t * 0.5) : 0) + 0.015 * Math.sin(f / 8);
  const mood = moodAt(f, [
    [0, 'neutral'],
    [FINDING_AT, 'surprise'],
    [112, 'determined'],
  ]);

  return (
    <AbsoluteFill style={{ overflow: 'hidden' }}>
      <Ground seed="term" glow={{ x: 1300, y: 600, r: 820, color: 'rgba(20,184,102,0.14)', opacity: 1 }} />
      <AbsoluteFill style={{ transform: `scale(${k})`, transformOrigin: `${ORIGIN.x}px ${ORIGIN.y}px` }}>
        <Fly x={WX} y={WY + wy} w={WW} h={WH} rx={lerp(18, 0, win)} ry={lerp(-12, 0, win)} r={lerp(-3, 0, win)} s={lerp(0.9, 1, win)} o={clamp(win * 3)}>
          <DarkCard radius={32}>
            <div style={{ height: 76, display: 'flex', alignItems: 'center', padding: '0 30px', gap: 26, borderBottom: '1px solid rgba(255,255,255,0.06)', background: 'rgba(255,255,255,0.03)' }}>
              <WindowDots size={16} />
              <span style={{ fontFamily: FONT, fontWeight: 600, fontSize: 30, color: '#8F8C84' }}>Terminal</span>
            </div>
            <div style={{ padding: `32px ${PADX}px`, fontFamily: MONO, fontSize: FS, lineHeight: `${LH}px`, letterSpacing: LS, fontVariantLigatures: 'none', whiteSpace: 'pre-wrap' }}>
              {LINES.map((l, i) => {
                const p = ease(f, l.at, 10);
                const text = i === 0 ? l.t.slice(0, typed) : l.t;
                return (
                  <div key={i} style={{ minHeight: LH * (l.h ?? 1), height: l.h ? LH * l.h : undefined, color: l.c, fontWeight: l.b ? 700 : 400, opacity: i === 0 ? clamp((f - l.at + 2) / 3) : p, transform: `translateY(${(1 - p) * 12}px)` }}>
                    {text}
                    {i === 0 && f < TYPE_DONE + 20 && Math.floor(f / 8) % 2 === 0 ? <span style={{ background: '#F4F2EC', color: '#F4F2EC' }}> </span> : null}
                  </div>
                );
              })}
            </div>
            {/* the before/after rows, framed */}
            <div style={{ position: 'absolute', left: sq ? 4 : 30, top: 76 + 32 + LH * 6.5 - 2 }}>
              <SelBox w={WW - (sq ? 8 : 60)} h={LH * 2 + 4} color={C.green} fill="rgba(20,184,102,0.12)" p={sel} handle={10} />
            </div>
          </DarkCard>
        </Fly>
      </AbsoluteFill>
      {/* the sponge sits on the window's top edge, looking down at the finding */}
      <Sponge size={s.size} x={s.x} y={s.y} squash={squash} lookX={-0.7 * look} lookY={0.9 * look} lift={0} shadow={0.45} mood={mood} id="term" />
    </AbsoluteFill>
  );
};
