import React from "react";
import { AbsoluteFill, Easing, useCurrentFrame, useVideoConfig } from "remotion";
import { DotPattern, RadialHalftone } from "../comic/defs";
import { INK } from "../comic/iso";
import { Letters3D, LetterAnim } from "../comic/Letters3D";
import { Bolt, Bug, Cube, ErrorTile, FailChip, HatchShadow, PixelHand } from "../comic/props";
import { Keyboard, Robot } from "../comic/Robot";
import { F } from "../fonts";
import { Grain } from "../fx/Grain";
import { ease, springT } from "../lib/util";

const PURPLE = "#7b3cf0";
const RAY_A = "#8b4dff";
const RAY_B = "#6a2ee0";
const LAV = "#b9a9ff";
const HATCH = "#c3b5ff";

// Drop-in with squash: letters fall from above, land, squash, settle.
const dropAnim = (frame: number, fps: number, start: number, stagger: number) => (i: number): LetterAnim => {
  const s0 = start + i * stagger;
  const t = springT(frame, s0, fps, 260, 15);
  if (frame < s0) return { o: 0 };
  const dy = (1 - t) * -760;
  // impact squash right after the first landing
  const since = (frame - s0) / fps;
  const land = 0.16;
  const k = since > land ? Math.exp(-(since - land) * 9) * Math.cos((since - land) * 26) : 0;
  return { dy, sy: 1 - 0.22 * k, sx: 1 + 0.16 * k, rot: (1 - t) * (i % 2 ? 14 : -14) };
};

const bob = (frame: number, phase: number, amp = 10, speed = 0.05) => Math.sin(frame * speed + phase) * amp;

