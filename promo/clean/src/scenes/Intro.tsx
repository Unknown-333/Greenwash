import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { BOUNCY, SNAPPY, clamp, ease, easeIn, lerp, sp } from '../anim';
import { C, FONT, MONO } from '../theme';
import { Check, DarkCard, Fly, LightCard, WindowDots } from '../ui/Bits';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';
import { moodAt } from '../ui/Face';
import { Typed } from '../ui/Type';
import { useSq } from '../layout';

export const INTRO_LEN = 190;
export const LAND = 50; // frame the sponge hits the line

const CX = 960;
const CY = 540;
const GAP = 156; // half the space the sponge opens between the words

// Where the sponge is, frame by frame: a gravity drop, a squash on impact, one rebound, then a bob.
export const introSponge = (f: number, _sq = false) => {
  const drop = easeIn(f, 22, LAND - 22);
  let y = lerp(-320, CY - 18, drop);
  let squash = f < LAND ? lerp(1, 0.84, drop) : 1;
  if (f >= LAND) {
    const t = f - LAND;
    squash = 1 + 0.3 * Math.exp(-t / 6) * Math.cos(t * 0.5);
    const hop = sp(f, LAND, { damping: 9, stiffness: 140 });
    y = CY - 18 - 46 * Math.sin(Math.PI * clamp(t / 26)) * (1 - clamp(t / 26)) * 2;
    y += 5 * Math.sin((f - LAND) / 16) * clamp(hop);
  }
  return { x: CX, y, squash };
};

type CardDef = {
  x: number;
  y: number;
  w: number;
  h: number;
  r: number;
  depth: number; // 0 near the ground plane, 1 close to camera
  kind: 'term' | 'check' | 'code' | 'pass' | 'skip' | 'bars' | 'chip' | 'ghost';
};

const CARDS: CardDef[] = [
  { x: 250, y: 64, w: 360, h: 210, r: -4, depth: 0.2, kind: 'term' },
  { x: 560, y: 262, w: 178, h: 178, r: -5, depth: 0.1, kind: 'check' },
  { x: 790, y: 336, w: 340, h: 236, r: -7, depth: 0.1, kind: 'code' },
  { x: 610, y: 770, w: 330, h: 214, r: -5, depth: 0, kind: 'pass' },
  { x: 1290, y: 720, w: 200, h: 200, r: -4, depth: 0.1, kind: 'skip' },
  { x: 1400, y: 880, w: 330, h: 212, r: 4, depth: 0.2, kind: 'bars' },
  { x: 1700, y: 960, w: 190, h: 190, r: 7, depth: 0.3, kind: 'chip' },
  { x: 90, y: 470, w: 150, h: 110, r: -8, depth: 0.9, kind: 'ghost' },
  { x: 1830, y: 210, w: 170, h: 120, r: 9, depth: 0.85, kind: 'ghost' },
];

// Square: the same cards, placed clear of the two stacked words.
const SQ_POS: [number, number][] = [
  [560, 110],
  [1390, 120],
  [1330, 545],
  [590, 560],
  [1360, 960],
  [620, 960],
  [990, 990],
  [450, 300],
  [1480, 330],
];

