import React, { useCallback, useMemo } from "react";
import { AbsoluteFill, Easing, useCurrentFrame, useVideoConfig } from "remotion";
import { INK } from "../comic/iso";
import { Letters3D, LetterAnim } from "../comic/Letters3D";
import { HatchShadow } from "../comic/props";
import { F, measure } from "../fonts";
import { Grain } from "../fx/Grain";
import { coverScale, ease, lerp, springT } from "../lib/util";
import { PixelCanvas } from "../pixel/PixelCanvas";
import { Sponge } from "../sponge/Sponge";
import { drawSunrise, H9, S9_PALETTE, W9 } from "./S9bg";

const WORD = "GREENWASH";
const SIZE = 430;
const BASE = 985;
const TRACK = -4;
const TOP = BASE - SIZE * 0.86 * 0.98 - 40; // where the sponge stands on a letter's top face
const HOPS = [0, 2, 4, 6, 8]; // letters it lands on
const H0 = 34; // first landing
const HOP = 15; // frames per hop (an eighth note at 120 BPM)
export const S9_LANDINGS = HOPS.map((_, i) => H0 + i * HOP);
const LEAVE = H0 + HOPS.length * HOP; // big jump up into the lockup
const LOCK = LEAVE + 39; // sponge lands on the plate at LOCK + 6, on the beat

const star = (cx: number, cy: number, r: number) =>
  Array.from({ length: 10 }, (_, i) => {
    const a = -Math.PI / 2 + (i * Math.PI) / 5;
    const rr = i % 2 ? r * 0.45 : r;
    return `${cx + Math.cos(a) * rr},${cy + Math.sin(a) * rr}`;
  }).join(" ");