export const S1: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();

  // camera: steady push-in, small punch when each word lands
  const push = ease(frame, 0, 80, 1.0, 1.04) + ease(frame, 80, 148, 0, 0.11, Easing.in(Easing.sin));
  const punch = (f0: number) => {
    const s = (frame - f0) / fps;
    return s > 0 ? Math.exp(-s * 7) * 0.035 : 0;
  };
  const cam = push + punch(26) + punch(58) + punch(90) + punch(120);
  const camRot = ease(frame, 0, 148, 0.6, -0.8) + Math.sin(frame * 0.5) * (frame > 70 ? 0.35 : 0);
  // red alarm pulse on every beat once the test has failed
  const alarm = [60, 90, 120].reduce((a, f0) => a + (frame >= f0 ? Math.exp(-(frame - f0) / 7) : 0), 0);

  const press = frame < 8 ? 0 : frame < 14 ? (frame - 8) / 6 : frame < 30 ? 1 : Math.max(0, 1 - (frame - 30) / 10);
  const handIn = ease(frame, 0, 10, 60, 0, Easing.out(Easing.cubic));
  const handLift = frame < 8 ? (8 - frame) * 4 : frame > 30 ? Math.min(60, (frame - 30) * 3) : 0;

  const pop = (f0: number) => springT(frame, f0, fps, 220, 13);

  const raysRot = frame * 0.12;
  const rays = 20;

  return (
    <AbsoluteFill style={{ background: PURPLE, overflow: "hidden" }}>
      <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0 }}>
        <defs>
          <DotPattern id="s1dots" color="#5b1fcf" gap={20} r={2.6} />
          <DotPattern id="s1dotsL" color="#ffffff" gap={20} r={1.6} />
          <radialGradient id="s1vig" cx="0.5" cy="0.5" r="0.75">
            <stop offset="0.55" stopColor="#2a0a6e" stopOpacity="0" />
            <stop offset="1" stopColor="#2a0a6e" stopOpacity="0.55" />
          </radialGradient>
          <radialGradient id="s1disc" cx="0.42" cy="0.38" r="0.7">
            <stop offset="0" stopColor="#cdc2ff" />
            <stop offset="0.8" stopColor="#b3a2ff" />
            <stop offset="1" stopColor="#a08cff" />
          </radialGradient>
        </defs>

        <g transform={`translate(960 560) scale(${cam}) rotate(${camRot}) translate(-960 -560)`}>
          {/* sunburst */}
          <g transform={`rotate(${raysRot} 960 540)`}>
            <rect x={-800} y={-800} width={3520} height={2680} fill={RAY_B} />
            {Array.from({ length: rays }, (_, i) => {
              const a0 = (i / rays) * Math.PI * 2;
              const a1 = a0 + (Math.PI * 2) / rays / 2;
              const R = 2600;
              return (
                <polygon
                  key={i}
                  points={`960,540 ${960 + Math.cos(a0) * R},${540 + Math.sin(a0) * R} ${960 + Math.cos(a1) * R},${540 + Math.sin(a1) * R}`}
                  fill={RAY_A}
                />
              );
            })}
          </g>
          <rect x={-400} y={-400} width={2720} height={1880} fill="url(#s1dots)" opacity={0.9} />

          {/* lavender disc behind the hero, with a halftone fade at its rim */}
          <circle cx={950} cy={470} r={380} fill="url(#s1disc)" />
          <g opacity={0.5}>
            <RadialHalftone cx={950} cy={470} R={380} r0={0} r1={4.5} gap={16} color="#8f78ff" inner={0.72} />
          </g>

          {/* far props (behind words) */}
          <g transform={`translate(${250} ${150 + bob(frame, 1)}) rotate(-14)`}>
            <HatchShadow dx={18} dy={16} color={HATCH}>
              <Cube s={30} color="#ffffff" top="#d9d0ff" />
            </HatchShadow>
            <Cube s={30} color="#ffffff" top="#d9d0ff" />
          </g>
          <g transform={`translate(${1700} ${130 + bob(frame, 2)}) rotate(12)`}>
            <Cube s={34} color="#1fd1a5" />
          </g>

          {/* words */}
          <Letters3D
            text="TEST"
            x={440}
            y={600}
            size={300}
            family={F.display}
            stretchY={1.06}
            tracking={-6}
            arc={22}
            tilt={-5}
            jitter={3.5}
            jitterY={8}
            sizeJitter={0.04}
            seed={3}
            face={["#ffffff", "#ffffff", "#e9e4ff"]}
            halftone={{ color: "#c9bfff", r0: 0, r1: 3.2, gap: 11, from: 0.45 }}
            outline={8}
            extrude={{ dx: 18, dy: 34, color: INK, steps: 22 }}
            shadow={{ dx: 26, dy: 26, color: HATCH, gap: 12, width: 4.5 }}
            anim={dropAnim(frame, fps, 16, 4)}
          />
          <Letters3D
            text="FAILED"
            x={1510}
            y={560}
            size={222}
            family={F.display}
            stretchY={1.06}
            tracking={-6}
            arc={26}
            tilt={-7}
            jitter={4}
            jitterY={10}
            sizeJitter={0.05}
            seed={11}
            face={["#ff6b78", "#ff3346", "#e01836"]}
            halftone={{ color: "#a80f2a", r0: 0, r1: 3.6, gap: 11, from: 0.35 }}
            outline={8}
            extrude={{ dx: 18, dy: 34, color: INK, steps: 22 }}
            shadow={{ dx: 26, dy: 26, color: HATCH, gap: 12, width: 4.5 }}
            anim={dropAnim(frame, fps, 44, 4)}
          />

          {/* robot + keyboard */}
          {(() => {
            const rb = bob(frame, 0, 6, 0.09) + (frame > 70 ? Math.sin(frame * 1.7) * 3 : 0);
            const robotT = `translate(950 ${1000 + rb}) scale(0.92)`;
            const kbT = `translate(845 ${905 + rb * 0.5}) scale(0.95) rotate(-3)`;
            const pose = { eyes: "worried" as const, type: frame * (frame > 70 ? 1.1 : 0.55), sweat: ease(frame, 50, 70), screenRed: 0.6 + 0.4 * Math.sin(frame * 0.3) };
            return (
              <g>
                <HatchShadow dx={34} dy={24} color={HATCH}>
                  <g transform={robotT}>
                    <Robot pose={pose} />
                  </g>
                  <g transform={kbT}>
                    <Keyboard press={press} />
                  </g>
                </HatchShadow>
                <g transform={robotT}>
                  <Robot pose={pose} />
                </g>
                <g transform={kbT}>
                  <Keyboard press={press} />
                </g>
              </g>
            );
          })()}

          {/* pixel hand pressing RUN */}
          <g transform={`translate(${1132 + handIn} ${770 - handLift + handIn}) rotate(-24)`}>
            <HatchShadow dx={20} dy={18} color={HATCH}>
              <PixelHand px={9} />
            </HatchShadow>
            <PixelHand px={9} />
          </g>

          {/* floating props: error tiles, bugs, bolts, chips, cubes */}
          {(
            [
              { x: 300, y: 860, r: -12, f0: 30, el: <ErrorTile w={170} h={124} />, ph: 0.5 },
              { x: 1690, y: 860, r: 10, f0: 40, el: <ErrorTile w={150} h={112} />, ph: 2.1 },
              { x: 610, y: 950, r: 18, f0: 52, el: <Bug size={0.95} leg={frame * 0.6} />, ph: 1.3 },
              { x: 1500, y: 950, r: -24, f0: 60, el: <Bug size={0.8} leg={frame * 0.6 + 2} />, ph: 2.8 },
              { x: 760, y: 140, r: 28, f0: 66, el: <Bug size={0.7} leg={frame * 0.6 + 4} />, ph: 0.2 },
              { x: 640, y: 720, r: -6, f0: 20, el: <Bolt color="#ff6a1a" s={1.15} />, ph: 1.7 },
              { x: 1370, y: 745, r: 14, f0: 26, el: <Bolt color="#ffffff" s={0.95} />, ph: 0.9 },
              { x: 1220, y: 150, r: 8, f0: 70, el: <FailChip />, ph: 3.3 },
              { x: 120, y: 980, r: 20, f0: 0, el: <Cube s={26} color="#ff6a1a" top="#ffb27a" />, ph: 0 },
              { x: 1830, y: 640, r: -10, f0: 0, el: <Cube s={22} color="#ffffff" top="#d9d0ff" />, ph: 1 },
              { x: 1090, y: 1030, r: 16, f0: 0, el: <Cube s={24} color="#1fd1a5" />, ph: 2 },
              { x: 520, y: 330, r: -8, f0: 0, el: <Cube s={18} color="#1fd1a5" />, ph: 3 },
              { x: 170, y: 300, r: 14, f0: 78, el: <ErrorTile w={140} h={104} />, ph: 1.1 },
              { x: 1790, y: 330, r: -12, f0: 92, el: <ErrorTile w={130} h={98} />, ph: 2.4 },
              { x: 420, y: 1010, r: 8, f0: 106, el: <FailChip />, ph: 0.6 },
              { x: 1640, y: 1000, r: -8, f0: 120, el: <FailChip />, ph: 1.9 },
            ] as const
          ).map((p, i) => {
            const s = p.f0 ? pop(p.f0) : 1;
            if (s <= 0.001) return null;
            const t = `translate(${p.x} ${p.y + bob(frame, p.ph, 12, 0.07)}) rotate(${p.r + bob(frame, p.ph, 4, 0.05)}) scale(${s})`;
            return (
              <g key={i}>
                <HatchShadow dx={20} dy={18} color={HATCH}>
                  <g transform={t}>{p.el}</g>
                </HatchShadow>
                <g transform={t}>{p.el}</g>
              </g>
            );
          })}

          {/* white sparkles */}
          {[
            [470, 230, 1],
            [1820, 300, 0.8],
            [150, 640, 0.7],
            [1290, 990, 0.9],
          ].map(([x, y, s], i) => (
            <path
              key={i}
              d="M0,-30 C4,-6 6,-4 30,0 C6,4 4,6 0,30 C-4,6 -6,4 -30,0 C-6,-4 -4,-6 0,-30 Z"
              transform={`translate(${x} ${y}) scale(${s * (0.8 + 0.2 * Math.sin(frame * 0.2 + i))})`}
              fill="#fff"
              stroke={INK}
              strokeWidth={4}
            />
          ))}
        </g>
        <rect width={1920} height={1080} fill="url(#s1vig)" />
        <rect width={1920} height={1080} fill="#ff2346" opacity={Math.min(0.22, alarm * 0.2)} style={{ mixBlendMode: "screen" }} />
      </svg>
      <Grain grain={0.2} paper={0.4} specks={300} seed={1} />
    </AbsoluteFill>
  );
};
