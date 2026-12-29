import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { BOUNCY, clamp, ease, easeIn, lerp, sp } from '../anim';
import { C, FONT, MONO, SHADOW_LIGHT } from '../theme';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';
import { moodAt } from '../ui/Face';
import { Typed } from '../ui/Type';
import { useSq } from '../layout';

export const END_LEN = 240;
const LAND = 34; // the film's transition sponge lands here first; the scene takes over at LAND

const slideOf = (f: number) => sp(f, LAND + 8, { damping: 18, stiffness: 110 });
// Square: the sponge stays centred on top and the name sits under it.
export const endSponge = (f: number, sq = false) => {
  const t = Math.max(0, f - LAND);
  return { x: sq ? 960 : lerp(960, 452, slideOf(f)), y: (sq ? 280 : 400) + Math.sin(f / 20) * 3 * clamp(t / 30), size: sq ? 210 : 230 };
};

// The end card: the sponge drops, becomes the logo, the name and the call to action settle.
export const End: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const t = Math.max(0, f - LAND);
  const y = 400;
  const squash = 1 + 0.1 * Math.exp(-t / 6) * Math.cos(t * 0.55);
  const slide = slideOf(f);
  const cta = sp(f, LAND + 46, { damping: 15, stiffness: 140 });
  const url = ease(f, LAND + 60, 24);
  const blink = f > 300 && f < 310 ? Math.sin(((f - 300) / 10) * Math.PI) : 0;
  const mood = moodAt(f, [
    [0, 'surprise'],
    [LAND, 'happy'],
    [150, 'wink'],
    [176, 'happy'],
  ]);
  const sx = endSponge(f, sq).x;

  return (
    <AbsoluteFill style={{ overflow: 'hidden' }}>
      <Ground seed="end" glow={{ x: 960, y: 420, r: 900, color: 'rgba(20,184,102,0.12)', opacity: 1 }} />
      <Sponge size={endSponge(f, sq).size} x={sx} y={endSponge(f, sq).y} squash={squash} blink={blink} lookX={0.5 * slide} lookY={-0.1} lift={0} shadow={0.6} mood={mood} id="end" />
      <div style={{ position: 'absolute', left: sq ? 960 : sx + 170, top: sq ? 400 : 300, transform: sq ? 'translateX(-50%)' : undefined, opacity: clamp(slide * 2) }}>
        <Typed text="greenwash" frame={f} start={LAND + 10} rate={2} settle={20} size={sq ? 180 : 210} weight={600} tracking={-0.045} accent={C.green} sweepHold={4} />
      </div>
      <div style={{ position: 'absolute', left: 0, right: 0, top: sq ? 636 : 590, display: 'flex', justifyContent: 'center' }}>
        <Typed text="Make green mean it." frame={f} start={LAND + 34} rate={1.4} size={sq ? 64 : 76} weight={500} tracking={-0.03} color={C.ink2} accent={C.green} />
      </div>
      <div style={{ position: 'absolute', left: 0, right: 0, top: sq ? 746 : 744, display: 'flex', justifyContent: 'center', alignItems: 'center', gap: 28 }}>
        <div
          style={{
            transform: `translateY(${(1 - cta) * 40}px) scale(${lerp(0.9, 1, cta)})`,
            opacity: clamp(cta * 2),
            height: 96,
            padding: '0 44px',
            borderRadius: 48,
            display: 'flex',
            alignItems: 'center',
            gap: 18,
            background: `linear-gradient(180deg, #1CC572 0%, ${C.green} 55%, ${C.greenDeep} 100%)`,
            boxShadow: `inset 0 1px 0 rgba(255,255,255,0.35), 0 2px 0 ${C.greenDeep}, ${SHADOW_LIGHT}`,
            color: '#fff',
            fontFamily: FONT,
            fontWeight: 600,
            fontSize: sq ? 48 : 46,
            letterSpacing: '-0.02em',
          }}
        >
          <svg width={44} height={44} viewBox="0 0 24 24">
            <path d="M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.4l-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z" fill="#fff" />
          </svg>
          Star it on GitHub
        </div>
      </div>
      <div style={{ position: 'absolute', left: 0, right: 0, top: sq ? 876 : 880, textAlign: 'center', fontFamily: MONO, fontSize: 56, letterSpacing: sq ? '-0.06em' : 0, fontWeight: 500, color: C.ink, opacity: url, transform: `translateY(${(1 - url) * 16}px)` }}>
        github.com/Unknown-333/Greenwash
      </div>
    </AbsoluteFill>
  );
};