export const S9: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const sun = ease(frame, 0, 260, 0, 1, Easing.out(Easing.quad));
  const draw = useCallback(drawSunrise(frame, sun), [frame, sun]);
  const xs = useMemo(() => {
    const ws = [...WORD].map((c) => measure(c, F.display, SIZE));
    const total = ws.reduce((a, b) => a + b, 0) + TRACK * (ws.length - 1);
    let cur = 960 - total / 2;
    return ws.map((w) => {
      const c = cur + w / 2;
      cur += w + TRACK;
      return c;
    });
  }, []);
  // sponge path: arcs from letter to letter
  const hi = Math.min(HOPS.length - 1, Math.max(0, Math.floor((frame - H0) / HOP)));
  const ph = frame < H0 ? (frame - (H0 - 24)) / 24 : (frame - (H0 + hi * HOP)) / HOP;
  const fromX = frame < H0 ? -150 : xs[HOPS[hi]];
  const toX = frame < H0 ? xs[0] : xs[HOPS[Math.min(HOPS.length - 1, hi + 1)]];
  let spX = lerp(fromX, toX, Math.min(1, Math.max(0, ph)));
  let spY = TOP - Math.sin(Math.min(1, Math.max(0, ph)) * Math.PI) * (frame < H0 ? 260 : 150);
  let spS = 1.05;
  const landed = S9_LANDINGS.filter((l) => frame >= l).pop();
  const since = landed !== undefined ? frame - landed : 99;
  let squash = since < 5 ? 0.35 * (1 - since / 5) : ph > 0.15 && ph < 0.85 ? -0.12 : 0;
  // big leap out of the letters, then land on the lockup plate
  if (frame >= LEAVE - HOP) {
    const k = ease(frame, LEAVE - 4, LOCK + 6, 0, 1, Easing.inOut(Easing.cubic));
    spX = lerp(xs[8], 470, k);
    spY = lerp(TOP, 440, k) - Math.sin(k * Math.PI) * 130;
    spS = lerp(1.05, 0.95, k);
    if (frame >= LOCK + 6) {
      const s2 = frame - LOCK - 6;
      squash = s2 < 8 ? 0.3 * Math.cos(s2 * 0.6) * (1 - s2 / 8) : 0;
      spY = 440 + Math.abs(Math.sin(frame * 0.1)) * -10;
    } else squash = -0.15;
  }
  spX = Math.min(spX, 1610); // whole sponge stays inside the frame on the last letter
  const letterAnim = (i: number): LetterAnim => {
    const s0 = 2 + i * 3;
    if (frame < s0) return { o: 0 };
    const t = springT(frame, s0, fps, 240, 12);
    const hit = S9_LANDINGS.findIndex((l, j) => HOPS[j] === i && frame >= l && frame < l + 14);
    const d = hit >= 0 ? Math.exp(-(frame - S9_LANDINGS[hit]) / 4) * 0.12 : 0;
    const out = ease(frame, LEAVE, LOCK, 0, 1, Easing.in(Easing.cubic));
    return { dy: (1 - t) * 520 + d * 220 + out * 900, sy: (0.5 + 0.5 * t) * (1 - d), sx: (1.2 - 0.2 * t) * (1 + d * 0.6) };
  };
  const camS = frame < LEAVE ? ease(frame, 0, 70, 1.24, 1.0, Easing.inOut(Easing.sin)) + ease(frame, 70, LEAVE, 0, 0.03) : ease(frame, LEAVE, LOCK, 1.03, 1.0, Easing.out(Easing.cubic)) + ease(frame, LOCK, 330, 0, 0.06, Easing.inOut(Easing.sin));
  const camX0 = frame < LEAVE ? (960 - spX) * 0.35 : lerp((960 - xs[8]) * 0.35, 0, ease(frame, LEAVE, LOCK, 0, 1)) + ease(frame, LOCK, 330, 0, -30, Easing.inOut(Easing.sin));
  const lim = Math.max(0, (camS - 1) * 960);
  const camX = Math.max(-lim, Math.min(lim, camX0));
  const plate = springT(frame, LOCK - 6, fps, 200, 15);
  const plateY = (1 - plate) * -900;
  const late = springT(frame, LOCK + 10, fps, 220, 14);
  const star2 = springT(frame, LOCK + 22, fps, 260, 12);
  return (
    <AbsoluteFill style={{ background: "#140a2e", overflow: "hidden" }}>
      <div style={{ position: "absolute", inset: 0, transform: `translate(${camX}px,0) scale(${Math.max(camS, coverScale(0, camX, 0, 960, 648))})`, transformOrigin: "50% 60%" }}>
        <PixelCanvas w={W9} h={H9} palette={S9_PALETTE} lambda={0.3} draw={draw} frame={frame} glow={0.8} glowBlur={30} />
        <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0 }}>
          <Letters3D text={WORD} x={960} y={BASE} size={SIZE} family={F.display} stretchY={0.98} tracking={TRACK} arc={0} tilt={0} jitter={1.5} jitterY={0} seed={9}
            face={["#ffffff", "#e7fff0", "#9cf5bd"]} halftone={{ color: "#3fcf74", r0: 0, r1: 3.4, gap: 11, from: 0.5 }} outline={9}
            extrude={{ dx: 0, dy: 0, color: "#11612f", far: "#062814", steps: 30 }} vp={{ x: 960, y: 60, depth: 0.2 }}
            shadow={{ dx: 30, dy: 30, color: "#2a1452", gap: 12, width: 5 }} anim={letterAnim} />
          <g transform={`translate(0 ${plateY})`}>
            <HatchShadow dx={34} dy={34} color="#2a1452" gap={12} width={5}>
              <rect x={210} y={130} width={1500} height={670} rx={56} fill="#000" />
            </HatchShadow>
            <rect x={222} y={146} width={1500} height={670} rx={56} fill={INK} />
            <rect x={210} y={130} width={1500} height={670} rx={56} fill="#fff6d6" stroke={INK} strokeWidth={10} />
            <Letters3D text="greenwash" x={1190} y={400} size={190} family={F.round} stretchY={1} tracking={0} arc={0} tilt={-2} jitter={1.5} seed={4}
              face={["#7dffb0", "#2fd06e", "#119a48"]} outline={8} extrude={{ dx: 6, dy: 18, color: INK, steps: 12 }} />
            <g opacity={late} transform={`translate(0 ${(1 - late) * 30})`}>
              <text x={960} y={555} textAnchor="middle" fontFamily={F.display} fontSize={84} fill={INK} letterSpacing={1}>Make green mean it.</text>
              <rect x={370} y={604} width={1180} height={104} rx={22} fill={INK} />
              <text x={960} y={675} textAnchor="middle" fontFamily={F.mono} fontWeight={800} fontSize={60} fill="#ffe08a" style={{ fontVariantLigatures: "none" }}>
                github.com/Unknown-333/Greenwash
              </text>
            </g>
          </g>
          <g transform={`translate(960 ${900 + (1 - star2) * 300}) scale(${0.6 + 0.4 * star2})`}>
            <rect x={-330} y={-56} width={660} height={112} rx={56} fill={INK} transform="translate(10 12)" />
            <rect x={-330} y={-56} width={660} height={112} rx={56} fill="#ffe08a" stroke={INK} strokeWidth={8} />
            <polygon points={star(-250, 0, 36)} fill="#ff8f5a" stroke={INK} strokeWidth={6} strokeLinejoin="round" transform={`rotate(${frame * 1.5} -250 0)`} />
            <text x={36} y={21} textAnchor="middle" fontFamily={F.display} fontSize={64} fill={INK}>Star it on GitHub</text>
          </g>
          <g transform={`translate(${spX} ${spY}) scale(${spS}) rotate(${frame >= LOCK + 6 ? Math.sin(frame * 0.08) * 3 : (spX - (xs[0] ?? 0)) * 0.01})`}>
            <Sponge env="#ff8f5a" mood={frame >= LOCK ? "grin" : "smile"} squash={squash} look={frame >= LOCK ? [0.6, 0.2] : [1, 0.4]} blink={frame % 150 > 144 ? 1 : 0}
              arms={frame >= LEAVE - 6 && frame < LOCK + 6 ? [160, 160] : since < 6 ? [120, 120] : [40, 40]} />
          </g>
        </svg>
      </div>
      <Grain grain={0.14} paper={0.14} specks={70} seed={9} />
    </AbsoluteFill>
  );
};