const CardFace: React.FC<{ kind: CardDef['kind'] }> = ({ kind }) => {
  switch (kind) {
    case 'term':
      return (
        <DarkCard radius={26} pad="26px 30px">
          <WindowDots size={14} dark />
          <div style={{ marginTop: 26, fontFamily: MONO, fontSize: 30, color: '#E9E6DE' }}>$ npm test</div>
          <div style={{ display: 'flex', gap: 10, marginTop: 22, alignItems: 'flex-end' }}>
            {[30, 46, 38, 60, 52, 74, 92].map((h, i) => (
              <div key={i} style={{ width: 28, height: h * 0.7, borderRadius: 7, background: i === 6 ? C.green : '#3A3C36' }} />
            ))}
          </div>
        </DarkCard>
      );
    case 'check':
      return (
        <LightCard radius={30} style={{ display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
          <Check size={96} />
        </LightCard>
      );
    case 'code':
      return (
        <LightCard radius={28}>
          <div style={{ height: 58, background: C.green, display: 'flex', alignItems: 'center', padding: '0 24px', color: '#fff', fontFamily: FONT, fontWeight: 600, fontSize: 28, letterSpacing: '-0.01em' }}>
            pricing.test.js
          </div>
          <div style={{ padding: '20px 24px', fontFamily: MONO, fontSize: 30, lineHeight: 1.45, color: C.ink }}>
            <div>expect(total)</div>
            <div>
              {'  .'}
              <span style={{ background: C.greenSoft, color: C.greenDeep, borderRadius: 8, padding: '0 6px' }}>toEqual(90)</span>
            </div>
          </div>
        </LightCard>
      );
    case 'pass':
      return (
        <LightCard radius={28} pad="30px 30px">
          <div style={{ fontFamily: FONT, fontWeight: 600, fontSize: 34, color: C.ink, letterSpacing: '-0.02em' }}>All tests pass</div>
          <div style={{ height: 12, width: 210, borderRadius: 6, background: '#ECEAE4', marginTop: 18 }} />
          <div style={{ marginTop: 30, display: 'inline-flex', alignItems: 'center', gap: 10, background: C.ink, color: '#fff', borderRadius: 40, padding: '12px 26px', fontWeight: 600, fontSize: 28 }}>
            Merge
          </div>
        </LightCard>
      );
    case 'skip':
      return (
        <LightCard radius={32} style={{ background: '#FDE6E3', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
          <div style={{ fontFamily: MONO, fontWeight: 700, fontSize: 38, color: C.red }}>it.skip</div>
        </LightCard>
      );
    case 'bars':
      return (
        <DarkCard radius={26} pad="26px 30px">
          <WindowDots size={14} dark />
          {[0.78, 0.92, 0.6].map((w, i) => (
            <div key={i} style={{ height: 13, width: `${w * 100}%`, borderRadius: 7, background: '#3A3C36', marginTop: i === 0 ? 30 : 18 }} />
          ))}
          <div style={{ height: 13, width: '74%', borderRadius: 7, background: C.green, marginTop: 24 }} />
        </DarkCard>
      );
    case 'chip':
      return (
        <LightCard radius={32} style={{ display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
          <div style={{ background: C.green, color: '#fff', fontFamily: FONT, fontWeight: 700, fontSize: 40, letterSpacing: '0.02em', padding: '14px 26px', borderRadius: 18 }}>PASS</div>
        </LightCard>
      );
    default:
      return (
        <LightCard radius={22} pad="22px 22px">
          <div style={{ height: 12, width: '70%', borderRadius: 6, background: '#E6E3DC' }} />
          <div style={{ height: 12, width: '45%', borderRadius: 6, background: '#EFEDE8', marginTop: 14 }} />
        </LightCard>
      );
  }
};

export const Intro: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const s = introSponge(f, sq);
  const push = sp(f, LAND - 12, SNAPPY); // the words part before the sponge arrives, so it never covers them
  const leftX = lerp(CX, CX - GAP, push);
  const lookX = clamp((f - LAND - 6) / 20) * 0.9 - clamp((f - 140) / 20) * 0.4;
  const blink = f > 118 && f < 128 ? Math.sin(((f - 118) / 10) * Math.PI) : 0;

  return (
    <AbsoluteFill style={{ overflow: 'hidden' }}>
      <Ground seed="intro" />
      {CARDS.map((c0, i) => {
        const c = sq ? { ...c0, x: SQ_POS[i][0], y: SQ_POS[i][1] } : c0;
        const dist = Math.hypot(c.x - CX, c.y - CY);
        const start = LAND + 1 + dist / 120;
        const cfg = { damping: 17, stiffness: 120, mass: 1 };
        const p = sp(f, start, cfg);
        const pPrev = sp(f - 1, start, cfg);
        const out = easeIn(f, 160 + i * 2, 90);
        const outPrev = easeIn(f - 1, 160 + i * 2, 90);
        const dx = (c.x - CX) / Math.max(dist, 1);
        const dy = (c.y - CY) / Math.max(dist, 1);
        const travel = 520 * out * (0.7 + c.depth);
        const x = lerp(CX, c.x, p) + dx * travel;
        const y = lerp(CY, c.y, p) + dy * travel;
        const scale = lerp(0.35, 1, p) * (1 + 0.22 * c.depth) + out * (0.4 + c.depth * 0.8);
        // motion blur from the real speed (px per frame), plus depth of field for near cards
        const speed = Math.abs(p - pPrev) * dist + Math.abs(out - outPrev) * 520 * (0.7 + c.depth);
        const blur = Math.min(16, speed * 0.32) + (c.depth > 0.5 ? c.depth * 10 : 0) + out * 6;
        const o = clamp(p * 3) * (c.kind === 'ghost' ? 0.7 : 1);
        return (
          <Fly key={i} x={x} y={y} w={c.w} h={c.h} r={lerp(c.r * 3, c.r, p)} ry={lerp(30 * dx, 0, p)} s={scale * (sq ? 0.75 : 1)} blur={blur} o={o}>
            <CardFace kind={c.kind} />
          </Fly>
        );
      })}

      <div
        style={{
          position: 'absolute',
          left: sq ? CX : leftX,
          top: CY - 76 - (sq ? 236 * push : 0),
          transform: sq ? 'translateX(-50%)' : `translateX(${-50 - 50 * push}%)`,
        }}
      >
        <Typed text="Introducing" frame={f} start={2} rate={1.6} size={132} weight={500} tracking={-0.022} />
      </div>
      <div style={{ position: 'absolute', left: sq ? CX : CX + GAP, top: sq ? CY + 150 : CY - 76, transform: sq ? 'translateX(-50%)' : undefined }}>
        <Typed text="greenwash" frame={f} start={LAND + 6} rate={2.2} settle={20} size={132} weight={600} tracking={-0.03} sweepHold={4} />
      </div>

      <Sponge size={214} x={s.x} y={s.y} squash={s.squash} lookX={lookX} lookY={-0.1} blink={blink} lift={Math.max(0, CY - 18 - s.y) * 0.6} shadow={clamp((s.y + 200) / 500)} mood={moodAt(f, [[0, 'surprise'], [LAND, 'happy'], [LAND + 60, 'neutral']])} id="intro" />
    </AbsoluteFill>
  );
};
