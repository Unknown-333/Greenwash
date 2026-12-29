import * as THREE from 'three';
import {staticFile} from 'remotion';
import {loadFontFace} from './util';

let fontsReady: Promise<void> | null = null;
/** Display + mono faces for canvas textures. */
export const loadFonts = () => {
  if (!fontsReady) {
    fontsReady = Promise.all([
      loadFontFace('Anton', staticFile('fonts/Anton-Regular.ttf')),
      loadFontFace('Lilita', staticFile('fonts/LilitaOne-Regular.ttf')),
      loadFontFace('JBM', staticFile('fonts/jetbrains-mono-latin-800-normal.woff2'), '800'),
      loadFontFace('JBM7', staticFile('fonts/jetbrains-mono-latin-700-normal.woff2'), '700'),
    ]).then(() => undefined);
  }
  return fontsReady;
};

export const canvasTex = (w: number, h: number, draw: (c: CanvasRenderingContext2D, w: number, h: number) => void) => {
  const cv = document.createElement('canvas');
  cv.width = w;
  cv.height = h;
  const c = cv.getContext('2d')!;
  draw(c, w, h);
  const t = new THREE.CanvasTexture(cv);
  t.colorSpace = THREE.NoColorSpace;
  t.anisotropy = 8;
  t.minFilter = THREE.LinearMipmapLinearFilter;
  t.generateMipmaps = true;
  t.needsUpdate = true;
  return t;
};

export const rr = (c: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) => {
  c.beginPath();
  c.moveTo(x + r, y);
  c.arcTo(x + w, y, x + w, y + h, r);
  c.arcTo(x + w, y + h, x, y + h, r);
  c.arcTo(x, y + h, x, y, r);
  c.arcTo(x, y, x + w, y, r);
  c.closePath();
};

/** Halftone dot fill inside the current clip, darker toward `dir` (0 = top, 1 = bottom). */
export const dots = (c: CanvasRenderingContext2D, w: number, h: number, col: string, cell: number, from: number, to: number) => {
  c.fillStyle = col;
  for (let y = cell / 2; y < h; y += cell) {
    const t = from + (to - from) * (y / h);
    for (let x = ((Math.round(y / cell) % 2) * cell) / 2; x < w; x += cell) {
      const r = Math.sqrt(Math.max(0, t)) * cell * 0.55;
      if (r < 0.3) continue;
      c.beginPath();
      c.arc(x, y, r, 0, Math.PI * 2);
      c.fill();
    }
  }
};

/** Draw mono code with simple syntax colours. Tokens: [text, colour]. */
export const codeLine = (c: CanvasRenderingContext2D, x: number, y: number, size: number, toks: [string, string][]) => {
  c.font = `800 ${size}px JBM`;
  c.textBaseline = 'alphabetic';
  let cx = x;
  for (const [t, col] of toks) {
    c.fillStyle = col;
    c.fillText(t, cx, y);
    cx += c.measureText(t).width;
  }
  return cx;
};

export const INK = '#0b0910';
export const PAPER = '#fbf8f1';
export const GREEN = '#2fd16b';
export const GREEN_D = '#14874a';
export const RED = '#ff3b4e';
export const ORANGE = '#ff6a1a';
export const LILAC = '#c9c2ff';
