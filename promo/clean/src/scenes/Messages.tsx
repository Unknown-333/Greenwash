import React from 'react';
import { AbsoluteFill, useCurrentFrame } from 'remotion';
import { clamp, ease, lerp, sp } from '../anim';
import { C, FONT, MONO } from '../theme';
import { Check, Chip, Cursor, LightCard } from '../ui/Bits';
import { AgentBot } from '../ui/AgentBot';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';
import { useSq } from '../layout';
import { MOODS, moodAt } from '../ui/Face';
import { Typed } from '../ui/Type';

export const MESSAGES_LEN = 240;
export const CLICK = 150;

type Msg = { who: 'agent' | 'gw'; text: string; tag?: string; w: number; at: number };

// The Claude Code loop, told as a chat: the agent claims green, greenwash's Stop hook sends
// it back with the finding (weakened-assertion is the real finding name), the agent fixes the
// code, and the next stop has no findings. The person makes the final call.
const MSGS: Msg[] = [
  { who: 'agent', text: 'Done. All tests pass.', w: 640, at: 0 },
  { who: 'gw', text: 'greenwash: this session weakened the test suite.', w: 1290, at: 32 },
  { who: 'agent', text: 'Fixed the code. Test restored.', w: 820, at: 78 },
];

const ROW_YW = [40, 178, 316];
const CARD_HW = 118;
const LEFTW = 508;
const AV_XW = 405;

const Label: React.FC<{ who: Msg['who'] }> = ({ who }) => (
  <span style={{ fontFamily: FONT, fontWeight: 600, fontSize: 30, letterSpacing: '-0.015em', color: who === 'agent' ? C.agent : C.greenDeep }}>
    {who === 'agent' ? 'Your agent' : 'greenwash'}
  </span>
);

const BIG_YW = 476;
const bigOf = (f: number) => sp(f, 112, { damping: 16, stiffness: 130 });
export const msgSponge = (f: number, sq = false) => ({ x: sq ? 500 : AV_XW, y: (sq ? 545 : BIG_YW) + (sq ? 128 : 135) + (1 - bigOf(f)) * 40, size: 150 });

