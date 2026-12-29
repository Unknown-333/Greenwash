import React from 'react';
import { clamp, lerp } from '../anim';
import { moodAt } from '../ui/Face';
import { Sponge } from '../ui/Sponge';
import { whip } from './cam';

export type Pt = { x: number; y: number; size: number };

// Three transition kinds, all carried by the sponge:
//  whip: the camera pans with directional motion blur and the sponge leaps ahead of it;
//  iris: the next shot opens in a circle that grows out from the sponge as it jumps;
//  zoom: the camera dives into the sponge until it fills the frame, and comes out in the next shot.
export type Kind = 'whip' | 'iris' | 'zoom';
export const HALF_OF: Record<Kind, number> = { whip: 13, iris: 15, zoom: 18 };
export const WIND = 6; // anticipation before the launch
export const SETTLE = 18; // landing wobble after the transition ends
export const COVER = 2700; // sponge width that covers the whole frame from the centre

export type Flight = {
  kind: Kind;
  a: number; // first frame (transition start)
  b: number; // transition ends
  p0: Pt;
  target: (f: number) => Pt; // screen position of the landing spot (or the exit point) at frame f
  land: boolean;
  night?: boolean;
  hop?: number;
};

const glerp = (a: number, b: number, t: number) => a * Math.pow(b / a, t);

export const posAt = (fl: Flight, f: number) => {
  if (fl.kind === 'zoom') {
    const m = (fl.a + fl.b) / 2;
    if (f < m) {
      const t = clamp((f - fl.a) / (m - fl.a));
      const u = t * t;
      return { x: lerp(fl.p0.x, 960, u), y: lerp(fl.p0.y, 540, u), size: glerp(fl.p0.size, COVER, u), w: 1 };
    }
    const tg = fl.target(Math.min(f, fl.b + SETTLE));
    const t = clamp((f - m) / (fl.b - m));
    const u = 1 - (1 - t) * (1 - t);
    return { x: lerp(960, tg.x, u), y: lerp(540, tg.y, u), size: glerp(COVER, tg.size, u), w: 1 };
  }
  const g = whip((f - fl.a - WIND) / (fl.b - fl.a - WIND));
  const t = fl.target(Math.min(f, fl.b + SETTLE));
  const hop = (fl.hop ?? 150) * Math.sin(Math.PI * g);
  const size = lerp(fl.p0.size, t.size, g) * (1 + 0.16 * Math.sin(Math.PI * g));
  let x = lerp(fl.p0.x, t.x, g);
  let y = lerp(fl.p0.y, t.y, g) - hop;
  // wind-up: sink and lean back before the jump
  const w = clamp((f - fl.a) / WIND);
  const back = Math.sin(w * Math.PI) * (1 - g);
  const dx = t.x - fl.p0.x;
  const dy = t.y - fl.p0.y;
  const len = Math.max(1, Math.hypot(dx, dy));
  x -= (dx / len) * 22 * back;
  y -= (dy / len) * 22 * back;
  return { x, y, size, w };
};

export const Driver: React.FC<{ fl: Flight; f: number; id: string }> = ({ fl, f, id }) => {
  const end = fl.b + (fl.land ? SETTLE : 0);
  if (f < fl.a || f >= end) return null;
  const p = posAt(fl, f);
  const q = posAt(fl, f - 1);
  const vx = p.x - q.x;
  const vy = p.y - q.y;
  const speed = Math.hypot(vx, vy);
  const zoom = fl.kind === 'zoom';
  let squash = 1;
  if (f >= fl.b) {
    const t = f - fl.b;
    squash = 1 + 0.26 * Math.exp(-t / 5) * Math.cos(t * 0.55);
  } else if (zoom) {
    squash = 1;
  } else if (f < fl.a + WIND) {
    squash = 1 + 0.2 * Math.sin((p.w * Math.PI) / 2);
  } else {
    const st = 1 + Math.min(0.3, speed * 0.005);
    const hz = Math.abs(vx) / (Math.abs(vx) + Math.abs(vy) + 0.001);
    squash = lerp(1 / st, st, hz);
  }
  const tilt = zoom || f >= fl.b ? 0 : clamp(vx * 0.12, -18, 18);
  const blur = zoom ? Math.min(10, Math.abs(Math.log(p.size / q.size)) * 30) : Math.min(9, speed * 0.05);
  const mood = moodAt(f - fl.a, [
    [0, 'neutral'],
    [1, zoom ? 'surprise' : 'determined'],
    [fl.b - fl.a - 2, fl.land ? 'happy' : 'determined'],
  ]);
  return (
    <Sponge
      size={p.size}
      x={p.x}
      y={p.y}
      squash={squash}
      tilt={tilt}
      blur={blur}
      lookX={zoom ? 0 : clamp(vx / 30, -1, 1)}
      lookY={zoom ? 0 : clamp(vy / 30, -1, 1)}
      shadow={fl.land ? clamp((f - fl.b + 6) / 8) * 0.5 : 0}
      night={fl.night}
      mood={mood}
      id={id}
    />
  );
};
