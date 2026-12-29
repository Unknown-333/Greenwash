import React from 'react';
import { AbsoluteFill, random, useCurrentFrame } from 'remotion';
import { BOUNCY, clamp, easeIn, lerp, sp } from '../anim';
import { C, FONT, MONO } from '../theme';
import { Check, DarkCard, Fly, LightCard } from '../ui/Bits';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';
import { useSq } from '../layout';
import { moodAt } from '../ui/Face';

export const CAUGHT_LEN = 200;
const SWAP = 126; // word changes while it is buried
const BURST = 134; // sponge lands, cards fly off

// Real cheat patterns greenwash reports (README finding table).
const FACES = ['it.skip', 'toBeDefined()', 'xit', 'deleted-test', 'PASS', '@pytest.mark.skip', 'it.todo', 'describe.skip', 'retryTimes', 'PASS', 't.skip()', 'xfail', 'it.only', 'PASS', '|| true', '.skip'];

const cards = FACES.map((t, i) => {
  const r = (k: string) => random(`c-${i}-${k}`);
  const dark = r('d') < 0.35;
  return {
    t,
    dark,
    pass: t === 'PASS',
    x: 260 + r('x') * 1400,
    y: 380 + r('y') * 360,
    w: t === 'PASS' ? 230 : 130 + t.length * 26,
    h: 120,
    rot: (r('r') - 0.5) * 34,
    at: 88 + i * 2.2, // the word reads whole and alone before the first card falls
  };
});

const Face: React.FC<{ c: (typeof cards)[number]; sq?: boolean }> = ({ c, sq }) => {
  const inner = c.pass ? (
    <div style={{ display: 'flex', alignItems: 'center', gap: 16, height: '100%', justifyContent: 'center' }}>
      <Check size={56} />
      <span style={{ fontFamily: FONT, fontWeight: 700, fontSize: sq ? 48 : 40, color: C.ink }}>PASS</span>
    </div>
  ) : (
    <div style={{ display: 'flex', alignItems: 'center', height: '100%', justifyContent: 'center', fontFamily: MONO, fontWeight: 600, fontSize: sq ? 48 : 42, color: c.dark ? '#FF8E8A' : C.red, fontVariantLigatures: 'none', whiteSpace: 'nowrap' }}>
      {c.t}
    </div>
  );
  return c.dark ? <DarkCard radius={24}>{inner}</DarkCard> : <LightCard radius={24}>{inner}</LightCard>;
};

// Square: the word is 290 px instead of 470, so the sponge's perch on the "t" moves with it.
const REST = (sq: boolean) => (sq ? 338 : 277);
const caughtY = (f: number, sq = false) => {
  const drop = easeIn(f, BURST - 18, 18);
  const r = REST(sq);
  return f < BURST ? lerp(-260, r, drop) : r + Math.sin((f - BURST) / 18) * 5 - 40 * Math.sin(Math.PI * clamp((f - BURST) / 22)) * (1 - clamp((f - BURST) / 22));
};
export const caughtSponge = (f: number, sq = false) => ({ x: sq ? 1310 : 1526, y: caughtY(f, sq), size: sq ? 170 : 210 });

export const Caught: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const before = f < SWAP;
  const wordIn = sp(f, before ? 0 : SWAP, before ? { damping: 16, stiffness: 140 } : BOUNCY);
  const sy = caughtY(f, sq);
  const drop = easeIn(f, BURST - 18, 18);
  const squash = f < BURST ? lerp(1, 0.86, drop) : 1 + 0.28 * Math.exp(-(f - BURST) / 6) * Math.cos((f - BURST) * 0.55);

  return (
    <AbsoluteFill style={{ overflow: 'hidden' }}>
      <Ground seed="caught" glow={{ x: 960, y: 560, r: 900, color: before ? 'rgba(229,72,77,0.08)' : 'rgba(20,184,102,0.16)', opacity: 1 }} />

      <div style={{ position: 'absolute', left: 0, right: 0, top: sq ? 330 : 210, display: 'flex', justifyContent: 'center', transform: `scale(${lerp(before ? 1.08 : 0.9, 1, wordIn)})` }}>
        <div
          style={{
            fontFamily: FONT,
            fontWeight: 700,
            fontSize: sq ? 290 : 470,
            lineHeight: 1.3,
            letterSpacing: '-0.055em',
            color: before ? C.ink : C.green,
            backgroundImage: before ? undefined : `linear-gradient(180deg, #2BD27F 0%, ${C.green} 45%, ${C.greenDeep} 100%)`,
            WebkitBackgroundClip: before ? undefined : 'text',
            WebkitTextFillColor: before ? undefined : 'transparent',
            filter: before ? undefined : 'drop-shadow(0 24px 40px rgba(11,154,82,0.25))',
          }}
        >
          {before ? 'Cheats' : 'caught.'}
        </div>
      </div>

      {cards.map((c, i) => {
        const p = sp(f, c.at, { damping: 13, stiffness: 150, mass: 0.9 });
        const pPrev = sp(f - 1, c.at, { damping: 13, stiffness: 150, mass: 0.9 });
        const out = easeIn(f, BURST + (i % 5), 26);
        const outPrev = easeIn(f - 1, BURST + (i % 5), 26);
        const cx0 = sq ? 960 + (c.x - 960) * 0.64 : c.x;
        const cy0 = sq ? 560 + (c.y - 560) * 0.9 : c.y;
        const ang = Math.atan2(cy0 - 560, cx0 - 960);
        const fly = out * 1500;
        const x = cx0 + Math.cos(ang) * fly;
        const y = lerp(-300, cy0, p) + Math.sin(ang) * fly;
        const speed = Math.abs(p - pPrev) * (c.y + 300) + Math.abs(out - outPrev) * 1500;
        return (
          <Fly key={i} x={x} y={y} w={sq ? c.w * 1.15 : c.w} h={c.h} r={lerp(c.rot * 2.4, c.rot, p) + out * c.rot * 2} s={1 + out * 0.5} blur={Math.min(18, speed * 0.25)} o={clamp(p * 4)}>
            <Face c={c} sq={sq} />
          </Fly>
        );
      })}

      <Sponge size={caughtSponge(f, sq).size} x={caughtSponge(f, sq).x} y={sy} squash={squash} lookX={-0.6} lookY={0.4} lift={0} shadow={0.35} mood={moodAt(f, [[0, 'surprise'], [BURST, 'happy']])} id="caught" />
    </AbsoluteFill>
  );
};