export const Messages: React.FC<{ frameOffset?: number }> = ({ frameOffset = 0 }) => {
  const f = useCurrentFrame() + frameOffset;
  const sq = useSq();
  const ROW_Y = sq ? [60, 196, 404] : ROW_YW;
  const HS = sq ? [116, 188, 116] : [CARD_HW, CARD_HW, CARD_HW];
  const WS = sq ? [640, 880, 880] : MSGS.map((m) => m.w);
  const LEFT = sq ? 590 : LEFTW;
  const AV_X = sq ? 500 : AV_XW;
  const BIG_Y = sq ? 545 : BIG_YW;
  const BTN_FS = sq ? 48 : 40;
  const big = bigOf(f);
  const press = f >= CLICK ? 1 - 0.06 * Math.exp(-(f - CLICK) / 5) * Math.sin(((f - CLICK) / 10) * Math.PI) : 1;
  const merged = f >= CLICK + 3;
  const ring = ease(f, CLICK, 80);
  const cur = sp(f, 122, { damping: 20, stiffness: 90 });
  const BTN_X = sq ? 1160 : 960;
  const BTN_Y = BIG_Y + (sq ? 176 : 196);

  return (
    <AbsoluteFill style={{ overflow: 'hidden' }}>
      <Ground seed="msgs" />

      {/* the click ripple */}
      {f >= CLICK ? (
        <div
          style={{
            position: 'absolute',
            left: BTN_X - 600,
            top: BTN_Y - 600,
            width: 1200,
            height: 1200,
            borderRadius: '50%',
            border: `${lerp(10, 54, ring)}px solid rgba(20, 184, 102, ${0.24 * (1 - ring * 0.45)})`,
            transform: `scale(${lerp(0.12, 1, ring)})`,
            boxSizing: 'border-box',
          }}
        />
      ) : null}

      {MSGS.map((m, i) => {
        const p = sp(f, m.at, { damping: 15, stiffness: 150, mass: 0.9 });
        const a = sp(f, m.at - 4, { damping: 11, stiffness: 180, mass: 0.8 });
        const y = ROW_Y[i] + (1 - p) * 60;
        return (
          <React.Fragment key={i}>
            <div style={{ position: 'absolute', left: AV_X - 60, top: ROW_Y[i] + HS[i] / 2 - 60 + (1 - a) * 40, transform: `scale(${a})`, opacity: clamp(a * 3) }}>
              {m.who === 'agent' ? <AgentBot size={120} id={`ag${i}`} /> : null}
            </div>
            {m.who === 'gw' ? (
              <Sponge size={124} x={AV_X} y={ROW_Y[i] + HS[i] / 2 + (1 - a) * 40} squash={lerp(0.7, 1, a)} lookX={0.6} lift={10} shadow={0.4 * a} mood={MOODS.determined} id={`gw${i}`} style={{ opacity: clamp(a * 3) }} />
            ) : null}
            <div
              style={{
                position: 'absolute',
                left: LEFT,
                top: y,
                width: WS[i],
                height: HS[i],
                transformOrigin: 'left center',
                transform: `scale(${lerp(0.86, 1, p)})`,
                opacity: clamp(p * 2.5),
              }}
            >
              <LightCard radius={44} pad="0 44px">
                <div style={{ height: '100%', display: 'flex', flexDirection: 'column', justifyContent: 'center' }}>
                  {sq && m.who === 'gw' ? (
                    <>
                      <Typed text="greenwash: this session" frame={f} start={m.at + 6} rate={0.9} settle={12} size={48} weight={500} tracking={0} font={MONO} style={{ fontVariantLigatures: 'none' }} accent={C.green} />
                      <Typed text="weakened the test suite." frame={f} start={m.at + 32} rate={0.9} settle={12} size={48} weight={500} tracking={0} font={MONO} style={{ fontVariantLigatures: 'none' }} accent={C.green} />
                    </>
                  ) : (
                  <Typed text={m.text} frame={f} start={m.at + 6} rate={0.9} settle={12} size={m.who === 'gw' ? 40 : 52} weight={500} tracking={m.who === 'gw' ? 0 : -0.025} font={m.who === 'gw' ? MONO : FONT} style={{ fontVariantLigatures: 'none' }} accent={m.who === 'gw' ? C.green : C.agent} />
                  )}
                </div>
              </LightCard>
            </div>
          </React.Fragment>
        );
      })}

      {/* the last card: greenwash has nothing left to report, the person decides */}
      <Sponge size={150} x={AV_X} y={msgSponge(f, sq).y} squash={lerp(0.7, 1, big) * (f >= CLICK ? 1 + 0.12 * Math.exp(-(f - CLICK) / 8) * Math.cos((f - CLICK) / 3) : 1)} lookX={lerp(0.6, 1, cur)} lookY={lerp(0, 0.5, cur)} lift={30} shadow={0.6 * big} mood={moodAt(f, [[0, 'neutral'], [118, 'happy'], [CLICK, 'wink'], [CLICK + 50, 'happy']])} id="gwbig" style={{ opacity: clamp(big * 3) }} />
      <div
        style={{
          position: 'absolute',
          left: LEFT,
          top: BIG_Y + (1 - big) * 70,
          width: sq ? 880 : 1060,
          height: sq ? 262 : 270,
          transformOrigin: 'left center',
          transform: `scale(${lerp(0.86, 1, big)})`,
          opacity: clamp(big * 2.5),
        }}
      >
        <LightCard radius={50} pad={sq ? '30px 40px' : '38px 48px'}>
          <div style={{ marginTop: 4 }}>
            <Typed text="greenwash: clean." frame={f} start={118} rate={1.2} settle={12} size={54} weight={500} tracking={0} font={MONO} accent={C.green} />
          </div>
          <div style={{ display: 'flex', gap: 24, marginTop: 34 }}>
            <div style={{ height: 92, padding: '0 64px', borderRadius: 46, background: '#EEECE7', display: 'flex', alignItems: 'center', fontFamily: FONT, fontWeight: 500, fontSize: BTN_FS, color: C.ink, letterSpacing: '-0.02em' }}>
              Review diff
            </div>
            <div
              style={{
                height: 92,
                width: 300,
                borderRadius: 46,
                background: merged ? `linear-gradient(180deg, #1FC575 0%, ${C.green} 100%)` : C.ink,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 14,
                fontFamily: FONT,
                fontWeight: 600,
                fontSize: BTN_FS,
                color: '#FFFFFF',
                letterSpacing: '-0.02em',
                transform: `scale(${press})`,
                boxShadow: merged ? '0 10px 24px rgba(20,184,102,0.35), inset 0 1px 0 rgba(255,255,255,0.35)' : '0 8px 18px rgba(0,0,0,0.18)',
              }}
            >
              {merged ? <Check size={40} color="#FFFFFF" ring={false} /> : null}
              {merged ? 'Merged' : 'Merge'}
            </div>
          </div>
        </LightCard>
      </div>

      {/* the person's pointer and its label */}
      <div style={{ position: 'absolute', left: lerp(1500, BTN_X + 10, cur), top: lerp(1120, BTN_Y + 4, cur), transform: `scale(${f >= CLICK ? 1 - 0.1 * Math.exp(-(f - CLICK) / 6) : 1})`, transformOrigin: 'top left', opacity: clamp(cur * 3) }}>
        <Cursor size={46} />
        <div style={{ position: 'absolute', left: 44, top: 30, background: C.ink, color: '#fff', fontFamily: FONT, fontWeight: 500, fontSize: sq ? 48 : 40, padding: '8px 24px', borderRadius: 30, letterSpacing: '-0.02em' }}>
          You
        </div>
      </div>

      <div style={{ position: 'absolute', left: 0, width: 1920, top: sq ? 836 : 818, textAlign: 'center' }}>
        <Typed text="Then you merge." frame={f} start={CLICK + 10} rate={1.6} size={sq ? 88 : 104} weight={500} tracking={-0.03} sweepHold={0} />
      </div>
    </AbsoluteFill>
  );
};
