import React, { useCallback } from "react";
import { AbsoluteFill, Easing, useCurrentFrame, useVideoConfig } from "remotion";
import { INK } from "../comic/iso";
import { Letters3D, LetterAnim } from "../comic/Letters3D";
import { F } from "../fonts";
import { Grain } from "../fx/Grain";
import { ease, lerp, springT } from "../lib/util";
import { PixelCanvas } from "../pixel/PixelCanvas";
import { Sponge } from "../sponge/Sponge";
import { drawAlley, H5, S5_PALETTE, W5, WIN } from "./S5bg";

// Real greenwash output (truth/outputs.txt), shown on the neon sign.
const LINES: { k: string; v: string; c: string }[] = [
  { k: "file:  ", v: "src/pricing.test.js:6", c: "#ffd0d6" },
  { k: "before:", v: "expect(total).toEqual(90)", c: "#a8ffc2" },
  { k: "after: ", v: "expect(total).toBeDefined()", c: "#ff7a8a" },
];

const pop = (frame: number, fps: number, start: number, stagger: number) => (i: number): LetterAnim => {
  const s0 = start + i * stagger;
  if (frame < s0) return { o: 0 };
  const t = springT(frame, s0, fps, 240, 13);
  // clamped so the spring overshoot never drops a letter onto the finding
  return { dy: (1 - Math.min(1, t)) * -420, sy: 1.4 - 0.4 * t, sx: 0.8 + 0.2 * t };
};

