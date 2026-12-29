import React from 'react';
import { AbsoluteFill, Audio, staticFile, useCurrentFrame } from 'remotion';
import { clamp } from '../anim';
import { HideSponge } from '../ui/Sponge';
import { Agents, agentsSponge } from '../scenes/Agents';
import { Caught, caughtSponge } from '../scenes/Caught';
import { DidThey, didSponge } from '../scenes/DidThey';
import { End, endSponge } from '../scenes/End';
import { Intro, introSponge } from '../scenes/Intro';
import { Kinds, kindsSponge } from '../scenes/Kinds';
import { Messages, msgSponge } from '../scenes/Messages';
import { Night, nightSponge } from '../scenes/Night';
import { Split, splitSponge } from '../scenes/Split';
import { Terminal, termSponge } from '../scenes/Terminal';
import { Sq, SQ_X0 } from '../layout';
import { H, W, camCss, drift, toScreen, whip } from './cam';
import { Driver, Flight, HALF_OF, Kind, Pt, SETTLE, posAt } from './Driver';

export const FILM_LEN = 2160; // 36.0 s

type ShotDef = {
  C: React.FC<{ frameOffset?: number }>;
  to: number; // cut out (frame), the next shot's cut in
  off?: number; // scene frame shown at the shot's first frame
  at?: (lf: number, sq: boolean) => Pt; // scene sponge position (scene coordinates) at scene frame lf
  night?: boolean;
  push?: number; // camera push-in over the shot
};
type TrDef = { kind: Kind; dir?: [number, number]; land: boolean; exit?: [number, number]; hop?: number };

// Cuts sit on the 0.5 s grid (30 frames).
export const SHOTS: ShotDef[] = [
  { C: DidThey, to: 120, off: 46, at: didSponge },
  { C: Intro, to: 270, off: 40, at: (lf, sq) => ({ ...introSponge(lf, sq), size: 214 }) },
  { C: Split, to: 450, at: splitSponge },
  { C: Agents, to: 600, at: agentsSponge },
  { C: Terminal, to: 840, at: termSponge },
  { C: Caught, to: 1020, at: caughtSponge },
  { C: Messages, to: 1320, at: msgSponge },
  { C: Night, to: 1500, at: nightSponge, night: true, push: 0.1 },
  { C: Kinds, to: 1800, at: kindsSponge },
  { C: End, to: FILM_LEN, off: 30, at: endSponge, push: 0.025 },
];

// TRS[i] carries SHOTS[i] into SHOTS[i + 1]. For a whip, dir is where the camera travels.
export const TRS: TrDef[] = [
  { kind: 'whip', dir: [0, -1], land: true, hop: 60 },
  { kind: 'iris', land: true, hop: 130 },
  { kind: 'zoom', land: true },
  { kind: 'whip', dir: [0, 1], land: true, hop: 120 },
  { kind: 'zoom', land: false, exit: [0.6, -1] },
  { kind: 'iris', land: false, exit: [-1, 0.3], hop: 140 },
  { kind: 'zoom', land: true },
  { kind: 'iris', land: true, hop: 120 },
  { kind: 'whip', dir: [1, 0], land: true, hop: 140 },
];

const half = (t: number) => HALF_OF[TRS[t].kind];
export const cutIn = (i: number) => (i === 0 ? 0 : SHOTS[i - 1].to);
const startOf = (i: number) => (i === 0 ? 0 : cutIn(i) - half(i - 1));
const endOf = (i: number) => (i === SHOTS.length - 1 ? FILM_LEN : SHOTS[i].to + half(i));
const localOf = (i: number, f: number) => f - startOf(i) + (SHOTS[i].off ?? 0);
const camOf = (i: number, f: number, sq = false) =>
  drift(f - startOf(i), endOf(i) - startOf(i), i * 1.3, sq ? 0.018 : SHOTS[i].push ?? 0.04);

