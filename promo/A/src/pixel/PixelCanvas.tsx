import React, { useLayoutEffect, useRef } from "react";
import { buildLut, ditherImage } from "./dither";

export type PixelDraw = (ctx: CanvasRenderingContext2D, glow: CanvasRenderingContext2D, w: number, h: number) => void;

type Props = {
  w?: number;
  h?: number;
  palette: string[];
  lambda?: number;
  draw: PixelDraw;
  frame: number;
  glow?: number; // opacity of the bloom layer
  glowBlur?: number; // px at display size
  style?: React.CSSProperties;
};

// Draw a low-res world with the normal canvas API, then ordered-dither it to a
// fixed palette and blow it up with nearest-neighbour. Optional bloom from a
// separate emissive layer.
export const PixelCanvas: React.FC<Props> = ({ w = 480, h = 270, palette, lambda = 0.35, draw, frame, glow = 0.6, glowBlur = 14, style }) => {
  const outRef = useRef<HTMLCanvasElement>(null);
  const glowRef = useRef<HTMLCanvasElement>(null);
  const work = useRef<HTMLCanvasElement | null>(null);

  useLayoutEffect(() => {
    if (!work.current) {
      work.current = document.createElement("canvas");
      work.current.width = w;
      work.current.height = h;
    }
    const ctx = work.current.getContext("2d", { willReadFrequently: true })!;
    const g = glowRef.current!.getContext("2d")!;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.clearRect(0, 0, w, h);
    draw(ctx, g, w, h);
    const lut = buildLut(palette, lambda);
    const img = ditherImage(ctx.getImageData(0, 0, w, h), lut);
    outRef.current!.getContext("2d")!.putImageData(img, 0, 0);
  }, [frame, draw, palette, lambda, w, h]);

  const full: React.CSSProperties = { position: "absolute", inset: 0, width: "100%", height: "100%", imageRendering: "pixelated" };
  return (
    <div style={{ position: "absolute", inset: 0, ...style }}>
      <canvas ref={outRef} width={w} height={h} style={full} />
      <canvas
        ref={glowRef}
        width={w}
        height={h}
        style={{ ...full, imageRendering: "auto", filter: `blur(${glowBlur}px)`, mixBlendMode: "screen", opacity: glow }}
      />
    </div>
  );
};
