// Small drawing helpers for the low-res pixel worlds.
import { rng } from "../lib/util";

export type Ctx = CanvasRenderingContext2D;

export const vgrad = (ctx: Ctx, y0: number, y1: number, stops: [number, string][]) => {
  const g = ctx.createLinearGradient(0, y0, 0, y1);
  stops.forEach(([o, c]) => g.addColorStop(o, c));
  return g;
};

export const rgrad = (ctx: Ctx, x: number, y: number, r0: number, r1: number, stops: [number, string][]) => {
  const g = ctx.createRadialGradient(x, y, r0, x, y, r1);
  stops.forEach(([o, c]) => g.addColorStop(o, c));
  return g;
};

// Text drawn with hard edges (alpha thresholded), for readable pixel signage.
const scratch: { c: HTMLCanvasElement | null } = { c: null };
export const crispText = (
  ctx: Ctx,
  text: string,
  x: number,
  y: number,
  font: string,
  color: string,
  align: CanvasTextAlign = "center",
  threshold = 110,
) => {
  if (!scratch.c) scratch.c = document.createElement("canvas");
  const c = scratch.c;
  const s = c.getContext("2d", { willReadFrequently: true })!;
  s.font = font;
  const m = s.measureText(text);
  const w = Math.ceil(m.width) + 8;
  const asc = Math.ceil(m.actualBoundingBoxAscent) + 4;
  const h = asc + Math.ceil(m.actualBoundingBoxDescent) + 4;
  c.width = w;
  c.height = h;
  s.font = font;
  s.textBaseline = "alphabetic";
  s.fillStyle = color;
  s.fillText(text, 4, asc);
  const img = s.getImageData(0, 0, w, h);
  for (let i = 3; i < img.data.length; i += 4) img.data[i] = img.data[i] >= threshold ? 255 : 0;
  s.putImageData(img, 0, 0);
  const dx = align === "center" ? Math.round(x - w / 2) : align === "right" ? Math.round(x - w) : Math.round(x - 4);
  ctx.drawImage(c, dx, Math.round(y - asc));
};

// Chunky extruded title (no outline), like dithered 3D lettering.
export const extrudedText = (
  ctx: Ctx,
  text: string,
  x: number,
  y: number,
  size: number,
  family: string,
  face: [number, string][],
  sideNear: string,
  sideFar: string,
  depth: number,
  dir: [number, number] = [0.35, 1],
  rot = 0,
  outline?: string,
) => {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(rot);
  ctx.font = `${size}px "${family}"`;
  ctx.textAlign = "center";
  ctx.textBaseline = "alphabetic";
  for (let k = depth; k >= 1; k--) {
    ctx.fillStyle = k > depth * 0.5 ? sideFar : sideNear;
    if (outline && k === depth) {
      ctx.strokeStyle = outline;
      ctx.lineWidth = 3;
      ctx.lineJoin = "round";
      ctx.strokeText(text, dir[0] * k, dir[1] * k);
    }
    ctx.fillText(text, dir[0] * k, dir[1] * k);
  }
  const g = ctx.createLinearGradient(0, -size * 0.75, 0, 0);
  face.forEach(([o, c]) => g.addColorStop(o, c));
  ctx.fillStyle = g;
  ctx.fillText(text, 0, 0);
  ctx.restore();
};

export const stars = (ctx: Ctx, seed: number, n: number, x0: number, y0: number, x1: number, y1: number, frame: number, color = "#ffffff") => {
  const r = rng(seed);
  for (let i = 0; i < n; i++) {
    const x = Math.floor(x0 + r() * (x1 - x0));
    const y = Math.floor(y0 + Math.pow(r(), 1.3) * (y1 - y0));
    const tw = Math.sin(frame * 0.08 + r() * 20);
    const big = r() > 0.93;
    ctx.globalAlpha = 0.45 + 0.55 * (tw * 0.5 + 0.5) * (big ? 1 : 0.8);
    ctx.fillStyle = color;
    ctx.fillRect(x, y, 1, 1);
    if (big && tw > -0.2) {
      ctx.fillRect(x - 1, y, 3, 1);
      ctx.fillRect(x, y - 1, 1, 3);
    }
  }
  ctx.globalAlpha = 1;
};

// Puffy cloud built from overlapping circles, lit from above.
export const cloud = (ctx: Ctx, seed: number, cx: number, cy: number, w: number, h: number, lit: string, mid: string, shade: string) => {
  const r = rng(seed);
  const blobs: [number, number, number][] = [];
  const n = Math.round(w / (h * 0.55)) + 3;
  for (let i = 0; i < n; i++) {
    const u = i / (n - 1);
    const bx = cx - w / 2 + u * w;
    const hump = Math.sin(u * Math.PI);
    const br = h * (0.35 + 0.45 * hump) * (0.8 + r() * 0.4);
    blobs.push([bx, cy - hump * h * 0.25 + (r() - 0.5) * h * 0.2, br]);
  }
  // shade body
  ctx.fillStyle = shade;
  blobs.forEach(([x, y, rr]) => {
    ctx.beginPath();
    ctx.arc(x, y + rr * 0.25, rr, 0, Math.PI * 2);
    ctx.fill();
  });
  ctx.fillStyle = mid;
  blobs.forEach(([x, y, rr]) => {
    ctx.beginPath();
    ctx.arc(x, y, rr * 0.95, 0, Math.PI * 2);
    ctx.fill();
  });
  ctx.fillStyle = lit;
  blobs.forEach(([x, y, rr]) => {
    ctx.beginPath();
    ctx.arc(x - rr * 0.15, y - rr * 0.22, rr * 0.7, 0, Math.PI * 2);
    ctx.fill();
  });
  // flat base
  ctx.fillStyle = shade;
  ctx.fillRect(cx - w / 2 - h * 0.3, cy + h * 0.28, w + h * 0.6, h * 0.25);
};
