import React from "react";
import { useCurrentFrame, useVideoConfig } from "remotion";
import { INK } from "./comic/iso";
import { F, measure } from "./fonts";
import { ease, springT } from "./lib/util";
import { Sponge } from "./sponge/Sponge";

// Hook line, readable on frame 0 (it is the thumbnail). It matches the picture: the test fails.
const HOOK = "A test fails. Your agent \u201cfixes\u201d it.";

export const HookCaption: React.FC<{ until: number }> = ({ until }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  if (frame > until + 20) return null;
  const size = 64;
  const w = measure(HOOK, F.display, size) + 90;
  const out = ease(frame, until, until + 16, 0, 1);
  const wob = Math.sin(frame * 0.09) * 0.6;
  const squash = frame < 10 ? 1 + 0.06 * Math.sin((frame / 10) * Math.PI) : 1;
  const y = 44 - out * 220;
  void fps;
  return (
    <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0, pointerEvents: "none" }}>
      <g transform={`translate(960 ${y + 52}) rotate(${-1.5 + wob}) scale(${squash})`}>
        <rect x={-w / 2 + 12} y={-52 + 14} width={w} height={104} rx={22} fill={INK} />
        <rect x={-w / 2} y={-52} width={w} height={104} rx={22} fill="#fff6d6" stroke={INK} strokeWidth={8} />
        <text x={0} y={23} textAnchor="middle" fontFamily={F.display} fontSize={size} fill={INK} letterSpacing={1}>
          {HOOK}
        </text>
      </g>
    </svg>
  );
};

// Sponge + wordmark that stays top-left from 2 s until the end card names it in full.
export const CornerMark: React.FC<{ from: number; until: number }> = ({ from, until }) => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  if (frame < from || frame > until + 20) return null;
  const t = springT(frame, from, fps, 240, 13);
  const out = ease(frame, until, until + 14, 0, 1);
  const bob = Math.sin(frame * 0.1) * 2;
  return (
    <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0, pointerEvents: "none" }}>
      <g transform={`translate(${36 - (1 - t) * 420 - out * 460} 30)`}>
        <rect x={6} y={8} width={350} height={84} rx={42} fill={INK} />
        <rect x={0} y={0} width={350} height={84} rx={42} fill="#fff6d6" stroke={INK} strokeWidth={6} />
        <g transform={`translate(60 ${80 + bob}) scale(0.3)`}>
          <Sponge env="#fff6d6" mood="smile" look={[1, 0]} blink={frame % 140 > 134 ? 1 : 0} />
        </g>
        <text x={112} y={58} fontFamily={F.round} fontWeight={800} fontSize={48} fill="#1aa851" stroke={INK} strokeWidth={0} letterSpacing={0}>
          greenwash
        </text>
      </g>
    </svg>
  );
};