// Pan offset of shot i at frame f from whip transitions (0 while it is the only shot on screen).
const panOf = (i: number, f: number, sq = false) => {
  const VW = W; // a full canvas width, so the next shot's edge never shows inside the square window
  let ox = 0;
  let oy = 0;
  if (i > 0 && TRS[i - 1].kind === 'whip') {
    const tr = TRS[i - 1];
    const u = whip((f - (cutIn(i) - half(i - 1))) / (2 * half(i - 1)));
    ox += tr.dir![0] * VW * (1 - u);
    oy += tr.dir![1] * H * (1 - u);
  }
  if (i < SHOTS.length - 1 && TRS[i].kind === 'whip') {
    const tr = TRS[i];
    const u = whip((f - (SHOTS[i].to - half(i))) / (2 * half(i)));
    ox -= tr.dir![0] * VW * u;
    oy -= tr.dir![1] * H * u;
  }
  return { ox, oy };
};

const flightOf = (i: number, sq: boolean): Flight => {
  const tr = TRS[i];
  const a = SHOTS[i].to - half(i);
  const b = SHOTS[i].to + half(i);
  const from = SHOTS[i].at!(localOf(i, a), sq);
  const s0 = toScreen(from, camOf(i, a, sq));
  const p0 = { x: s0.x, y: s0.y, size: from.size * camOf(i, a, sq).s };
  const next = SHOTS[i + 1];
  const target = (f: number): Pt => {
    if (tr.land && next.at) {
      const q = next.at(localOf(i + 1, f), sq);
      const c = camOf(i + 1, f, sq);
      const { ox, oy } = panOf(i + 1, f, sq);
      const s = toScreen(q, c, ox, oy);
      return { x: s.x, y: s.y, size: q.size * c.s };
    }
    const e = tr.exit ?? tr.dir ?? [1, 0];
    return { x: p0.x + e[0] * 1500, y: p0.y + e[1] * 1500, size: p0.size * 1.1 };
  };
  return { kind: tr.kind, a, b, p0, target, land: tr.land, night: next.night, hop: tr.hop };
};

type Look = { z: number; zx: number; zy: number; blur: number; dir: [number, number]; mask?: string; skip?: boolean };

// How shot i looks at frame f: extra zoom about a point, blur, and the iris mask.
const lookOf = (i: number, f: number, sq: boolean, flights: Flight[]): Look => {
  const L: Look = { z: 1, zx: 960, zy: 540, blur: 0, dir: [0, 0] };
  if (i > 0) {
    const fl = flights[i - 1];
    const u = clamp((f - fl.a) / (fl.b - fl.a));
    if (fl.kind === 'iris' && f < fl.b) {
      const c = posAt(fl, f);
      const r = 2300 * whip(u) + 1;
      L.mask = `radial-gradient(circle at ${c.x.toFixed(1)}px ${c.y.toFixed(1)}px, #000 ${Math.max(0, r - 26).toFixed(1)}px, transparent ${r.toFixed(1)}px)`;
      L.z = 1.08 - 0.08 * u;
      L.zx = c.x;
      L.zy = c.y;
    }
    if (fl.kind === 'zoom' && f < fl.b) {
      const m = (fl.a + fl.b) / 2;
      if (f < m) L.skip = true;
      const v = clamp((f - m) / (fl.b - m));
      const tg = fl.land ? fl.target(f) : { x: 960, y: 540 };
      L.z = 1 + 0.7 * (1 - v) * (1 - v);
      L.zx = tg.x;
      L.zy = tg.y;
      L.blur = 16 * (1 - v);
    }
  }
  if (i < SHOTS.length - 1) {
    const fl = flights[i];
    const u = clamp((f - fl.a) / (fl.b - fl.a));
    if (fl.kind === 'iris' && f >= fl.a) {
      L.z *= 1 + 0.06 * u;
      L.blur = Math.max(L.blur, 5 * u);
    }
    if (fl.kind === 'zoom' && f >= fl.a) {
      const m = (fl.a + fl.b) / 2;
      if (f >= m) L.skip = true;
      const t = clamp((f - fl.a) / (m - fl.a));
      L.z *= 1 + 2.2 * t * t;
      L.zx = fl.p0.x;
      L.zy = fl.p0.y;
      L.blur = Math.max(L.blur, 18 * t * t);
    }
  }
  return L;
};

