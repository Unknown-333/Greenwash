import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { BOUNCY, clamp, ease, lerp, sp } from '../anim';
import { C, FONT } from '../theme';
import { Chip, DarkCard, DiffLine, Fly } from '../ui/Bits';
import { moodAt } from '../ui/Face';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';
import { Typed } from '../ui/Type';
import { useSq } from '../layout';

export const SPLIT_LEN = 200;

// The real cheat from the demo repo (truth/run.ps1, pricing.test.js line 6):
// expect(total).toEqual(90) is shown alone, then expect(total).toBeDefined() crashes in.
const SEAM = 840;
const CARD_X = 1395; // centre
const CARD_Y = 540;
const CARD_W = 880;
const CARD_H = 330;
export const CRASH = 90; // the looser line lands
const IN = 16;

// Square: the headline panel sits on top, the seam is horizontal, the card is below it.
const SQ_SEAM = 450;
export const splitSponge = (f: number, sq = false) =>
  sq ? { x: 1320, y: SQ_SEAM - 30 + Math.sin(f / 18) * 6, size: 170 } : { x: SEAM, y: 528 + Math.sin(f / 18) * 6, size: 190 };

export const Split: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const s = splitSponge(f, sq);
  const cx = sq ? 960 : CARD_X;
  const cy = sq ? 760 : CARD_Y;
  const cw = sq ? 1020 : CARD_W;
  const ch = sq ? 380 : CARD_H;
  const code = sq ? 48 : 42;
  const label = sq ? 48 : 40;
  const card = sp(f, IN, { damping: 16, stiffness: 110, mass: 1 });
  const cardPrev = sp(f - 1, IN, { damping: 16, stiffness: 110, mass: 1 });
  const crash = sp(f, CRASH - 10, { damping: 13, stiffness: 210, mass: 0.8 });
  const crashPrev = sp(f - 1, CRASH - 10, { damping: 13, stiffness: 210, mass: 0.8 });
  const hit = f - CRASH;
  const shake = hit >= 0 ? Math.exp(-hit / 6) * Math.sin(hit * 1.9) * 14 : 0;
  const red = ease(f, CRASH - 2, 8);
  const chip = sp(f, CRASH + 2, BOUNCY);
  const look = clamp((f - 30) / 20);
  const squash = 1 + (hit >= 0 ? 0.2 * Math.exp(-hit / 6) * Math.cos(hit * 0.6) : 0.02 * Math.sin(f / 9));
  const mood = moodAt(f, [
    [0, 'neutral'],
    [CRASH, 'surprise'],
    [CRASH + 34, 'determined'],
  ]);
  const thread = ease(f, IN + 10, 26);

  return (
    <AbsoluteFill style={{ background: '#F5F4F1', overflow: 'hidden' }}>
      <div style={{ position: 'absolute', left: (sq ? 960 : SEAM) - 520, top: sq ? 240 : 20, width: 1040, height: 1040, borderRadius: '50%', background: 'radial-gradient(circle, rgba(20, 184, 102, 0.20) 0%, rgba(20, 184, 102, 0.07) 38%, rgba(20,184,102,0) 66%)' }} />
      {/* left panel: the headline */}
      <div style={{ position: 'absolute', left: 0, top: 0, width: sq ? 1920 : SEAM, height: sq ? SQ_SEAM : 1080, overflow: 'hidden' }}>
        <Ground tone="green" seed="split" width={sq ? 1920 : SEAM} height={sq ? SQ_SEAM : 1080} />
        <div style={{ position: 'absolute', left: sq ? 480 : 96, top: sq ? 84 : 384 }}>
          <Typed text="Your agent" frame={f} start={4} rate={1.8} size={124} weight={500} tracking={-0.03} accent={C.red} />
        </div>
        <div style={{ position: 'absolute', left: sq ? 480 : 96, top: sq ? 230 : 530 }}>
          <Typed text="can cheat." frame={f} start={18} rate={2.2} size={124} weight={500} tracking={-0.03} accent={C.red} sweepHold={4} />
        </div>
      </div>

      {/* thread from the sponge to the card */}
      <svg width={1920} height={1080} style={{ position: 'absolute', inset: 0 }}>
        <path d={sq ? `M${s.x} ${s.y + 80} C ${s.x} ${s.y + 120}, ${s.x} ${cy - ch / 2 - 40}, ${s.x} ${cy - ch / 2 - 2}` : `M${SEAM + 92} ${s.y + 12} C ${SEAM + 140} ${s.y + 12}, ${CARD_X - CARD_W / 2 - 60} ${CARD_Y}, ${CARD_X - CARD_W / 2 - 4} ${CARD_Y}`} fill="none" stroke="#1B1C19" strokeWidth={2.6} strokeLinecap="round" pathLength={1} strokeDasharray={1} strokeDashoffset={1 - thread} opacity={0.8} />
      </svg>

      <Fly x={lerp(cx + 700, cx, card) + shake} y={cy + shake * 0.4} w={cw} h={ch} r={lerp(12, -1, card)} ry={lerp(-26, 0, card)} s={lerp(1.12, 1, card)} blur={Math.min(14, Math.abs(card - cardPrev) * 700 * 0.3)} o={clamp(card * 3)}>
        <DarkCard radius={32} pad="30px 40px">
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', height: sq ? 82 : 60 }}>
            <span style={{ fontFamily: FONT, fontWeight: 500, fontSize: label, color: '#A9A69D' }}>pricing.test.js</span>
            <div style={{ transform: `scale(${chip})`, transformOrigin: 'right center' }}>
              <Chip text="Loosened" bg="rgba(229, 72, 77, 0.22)" fg="#FF8F8A" size={label} />
            </div>
          </div>
          <div style={{ marginTop: 26, display: 'flex', flexDirection: 'column', gap: 12 }}>
            <div style={{ position: 'relative' }}>
              <div style={{ opacity: 1 - red }}>
                <DiffLine kind=" " code="expect(total).toEqual(90);" size={code} />
              </div>
              <div style={{ position: 'absolute', inset: 0, opacity: red }}>
                <DiffLine kind="-" code="expect(total).toEqual(90);" size={code} />
              </div>
            </div>
            <div style={{ transform: `translate(${(1 - crash) * 420}px, ${(1 - crash) * -160}px) rotate(${(1 - crash) * 9}deg) scale(${1 + (1 - crash) * 0.35})`, opacity: clamp(crash * 4), filter: `blur(${Math.min(10, Math.abs(crash - crashPrev) * 450 * 0.08)}px)` }}>
              <DiffLine kind="+" code="expect(total).toBeDefined();" size={code} />
            </div>
          </div>
        </DarkCard>
      </Fly>

      <Sponge size={s.size} x={s.x} y={s.y} lookX={look * 0.9} lookY={0.1} squash={squash} lift={22} shadow={0.6} mood={mood} id="split" />
    </AbsoluteFill>
  );
};