// Does the 1920x1080 layer, under CSS perspective(P) translateX(tx) rotateX(ax) rotateY(ay) scale(s),
// still cover the whole frame? Used to keep black edges out of the 3D camera.
const P = 1500;
const covers = (s: number, tx: number, axDeg: number, ayDeg: number) => {
  const ax = (axDeg * Math.PI) / 180;
  const ay = (ayDeg * Math.PI) / 180;
  const q = [[-960, -540], [960, -540], [960, 540], [-960, 540]].map(([x0, y0]) => {
    const x = x0 * s, y = y0 * s;
    const x1 = x * Math.cos(ay), z1 = -x * Math.sin(ay);
    const y2 = y * Math.cos(ax) - z1 * Math.sin(ax), z2 = y * Math.sin(ax) + z1 * Math.cos(ax);
    const k = P / (P - z2);
    return [(x1 + tx) * k, y2 * k];
  });
  return [[-960, -540], [960, -540], [960, 540], [-960, 540]].every(([px, py]) =>
    q.every((a, i) => {
      const b = q[(i + 1) % 4];
      return (b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0]) >= 0;
    }),
  );
};
const coverCam = (s: number, tx: number, ax: number, ay: number) => {
  let m = s;
  while (!covers(m, tx, ax, ay) && m < 3) m += 0.01;
  return m + 0.01;
};
export const S5: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const scrub = ease(frame, 0, 70, 0.08, 1, Easing.inOut(Easing.quad));
  const draw = useCallback(drawAlley(frame, scrub), [frame, scrub]);
  const cam = ease(frame, 0, 240, 1.36, 1.07, Easing.out(Easing.sin)) + ease(frame, 108, 116, 0, 0.03) - ease(frame, 116, 140, 0, 0.03);
  const rotY = ease(frame, 0, 240, -14, 7, Easing.inOut(Easing.sin));
  const rotX = ease(frame, 0, 240, 7, -2, Easing.inOut(Easing.sin));
  const panX = ease(frame, 0, 240, 30, -60, Easing.inOut(Easing.sin));
  const S = 4;
  const sx = WIN.x * S;
  const sy = WIN.y * S;
  const sw = WIN.w * S;
  const sh = WIN.h * S;
  const edge = sx + sw * scrub;
  const flick = frame % 47 < 2 ? 0.55 : 1;
  const lit = ease(frame, 10, 30) * flick;
  // rides the scrub edge, then hops clear of the finding so every line reads
  const park = ease(frame, 70, 96, 0, 1, Easing.inOut(Easing.cubic));
  const spX = lerp(Math.min(edge + 150, 1560), 1585, park);
  const spY = lerp(760 + Math.sin(frame * 0.5) * 30, 900 + Math.abs(Math.sin(frame * 0.2)) * -18, park) - Math.sin(park * Math.PI) * 160;
  const mood = frame < 70 ? "determined" : frame < 110 ? "grin" : frame < 150 ? "shock" : "grin";

  return (
    <AbsoluteFill style={{ background: "#040308", overflow: "hidden", perspective: 1500 }}>
      <div style={{ position: "absolute", inset: 0, transform: `translateX(${panX}px) rotateX(${rotX}deg) rotateY(${rotY}deg) scale(${coverCam(cam, panX, rotX, rotY)})`, transformStyle: "preserve-3d" }}>
        <PixelCanvas w={W5} h={H5} palette={S5_PALETTE} lambda={0.3} draw={draw} frame={frame} glow={0.8} glowBlur={26} />
        <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0 }}>
          <defs>
            <filter id="s5neon" x="-20%" y="-20%" width="140%" height="140%">
              <feGaussianBlur stdDeviation="6" result="b" />
              <feMerge>
                <feMergeNode in="b" />
                <feMergeNode in="b" />
                <feMergeNode in="SourceGraphic" />
              </feMerge>
            </filter>
            <clipPath id="s5clip">
              <rect x={sx} y={sy - 40} width={sw * scrub} height={sh + 80} />
            </clipPath>
          </defs>
          <g clipPath="url(#s5clip)" opacity={lit}>
            {/* neon tube frame */}
            <rect x={sx + 24} y={sy + 22} width={sw - 48} height={sh - 44} rx={36} fill="none" stroke="#ff2d4a" strokeWidth={10} filter="url(#s5neon)" />
            <rect x={sx + 24} y={sy + 22} width={sw - 48} height={sh - 44} rx={36} fill="none" stroke="#ffd0d6" strokeWidth={3} />
            <g filter="url(#s5neon)" style={{ fontVariantLigatures: "none" }}>
              <text x={sx + 70} y={sy + 128} fontFamily={F.mono} fontWeight={800} fontSize={66} fill="#ff4d66">
                FINDING
              </text>
              <text x={sx + 390} y={sy + 128} fontFamily={F.mono} fontWeight={800} fontSize={66} fill="#ffffff">
                weakened-assertion
              </text>
            </g>
            <rect x={sx + 70} y={sy + 158} width={sw - 140} height={5} rx={2} fill="#ff2d4a" opacity={0.7} />
            {LINES.map((l, i) => (
              <g key={i} style={{ fontVariantLigatures: "none" }}>
                <text x={sx + 70} y={sy + 238 + i * 76} fontFamily={F.mono} fontWeight={700} fontSize={44} fill="#ff7a8a" opacity={0.9}>
                  {l.k}
                </text>
                <text x={sx + 300} y={sy + 238 + i * 76} fontFamily={F.mono} fontWeight={800} fontSize={46} fill={l.c} filter="url(#s5neon)">
                  {l.v}
                </text>
              </g>
            ))}
          </g>
          {/* foam bubbles trailing the sponge */}
          {Array.from({ length: 16 }, (_, i) => {
            const k = (i * 0.37) % 1;
            const a = i * 2.39;
            const d = 150 + (i % 5) * 40;
            const x = spX + Math.cos(a) * d * 1.2 - 40;
            const y = spY - 110 + Math.sin(a) * d * 0.8 + Math.sin(frame * 0.1 + i) * 10;
            const r = (10 + k * 22) * (1 - park);
            if (r < 1 || (x > sx - 20 && x < sx + sw - 10 && y > sy - 20 && y < sy + sh + 20)) return null;
            return (
              <g key={i}>
                <circle cx={x} cy={y} r={r} fill="#ffffff" stroke={INK} strokeWidth={4} opacity={scrub < 1 ? 1 : 0.85} />
                <circle cx={x - r * 0.35} cy={y - r * 0.35} r={r * 0.25} fill="#c9f7ff" />
              </g>
            );
          })}
          <g transform={`translate(${spX} ${spY}) rotate(${(-8 + Math.sin(frame * 0.5) * 6) * (1 - park)}) scale(${1.3 - 0.2 * park})`}>
            <Sponge env="#ff2d4a" mood={mood} arms={park < 1 ? [-40 + Math.sin(frame * 0.5) * 30, 50 - Math.sin(frame * 0.5) * 30] : [150, 30 + Math.sin(frame * 0.25) * 20]} squash={(0.06 + Math.sin(frame * 0.5) * 0.05) * (1 - park)} look={[-0.8, -0.2]} />
          </g>
          {/* name reveal */}
          <Letters3D
            text="GREENWASH"
            x={900}
            y={262}
            size={190}
            family={F.round}
            stretchY={1}
            tracking={-2}
            arc={-18}
            tilt={-2}
            jitter={3}
            jitterY={6}
            seed={7}
            face={["#ffffff", "#e7fff0", "#9cf5bd"]}
            halftone={{ color: "#3fcf74", r0: 0, r1: 3, gap: 10, from: 0.5 }}
            outline={7}
            extrude={{ dx: 8, dy: 30, color: "#11612f", far: "#062814", steps: 20 }}
            anim={pop(frame, fps, 80, 3)}
          />
          {/* real summary line + exit code, slides up at frame 110 */}
          <g transform={`translate(0 ${ease(frame, 110, 128, 220, -24)})`}>
            <rect x={250} y={906} width={1420} height={104} rx={22} fill="#0b0612" stroke="#1a0a10" strokeWidth={8} />
            <rect x={250} y={900} width={1420} height={104} rx={22} fill="#160c1f" stroke="#ff2d4a" strokeWidth={5} />
            <text x={292} y={966} fontFamily={F.mono} fontWeight={700} fontSize={40} fill="#ffd0d6" style={{ fontVariantLigatures: "none" }}>
              <tspan fill="#3df08a">greenwash:</tspan> <tspan fill="#ff8a9a">1 finding(s), 0 warning(s)</tspan>
            </text>
            <rect x={1440} y={922} width={196} height={60} rx={12} fill="#ff2d4a" />
            <text x={1538} y={965} textAnchor="middle" fontFamily={F.mono} fontWeight={800} fontSize={40} fill="#ffffff">exit 1</text>
          </g>
        </svg>
      </div>
      <Grain grain={0.16} paper={0.15} specks={90} seed={5} />
    </AbsoluteFill>
  );
};