export const Film: React.FC<{ sq?: boolean }> = ({ sq = false }) => {
  const f = useCurrentFrame();
  const flights = TRS.map((_, i) => flightOf(i, sq));
  return (
    <AbsoluteFill style={{ background: '#F3F1EC', overflow: 'hidden' }}>
      <Audio src={staticFile('score.wav')} />
      <Sq.Provider value={sq}>
        <div style={{ position: 'absolute', left: sq ? -SQ_X0 : 0, top: 0, width: W, height: H }}>
          <svg width={0} height={0} style={{ position: 'absolute' }}>
            {SHOTS.map((_, i) => {
              const a = panOf(i, f, sq);
              const b = panOf(i, f - 1, sq);
              // directional motion blur along the pan, from the real speed in px per frame
              const sx = Math.min(70, Math.abs(a.ox - b.ox) * 0.45);
              const sy = Math.min(70, Math.abs(a.oy - b.oy) * 0.45);
              return (
                <filter key={i} id={`mb${i}`} x="-50%" y="-50%" width="200%" height="200%">
                  <feGaussianBlur stdDeviation={`${sx.toFixed(2)} ${sy.toFixed(2)}`} />
                </filter>
              );
            })}
          </svg>
          {SHOTS.map((s, i) => {
            if (f < startOf(i) || f >= endOf(i)) return null;
            const L = lookOf(i, f, sq, flights);
            if (L.skip) return null;
            const { ox, oy } = panOf(i, f, sq);
            const p1 = panOf(i, f - 1, sq);
            const moving = Math.hypot(ox - p1.ox, oy - p1.oy) > 1.5;
            const outAt = i < SHOTS.length - 1 ? flights[i].a : Infinity;
            const inEnd = i > 0 ? flights[i - 1].b + (TRS[i - 1].land ? SETTLE : 0) : -Infinity;
            const hidden = f >= outAt || f < inEnd;
            const lf = localOf(i, f);
            const Scene = s.C;
            const filters = [moving ? `url(#mb${i})` : '', L.blur > 0.3 ? `blur(${L.blur.toFixed(2)}px)` : ''].filter(Boolean).join(' ');
            return (
              <div
                key={i}
                style={{
                  position: 'absolute',
                  inset: 0,
                  transformOrigin: `${L.zx}px ${L.zy}px`,
                  transform: L.z !== 1 ? `scale(${L.z})` : undefined,
                  WebkitMaskImage: L.mask,
                  maskImage: L.mask,
                }}
              >
                <AbsoluteFill style={{ width: W, height: H, transform: camCss(camOf(i, f, sq), ox, oy), filter: filters || undefined }}>
                  <HideSponge.Provider value={hidden}>
                    <Scene frameOffset={lf - f} />
                  </HideSponge.Provider>
                </AbsoluteFill>
              </div>
            );
          })}
          {flights.map((fl, i) =>
            fl.kind === 'iris' && f >= fl.a && f < fl.b ? (
              <IrisRing key={`r${i}`} fl={fl} f={f} />
            ) : null,
          )}
          {flights.map((fl, i) => (
            <Driver key={i} fl={fl} f={f} id={`drv${i}`} />
          ))}
        </div>
      </Sq.Provider>
    </AbsoluteFill>
  );
};

// A thin bright rim on the iris edge so the reveal reads as a shape, not a cut.
const IrisRing: React.FC<{ fl: Flight; f: number }> = ({ fl, f }) => {
  const u = clamp((f - fl.a) / (fl.b - fl.a));
  const c = posAt(fl, f);
  const r = 2300 * whip(u) - 12;
  if (r < 20) return null;
  return (
    <div
      style={{
        position: 'absolute',
        left: c.x - r,
        top: c.y - r,
        width: 2 * r,
        height: 2 * r,
        borderRadius: '50%',
        border: `${Math.max(3, 12 * (1 - u))}px solid rgba(255,255,255,0.85)`,
        boxShadow: '0 0 30px rgba(20,184,102,0.45), inset 0 0 30px rgba(20,184,102,0.35)',
        boxSizing: 'border-box',
      }}
    />
  );
};
