import React, { useLayoutEffect, useRef } from "react";
import { AbsoluteFill, useCurrentFrame } from "remotion";
import { rng } from "../lib/util";

const W = 1920;
const H = 1080;

// One 384x384 tile of gaussian-ish grey noise, made once.
let tile: HTMLCanvasElement | null = null;
const noiseTile = () => {
  if (tile) return tile;
  const s = 384;
  tile = document.createElement("canvas");
  tile.width = s;
  tile.height = s;
  const ctx = tile.getContext("2d")!;
  const img = ctx.createImageData(s, s);
  const r = rng(77);
  for (let i = 0; i < s * s; i++) {
    const v = 128 + ((r() + r() + r() - 1.5) / 1.5) * 110;
    img.data[i * 4] = v;
    img.data[i * 4 + 1] = v;
    img.data[i * 4 + 2] = v;
    img.data[i * 4 + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
  return tile;
};

// Low-frequency blotches: printed-paper unevenness.
let paper: HTMLCanvasElement | null = null;
const paperTex = () => {
  if (paper) return paper;
  const sw = 96;
  const sh = 54;
  const small = document.createElement("canvas");
  small.width = sw;
  small.height = sh;
  const sctx = small.getContext("2d")!;
  const img = sctx.createImageData(sw, sh);
  const r = rng(5);
  for (let i = 0; i < sw * sh; i++) {
    const v = 128 + (r() - 0.5) * 70;
    img.data.set([v, v, v, 255], i * 4);
  }
  sctx.putImageData(img, 0, 0);
  paper = document.createElement("canvas");
  paper.width = W;
  paper.height = H;
  const ctx = paper.getContext("2d")!;
  ctx.imageSmoothingEnabled = true;
  ctx.filter = "blur(10px)";
  ctx.drawImage(small, -40, -40, W + 80, H + 80);
  return paper;
};
let paperUrl = "";
const paperDataUrl = () => (paperUrl ||= paperTex().toDataURL());

type Props = {
  grain?: number; // opacity of fine grain (overlay)
  paper?: number; // opacity of paper blotches (soft-light)
  specks?: number; // count of dust specks per frame
  speckColor?: string;
  seed?: number;
};

export const Grain: React.FC<Props> = ({ grain = 0.22, paper: paperAmt = 0.35, specks = 260, speckColor = "255,255,255", seed = 1 }) => {
  const frame = useCurrentFrame();
  const grainRef = useRef<HTMLCanvasElement>(null);
  const dustRef = useRef<HTMLCanvasElement>(null);

  useLayoutEffect(() => {
    const g = grainRef.current!.getContext("2d")!;
    const t = noiseTile();
    const r = rng(seed * 1000 + frame * 7 + 3);
    const ox = Math.floor(r() * 384);
    const oy = Math.floor(r() * 384);
    g.clearRect(0, 0, W, H);
    for (let y = -oy; y < H; y += 384) for (let x = -ox; x < W; x += 384) g.drawImage(t, x, y);

    const d = dustRef.current!.getContext("2d")!;
    d.clearRect(0, 0, W, H);
    // Fine specks: mostly 1-2 px, a few bigger flecks, a rare hair.
    for (let i = 0; i < specks; i++) {
      const x = r() * W;
      const y = r() * H;
      const big = r();
      const s = big > 0.97 ? 3 + r() * 2.5 : big > 0.8 ? 2 : 1.2;
      d.fillStyle = `rgba(${speckColor},${0.35 + r() * 0.55})`;
      d.beginPath();
      d.ellipse(x, y, s, s * (0.6 + r() * 0.6), r() * 3, 0, Math.PI * 2);
      d.fill();
    }
    if (r() > 0.6) {
      d.strokeStyle = `rgba(${speckColor},0.35)`;
      d.lineWidth = 1.2;
      d.beginPath();
      const x = r() * W;
      const y = r() * H;
      d.moveTo(x, y);
      d.bezierCurveTo(x + 20, y - 10, x + 30, y + 15, x + 45 + r() * 20, y + 5);
      d.stroke();
    }
  }, [frame, seed, specks, speckColor]);

  return (
    <AbsoluteFill style={{ pointerEvents: "none" }}>
      <img
        src={paperDataUrl()}
        style={{ position: "absolute", inset: 0, width: W, height: H, mixBlendMode: "soft-light", opacity: paperAmt }}
      />
      <canvas ref={grainRef} width={W} height={H} style={{ position: "absolute", inset: 0, mixBlendMode: "overlay", opacity: grain }} />
      <canvas ref={dustRef} width={W} height={H} style={{ position: "absolute", inset: 0 }} />
    </AbsoluteFill>
  );
};
