import React, { useCallback } from "react";
import { AbsoluteFill, Easing, useCurrentFrame, useVideoConfig } from "remotion";
import { INK } from "../comic/iso";
import { Letters3D, LetterAnim } from "../comic/Letters3D";
import { StampMark, TrainFront, TrainSide } from "../comic/train";
import { F } from "../fonts";
import { Grain } from "../fx/Grain";
import { coverScale, ease, lerp, springT } from "../lib/util";
import { PixelCanvas } from "../pixel/PixelCanvas";
import { Sponge, spongeHand } from "../sponge/Sponge";
import { drawStation, H6, S6_PALETTE, W6 } from "./S6bg";

// Real greenwash rule ids (README). FAKED is a warning, so it gets FLAGGED.
const CARDS = [
  { word: "SKIPPED", rule: "disabled-test", code: "it.skip(...)", stamp: "CAUGHT", col: "#ff2d4a" },
  { word: "LOOSENED", rule: "weakened-assertion", code: ".toBeDefined()", stamp: "CAUGHT", col: "#ff2d4a" },
  { word: "FAKED", rule: "fake-answer", code: "return 36", stamp: "FLAGGED", col: "#ff7a1a" },
  { word: "DELETED", rule: "deleted-test", code: "- test(...)", stamp: "CAUGHT", col: "#ff2d4a" },
];
const VP: [number, number] = [960, 448];
const T0 = 30;
const BEAT = 75; // 5 eighth notes at 120 BPM, so every stamp lands on the grid
// each cheat gets its own shot: where it rushes in from, where it parks (and how big, how
// tilted), where it leaves, and a camera move [start, end] that runs while it is on screen
const SHOTS = [
  { from: [960, 448], at: [1060, 650], size: 1.0, tilt: 0, ex: [260, 520], over: 0, drift: [0, 0], cam: [1.02, 1.12], camX: [0, 0], camY: [0, 0], camR: [-0.5, -2.2] },
  { from: [1640, 330], at: [1110, 630], size: 1.06, tilt: -5, ex: [-1300, 200], over: 0, drift: [-60, 0], cam: [1.09, 1.09], camX: [80, -70], camY: [0, 0], camR: [3.0, 1.4] },
  { from: [330, 520], at: [1010, 670], size: 0.96, tilt: 5, ex: [1300, -120], over: 0, drift: [50, -20], cam: [1.11, 1.04], camX: [-60, 40], camY: [-40, 20], camR: [-3.2, -1] },
  { from: [960, 300], at: [1050, 645], size: 1.14, tilt: 0, ex: [0, 0], over: 0.22, drift: [0, 0], cam: [1.14, 1.03], camX: [-20, 0], camY: [20, 0], camR: [2.2, 0] },
];

const drop = (frame: number, fps: number, start: number, stagger: number) => (i: number): LetterAnim => {
  const s0 = start + i * stagger;
  if (frame < s0) return { o: 0 };
  const t = springT(frame, s0, fps, 260, 13);
  return { dy: (1 - t) * -320, sy: 1.35 - 0.35 * t, sx: 0.8 + 0.2 * t };
};

const Train: React.FC<{ i: number; frame: number; fps: number }> = ({ i, frame, fps }) => {
  const c = CARDS[i];
  const t0 = T0 + i * BEAT;
  if (frame < t0 - 4) return null;
  const k = ease(frame, t0 - 4, t0 + 18, 0, 1, Easing.out(Easing.cubic));
  const brake = frame > t0 + 18 ? Math.exp(-(frame - t0 - 18) / 6) * Math.sin((frame - t0 - 18) * 0.9) * 10 : 0;
  const sh = SHOTS[i];
  const ex = i < 3 ? ease(frame, t0 + BEAT, t0 + BEAT + 12, 0, 1, Easing.in(Easing.quad)) : 0;
  if (ex >= 1) return null;
  // the last one overshoots toward the lens, then settles (zoom-through feel)
  const over = sh.over * Math.sin(Math.min(1, k) * Math.PI) * (k < 1 ? 1 : 0) + (frame > t0 + 18 ? sh.over * Math.exp(-(frame - t0 - 18) / 5) * Math.cos((frame - t0 - 18) * 0.5) * 0.4 : 0);
  const hold = ease(frame, t0 + 18, t0 + BEAT + 12, 0, 1, Easing.linear);
  const s = lerp(0.05, sh.size, k) * (1 + 0.05 * hold) * (1 + over) * (1 + ex * (i === 0 ? 2.4 : 0.6));
  // side entrances curve in along an arc instead of a straight line
  const arc = i === 1 || i === 2 ? Math.sin(k * Math.PI) * -90 : 0;
  const cx = lerp(sh.from[0], sh.at[0], k) + hold * sh.drift[0] + ex * sh.ex[0];
  const cy = lerp(sh.from[1], sh.at[1], k) + hold * sh.drift[1] + arc + ex * sh.ex[1] + brake;
  const st = springT(frame, t0 + 28, fps, 420, 18);
  return (
    <g opacity={1 - ex * 0.3}>
      <ellipse cx={cx} cy={cy + 280 * s} rx={460 * s} ry={40 * s} fill="#0a0418" opacity={0.6} />
      <TrainSide cx={cx} cy={cy} s={s} vp={sh.from as [number, number]} />
      <g transform={`translate(${cx} ${cy}) rotate(${sh.tilt * k}) scale(${s})`}>
        <TrainFront word={c.word} rule={c.rule} code={c.code} lights={0.6 + 0.4 * Math.sin(frame * 0.4)} />
        {frame >= t0 + 28 ? (
          <g transform={`translate(520 ${[-60, 40, -40, 60][i]}) rotate(${[-10, 8, -7, 9][i]}) scale(${2.4 - 1.4 * st})`} opacity={Math.min(1, st * 3)}>
            <StampMark text={c.stamp} col={c.col} />
          </g>
        ) : null}
      </g>
    </g>
  );
};

