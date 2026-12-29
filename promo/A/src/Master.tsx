import React from "react";
import { AbsoluteFill, Easing, Sequence, interpolate, useCurrentFrame } from "remotion";
import { S1 } from "./scenes/S1";
import { S2 } from "./scenes/S2";
import { S3 } from "./scenes/S3";
import { S4 } from "./scenes/S4";
import { S5 } from "./scenes/S5";
import { S6 } from "./scenes/S6";
import { S7 } from "./scenes/S7";
import { S8 } from "./scenes/S8";
import { S9 } from "./scenes/S9";
import { rng } from "./lib/util";
import { CornerMark, HookCaption } from "./Overlays";

type Kind = "flash" | "whip" | "pixel" | "iris" | "drop" | "zoom";
export const SCENES: { C: React.FC; d: number }[] = [
  { C: S1, d: 148 }, { C: S2, d: 292 }, { C: S3, d: 184 }, { C: S4, d: 200 }, { C: S5, d: 248 },
  { C: S6, d: 378 }, { C: S7, d: 220 }, { C: S8, d: 112 }, { C: S9, d: 380 },
];
// transition i sits between scene i and scene i+1
export const TRANS: { k: Kind; n: number; color?: string }[] = [
  { k: "flash", n: 12 }, { k: "whip", n: 14 }, { k: "pixel", n: 20, color: "#ffd23f" }, { k: "iris", n: 18 },
  { k: "drop", n: 16 }, { k: "pixel", n: 20, color: "#7a4dff" }, { k: "zoom", n: 16 }, { k: "pixel", n: 20, color: "#ffb347" },
];
export const STARTS: number[] = SCENES.reduce<number[]>((a, s, i) => {
  a.push(i === 0 ? 0 : a[i - 1] + SCENES[i - 1].d - TRANS[i - 1].n);
  return a;
}, []);
export const MASTER_LEN = STARTS[8] + SCENES[8].d;

const BW = 80, BH = 80, COLS = 24, ROWS = 14;
const order = (seed: number) => {
  const r = rng(seed);
  // diagonal sweep plus noise, so the dissolve has a direction like the reference
  return Array.from({ length: COLS * ROWS }, (_, i) => {
    const c = i % COLS, rr = Math.floor(i / COLS);
    return 0.55 * ((c / COLS) * 0.7 + (rr / ROWS) * 0.3) + 0.45 * r();
  });
};
const ORDERS = [order(3), order(7), order(11)];

const blockMask = (p: number, seed: number) => {
  const o = ORDERS[seed % 3];
  let rects = "";
  for (let i = 0; i < o.length; i++) if (o[i] < p) rects += `<rect x='${(i % COLS) * BW}' y='${Math.floor(i / COLS) * BH}' width='${BW}' height='${BH}'/>`;
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='1920' height='1080'>${rects}</svg>`;
  return `url("data:image/svg+xml;utf8,${encodeURIComponent(svg)}")`;
};

const Edge: React.FC<{ p: number; seed: number; color: string }> = ({ p, seed, color }) => {
  const o = ORDERS[seed % 3];
  return (
    <svg width={1920} height={1080} style={{ position: "absolute", inset: 0 }}>
      {o.map((t, i) =>
        t < p && t > p - 0.14 ? (
          <rect key={i} x={(i % COLS) * BW} y={Math.floor(i / COLS) * BH} width={BW} height={BH} fill={i % 3 === 0 ? "#ffffff" : color} opacity={0.85} />
        ) : null,
      )}
    </svg>
  );
};

const io = (t: number) => interpolate(t, [0, 1], [0, 1], { easing: Easing.inOut(Easing.cubic), extrapolateLeft: "clamp", extrapolateRight: "clamp" });

const Shot: React.FC<{ i: number }> = ({ i }) => {
  const f = useCurrentFrame();
  const { C, d } = SCENES[i];
  const tin = i > 0 ? TRANS[i - 1] : null;
  const tout = i < SCENES.length - 1 ? TRANS[i] : null;
  const pin = tin ? io(f / tin.n) : 1;
  const pout = tout ? io((f - (d - tout.n)) / tout.n) : 0;
  const style: React.CSSProperties = { position: "absolute", inset: 0, overflow: "hidden" };
  let transform = "";
  let filter = "";
  let overlay: React.ReactNode = null;
  // incoming
  if (tin && f < tin.n) {
    const q = 1 - pin;
    if (tin.k === "flash") { transform += ` scale(${1 + q * 0.25})`; overlay = <AbsoluteFill style={{ background: "#fff", opacity: q }} />; }
    if (tin.k === "whip") { transform += ` translateX(${q * 1920}px)`; filter += ` blur(${Math.sin(pin * Math.PI) * 14}px)`; }
    if (tin.k === "pixel") { style.WebkitMaskImage = style.maskImage = blockMask(pin * 1.15, i); style.WebkitMaskSize = style.maskSize = "100% 100%"; overlay = <Edge p={pin * 1.15} seed={i} color={tin.color!} />; }
    if (tin.k === "iris") { style.clipPath = `circle(${pin * 2300}px at 1700px 610px)`; transform += ` scale(${1 + q * 0.35})`; style.transformOrigin = "1700px 610px"; }
    if (tin.k === "drop") { transform += ` translateY(${q * 1080}px)`; filter += ` blur(${Math.sin(pin * Math.PI) * 10}px)`; }
    if (tin.k === "zoom") { transform += ` scale(${1 + q * 0.6})`; style.opacity = Math.min(1, pin * 1.6); }
  }
  // outgoing
  if (tout && pout > 0) {
    if (tout.k === "flash") transform += ` scale(${1 + pout * 0.7})`;
    if (tout.k === "whip") { transform += ` translateX(${-pout * 1920}px)`; filter += ` blur(${Math.sin(pout * Math.PI) * 14}px)`; }
    if (tout.k === "iris") { transform += ` scale(${1 + pout * 2.5})`; style.transformOrigin = "1700px 610px"; }
    if (tout.k === "drop") { transform += ` translateY(${-pout * 1080}px)`; filter += ` blur(${Math.sin(pout * Math.PI) * 10}px)`; }
    if (tout.k === "zoom") { transform += ` scale(${1 + pout * 1.6})`; filter += ` blur(${pout * 6}px)`; }
  }
  if (transform) style.transform = transform;
  if (filter) style.filter = filter;
  return (
    <AbsoluteFill>
      <div style={style}>
        <C />
      </div>
      {overlay}
    </AbsoluteFill>
  );
};

export const Master: React.FC<{ mark?: boolean }> = ({ mark = true }) => (
  <AbsoluteFill style={{ background: "#0b0620" }}>
    {SCENES.map((s, i) => (
      <Sequence key={i} from={STARTS[i]} durationInFrames={s.d}>
        <Shot i={i} />
      </Sequence>
    ))}
    <HookCaption until={STARTS[1] - 14} />
    {mark ? <CornerMark from={96} until={STARTS[8] + 4} /> : null}
  </AbsoluteFill>
);
