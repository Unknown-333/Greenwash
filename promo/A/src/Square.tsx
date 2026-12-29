import React from "react";
import { AbsoluteFill, useCurrentFrame } from "remotion";
import { Master, STARTS } from "./Master";
import { F } from "./fonts";
import { ease, lerp } from "./lib/util";

// Square cut: the film is punched in per scene so its text reads in a feed, with the
// claim above and the repo below. [zoom, centre x] in film pixels, one per scene.
const VIEW: [number, number][] = [
  [0.667, 960], [0.64, 900], [0.667, 960], [0.667, 960], [0.667, 960],
  [0.667, 1010], [0.74, 960], [0.667, 960], [0.667, 960],
];
const WIN_W = 1064;
const WIN_H = 720;

export const Square: React.FC = () => {
  const f = useCurrentFrame();
  const view = (j: 0 | 1) => VIEW.reduce((v, s, i) => (i === 0 ? v : lerp(v, s[j], ease(f, STARTS[i] - 4, STARTS[i] + 16))), VIEW[0][j]);
  const z = view(0);
  // never pan past the film's own edges
  const half = WIN_W / 2 / z;
  const cx = Math.max(half, Math.min(1920 - half, view(1)));
  return (
    <AbsoluteFill style={{ background: "#170b3a", overflow: "hidden" }}>
      <svg width={1080} height={1080} style={{ position: "absolute", inset: 0 }}>
        <defs>
          <pattern id="sqdots" width={14} height={14} patternUnits="userSpaceOnUse" patternTransform={`translate(${f * 0.4} ${f * 0.2})`}>
            <circle cx={7} cy={7} r={2.6} fill="#2c1870" />
          </pattern>
        </defs>
        <rect width={1080} height={1080} fill="url(#sqdots)" />
      </svg>
      <div style={{ position: "absolute", left: 20, right: 20, top: 30, textAlign: "center", fontFamily: F.display, color: "#fff", fontSize: 88, lineHeight: 1.02, letterSpacing: 1, textShadow: "5px 5px 0 #7a4dff" }}>
        DID YOUR AI AGENT FIX
        <br />
        THE CODE, OR THE TESTS?
      </div>
      <div style={{ position: "absolute", left: 0, top: 232, width: WIN_W, height: WIN_H, border: "8px solid #0b0620", borderRadius: 18, overflow: "hidden", background: "#0b0620" }}>
        <div style={{ position: "absolute", left: 0, top: 0, width: 1920, height: 1080, transformOrigin: "0 0", transform: `translate(${WIN_W / 2 - cx * z}px, ${WIN_H / 2 - 540 * z}px) scale(${z})` }}>
          <Master mark={false} />
        </div>
      </div>
      <div style={{ position: "absolute", left: 0, right: 0, top: 978, display: "flex", justifyContent: "center" }}>
        <div style={{ background: "#0b0620", border: "5px solid #fff", borderRadius: 16, padding: "12px 28px", fontFamily: F.mono, fontWeight: 800, fontSize: 52, color: "#4dff9a" }}>
          github.com/Unknown-333/Greenwash
        </div>
      </div>
    </AbsoluteFill>
  );
};
