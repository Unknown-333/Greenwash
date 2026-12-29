import React from 'react';
import {AbsoluteFill, Sequence, useCurrentFrame, useVideoConfig} from 'remotion';
import {ThreeStage, SceneFactory} from './engine/stage';
import {s1} from './scenes/s1';
import {s2} from './scenes/s2';
import {s3} from './scenes/s3';
import {s4} from './scenes/s4';
import {s5} from './scenes/s5';
import {s6} from './scenes/s6';
import {s7} from './scenes/s7';

/** Film timeline in seconds (60 fps). Incoming shots overlap the outgoing one by `tr` seconds. */
type In = {kind: 'cut'} | {kind: 'iris'; tr: number; cx: number; cy: number} | {kind: 'pixel'; tr: number};
export const SHOTS: {f: SceneFactory; a: number; b: number; in: In}[] = [
  {f: s1, a: 0.0, b: 5.0, in: {kind: 'cut'}},
  {f: s2, a: 4.7, b: 10.0, in: {kind: 'iris', tr: 0.3, cx: 0.5, cy: 0.52}},
  {f: s3, a: 10.0, b: 14.8, in: {kind: 'cut'}},
  {f: s4, a: 14.4, b: 21.0, in: {kind: 'pixel', tr: 0.4}},
  {f: s5, a: 20.6, b: 27.0, in: {kind: 'pixel', tr: 0.4}},
  {f: s6, a: 26.6, b: 31.0, in: {kind: 'pixel', tr: 0.4}},
  {f: s7, a: 30.7, b: 35.0, in: {kind: 'iris', tr: 0.3, cx: 0.78, cy: 0.5}},
];
export const FILM_SECONDS = 35.0;

const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
const ease = (x: number) => (x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x));

/** Pixel-block dissolve: blocks switch on in Bayer order with a left-to-right bias. */
const PixelClip: React.FC<{id: string; p: number; w: number; h: number}> = ({id, p, w, h}) => {
  const cols = 32;
  const rows = Math.round((cols * h) / w);
  const rects: React.ReactNode[] = [];
  for (let y = 0; y < rows; y++)
    for (let x = 0; x < cols; x++) {
      const th = (BAYER[(y % 4) * 4 + (x % 4)] + 0.5) / 16;
      const bias = (x / cols) * 0.45 + ((y * 7 + x * 13) % 5) * 0.03;
      if (p * 1.6 > th * 0.9 + bias) rects.push(<rect key={x + ',' + y} x={x / cols} y={y / rows} width={1 / cols + 0.001} height={1 / rows + 0.001} />);
    }
  return (
    <svg width={0} height={0} style={{position: 'absolute'}}>
      <defs>
        <clipPath id={id} clipPathUnits="objectBoundingBox">
          {rects}
        </clipPath>
      </defs>
    </svg>
  );
};

const Shot: React.FC<{f: SceneFactory; inn: In; idx: number}> = ({f, inn, idx}) => {
  const frame = useCurrentFrame();
  const {fps, width, height} = useVideoConfig();
  const t = frame / fps;
  let style: React.CSSProperties = {};
  let svg: React.ReactNode = null;
  if (inn.kind === 'iris' && t < inn.tr) {
    const p = ease(t / inn.tr) ** 1.4;
    style = {clipPath: `circle(${(p * 120).toFixed(2)}% at ${inn.cx * 100}% ${inn.cy * 100}%)`};
  } else if (inn.kind === 'pixel' && t < inn.tr) {
    const id = `pclip${idx}`;
    svg = <PixelClip id={id} p={t / inn.tr} w={width} h={height} />;
    style = {clipPath: `url(#${id})`};
  }
  return (
    <AbsoluteFill>
      {svg}
      <AbsoluteFill style={style}>
        <ThreeStage factory={f} />
      </AbsoluteFill>
    </AbsoluteFill>
  );
};

export const Film: React.FC = () => {
  const {fps} = useVideoConfig();
  return (
    <AbsoluteFill style={{background: '#000'}}>
      {SHOTS.map((s, i) => (
        <Sequence key={i} from={Math.round(s.a * fps)} durationInFrames={Math.round((s.b - s.a) * fps)}>
          <Shot f={s.f} inn={s.in} idx={i} />
        </Sequence>
      ))}
    </AbsoluteFill>
  );
};
