import React, { useMemo } from "react";
import { measure } from "../fonts";
import { rng, useSvgId } from "../lib/util";
import { HalftoneRamp, HatchPattern } from "./defs";

export type LetterAnim = { dx?: number; dy?: number; rot?: number; sx?: number; sy?: number; o?: number };

type Props = {
  text: string;
  x: number; // centre of the word
  y: number; // baseline
  size: number;
  family: string;
  stretchY?: number; // vertical stretch of glyphs
  tracking?: number; // px between letters (negative overlaps)
  arc?: number; // px the end letters sit lower than the centre (arch)
  tilt?: number; // degrees the word leans along its arc
  jitter?: number; // per-letter random rotation (deg)
  jitterY?: number; // per-letter random baseline offset (px)
  sizeJitter?: number; // per-letter random scale (fraction)
  seed?: number;
  face: string | [string, string] | [string, string, string];
  halftone?: { color: string; r0: number; r1: number; gap?: number; curve?: number; from?: number };
  outline?: number;
  outlineColor?: string;
  extrude: { dx: number; dy: number; color: string; far?: string; steps?: number; outline?: boolean };
  vp?: { x: number; y: number; depth: number }; // extrude toward a vanishing point instead
  shadow?: { dx: number; dy: number; color: string; gap?: number; width?: number };
  anim?: (i: number, n: number) => LetterAnim;
  letterFill?: (i: number) => string | undefined; // per-letter face override
};

type Glyph = { ch: string; cx: number; w: number; rot: number; by: number; s: number };

const rotate = (x: number, y: number, deg: number) => {
  const a = (deg * Math.PI) / 180;
  return [x * Math.cos(a) - y * Math.sin(a), x * Math.sin(a) + y * Math.cos(a)];
};

