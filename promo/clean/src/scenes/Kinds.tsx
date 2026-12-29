import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { clamp, easeIO, lerp, sp } from '../anim';
import { C, FONT, MONO } from '../theme';
import { LightCard } from '../ui/Bits';
import { moodAt } from '../ui/Face';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';
import { Typed } from '../ui/Type';
import { useSq } from '../layout';

export const KINDS_LEN = 326;

// One word and one code line per finding type; the tag is the real finding name (README table).
// Each card stays red: the sponge scrubs it and stamps it CAUGHT (never a green "approved" look).
const KINDS = [
  { word: 'Skipped', code: "it.skip('rounds to cents', () => {", tag: 'disabled-test' },
  { word: 'Loosened', code: 'expect(total).toBeDefined();', tag: 'weakened-assertion' },
  { word: 'Deleted', code: "it('taxes a 10 dollar item', () => {", tag: 'deleted-test', strike: true },
  { word: 'Silenced', code: '"test": "jest || true"', tag: 'weakened-config' },
];
const T0 = 12;
const SLOT = 72; // a card slot; each card sits still and readable for 60 frames (1.0 s) of it
const STAMP = 40; // slot frame the stamp lands

// Card geometry. The sponge only ever moves beside or under the card, so it never covers its text.
const kg = (sq: boolean) => {
  const CX = sq ? 960 : 900;
  const CY = sq ? 560 : 600;
  const CW = sq ? 1060 : 1140;
  const CH = sq ? 390 : 340;
  const SIZE = sq ? 140 : 160;
  const EDGE_Y = CY + CH / 2 + 0.45 * SIZE - 16; // sponge rides the card's bottom lip
  return { CX, CY, CW, CH, SIZE, EDGE_Y, HOME: { x: sq ? 1330 : 1700, y: sq ? 905 : EDGE_Y }, R_END: CX + CW / 2 - 90, L_END: CX - CW / 2 + 90 };
};

const slotOf = (f: number) => clamp(Math.floor((f - T0) / SLOT), 0, KINDS.length - 1);

// The sponge: waits at home, hops onto the card's lower lip, scrubs along it, slides home underneath.
export const kindsSponge = (f: number, sq = false) => {
  const { HOME, EDGE_Y, R_END, L_END, SIZE: size } = kg(sq);
  const i = slotOf(f);
  const s = f - (T0 + i * SLOT);
  if (f < T0 + 20 || s < 20) return { ...HOME, y: HOME.y + Math.sin(f / 15) * 4, size };
  if (s < 30) {
    const u = easeIO(s, 20, 10);
    return { x: lerp(HOME.x, R_END, u), y: lerp(HOME.y, EDGE_Y, u) - Math.sin(Math.PI * u) * 80, size };
  }
  if (s < 46) {
    const u = easeIO(s, 30, 16);
    return { x: lerp(R_END, L_END, u), y: EDGE_Y + Math.abs(Math.sin(s * 1.6)) * 7, size };
  }
  const u = easeIO(s, 46, 14);
  return { x: lerp(L_END, HOME.x, u), y: lerp(EDGE_Y, HOME.y, u) + Math.sin(Math.PI * u) * 40, size };
};

