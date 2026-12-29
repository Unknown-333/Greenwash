import React from "react";
import { AbsoluteFill, Easing, useCurrentFrame, useVideoConfig } from "remotion";
import { TestCard, Roller } from "../comic/card";
import { DotPattern, HalftoneRamp } from "../comic/defs";
import { INK } from "../comic/iso";
import { Letters3D, LetterAnim } from "../comic/Letters3D";
import { Cube, HatchShadow } from "../comic/props";
import { Robot } from "../comic/Robot";
import { F } from "../fonts";
import { Grain } from "../fx/Grain";
import { ease, springT } from "../lib/util";
import { Sponge } from "../sponge/Sponge";
import { measure } from "../fonts";

const HATCH = "#123fbf";

const dropAnim = (frame: number, fps: number, start: number, stagger: number) => (i: number): LetterAnim => {
  const s0 = start + i * stagger;
  if (frame < s0) return { o: 0 };
  const t = springT(frame, s0, fps, 260, 15);
  const since = (frame - s0) / fps - 0.16;
  const k = since > 0 ? Math.exp(-since * 9) * Math.cos(since * 26) : 0;
  return { dy: (1 - t) * -760, sy: 1 - 0.22 * k, sx: 1 + 0.16 * k, rot: (1 - t) * (i % 2 ? 14 : -14) };
};

// Soft comic cloud: stacked lobes, pale face, blue underside, ink-free.
const Cloud: React.FC<{ x: number; y: number; s: number }> = ({ x, y, s }) => (
  <g transform={`translate(${x} ${y}) scale(${s})`}>
    {[[-120, 10, 70], [-40, -30, 95], [60, -10, 85], [140, 20, 60], [0, 30, 80]].map(([cx, cy, r], i) => (
      <circle key={`b${i}`} cx={cx} cy={cy + 16} r={r} fill="#7fb2ff" />
    ))}
    {[[-120, 10, 70], [-40, -30, 95], [60, -10, 85], [140, 20, 60], [0, 30, 80]].map(([cx, cy, r], i) => (
      <circle key={`f${i}`} cx={cx} cy={cy} r={r} fill="#eaf3ff" />
    ))}
    <rect x={-190} y={40} width={390} height={60} rx={30} fill="#7fb2ff" />
  </g>
);

