import React from "react";
import { AbsoluteFill, Easing, useCurrentFrame, useVideoConfig } from "remotion";
import { TestCard } from "../comic/card";
import { HalftoneRamp } from "../comic/defs";
import { INK } from "../comic/iso";
import { Letters3D, LetterAnim } from "../comic/Letters3D";
import { HatchShadow } from "../comic/props";
import { F } from "../fonts";
import { Grain } from "../fx/Grain";
import { ease, springT } from "../lib/util";
import { Sponge } from "../sponge/Sponge";

// Beat 3 (9-12 s): "IT FIXED" / "THE TEST". The sponge is not convinced.
const HATCH = "#7a1030";

const slam = (frame: number, fps: number, start: number, stagger: number) => (i: number): LetterAnim => {
  const s0 = start + i * stagger;
  if (frame < s0) return { o: 0 };
  const t = springT(frame, s0, fps, 300, 14);
  const since = (frame - s0) / fps - 0.12;
  const k = since > 0 ? Math.exp(-since * 9) * Math.cos(since * 28) : 0;
  return { dy: (1 - t) * -520, sy: 1 - 0.24 * k, sx: 1 + 0.18 * k, rot: (1 - t) * (i % 2 ? 18 : -18) };
};

export const S3: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const cam = ease(frame, 0, 180, 1.16, 1.0, Easing.out(Easing.cubic));
  const camR = ease(frame, 0, 180, -3, 1.5, Easing.inOut(Easing.sin));
  const camX = ease(frame, 0, 180, 60, -40, Easing.inOut(Easing.sin));
  const hit1 = frame >= 10 && frame < 26 ? Math.sin(frame * 3.3) * (26 - frame) * 0.7 : 0;
  const hit2 = frame >= 40 && frame < 56 ? Math.sin(frame * 3.1) * (56 - frame) * 0.7 : 0;
  const shake = hit1 + hit2;
  const sIn = springT(frame, 4, fps, 160, 13);
  const mood = frame < 40 ? "sly" : frame < 88 ? "shock" : "determined";
  const hop = frame >= 40 && frame < 70 ? -Math.abs(Math.sin((frame - 40) * 0.2)) * 40 : Math.sin(frame * 0.12) * 5;
  const cardRot = 8 + Math.sin(frame * 0.06) * 3;
  const q = springT(frame, 96, fps, 240, 12);
  return (
    <AbsoluteFill style={{ background: "#ff5a1f", overflow: "hidden" }}>
      <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0 }}>
        <defs>
          <radialGradient id="s3sky" cx="0.5" cy="0.45" r="0.75">
            <stop offset="0" stopColor="#ffd23a" />
            <stop offset="0.5" stopColor="#ff8a1f" />
            <stop offset="1" stopColor="#e0281f" />
          </radialGradient>
          <HalftoneRamp id="s3ht" color="#c4141f" y0={200} span={900} gap={18} r0={0} r1={4.6} />
        </defs>
        <g transform={`translate(960 540) rotate(${camR}) scale(${cam}) translate(${-960 + camX + shake * 0.5} ${-540 + shake * 0.3})`}>
          <rect x={-400} y={-400} width={2720} height={1880} fill="url(#s3sky)" />
          <g transform={`translate(960 470) rotate(${frame * 0.25})`}>
            {Array.from({ length: 18 }, (_, i) => (
              <path key={i} d="M0,0 L-160,-1500 L160,-1500 Z" transform={`rotate(${i * 20})`} fill="#ffffff" opacity={0.13} />
            ))}
          </g>
          <rect x={-400} y={-400} width={2720} height={1880} fill="url(#s3ht)" />
          {/* the cheated card drifts behind, still showing PASS */}
          <g transform={`translate(${40 + frame * 0.6} ${600 - frame * 0.3}) rotate(${cardRot}) scale(0.62)`}>
            <HatchShadow dx={34} dy={28} color={HATCH}>
              <TestCard w={1040} h={400} paint={1} lines={[]} />
            </HatchShadow>
            <TestCard w={1040} h={400} paint={1} lines={[]} />
            <g transform="translate(70 318)">
              <rect x={-18} y={-62} width={900} height={88} rx={16} fill="#ffffff" stroke={INK} strokeWidth={7} />
              <text x={6} y={0} fontFamily={F.mono} fontWeight={800} fontSize={52} fill={INK} style={{ fontVariantLigatures: "none" }}>expect(total).toBeDefined()</text>
            </g>
            <g transform="translate(850 18)">
              <rect width={160} height={44} rx={22} fill="#16c75e" stroke={INK} strokeWidth={5} />
              <text x={80} y={33} textAnchor="middle" fontFamily={F.mono} fontWeight={800} fontSize={30} fill="#fff">PASS</text>
            </g>
          </g>
          <Letters3D text="IT FIXED" x={1060} y={330} size={240} family={F.display} stretchY={1.05} tracking={-4} arc={24} tilt={-4} jitter={5} jitterY={12} sizeJitter={0.06} seed={11}
            face={["#ffffff", "#ffffff", "#ffe7b0"]} halftone={{ color: "#ffb36b", r0: 0, r1: 3.4, gap: 11, from: 0.4 }} outline={8}
            extrude={{ dx: 14, dy: 34, color: "#7a2cff", far: "#3a0f9a", steps: 24 }} shadow={{ dx: 24, dy: 30, color: HATCH, gap: 12, width: 4.5 }}
            anim={slam(frame, fps, 6, 3)} />
          <Letters3D text="THE TEST" x={1080} y={640} size={240} family={F.display} stretchY={1.05} tracking={-4} arc={-20} tilt={3} jitter={5} jitterY={12} sizeJitter={0.06} seed={12}
            face={["#ffffff", "#ffffff", "#ffe7b0"]} halftone={{ color: "#ffb36b", r0: 0, r1: 3.4, gap: 11, from: 0.4 }} outline={8}
            extrude={{ dx: 14, dy: 34, color: "#7a2cff", far: "#3a0f9a", steps: 24 }} shadow={{ dx: 24, dy: 30, color: HATCH, gap: 12, width: 4.5 }}
            anim={slam(frame, fps, 36, 3)} />
          {/* sarcastic air quotes around FIXED */}
          {frame >= 96 ? (
            <g opacity={Math.min(1, (frame - 96) / 4)}>
              {[[630, 330, -14], [1540, 320, 12]].map(([x, y, r], i) => (
                <text key={i} x={x} y={y} transform={`rotate(${r} ${x} ${y}) translate(${x} ${y}) scale(${q}) translate(${-x} ${-y})`} textAnchor="middle" fontFamily={F.display} fontSize={260} fill="#ffffff" stroke={INK} strokeWidth={10} paintOrder="stroke">"</text>
              ))}
            </g>
          ) : null}
        </g>
        {/* the sponge, close to camera, squinting at the claim */}
        <g transform={`translate(${1560 + (1 - sIn) * 420} ${1035 + hop}) scale(1.3) rotate(${-8 + Math.sin(frame * 0.1) * 2})`}>
          <Sponge env="#ff8a1f" mood={mood} look={[-1, -0.5]} arms={frame < 40 ? [30, 40] : frame < 88 ? [150, 160] : [20, 120]} squash={frame >= 40 && frame < 48 ? -0.25 : 0} />
        </g>
      </svg>
      <Grain grain={0.2} paper={0.35} specks={260} seed={3} />
    </AbsoluteFill>
  );
};
