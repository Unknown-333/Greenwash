import React, { useCallback } from "react";
import { AbsoluteFill, Easing, useCurrentFrame } from "remotion";
import { INK, rr } from "../comic/iso";
import { HatchShadow, PixelHand } from "../comic/props";
import { F } from "../fonts";
import { Grain } from "../fx/Grain";
import { ease, rng } from "../lib/util";
import { cloud, Ctx, rgrad, stars, vgrad } from "../pixel/paint";
import { PixelCanvas } from "../pixel/PixelCanvas";
import { Sponge } from "../sponge/Sponge";

const PALETTE = [
  "#030716", "#071036", "#0b1a5c", "#112684", "#1a36ad", "#2748d0", "#3d63ea", "#5b86f7", "#86aeff", "#b9d3ff", "#e6f0ff",
  "#2a1460", "#4b2a9e", "#7048d6", "#9c74f2",
  "#7a2a06", "#c8500e", "#f07a1c", "#ff9d3a", "#ffc677",
  "#ffffff",
];
const W = 480;
const H = 270;

const drawNight = (frame: number) => (ctx: Ctx, g: Ctx) => {
  const t = frame;
  ctx.fillStyle = vgrad(ctx, 0, H, [
    [0, "#030716"],
    [0.35, "#0b1a5c"],
    [0.7, "#1a36ad"],
    [1, "#3d63ea"],
  ]);
  ctx.fillRect(0, 0, W, H);
  stars(ctx, 4, 150, 0, 0, W, 150, t);
  // shooting streaks (diagonal, like the reference's code-mode sky)
  const sr = rng(3);
  for (let i = 0; i < 6; i++) {
    const x0 = ((sr() * W + t * (2 + sr() * 2)) % (W + 120)) - 60;
    const y0 = sr() * 90;
    ctx.strokeStyle = i % 2 ? "rgba(185,211,255,0.8)" : "rgba(255,255,255,0.6)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(x0, y0);
    ctx.lineTo(x0 - 60, y0 - 20);
    ctx.stroke();
  }
  // big orange pixel sun behind the bar, upper right
  const sx = 352;
  const sy = 58;
  g.fillStyle = "rgba(255,157,58,0.9)";
  g.beginPath();
  g.arc(sx, sy, 40, 0, Math.PI * 2);
  g.fill();
  ctx.fillStyle = rgrad(ctx, sx, sy, 30, 110, [
    [0, "rgba(240,122,28,0.55)"],
    [1, "rgba(26,54,173,0)"],
  ]);
  ctx.beginPath();
  ctx.arc(sx, sy, 110, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = vgrad(ctx, sy - 34, sy + 34, [
    [0, "#ffc677"],
    [0.5, "#ff9d3a"],
    [1, "#c8500e"],
  ]);
  ctx.beginPath();
  ctx.arc(sx, sy, 34, 0, Math.PI * 2);
  ctx.fill();
  // horizontal cut stripes through the sun's lower half
  ctx.fillStyle = "#0b1a5c";
  [16, 23, 29].forEach((dy, i) => ctx.fillRect(sx - 40, sy + dy, 80, 2 + i));
  // dithered cloud banks left and bottom
  const d = t * 0.08;
  cloud(ctx, 2, 40 - d, 70, 150, 40, "#b9d3ff", "#5b86f7", "#2748d0");
  cloud(ctx, 5, 20 - d * 0.6, 210, 220, 60, "#86aeff", "#3d63ea", "#1a36ad");
  cloud(ctx, 8, 300 - d * 0.8, 240, 260, 56, "#86aeff", "#3d63ea", "#1a36ad");
  cloud(ctx, 11, 470 - d, 150, 150, 40, "#86aeff", "#3d63ea", "#1a36ad");
  // sea of light dashes at the very bottom
  for (let i = 0; i < 40; i++) {
    const x = (sr() * W + t * 0.5) % W;
    const y = 250 + sr() * 18;
    ctx.fillStyle = i % 3 ? "#e6f0ff" : "#ff9d3a";
    ctx.fillRect(Math.round(x), Math.round(y), 4 + Math.round(sr() * 8), 1);
  }
};

// The prompt bar: white pill, thick ink outline, deep purple extruded underside.
const PromptBar: React.FC<{ typed: string; caret: boolean; press: number }> = ({ typed, caret, press }) => {
  const w = 1760;
  const h = 250;
  const r = 125;
  const depth = 46;
  return (
    <g strokeLinejoin="round">
      <path d={rr(0, depth, w, h, r)} fill="#6d3bef" stroke={INK} strokeWidth={10} />
      <path d={rr(18, depth + 6, w - 36, h - 20, r)} fill="#8c5cff" opacity={0.6} />
      <path d={rr(0, 0, w, h, r)} fill="#ffffff" stroke={INK} strokeWidth={10} />
      <path d={rr(30, 22, w - 60, 40, 20)} fill="#eef0ff" />
      {/* sponge icon in a lilac well */}
      <circle cx={140} cy={h / 2} r={88} fill="#efeaff" stroke={INK} strokeWidth={8} />
      <path d={`M98,${h / 2 - 40} L148,${h / 2} L98,${h / 2 + 40}`} stroke={INK} strokeWidth={30} strokeLinecap="round" strokeLinejoin="round" fill="none" />
      <path d={`M98,${h / 2 - 40} L148,${h / 2} L98,${h / 2 + 40}`} stroke="#16c75e" strokeWidth={18} strokeLinecap="round" strokeLinejoin="round" fill="none" />
      <rect x={156} y={h / 2 + 30} width={44} height={16} rx={6} fill="#16c75e" stroke={INK} strokeWidth={5} />
      <text x={270} y={h / 2 + 40} fontFamily={F.mono} fontWeight={800} fontSize={118} fill={INK} style={{ fontVariantLigatures: "none" }}>
        {typed}
      </text>
      {caret ? <rect x={270 + typed.length * 71 + 8} y={h / 2 - 66} width={12} height={132} rx={4} fill="#7a4dff" /> : null}
      {/* send button */}
      <g transform={`translate(${w - 140} ${h / 2 + press * 14})`}>
        <circle cx={0} cy={18 - press * 14} r={96} fill={INK} />
        <circle cx={0} cy={0} r={96} fill="#ff6a1a" stroke={INK} strokeWidth={10} />
        <circle cx={-26} cy={-30} r={26} fill="#ffb27a" opacity={0.6} />
        <path d="M0,46 V-42 M-38,-6 L0,-46 L38,-6" stroke="#ffffff" strokeWidth={24} strokeLinecap="round" fill="none" />
      </g>
    </g>
  );
};

export const S4: React.FC = () => {
  const frame = useCurrentFrame();
  const draw = useCallback(drawNight(frame), [frame]);
  const full = "greenwash check";
  const n = Math.floor(ease(frame, 14, 74, 0, full.length, Easing.linear));
  const press = frame > 112 && frame < 128 ? 1 : 0;
  const cam = ease(frame, 0, 130, 1.0, 1.06, Easing.inOut(Easing.sin)) * ease(frame, 128, 200, 1, 1.5, Easing.in(Easing.cubic));
  const hx = ease(frame, 80, 112, 260, 0, Easing.out(Easing.cubic));
  const jump = frame >= 112 ? Math.max(0, Math.sin(((frame - 112) / 34) * Math.PI)) * 120 * (frame < 146 ? 1 : 0) : Math.abs(Math.sin(frame * 0.16)) * 14;
  const mood = frame >= 112 ? "grin" : frame >= 74 ? "sly" : "determined";
  return (
    <AbsoluteFill style={{ background: "#030716", overflow: "hidden" }}>
      <div style={{ position: "absolute", inset: 0, transform: `scale(${cam * 1.02})`, transformOrigin: "88% 48%" }}>
        <PixelCanvas w={W} h={H} palette={PALETTE} lambda={0.3} draw={draw} frame={frame} glow={0.7} glowBlur={22} />
      </div>
      <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0 }}>
        <g transform={`translate(1700 610) scale(${cam}) rotate(-3) translate(-1700 -520)`}>
          <HatchShadow dx={36} dy={40} color="#071036" gap={12} width={5}>
            <g transform="translate(80 400)">
              <PromptBar typed={full} caret={false} press={0} />
            </g>
          </HatchShadow>
          <g transform="translate(80 400)">
            <PromptBar typed={full.slice(0, n)} caret={Math.floor(frame / 15) % 2 === 0 || n < full.length} press={press} />
          </g>
          <g transform={`translate(420 ${400 - jump}) scale(1.05) rotate(${frame >= 112 && frame < 146 ? -8 : 0})`}>
            <Sponge env="#9c74f2" mood={mood as "grin"} look={[1, 0.4]} arms={frame >= 112 ? [150, 150] : [40, 95 + Math.sin(frame * 0.5) * 12]} squash={frame >= 108 && frame < 114 ? 0.3 : jump > 60 ? -0.15 : 0} />
          </g>
          <g transform={`translate(${1665 + hx} ${590 + hx * 0.6 + press * 10}) rotate(-28)`}>
            <HatchShadow dx={20} dy={18} color="#071036">
              <PixelHand px={12} />
            </HatchShadow>
            <PixelHand px={12} />
          </g>
        </g>
      </svg>
      <Grain grain={0.16} paper={0.2} specks={120} seed={4} />
    </AbsoluteFill>
  );
};