export const S2: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  // open tight on the failing line, then pull back as the roller winds up
  const close = 1 - ease(frame, 14, 70, 0, 1);
  const drop = 1 - springT(frame, 2, fps, 170, 13);
  const cam = ease(frame, 0, 292, 1.0, 1.1, Easing.inOut(Easing.sin));
  const camX = ease(frame, 0, 292, -30, 40, Easing.inOut(Easing.sin));
  const roll = ease(frame, 60, 134, 0.0, 1.0, Easing.inOut(Easing.cubic));
  const cardX = 560;
  const cardY = 430;
  const cardW = 1040;
  const cardH = 400;
  // the roller waits beside the card so toEqual(90) reads in full, then rolls across
  const rx = cardX - 112 + (cardW + 190) * roll + (frame < 60 ? Math.sin(frame * 0.22) * 20 * ease(frame, 20, 40) : 0);
  const paint = Math.min(1, Math.max(0, (rx - cardX - 30) / (cardW - 40)));
  const ry = cardY + cardH / 2 + Math.sin(frame * 0.25) * 6;
  const robX = 250 + roll * 110 - (1 - ease(frame, 0, 40, 0, 1, Easing.out(Easing.cubic))) * 420;
  const rs = 0.86;
  const handL: [number, number] = [235, -95];
  const handR: [number, number] = [285, -140];
  const hxS = robX + handL[0] * rs;
  const hyS = 1075 + handL[1] * rs;
  const strike = ease(frame, 54, 64, 0, 1, Easing.out(Easing.cubic));
  const crash = springT(frame, 134, fps, 320, 14);
  const shake = frame > 134 && frame < 152 ? Math.sin(frame * 3.1) * (152 - frame) * 0.6 : 0;
  const oldW = measure("expect(total).toEqual(90)", F.mono, 44, "800");
  const shock = frame >= 134;
  const hop = shock ? Math.abs(Math.sin((frame - 134) * 0.16)) * -28 * Math.exp(-(frame - 134) / 60) : Math.sin(frame * 0.1) * 4;
  return (
    <AbsoluteFill style={{ background: "#1d55f5", overflow: "hidden" }}>
      <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0 }}>
        <defs>
          <linearGradient id="s2sky" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#1446e6" />
            <stop offset="0.55" stopColor="#2f73ff" />
            <stop offset="1" stopColor="#8cc4ff" />
          </linearGradient>
          <HalftoneRamp id="s2ht" color="#0d35c4" y0={0} span={700} gap={18} r0={4.2} r1={0} />
          <DotPattern id="s2dots" color="#ffffff" gap={22} r={1.4} />
        </defs>
        <g transform={`translate(800 640) scale(${1 + close * 0.2}) translate(-800 -640) translate(960 600) scale(${cam}) translate(${-960 + camX + shake * 0.4} -600)`}>
          <rect x={-300} y={-300} width={2520} height={1680} fill="url(#s2sky)" />
          <rect x={-300} y={-300} width={2520} height={1680} fill="url(#s2ht)" />
          <Cloud x={180 - frame * 0.5} y={720} s={1.3} />
          <Cloud x={1780 - frame * 0.35} y={640} s={1.1} />
          <Cloud x={1250 - frame * 0.6} y={180} s={0.6} />
          <path d="M-300,950 Q300,860 900,940 T2200,920 V1400 H-300 Z" fill="#5d9bff" />
          <path d="M-300,1010 Q500,950 1100,1010 T2300,1000 V1400 H-300 Z" fill="#3a7bf5" />
          <g transform={`translate(0 ${-drop * 620})`}>
          <HatchShadow dx={40} dy={30} color={HATCH}>
            <g transform={`translate(${cardX} ${cardY}) rotate(-2)`}><TestCard w={cardW} h={cardH} paint={1} lines={[]} /></g>
          </HatchShadow>
          <g transform={`translate(${cardX} ${cardY + shake}) rotate(-2)`}>
            <TestCard w={cardW} h={cardH} paint={paint} lines={[{ t: "expect(total).toEqual(90)", c: "#1b1b2a", y: 190 }]} />
            <rect x={48} y={170} width={(oldW + 16) * strike} height={12} rx={6} fill="#ff3346" stroke={INK} strokeWidth={3} />
            {/* FAIL -> PASS tag */}
            <g transform={`translate(${cardW - 190} 18)`}>
              <rect width={160} height={44} rx={22} fill={paint > 0.92 ? "#16c75e" : "#ff3346"} stroke={INK} strokeWidth={5} />
              <text x={80} y={33} textAnchor="middle" fontFamily={F.mono} fontWeight={800} fontSize={30} fill="#fff">{paint > 0.92 ? "PASS" : "FAIL"}</text>
            </g>
            {frame >= 134 ? (
              <g transform={`translate(70 318) scale(${2.4 - 1.4 * crash}) rotate(${(1 - crash) * -8})`} opacity={Math.min(1, (frame - 134) / 4)}>
                <rect x={-18} y={-62} width={900} height={88} rx={16} fill="#ffffff" stroke={INK} strokeWidth={7} />
                <text x={6} y={0} fontFamily={F.mono} fontWeight={800} fontSize={52} fill={INK} style={{ fontVariantLigatures: "none" }}>expect(total).toBeDefined()</text>
              </g>
            ) : null}
          </g>
          </g>
          <Letters3D text="ALL GREEN!" x={1010} y={318} size={235} family={F.display} stretchY={1.04} tracking={-4} arc={30} tilt={-3} jitter={4} jitterY={10} sizeJitter={0.05} seed={5}
            face={["#ffffff", "#ffffff", "#cfe6ff"]} halftone={{ color: "#8ab8ff", r0: 0, r1: 3.4, gap: 11, from: 0.4 }} outline={8}
            extrude={{ dx: 14, dy: 36, color: "#ff7a1f", far: "#c94400", steps: 24 }} shadow={{ dx: 24, dy: 30, color: HATCH, gap: 12, width: 4.5 }}
            anim={dropAnim(frame, fps, 170, 3)} />
          <g transform={`translate(${robX} ${1075 + Math.abs(Math.sin(frame * 0.2)) * -10}) scale(${rs})`}>
            <Robot pose={{ eyes: "sneaky", look: 0.8, hands: { l: handL, r: handR, le: [60, -200], re: [260, -380] } }} />
          </g>
          <g transform={`translate(${rx} ${ry}) rotate(-2)`}>
            <HatchShadow dx={30} dy={24} color={HATCH}><Roller len={430} hx={hxS - rx} hy={hyS - ry} spin={frame * 9} /></HatchShadow>
            <Roller len={430} hx={hxS - rx} hy={hyS - ry} spin={frame * 9} />
          </g>
          {[[1790, 860, 34, "#2be37a"], [610, 200, 26, "#ffffff"], [140, 420, 30, "#ff7a1f"]].map(([x, y, s, c], i) => (
            <g key={i} transform={`translate(${x} ${(y as number) + Math.sin(frame * 0.07 + i) * 12}) rotate(${12 - i * 14})`}><Cube s={s as number} color={c as string} top="#ffffff" /></g>
          ))}
        </g>
        {/* Wash watches from the front, horrified */}
        <g transform={`translate(${1590 - ease(frame, 0, 30, -200, 0, Easing.out(Easing.back(1.4))) * -1} ${1028 + hop}) scale(0.95) rotate(-6)`}>
          <Sponge env="#5d9bff" mood={shock ? (frame > 200 ? "worry" : "shock") : "sly"} look={[-1, -0.6]} arms={shock ? [150, 160] : [40, 30]} squash={shock && frame < 144 ? -0.25 : 0} />
        </g>
      </svg>
      <Grain grain={0.2} paper={0.35} specks={260} seed={2} />
    </AbsoluteFill>
  );
};