export const Letters3D: React.FC<Props> = (p) => {
  const uid = useSvgId("l3d");
  const {
    text,
    x,
    y,
    size,
    family,
    stretchY = 1,
    tracking = 0,
    arc = 0,
    tilt = 0,
    jitter = 3,
    jitterY = 0,
    sizeJitter = 0,
    seed = 1,
    outline = 8,
    outlineColor = "#0b0b12",
  } = p;

  const glyphs = useMemo<Glyph[]>(() => {
    const r = rng(seed);
    const chars = [...text];
    const ws = chars.map((c) => (c === " " ? size * 0.22 : measure(c, family, size)));
    const total = ws.reduce((a, b) => a + b, 0) + tracking * (chars.length - 1);
    let cur = x - total / 2;
    const out: Glyph[] = [];
    chars.forEach((ch, i) => {
      const w = ws[i];
      const cx = cur + w / 2;
      cur += w + tracking;
      const u = total > 0 ? (cx - x) / (total / 2) : 0; // -1..1 along the word
      const s = 1 + (r() - 0.5) * 2 * sizeJitter;
      const rot = tilt + u * (arc ? Math.atan((2 * arc) / (total / 2)) * (180 / Math.PI) * 0.5 : 0) + (r() - 0.5) * 2 * jitter;
      const by = y + arc * u * u + (r() - 0.5) * 2 * jitterY + (cx - x) * Math.tan((tilt * Math.PI) / 180);
      if (ch !== " ") out.push({ ch, cx, w, rot, by, s });
    });
    return out;
  }, [text, x, y, size, family, tracking, arc, tilt, jitter, jitterY, sizeJitter, seed]);

  const n = glyphs.length;
  const capH = size * 0.86 * stretchY; // Anton/Lilita caps are tall; used for gradients and halftone span
  const ex = p.extrude;
  const steps = ex.steps ?? 26;
  const faceId = `${uid}f`;
  const htId = `${uid}h`;
  const hatchId = `${uid}s`;
  const shMask = `${uid}m`;
  const htMask = `${uid}k`;

  const tf = (g: Glyph, i: number) => {
    const a = p.anim ? p.anim(i, n) : {};
    const sx = g.s * (a.sx ?? 1);
    const sy = g.s * (a.sy ?? 1) * stretchY;
    const rot = g.rot + (a.rot ?? 0);
    return { tx: g.cx + (a.dx ?? 0), ty: g.by + (a.dy ?? 0), rot, sx, sy, o: a.o ?? 1 };
  };

  // World-space extrusion vector for a glyph, expressed in its local (rotated, scaled) frame.
  const localStep = (g: Glyph, t: ReturnType<typeof tf>, k: number, extra = { dx: 0, dy: 0 }) => {
    let wx = ex.dx;
    let wy = ex.dy;
    if (p.vp) {
      wx = (p.vp.x - t.tx) * p.vp.depth;
      wy = (p.vp.y - (t.ty - capH / 2)) * p.vp.depth;
    }
    const fx = (wx * k) / steps + extra.dx;
    const fy = (wy * k) / steps + extra.dy;
    const [lx, ly] = rotate(fx, fy, -t.rot);
    return [lx / t.sx, ly / t.sy];
  };

  const textEl = (g: Glyph, key: string | number, dx: number, dy: number, props: React.SVGProps<SVGTextElement>) => (
    <text
      key={key}
      x={dx}
      y={dy}
      fontFamily={family}
      fontSize={size}
      textAnchor="middle"
      strokeLinejoin="round"
      paintOrder="stroke"
      {...props}
    >
      {g.ch}
    </text>
  );

  const group = (g: Glyph, i: number, children: React.ReactNode, key: string) => {
    const t = tf(g, i);
    if (t.o <= 0) return null;
    return (
      <g key={key} transform={`translate(${t.tx} ${t.ty}) rotate(${t.rot}) scale(${t.sx} ${t.sy})`} opacity={t.o}>
        {children}
      </g>
    );
  };

  const faceFill = typeof p.face === "string" ? p.face : `url(#${faceId})`;
  const sw = (outline * 2) / 1; // stroke width (half is hidden under the fill)

  return (
    <g>
      <defs>
        {typeof p.face !== "string" ? (
          <linearGradient id={faceId} gradientUnits="userSpaceOnUse" x1={0} y1={-capH / stretchY} x2={0} y2={0}>
            {p.face.map((c, i) => (
              <stop key={i} offset={i / (p.face.length - 1)} stopColor={c} />
            ))}
          </linearGradient>
        ) : null}
        {p.halftone ? (
          <HalftoneRamp
            id={htId}
            color={p.halftone.color}
            y0={y - capH * (1 - (p.halftone.from ?? 0)) + Math.abs(arc) * 0}
            span={capH * (1 - (p.halftone.from ?? 0)) + Math.abs(arc)}
            gap={p.halftone.gap ?? 12}
            r0={p.halftone.r0}
            r1={p.halftone.r1}
            curve={p.halftone.curve}
          />
        ) : null}
        {p.shadow ? <HatchPattern id={hatchId} color={p.shadow.color} gap={p.shadow.gap ?? 12} width={p.shadow.width ?? 4.5} /> : null}
        {p.shadow ? (
          <mask id={shMask} maskUnits="userSpaceOnUse" x={-4000} y={-4000} width={10000} height={10000}>
            {glyphs.map((g, i) => {
              const t = tf(g, i);
              const els: React.ReactNode[] = [];
              for (let k = 0; k <= steps; k += 2) {
                const [lx, ly] = localStep(g, t, k, { dx: p.shadow!.dx, dy: p.shadow!.dy });
                els.push(textEl(g, k, lx, ly, { fill: "white", stroke: "white", strokeWidth: sw }));
              }
              return group(g, i, els, `sm${i}`);
            })}
          </mask>
        ) : null}
        {p.halftone ? (
          <mask id={htMask} maskUnits="userSpaceOnUse" x={-4000} y={-4000} width={10000} height={10000}>
            {glyphs.map((g, i) => group(g, i, textEl(g, 0, 0, 0, { fill: "white", stroke: "black", strokeWidth: sw }), `hm${i}`))}
          </mask>
        ) : null}
      </defs>

      {/* hatched cast shadow */}
      {p.shadow ? <rect x={-4000} y={-4000} width={10000} height={10000} fill={`url(#${hatchId})`} mask={`url(#${shMask})`} /> : null}

      {/* extrusion: outline pass then colour pass, far to near */}
      {glyphs.map((g, i) => {
        const t = tf(g, i);
        const els: React.ReactNode[] = [];
        if (ex.outline !== false) {
          for (let k = steps; k >= 0; k -= 1) {
            const [lx, ly] = localStep(g, t, k);
            els.push(textEl(g, `o${k}`, lx, ly, { fill: outlineColor, stroke: outlineColor, strokeWidth: sw }));
          }
        }
        for (let k = steps; k >= 1; k -= 1) {
          const [lx, ly] = localStep(g, t, k);
          const c = ex.far && k > steps * 0.55 ? ex.far : ex.color;
          els.push(textEl(g, `c${k}`, lx, ly, { fill: c }));
        }
        return group(g, i, els, `ex${i}`);
      })}

      {/* faces */}
      {glyphs.map((g, i) =>
        group(
          g,
          i,
          textEl(g, 0, 0, 0, { fill: p.letterFill?.(i) ?? faceFill, stroke: outlineColor, strokeWidth: sw }),
          `fc${i}`,
        ),
      )}

      {/* halftone screen over the faces, fixed in world space like real print */}
      {p.halftone ? <rect x={-4000} y={-4000} width={10000} height={10000} fill={`url(#${htId})`} mask={`url(#${htMask})`} /> : null}
    </g>
  );
};