export const S6: React.FC = () => {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const draw = useCallback(drawStation(frame), [frame]);
  const punch = CARDS.reduce((a, _, i) => {
    const d = (frame - (T0 + i * BEAT + 28)) / fps;
    return a + (d > 0 ? Math.exp(-d * 8) * 0.03 : 0);
  }, 0);
  // camera: each arrival eases into that shot's own move
  const shotAt = (key: "cam" | "camX" | "camY" | "camR") => {
    const at = (i: number) => lerp(SHOTS[i][key][0], SHOTS[i][key][1], ease(frame, T0 + i * BEAT - 4, T0 + (i + 1) * BEAT + 8, 0, 1, Easing.inOut(Easing.sin)));
    return SHOTS.reduce((v, _, i) => lerp(v, at(i), ease(frame, T0 + i * BEAT - 8, T0 + i * BEAT + 14, 0, 1, Easing.inOut(Easing.cubic))), at(0));
  };
  const cam = shotAt("cam") + punch;
  const camX = shotAt("camX");
  const camY = shotAt("camY");
  const camR = shotAt("camR");
  // the sponge leaps with its stamp on every hit
  const hits = CARDS.map((_, i) => T0 + i * BEAT + 28);
  const last = hits.filter((h) => frame >= h - 10).pop();
  const ph = last !== undefined ? (frame - (last - 10)) / 26 : 2;
  const leap = ph < 1 ? Math.sin(ph * Math.PI) : 0;
  const armDeg = ph < 1 ? lerp(165, 95, Math.min(1, ph * 1.6)) : 150 + Math.sin(frame * 0.2) * 8;
  const hand = spongeHand(1, armDeg);
  const mood = ph < 1.6 && last !== undefined ? "grin" : "determined";
  const idle = Math.abs(Math.sin(frame * 0.13)) * -14;
  const speed = CARDS.some((_, i) => frame >= T0 + i * BEAT - 4 && frame < T0 + i * BEAT + 14);
  const cur = Math.max(0, Math.min(3, Math.floor((frame - T0 + 4) / BEAT)));
  const src = SHOTS[cur].from;
  return (
    <AbsoluteFill style={{ background: "#0a0418", overflow: "hidden" }}>
      <div style={{ position: "absolute", inset: 0, transform: `translate(${camX}px,${camY}px) scale(${Math.max(cam, coverScale(camR, camX, camY, 960, 486))}) rotate(${camR}deg)`, transformOrigin: "50% 45%" }}>
        <PixelCanvas w={W6} h={H6} palette={S6_PALETTE} lambda={0.3} draw={draw} frame={frame} glow={0.7} glowBlur={20} />
        <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0 }}>
          {speed
            ? Array.from({ length: 22 }, (_, j) => {
                const a = (j / 22) * Math.PI * 2 + j * 0.37;
                const r0 = 260 + ((frame * 40 + j * 97) % 500);
                return (
                  <line key={j} x1={src[0] + Math.cos(a) * r0} y1={src[1] + Math.sin(a) * r0} x2={src[0] + Math.cos(a) * (r0 + 220)} y2={src[1] + Math.sin(a) * (r0 + 220)}
                    stroke={j % 3 ? "#ffd0a0" : "#ff8f2e"} strokeWidth={6} strokeLinecap="round" opacity={0.7} />
                );
              })
            : null}
          {[3, 2, 1, 0].map((i) => (
            <Train key={i} i={i} frame={frame} fps={fps} />
          ))}
          <Letters3D text="SNEAKY CHEATS" x={1050} y={212} size={140} family={F.round} stretchY={1} tracking={0} arc={-10} tilt={0} jitter={3} jitterY={5} seed={11}
            face={["#ffffff", "#fff4c8", "#ffd23f"]} halftone={{ color: "#ff8f2e", r0: 0, r1: 3, gap: 10, from: 0.5 }} outline={7}
            extrude={{ dx: 6, dy: 22, color: "#c8501e", far: "#3a1800", steps: 16 }} anim={drop(frame, fps, 2, 3)} />
          <g transform={`translate(${400 + leap * 90} ${975 + idle - leap * 150}) scale(1.1) rotate(${leap * 10})`}>
            <Sponge env="#ff8f2e" mood={mood} look={[1, -0.2]} arms={[30 + Math.sin(frame * 0.3) * 10, armDeg]} squash={ph > 0.9 && ph < 1.2 ? 0.3 : leap > 0.5 ? -0.12 : 0} />
            <g transform={`translate(${hand[0]} ${hand[1]}) rotate(${-armDeg})`}>
              <rect x={-16} y={-96} width={32} height={80} rx={14} fill="#c8742e" stroke={INK} strokeWidth={6} />
              <circle cx={0} cy={-104} r={26} fill="#e8964a" stroke={INK} strokeWidth={6} />
              <rect x={-58} y={-22} width={116} height={30} rx={8} fill="#2a1460" stroke={INK} strokeWidth={6} />
              <rect x={-54} y={8} width={108} height={14} rx={4} fill="#ff2d4a" stroke={INK} strokeWidth={4} />
            </g>
          </g>
        </svg>
      </div>
      <Grain grain={0.16} paper={0.15} specks={90} seed={6} />
    </AbsoluteFill>
  );
};
