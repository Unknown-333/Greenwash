import { Easing, interpolate, spring } from 'remotion';

export const FPS = 60;

export type SpringCfg = { damping?: number; stiffness?: number; mass?: number };

// Springs tuned for the film: soft settle, small overshoot, never linear.
export const SOFT: SpringCfg = { damping: 18, stiffness: 120, mass: 1 };
export const SNAPPY: SpringCfg = { damping: 15, stiffness: 190, mass: 0.9 };
export const BOUNCY: SpringCfg = { damping: 10, stiffness: 170, mass: 0.9 };
export const GENTLE: SpringCfg = { damping: 26, stiffness: 90, mass: 1 };

export const sp = (frame: number, start: number, cfg: SpringCfg = SOFT) =>
  spring({ frame: frame - start, fps: FPS, config: cfg });

export const clamp = (v: number, a = 0, b = 1) => Math.min(b, Math.max(a, v));
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;

// Eased 0..1 over [start, start + dur] frames.
export const ease = (
  frame: number,
  start: number,
  dur: number,
  fn: (t: number) => number = Easing.bezier(0.22, 1, 0.36, 1),
) => fn(clamp((frame - start) / dur));

export const easeIO = (frame: number, start: number, dur: number) =>
  ease(frame, start, dur, Easing.bezier(0.65, 0, 0.35, 1));

export const easeIn = (frame: number, start: number, dur: number) =>
  ease(frame, start, dur, Easing.bezier(0.55, 0, 0.9, 0.4));

export const range = (frame: number, input: number[], output: number[]) =>
  interpolate(frame, input, output, {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
    easing: Easing.bezier(0.33, 0, 0.2, 1),
  });
