import React, { useCallback } from "react";
import { AbsoluteFill, Easing, useCurrentFrame, useVideoConfig } from "remotion";
import { INK } from "../comic/iso";
import { F, measure } from "../fonts";
import { Grain } from "../fx/Grain";
import { coverScale, ease, springT } from "../lib/util";
import { PixelCanvas } from "../pixel/PixelCanvas";
import { Sponge } from "../sponge/Sponge";
import { drawSunrise, H9, S9_PALETTE, W9 } from "./S9bg";

// Beat 8: sunrise hills and water, little signs pop up. Claims from README:
// "It has no LLM inside", one local binary; JS/TS, Python, Go, Rust, Java (preview).
const BIG = [
  { t: "NO LLM", x: 470, y: 330, d: 6, tilt: -4 },
  { t: "RUNS LOCAL", x: 1400, y: 310, d: 20, tilt: 3 },
];
const LANGS = ["JS", "TS", "PYTHON", "GO", "RUST", "JAVA"];

const Sign: React.FC<{ t: string; x: number; y: number; size: number; pop: number; tilt: number; dark?: boolean; sub?: string; post: number }> = ({
  t, x, y, size, pop, tilt, dark, sub, post,
}) => {
  const w = measure(t, F.display, size, "900") + size * 0.9;
  const h = size * 1.35;
  const face = dark ? "#1b0f33" : "#fff6d6";
  const col = dark ? "#5cf08f" : INK;
  return (
    <g transform={`translate(${x} ${y + post}) scale(${pop}) rotate(${tilt * pop}) translate(0 ${-post})`} opacity={pop > 0.01 ? 1 : 0}>
      <rect x={-size * 0.12} y={h / 2 - 6} width={size * 0.24} height={post - h / 2 + 6} fill="#7a4a2a" stroke={INK} strokeWidth={6} />
      <rect x={-w / 2 + 12} y={-h / 2 + 14} width={w} height={h} rx={14} fill={INK} />
      <rect x={-w / 2} y={-h / 2} width={w} height={h} rx={14} fill={face} stroke={INK} strokeWidth={8} />
      <rect x={-w / 2 + 14} y={h / 2 - 22} width={w - 28} height={8} rx={4} fill={dark ? "#27935a" : "#ff8f5a"} />
      <text x={0} y={size * 0.36} textAnchor="middle" fontFamily={F.display} fontWeight={900} fontSize={size} fill={col}
        style={{ fontVariantLigatures: "none" }}>{t}</text>
      {sub ? (
        <g transform={`translate(${w / 2 - 10} ${-h / 2 - 6}) rotate(8)`}>
          <rect x={-86} y={-24} width={120} height={40} rx={10} fill="#ff8f5a" stroke={INK} strokeWidth={5} />
          <text x={-26} y={8} textAnchor="middle" fontFamily={F.mono} fontWeight={800} fontSize={24} fill={INK}>{sub}</text>
        </g>
      ) : null}
    </g>
  );
};

export const S8: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const rise = ease(frame, 0, 120, -0.5, 0, Easing.out(Easing.quad));
  const draw = useCallback(drawSunrise(frame, rise), [frame, rise]);
  const cam = ease(frame, 0, 120, 1.14, 1.03, Easing.out(Easing.cubic));
  const camX = ease(frame, 0, 120, -50, 10, Easing.inOut(Easing.sin));
  const camY = ease(frame, 0, 120, 70, 0, Easing.out(Easing.cubic));
  const roll = ease(frame, 0, 120, -2.5, 0.6, Easing.inOut(Easing.sin));
  const pop = (s0: number) => (frame < s0 ? 0 : springT(frame, s0, fps, 260, 11));
  // sponge hops every 20 frames, arms point at whichever sign just popped
  const ph = (frame % 20) / 20;
  const hop = Math.sin(ph * Math.PI);
  const land = ph < 0.12 ? 1 - ph / 0.12 : 0;
  const right = frame >= 34;
  const langW = LANGS.map((l) => measure(l, F.display, 64, "900") + 64 * 0.9 + 26);
  const total = langW.reduce((a, b) => a + b, 0);
  let cursor = 960 - total / 2;

  return (
    <AbsoluteFill style={{ background: "#140a2e", overflow: "hidden" }}>
      <div style={{ position: "absolute", inset: 0, transform: `translate(${camX}px, ${camY}px) rotate(${roll}deg) scale(${Math.max(cam, coverScale(roll, camX, camY))})` }}>
        <PixelCanvas w={W9} h={H9} palette={S9_PALETTE} lambda={0.3} draw={draw} frame={frame} glow={0.8} glowBlur={30} />
        <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0 }}>
          {BIG.map((b, i) => (
            <Sign key={b.t} t={b.t} x={b.x} y={b.y} size={112} pop={pop(b.d)} tilt={b.tilt} post={200} />
          ))}
          {LANGS.map((l, i) => {
            const x = cursor + langW[i] / 2;
            cursor += langW[i];
            return (
              <Sign key={l} t={l} x={x} y={600} size={64} pop={pop(40 + i * 7)} tilt={i % 2 ? 3 : -3} dark post={90}
                sub={l === "JAVA" ? "preview" : undefined} />
            );
          })}
          <g transform={`translate(${960 + Math.sin(frame * 0.05) * 60} ${1005 - hop * 50}) scale(${1.25})`}>
            <Sponge mood={frame < 30 ? "smile" : "grin"} squash={land * 0.18 - hop * 0.06}
              arms={right ? [140 + hop * 20, 140 + hop * 20] : [120 + hop * 30, 30]} look={right ? [0, -1] : [-0.7, -0.8]} blink={frame % 70 > 66 ? 1 : 0} />
          </g>
        </svg>
      </div>
      <Grain grain={0.15} paper={0.12} specks={70} seed={8} />
    </AbsoluteFill>
  );
};
