import React from 'react';
import { clamp, lerp } from '../anim';

// The sponge's face as blendable numbers, so moods change smoothly instead of popping.
export type Mood = {
  smile: number; // -1 frown .. 1 big smile
  open: number; // 0 closed .. 1 open mouth
  round: number; // 0 wide .. 1 small "o"
  eye: number; // eye height scale (1 normal, 1.25 surprised, 0.75 determined)
  happy: number; // 0 pill eyes .. 1 "^ ^" arcs
  wink: number; // 0 .. 1 right eye shut into an arc
  brow: number; // 0 none .. 1 determined brows
};

export const MOODS: Record<string, Mood> = {
  neutral: { smile: 0.35, open: 0, round: 0, eye: 1, happy: 0, wink: 0, brow: 0 },
  happy: { smile: 1, open: 0.75, round: 0, eye: 1, happy: 1, wink: 0, brow: 0 },
  surprise: { smile: 0, open: 0.9, round: 1, eye: 1.28, happy: 0, wink: 0, brow: 0 },
  wink: { smile: 0.9, open: 0.35, round: 0, eye: 1, happy: 0, wink: 1, brow: 0 },
  determined: { smile: -0.15, open: 0, round: 0, eye: 0.78, happy: 0, wink: 0, brow: 1 },
  worried: { smile: -0.5, open: 0.15, round: 0.3, eye: 1.1, happy: 0, wink: 0, brow: 0 },
};

export const mixMood = (a: Mood, b: Mood, t: number): Mood => {
  const k = clamp(t);
  const o = {} as Mood;
  (Object.keys(a) as (keyof Mood)[]).forEach((key) => {
    o[key] = lerp(a[key], b[key], k);
  });
  return o;
};

// Picks the mood at frame f from a list of [frame, mood name] keys, blending over 8 frames.
export const moodAt = (f: number, keys: [number, string][]): Mood => {
  let m = MOODS[keys[0][1]];
  for (let i = 1; i < keys.length; i++) {
    m = mixMood(m, MOODS[keys[i][1]], (f - keys[i][0]) / 8);
  }
  return m;
};

const INK = '#5A2E00';

// Drawn in the face frame: centre between the eyes, x along the eye line.
export const Face: React.FC<{ m: Mood; blink: number; gid: (n: string) => string; night?: boolean }> = ({ m, blink, gid }) => {
  const eyeH = 40 * m.eye * (1 - 0.88 * blink);
  const eyeW = 21 * (1 + (m.eye - 1) * 0.5);
  const pill = (cx: number, shut: number) => (
    <g transform={`translate(${cx} 0) rotate(-13)`}>
      <rect x={-eyeW / 2} y={-(eyeH * (1 - shut)) / 2 - 0.01} width={eyeW} height={Math.max(0.01, eyeH * (1 - shut))} rx={eyeW / 2} fill={`url(#${gid('eye')})`} opacity={1 - shut * 0.9} />
      {shut > 0.02 ? (
        <path d="M-12 4 Q 0 -10 12 4" stroke="#FFFFFF" strokeWidth={8} strokeLinecap="round" fill="none" opacity={shut} />
      ) : null}
    </g>
  );
  // mouth: an upper lip curve and a lower curve; their gap is the open mouth
  const w = lerp(30, 15, m.round);
  const up = m.smile * 7 - m.round * 6 * m.open;
  const low = up + m.open * 20 + m.smile * 4 * m.open;
  const mouth = `M${-w / 2} 0 Q 0 ${up * 2} ${w / 2} 0 Q 0 ${low * 2} ${-w / 2} 0 Z`;
  const browA = 1 - m.brow;
  return (
    <g>
      {pill(-23.4, Math.max(m.happy, 0))}
      {pill(23.4, Math.max(m.happy, m.wink))}
      {m.brow > 0.02 ? (
        <g opacity={m.brow} stroke={INK} strokeWidth={7} strokeLinecap="round">
          <line x1={-38} y1={-33 - browA * 6} x2={-12} y2={-29} />
          <line x1={36} y1={-35 - browA * 6} x2={12} y2={-29} />
        </g>
      ) : null}
      <g transform="translate(-5 35)">
        <path d={mouth} fill={INK} stroke={INK} strokeWidth={5} strokeLinejoin="round" />
        {m.open > 0.3 ? <ellipse cx={0} cy={low * 0.9} rx={w * 0.22} ry={Math.max(0.1, m.open * 4)} fill="#E8664F" opacity={clamp((m.open - 0.3) * 2) * (1 - m.round)} /> : null}
      </g>
    </g>
  );
};
