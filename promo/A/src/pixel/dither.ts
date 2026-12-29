// Ordered (Bayer 4x4) dithering to a hand-picked palette.
//
// For every colour we precompute (in a 32^3 lookup table) the pair of palette
// colours whose mix best matches it, and the mix ratio. Each pixel then picks
// one of the two by comparing the ratio with the Bayer threshold, which gives
// the classic crosshatch / checker gradients of 16-bit era pixel art.

export type RGB = [number, number, number];

export const hex = (h: string): RGB => {
  const v = parseInt(h.replace("#", ""), 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
};

const BAYER4 = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

type Lut = { a: Uint8Array; b: Uint8Array; t: Uint8Array; pal: RGB[] };
const cache = new Map<string, Lut>();

// lambda penalises mixing two very different colours (keeps dithers tight).
export const buildLut = (palette: string[], lambda = 0.35): Lut => {
  const key = palette.join(",") + lambda;
  const hit = cache.get(key);
  if (hit) return hit;
  const pal = palette.map(hex);
  // sort by luminance so A is always the darker colour (stable patterns)
  pal.sort((p, q) => p[0] * 0.3 + p[1] * 0.59 + p[2] * 0.11 - (q[0] * 0.3 + q[1] * 0.59 + q[2] * 0.11));
  const n = pal.length;
  const A = new Uint8Array(32768);
  const B = new Uint8Array(32768);
  const T = new Uint8Array(32768);
  // precompute pair data
  const pairs: { i: number; j: number; dr: number; dg: number; db: number; len2: number }[] = [];
  for (let i = 0; i < n; i++)
    for (let j = i; j < n; j++) {
      const dr = pal[j][0] - pal[i][0];
      const dg = pal[j][1] - pal[i][1];
      const db = pal[j][2] - pal[i][2];
      pairs.push({ i, j, dr, dg, db, len2: dr * dr + dg * dg + db * db });
    }
  for (let r = 0; r < 32; r++)
    for (let g = 0; g < 32; g++)
      for (let b = 0; b < 32; b++) {
        const cr = r * 8.226;
        const cg = g * 8.226;
        const cb = b * 8.226;
        let best = Infinity;
        let bi = 0;
        let bj = 0;
        let bt = 0;
        for (let k = 0; k < pairs.length; k++) {
          const p = pairs[k];
          const a = pal[p.i];
          let t = 0;
          if (p.len2 > 0) {
            t = ((cr - a[0]) * p.dr + (cg - a[1]) * p.dg + (cb - a[2]) * p.db) / p.len2;
            t = t < 0 ? 0 : t > 1 ? 1 : t;
            t = Math.round(t * 16) / 16;
          }
          const er = a[0] + p.dr * t - cr;
          const eg = a[1] + p.dg * t - cg;
          const eb = a[2] + p.db * t - cb;
          // weighted error (green matters most) + mixing penalty
          const e = er * er * 0.3 + eg * eg * 0.59 + eb * eb * 0.11 + lambda * 0.1 * p.len2 * t * (1 - t);
          if (e < best) {
            best = e;
            bi = p.i;
            bj = p.j;
            bt = t;
          }
        }
        const idx = (r << 10) | (g << 5) | b;
        A[idx] = bi;
        B[idx] = bj;
        T[idx] = Math.round(bt * 16);
      }
  const lut = { a: A, b: B, t: T, pal };
  cache.set(key, lut);
  return lut;
};

export const ditherImage = (img: ImageData, lut: Lut, ox = 0, oy = 0) => {
  const d = img.data;
  const w = img.width;
  const { a, b, t, pal } = lut;
  for (let y = 0; y < img.height; y++) {
    for (let x = 0; x < w; x++) {
      const o = (y * w + x) * 4;
      const idx = ((d[o] >> 3) << 10) | ((d[o + 1] >> 3) << 5) | (d[o + 2] >> 3);
      const th = BAYER4[(((y + oy) & 3) << 2) | ((x + ox) & 3)];
      const c = pal[t[idx] > th ? b[idx] : a[idx]];
      d[o] = c[0];
      d[o + 1] = c[1];
      d[o + 2] = c[2];
      d[o + 3] = 255;
    }
  }
  return img;
};
