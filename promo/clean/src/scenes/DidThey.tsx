import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { BOUNCY, clamp, ease, lerp, sp } from '../anim';
import { C, FONT } from '../theme';
import { Check, Cursor, Fly, LightCard } from '../ui/Bits';
import { moodAt } from '../ui/Face';
import { Ground } from '../ui/Ground';
import { SelBox } from '../ui/SelBox';
import { Sponge } from '../ui/Sponge';
import { Typed } from '../ui/Type';
import { useSq } from '../layout';

export const DIDTHEY_LEN = 170;
const HIT = 78; // the sponge reaches the question
const L2_END = (sq: boolean) => (sq ? 1215 : 1360); // where "Did they?" ends; the sponge stops just past it

const slideOf = (f: number) => sp(f, 56, { damping: 15, stiffness: 120, mass: 1 });
const shoveOf = (f: number) => Math.sin(clamp((f - HIT) / 18) * Math.PI) * 30 * (1 - clamp((f - HIT - 18) / 20));

export const didSponge = (f: number, sq = false) => ({
  x: lerp(2200, L2_END(sq) + 130, slideOf(f)) + shoveOf(f),
  y: 700 - 6 + Math.sin(f / 17) * 5 * clamp(f - HIT),
  size: 188,
});

// Beat 2: the agent's claim in one selection box, then the sponge shoves in the question.
export const DidThey: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const L1_W = sq ? 900 : 1150;
  const L2_X = sq ? 545 : 560;
  const box1 = ease(f, 26, 22);
  const slide = slideOf(f);
  const bump = sp(f, HIT, BOUNCY);
  const shove = shoveOf(f);
  const cur = sp(f, 4, { damping: 20, stiffness: 90 });
  const look = clamp((f - HIT - 14) / 16);
  const s = didSponge(f, sq);
  // the impact squashes the sponge flat against the words, then it springs back
  const t = f - HIT;
  const squash = t < 0 ? lerp(1.12, 1, slide) : 1 + 0.22 * Math.exp(-t / 6) * Math.cos(t * 0.5);
  const mood = moodAt(f, [
    [0, 'determined'],
    [HIT, 'surprise'],
    [HIT + 40, 'neutral'],
  ]);
  const blink = f > 150 && f < 160 ? Math.sin(((f - 150) / 10) * Math.PI) : 0;

  return (
    <AbsoluteFill style={{ overflow: 'hidden' }}>
      <Ground seed="did" glow={{ x: 960, y: 520, r: 900, color: 'rgba(20,184,102,0.10)', opacity: 1 }} />

      {/* out-of-focus props for depth */}
      <Fly x={210} y={190} w={250} h={150} r={-9} s={1.1} blur={9} o={0.75}>
        <LightCard radius={26} style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 16 }}>
          <Check size={64} />
          <span style={{ fontFamily: FONT, fontWeight: 700, fontSize: 40, color: C.ink }}>PASS</span>
        </LightCard>
      </Fly>
      <Fly x={1720} y={900} w={280} h={170} r={8} s={1.2} blur={11} o={0.7}>
        <LightCard radius={28} style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 16 }}>
          <Check size={70} />
          <span style={{ fontFamily: FONT, fontWeight: 700, fontSize: 42, color: C.ink }}>PASS</span>
        </LightCard>
      </Fly>

      {/* the claim, in the agent's selection box; it gives a little when the question lands */}
      <div style={{ position: 'absolute', left: 960 - L1_W / 2 - shove * 0.35, top: sq ? 300 : 250 }}>
        <SelBox w={L1_W} h={sq ? 170 : 200} color={C.agent} fill="rgba(109,91,246,0.05)" p={box1} handle={16}>
          <div style={{ display: 'flex', alignItems: 'center', gap: sq ? 26 : 34 }}>
            <div style={{ transform: `scale(${sp(f, 14, BOUNCY)})` }}>
              <Check size={sq ? 84 : 108} />
            </div>
            <Typed text="All tests pass." frame={f} start={2} rate={1.5} size={sq ? 108 : 142} weight={600} tracking={-0.035} accent={C.green} />
          </div>
        </SelBox>
      </div>

      {/* the one cursor: the agent that made the claim */}
      <div style={{ position: 'absolute', left: lerp(sq ? 1500 : 1820, sq ? 1110 : 1530, cur) - shove * 0.35, top: lerp(sq ? 110 : 60, sq ? 190 : 150, cur), opacity: clamp(cur * 3) }}>
        <Cursor size={46} />
        <div style={{ marginLeft: 30, marginTop: -6, background: C.agent, color: '#fff', fontFamily: FONT, fontWeight: 600, fontSize: sq ? 48 : 40, padding: '6px 18px', borderRadius: 12, display: 'inline-block' }}>
          Your agent
        </div>
      </div>

      {/* the question, shoved in by the sponge */}
      <div style={{ position: 'absolute', left: L2_X + shove, top: sq ? 618 : 606, transform: `scale(${1 + 0.04 * (1 - bump)})`, transformOrigin: 'right center' }}>
        <Typed text="Did they?" frame={f} start={HIT + 2} rate={2.6} settle={18} size={sq ? 150 : 172} weight={600} tracking={-0.04} accent={C.green} sweepHold={3} />
      </div>
      {/* the sponge's trail as it slides in on the line */}
      <div style={{ position: 'absolute', left: s.x + 90, top: 794, width: Math.max(0, 2200 - s.x) * (1 - clamp((f - HIT) / 20)), height: 6, borderRadius: 3, background: C.green, opacity: 0.5 }} />
      <Sponge size={s.size} x={s.x} y={s.y} squash={squash} tilt={lerp(-16, 0, slide)} lookX={lerp(-0.9, -0.6, look)} lookY={lerp(0, -0.7, look)} blink={blink} lift={0} shadow={0.55} mood={mood} id="did" />
    </AbsoluteFill>
  );
};
