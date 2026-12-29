import React from "react";
import { AbsoluteFill } from "remotion";
import { Sponge, Mood } from "../sponge/Sponge";

const moods: Mood[] = ["smile", "grin", "shock", "worry", "determined", "sly"];
export const SpongeTest: React.FC = () => (
  <AbsoluteFill style={{ background: "#6a3ce0" }}>
    <svg width={1920} height={1080} viewBox="0 0 1920 1080">
      {moods.map((m, i) => (
        <g key={m} transform={`translate(${330 + (i % 3) * 630} ${470 + Math.floor(i / 3) * 500}) scale(1.2)`}>
          <Sponge mood={m} arms={[[20, 20], [140, 140], [100, 160], [30, 60], [60, 10], [10, 120]][i] as [number, number]} />
        </g>
      ))}
    </svg>
  </AbsoluteFill>
);