export const Kinds: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const { CX, CY, CW, CH, R_END } = kg(sq);
  const sp0 = kindsSponge(f, sq);
  const sp1 = kindsSponge(f - 1, sq);
  const i = slotOf(f);
  const s = f - (T0 + i * SLOT);
  // squash and stretch: stretch in the hops, squash on each landing (card lip at 30, home at 60)
  const vy = sp0.y - sp1.y;
  const vx = sp0.x - sp1.x;
  let squash = 1 + Math.min(0.2, Math.abs(vx) * 0.004) - Math.min(0.2, Math.abs(vy) * 0.008);
  [30, 60].forEach((k) => {
    const t = s - k;
    if (t >= 0) squash += 0.2 * Math.exp(-t / 5) * Math.cos(t * 0.6);
  });
  const mood = moodAt(s, [
    [0, 'neutral'],
    [22, 'determined'],
    [STAMP, 'surprise'],
    [54, 'happy'],
  ]);

  return (
    <AbsoluteFill style={{ overflow: 'hidden' }}>
      <Ground seed="kinds" glow={{ x: CX, y: CY, r: 900, color: 'rgba(229,72,77,0.08)', opacity: 1 }} />
      <div style={{ position: 'absolute', left: 0, width: 1920, top: sq ? 140 : 140, display: 'flex', justifyContent: 'center' }}>
        <Typed text="Keep your tests honest." frame={f} start={4} rate={2.2} size={sq ? 96 : 112} weight={600} tracking={-0.035} accent={C.green} sweepHold={3} />
      </div>
      {KINDS.map((k, j) => {
        const st = T0 + j * SLOT;
        const IN_CFG = { damping: 18, stiffness: 260, mass: 0.8 };
        const OUT_CFG = { damping: 20, stiffness: 220, mass: 0.8 };
        const p = sp(f, st - 8, IN_CFG);
        const out = sp(f, st + SLOT - 6, OUT_CFG);
        const outPrev = sp(f - 1, st + SLOT - 6, OUT_CFG);
        if (f < st - 10 || (j < KINDS.length - 1 && out > 0.999)) return null;
        const last = j === KINDS.length - 1;
        // scrubbed area follows the sponge from the right end leftwards (a lighter red, not green)
        const wiped = f < st + 30 ? 0 : f >= st + 46 ? 1 : clamp((R_END + 90 - sp0.x) / CW) * 1.08;
        const stamp = sp(f, st + STAMP, { damping: 12, stiffness: 260, mass: 0.7 });
        const x = CX - (last ? 0 : out * 1600);
        const y = lerp(CY + 640, CY, p);
        const r = lerp(7, 0, p) - (last ? 0 : out * 10);
        return (
          <div key={j} style={{ position: 'absolute', left: x - CW / 2, top: y - CH / 2, width: CW, height: CH, transform: `rotate(${r}deg) scale(${lerp(0.9, 1, p)})`, filter: last ? undefined : `blur(${Math.min(12, Math.abs(out - outPrev) * 1600 * 0.06)}px)` }}>
            <LightCard radius={36} pad={sq ? '28px 40px' : '30px 52px'}>
              <div style={{ position: 'absolute', inset: 0, background: '#FCE9E7' }} />
              <div style={{ position: 'absolute', top: 0, bottom: 0, right: 0, width: `${wiped * 100}%`, background: 'rgba(255,255,255,0.45)' }} />
              <div style={{ position: 'relative', display: 'flex', flexDirection: 'column', alignItems: 'flex-start' }}>
                <span style={{ fontFamily: FONT, fontWeight: 700, fontSize: sq ? 80 : 86, lineHeight: 1.15, letterSpacing: '-0.035em', color: C.red }}>{k.word}</span>
                <div style={{ marginTop: sq ? 14 : 10, letterSpacing: sq ? '-0.06em' : 0, fontFamily: MONO, fontSize: sq ? 48 : 44, color: C.ink, fontVariantLigatures: 'none', whiteSpace: 'pre', textDecoration: k.strike ? 'line-through' : undefined, textDecorationColor: C.red, textDecorationThickness: 4 }}>
                  {k.code}
                </div>
                <span style={{ marginTop: sq ? 22 : 18, display: 'inline-flex', alignItems: 'center', fontFamily: MONO, fontWeight: 500, fontSize: sq ? 48 : 40, color: C.red, background: 'rgba(229,72,77,0.12)', borderRadius: 38, height: sq ? 76 : 66, padding: '0 26px' }}>
                  {k.tag}
                </span>
              </div>
              {/* the stamp: slammed on from above the card, then it sits */}
              <div style={{ position: 'absolute', right: sq ? 40 : 52, bottom: sq ? 92 : 54, transform: `rotate(-5deg) scale(${lerp(2.2, 1, stamp)})`, transformOrigin: 'center', opacity: clamp(stamp * 4), fontFamily: FONT, fontWeight: 800, fontSize: 56, letterSpacing: '0.06em', color: C.red, border: `6px solid ${C.red}`, borderRadius: 16, padding: '2px 22px', lineHeight: 1.1, background: 'rgba(255,255,255,0.55)' }}>
                CAUGHT
              </div>
            </LightCard>
          </div>
        );
      })}
      <Sponge size={sp0.size} x={sp0.x} y={sp0.y} squash={squash} tilt={clamp(vx * 0.4, -14, 14)} lookX={vx < -1 ? -1 : -0.7} lookY={-0.4} lift={0} shadow={0.5} mood={mood} id="kinds" />
    </AbsoluteFill>
  );
};
