import React, { useCallback } from "react";
import { AbsoluteFill, Easing, interpolate, useCurrentFrame } from "remotion";
import { F } from "../fonts";
import { Grain } from "../fx/Grain";
import { coverScale, ease, rng } from "../lib/util";
import { cloud, Ctx, crispText, extrudedText, rgrad, stars, vgrad } from "../pixel/paint";
import { PixelCanvas } from "../pixel/PixelCanvas";
import { Sponge } from "../sponge/Sponge";

// Night field of deleted tests. Low-res 480x270 world, dithered, with a
// smooth sponge on top.
const PALETTE = [
  // sky
  "#05040f", "#0b0920", "#141036", "#1e174e", "#2a2068", "#3a2b86", "#4d38a3", "#6a4fc2", "#8e6ddb", "#b791ee", "#dcb8f7", "#f6e2ff",
  // moon
  "#fff6dc", "#f2dfb0", "#d1bb8a", "#a99470",
  // field
  "#020a08", "#041510", "#082319", "#0c3324", "#124632", "#195b41", "#227352", "#2f8f66", "#46ad7e", "#6fd09e", "#a6efc4",
  // stone
  "#1a1540", "#2a2360", "#3c3380", "#5547a3", "#7466c4", "#988be0", "#c2b8f5",
  // warm
  "#5a1d08", "#9a3a0c", "#e0661a", "#ff8f2e", "#ffbb66", "#ffe2a8",
  // green glow
  "#14c25a", "#3df08a", "#b8ffd6",
  // ink / white
  "#000000", "#ffffff",
];

const W = 480;
const H = 270;
const HZ = 150; // horizon
const FOC = 122;
const CAMH = 1;

const proj = (X: number, Z: number, Y = 0) => ({ x: W / 2 + (X * FOC) / Z, y: HZ + ((CAMH - Y) * FOC) / Z, s: FOC / Z });

type Stone = { X: number; Z: number; w: number; h: number; label?: string[]; open?: boolean; tilt: number };

const makeStones = (): Stone[] => {
  const r = rng(21);
  const out: Stone[] = [];
  const rows = [2.3, 3.1, 4.1, 5.4, 7.1, 9.3, 12.2, 16];
  rows.forEach((Z, ri) => {
    const reach = ((W / 2 + 30) / FOC) * Z;
    for (let side = -1; side <= 1; side += 2) {
      for (let k = 0; ; k++) {
        const X = side * (0.95 + k * 1.45 + (r() - 0.5) * 0.3 + (ri % 2) * 0.7);
        if (Math.abs(X) > reach) break;
        if (ri === 0 && Math.abs(X) < 2.2) continue; // keep room for the hero stones
        out.push({ X, Z: Z + (r() - 0.5) * 0.3, w: 0.5 + r() * 0.14, h: 0.6 + r() * 0.2, tilt: (r() - 0.5) * 0.14 });
      }
    }
  });
  // hero stones near the camera carry real deleted-test names
  out.push({ X: -1.25, Z: 1.55, w: 0.92, h: 1.0, label: ["ROUNDS", "TO CENTS"], tilt: -0.05 });
  out.push({ X: 1.3, Z: 1.62, w: 0.9, h: 0.98, label: ["TEST_", "REFUND"], tilt: 0.05, open: true });
  return out.sort((a, b) => b.Z - a.Z);
};
const STONES = makeStones();

const drawStone = (ctx: Ctx, g: Ctx, st: Stone, frame: number) => {
  const p = proj(st.X, st.Z);
  const w = st.w * p.s;
  const h = st.h * p.s;
  const fog = Math.min(1, Math.max(0, (st.Z - 3) / 10));

  // long moon shadow toward the camera, down-left
  const sh0 = proj(st.X - st.w / 2, st.Z);
  const sh1 = proj(st.X + st.w / 2, st.Z);
  const tipZ = Math.max(0.95, st.Z - st.h * 1.9);
  const sh2 = proj(st.X + st.w / 2 - st.h * 0.9, tipZ);
  const sh3 = proj(st.X - st.w / 2 - st.h * 0.9, tipZ);
  ctx.fillStyle = "rgba(1,8,6,0.55)";
  ctx.beginPath();
  ctx.moveTo(sh0.x, sh0.y);
  ctx.lineTo(sh1.x, sh1.y);
  ctx.lineTo(sh2.x, sh2.y);
  ctx.lineTo(sh3.x, sh3.y);
  ctx.closePath();
  ctx.fill();

  const shape = (x: number, y: number, ww: number, hh: number) => {
    const rr = ww / 2;
    ctx.beginPath();
    ctx.moveTo(x - ww / 2, y);
    ctx.lineTo(x - ww / 2, y - hh + rr);
    ctx.arc(x, y - hh + rr, rr, Math.PI, 0);
    ctx.lineTo(x + ww / 2, y);
    ctx.closePath();
  };

  // thickness: back copies toward the vanishing point
  const depth = 0.16;
  for (let k = 4; k >= 1; k--) {
    const q = proj(st.X, st.Z + (depth * k) / 4);
    ctx.save();
    ctx.translate(q.x, q.y);
    ctx.rotate(st.tilt);
    ctx.fillStyle = fog > 0.5 ? "#2a2360" : "#1a1540";
    shape(0, 0, st.w * q.s, st.h * q.s);
    ctx.fill();
    ctx.restore();
  }
  ctx.save();
  ctx.translate(p.x, p.y);
  ctx.rotate(st.tilt);
  // face lit from the moon (upper right); far stones fade toward the horizon haze
  ctx.fillStyle = vgrad(ctx, -h, 0, [
    [0, fog > 0.55 ? "#988be0" : "#7466c4"],
    [0.5, fog > 0.55 ? "#7466c4" : "#5547a3"],
    [1, fog > 0.55 ? "#5547a3" : "#2a2360"],
  ]);
  shape(0, 0, w, h);
  ctx.fill();
  // rim light on the right edge
  if (w > 10) {
    ctx.strokeStyle = "#c2b8f5";
    ctx.lineWidth = Math.max(1, w * 0.05);
    ctx.beginPath();
    ctx.arc(0, -h + w / 2, w / 2 - ctx.lineWidth / 2, -Math.PI * 0.5, 0);
    ctx.lineTo(w / 2 - ctx.lineWidth / 2, -h * 0.35);
    ctx.stroke();
  }
  // engraving
  if (st.label) {
    // crack
    ctx.strokeStyle = "#2a2360";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(-w * 0.32, -h * 0.28);
    ctx.lineTo(-w * 0.2, -h * 0.2);
    ctx.lineTo(-w * 0.26, -h * 0.1);
    ctx.stroke();
  } else if (w > 20) {
    crispText(ctx, "RIP", 0, -h + w * 0.72, `700 ${Math.max(8, Math.round(w / 3.2))}px "${F.pixel}"`, "#3c3380");
  }
  ctx.restore();

  // grass tufts at the base
  const r = rng(Math.floor(st.X * 100 + st.Z * 1000));
  const nT = Math.ceil(w / 3);
  for (let i = 0; i < nT; i++) {
    const gx = p.x - w * 0.7 + r() * w * 1.4;
    const gh = Math.max(1, p.s * (0.05 + r() * 0.08));
    ctx.fillStyle = r() > 0.5 ? "#195b41" : "#227352";
    ctx.fillRect(Math.round(gx), Math.round(p.y - gh + 1), 1, Math.ceil(gh));
  }

  if (st.open) {
    // the restored test rises out of its grave, glowing green
    const rise = 0.5 + 0.5 * Math.sin(frame * 0.05);
    const cx = p.x + w * 0.05;
    const cy = p.y - h - 10 - rise * 4;
    const cw = 46;
    const chh = 34;
    g.fillStyle = "rgba(61,240,138,0.9)";
    g.beginPath();
    g.ellipse(cx, cy, 44, 34, 0, 0, Math.PI * 2);
    g.fill();
    // beam
    ctx.fillStyle = "rgba(61,240,138,0.22)";
    ctx.beginPath();
    ctx.moveTo(p.x - w * 0.4, p.y - h * 0.97);
    ctx.lineTo(p.x + w * 0.3, p.y - h * 0.97);
    ctx.lineTo(cx + cw * 0.55, cy + chh / 2);
    ctx.lineTo(cx - cw * 0.55, cy + chh / 2);
    ctx.closePath();
    ctx.fill();
    // card
    ctx.fillStyle = "#082319";
    ctx.fillRect(Math.round(cx - cw / 2) + 2, Math.round(cy - chh / 2) + 2, cw, chh);
    ctx.fillStyle = "#3df08a";
    ctx.fillRect(Math.round(cx - cw / 2), Math.round(cy - chh / 2), cw, chh);
    ctx.fillStyle = "#14c25a";
    ctx.fillRect(Math.round(cx - cw / 2), Math.round(cy - chh / 2), cw, 6);
    ctx.fillStyle = "#b8ffd6";
    ctx.fillRect(Math.round(cx - cw / 2) + 2, Math.round(cy - chh / 2) + 2, 2, 2);
    ctx.fillRect(Math.round(cx - cw / 2) + 6, Math.round(cy - chh / 2) + 2, 2, 2);
    // check mark
    ctx.strokeStyle = "#ffffff";
    ctx.lineWidth = 3;
    ctx.lineCap = "square";
    ctx.beginPath();
    ctx.moveTo(cx - 14, cy + 2);
    ctx.lineTo(cx - 8, cy + 8);
    ctx.lineTo(cx + 2, cy - 4);
    ctx.stroke();
    ctx.fillStyle = "#14c25a";
    ctx.fillRect(Math.round(cx + 6), Math.round(cy - 3), 12, 2);
    ctx.fillRect(Math.round(cx + 6), Math.round(cy + 2), 9, 2);
    ctx.fillRect(Math.round(cx + 6), Math.round(cy + 7), 11, 2);
    // sparkles
    const sr = rng(5);
    for (let i = 0; i < 9; i++) {
      const a = sr() * Math.PI * 2;
      const d = 26 + sr() * 18 + ((frame * 0.4 + i * 7) % 12);
      const x = Math.round(cx + Math.cos(a) * d);
      const y = Math.round(cy + Math.sin(a) * d * 0.7 - ((frame * 0.3 + i * 5) % 14));
      ctx.fillStyle = i % 2 ? "#b8ffd6" : "#ffffff";
      ctx.fillRect(x, y, 1, 1);
      if (i % 3 === 0) {
        ctx.fillRect(x - 1, y, 3, 1);
        ctx.fillRect(x, y - 1, 1, 3);
      }
      g.fillStyle = "rgba(184,255,214,0.8)";
      g.fillRect(x - 1, y - 1, 3, 3);
    }
    // the hole
    ctx.fillStyle = "#020a08";
    ctx.beginPath();
    ctx.ellipse(p.x - w * 0.05, p.y + 3, w * 0.45, 4, 0, 0, Math.PI * 2);
    ctx.fill();
  }
};

const drawWorld = (frame: number) => (ctx: Ctx, g: Ctx) => {
  const t = frame;
  // ---------- sky ----------
  ctx.fillStyle = vgrad(ctx, 0, HZ, [
    [0, "#05040f"],
    [0.3, "#120d33"],
    [0.62, "#2a2068"],
    [0.82, "#4d38a3"],
    [0.93, "#8e6ddb"],
    [1, "#dcb8f7"],
  ]);
  ctx.fillRect(0, 0, W, HZ + 2);
  // horizon bloom
  ctx.fillStyle = rgrad(ctx, W * 0.5, HZ + 10, 0, 260, [
    [0, "rgba(246,226,255,0.85)"],
    [0.25, "rgba(183,145,238,0.45)"],
    [1, "rgba(77,56,163,0)"],
  ]);
  ctx.save();
  ctx.scale(1, 0.32);
  ctx.fillRect(0, 0, W, (HZ + 2) / 0.32);
  ctx.restore();
  stars(ctx, 3, 170, 0, 0, W, HZ - 30, t);
  // moon halo + moon
  const mx = 392;
  const my = 50;
  ctx.fillStyle = rgrad(ctx, mx, my, 8, 78, [
    [0, "rgba(220,184,247,0.75)"],
    [0.4, "rgba(142,109,219,0.35)"],
    [1, "rgba(58,43,134,0)"],
  ]);
  ctx.fillRect(mx - 90, my - 90, 180, 180);
  g.fillStyle = "rgba(255,246,220,0.9)";
  g.beginPath();
  g.arc(mx, my, 22, 0, Math.PI * 2);
  g.fill();
  ctx.fillStyle = rgrad(ctx, mx - 5, my - 6, 2, 22, [
    [0, "#fff6dc"],
    [0.7, "#f2dfb0"],
    [1, "#d1bb8a"],
  ]);
  ctx.beginPath();
  ctx.arc(mx, my, 19, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "#d1bb8a";
  [
    [-6, -4, 4],
    [5, 3, 5],
    [-2, 9, 3],
    [8, -8, 2],
  ].forEach(([dx, dy, r]) => {
    ctx.beginPath();
    ctx.arc(mx + dx, my + dy, r, 0, Math.PI * 2);
    ctx.fill();
  });
  // thin moonlit clouds crossing the sky
  const cl = (x: number, y: number, w: number, c1: string, c2: string) => {
    ctx.fillStyle = c2;
    ctx.fillRect(x, y + 1, w, 3);
    ctx.fillRect(x + 8, y - 1, w - 22, 2);
    ctx.fillStyle = c1;
    ctx.fillRect(x + 10, y - 1, w * 0.4, 1);
    ctx.fillRect(x + 4, y + 1, w * 0.6, 1);
  };
  const drift = t * 0.04;
  cloud(ctx, 4, 330 - drift, 82, 110, 16, "#8e6ddb", "#4d38a3", "#2a2068");
  cloud(ctx, 6, 455 - drift * 1.3, 104, 80, 12, "#6a4fc2", "#3a2b86", "#1e174e");
  cloud(ctx, 9, 60 - drift * 0.7, 120, 140, 14, "#6a4fc2", "#3a2b86", "#1e174e");
  cl(250 - drift * 0.5, 58, 70, "#8e6ddb", "#3a2b86");

  // far hills + tree line
  ctx.fillStyle = "#3a2b86";
  ctx.beginPath();
  ctx.moveTo(0, HZ);
  for (let x = 0; x <= W; x += 4) ctx.lineTo(x, HZ - 6 - Math.sin(x * 0.018) * 4 - Math.sin(x * 0.05 + 1) * 2);
  ctx.lineTo(W, HZ);
  ctx.fill();
  ctx.fillStyle = "#1e174e";
  const tr = rng(8);
  ctx.beginPath();
  ctx.moveTo(0, HZ + 1);
  for (let x = 0; x <= W; x += 3) ctx.lineTo(x, HZ - 1 - (tr() > 0.6 ? 2 + tr() * 3 : tr() * 1.5) - Math.max(0, Math.sin(x * 0.03) * 3));
  ctx.lineTo(W, HZ + 1);
  ctx.fill();

  // ---------- field ----------
  ctx.fillStyle = vgrad(ctx, HZ, H, [
    [0, "#46ad7e"],
    [0.05, "#2f8f66"],
    [0.2, "#195b41"],
    [0.5, "#0c3324"],
    [1, "#041510"],
  ]);
  ctx.fillRect(0, HZ, W, H - HZ);
  // moonlight pool on the far field
  ctx.fillStyle = rgrad(ctx, mx - 40, HZ + 14, 0, 150, [
    [0, "rgba(166,239,196,0.35)"],
    [1, "rgba(34,115,82,0)"],
  ]);
  ctx.save();
  ctx.scale(1, 0.35);
  ctx.fillRect(0, HZ / 0.35, W, (H - HZ) / 0.35);
  ctx.restore();

  // path to the horizon
  const pa = proj(-0.42, 0.9);
  const pb = proj(0.42, 0.9);
  const pc = proj(0.12, 16);
  const pd = proj(-0.12, 16);
  ctx.fillStyle = vgrad(ctx, HZ, H, [
    [0, "#988be0"],
    [0.15, "#5547a3"],
    [0.5, "#2a2360"],
    [1, "#1a1540"],
  ]);
  ctx.beginPath();
  ctx.moveTo(pa.x, pa.y);
  ctx.lineTo(pb.x, pb.y);
  ctx.lineTo(pc.x, pc.y);
  ctx.lineTo(pd.x, pd.y);
  ctx.closePath();
  ctx.fill();

  // grass streaks with perspective (denser and shorter toward the horizon)
  const gr = rng(12);
  for (let i = 0; i < 2600; i++) {
    const Z = 1 + Math.pow(gr(), 1.6) * 16;
    const X = (gr() - 0.5) * 2 * ((W / 2 + 10) / FOC) * Z;
    const p = proj(X, Z);
    if (Math.abs(X) < 0.42 - Z * 0.02) continue;
    const len = Math.max(1, Math.round(p.s * (0.04 + gr() * 0.07)));
    const lit = gr();
    ctx.fillStyle = lit > 0.85 ? "#46ad7e" : lit > 0.45 ? "#227352" : "#082319";
    const sway = Math.round(Math.sin(t * 0.06 + X * 3) * (len > 3 ? 1 : 0));
    ctx.fillRect(Math.round(p.x), Math.round(p.y - len), 1, len);
    if (len > 3) ctx.fillRect(Math.round(p.x) + sway, Math.round(p.y - len - 1), 1, 1);
  }
  // little flowers near the camera
  for (let i = 0; i < 70; i++) {
    const Z = 1 + gr() * 4;
    const X = (gr() - 0.5) * 2 * (W / 2 / FOC) * Z;
    if (Math.abs(X) < 0.5) continue;
    const p = proj(X, Z);
    ctx.fillStyle = gr() > 0.5 ? "#c2b8f5" : "#ffbb66";
    ctx.fillRect(Math.round(p.x), Math.round(p.y), 1, 1);
  }

  // finish flag at the end of the path: DONE
  const fl = proj(0.25, 9.5);
  const poleH = 2.1 * fl.s;
  ctx.fillStyle = "#c2b8f5";
  ctx.fillRect(Math.round(fl.x), Math.round(fl.y - poleH), 1, Math.round(poleH));
  const fw = 12;
  const fh = 8;
  for (let yy = 0; yy < fh; yy++)
    for (let xx = 0; xx < fw; xx++) {
      const wave = Math.round(Math.sin(t * 0.15 + xx * 0.6) * 0.8);
      ctx.fillStyle = ((xx >> 1) + (yy >> 1)) % 2 ? "#ffffff" : "#0b0920";
      ctx.fillRect(Math.round(fl.x) + 1 + xx, Math.round(fl.y - poleH) + yy + wave, 1, 1);
    }
  g.fillStyle = "rgba(255,255,255,0.6)";
  g.fillRect(Math.round(fl.x) - 2, Math.round(fl.y - poleH) - 2, fw + 6, fh + 4);

  // stones far to near
  STONES.forEach((s) => drawStone(ctx, g, s, t));

  // fog band over the far field
  ctx.fillStyle = vgrad(ctx, HZ - 4, HZ + 34, [
    [0, "rgba(220,184,247,0)"],
    [0.3, "rgba(220,184,247,0.4)"],
    [1, "rgba(142,109,219,0)"],
  ]);
  ctx.fillRect(0, HZ - 4, W, 38);

  // fireflies
  const fr = rng(31);
  for (let i = 0; i < 26; i++) {
    const bx = fr() * W;
    const by = HZ + 6 + fr() * 100;
    const x = Math.round(bx + Math.sin(t * 0.03 + i) * 6);
    const y = Math.round(by + Math.cos(t * 0.025 + i * 2) * 4);
    const on = Math.sin(t * 0.09 + i * 1.7) > -0.3;
    if (!on) continue;
    const c = i % 3 ? "#ffbb66" : "#b8ffd6";
    ctx.fillStyle = c;
    ctx.fillRect(x, y, 1, 1);
    g.fillStyle = i % 3 ? "rgba(255,143,46,0.9)" : "rgba(61,240,138,0.9)";
    g.fillRect(x - 2, y - 2, 5, 5);
  }

  // ---------- title ----------
  g.fillStyle = rgrad(ctx, 240, 95, 0, 170, [
    [0, "rgba(142,109,219,0.7)"],
    [1, "rgba(142,109,219,0)"],
  ]);
  g.fillRect(60, 0, 360, 180);
  extrudedText(ctx, "SENT BACK", 240, 83, 60, F.round, [
    [0, "#ffffff"],
    [0.68, "#ffffff"],
    [1, "#c2b8f5"],
  ], "#6a4fc2", "#3a2b86", 8, [0.25, 1], -0.04);
  extrudedText(ctx, "BEFORE DONE", 244, 133, 44, F.round, [
    [0, "#ffe2a8"],
    [0.45, "#ffbb66"],
    [1, "#ff8f2e"],
  ], "#e0661a", "#9a3a0c", 6, [0.25, 1], -0.04);
};

export const S7: React.FC = () => {
  const frame = useCurrentFrame();
  const draw = useCallback(drawWorld(frame), [frame]);
  // camera: dive to the first grave, whip across to the second, pull back
  const k = [0, 24, 78, 122, 176, 220];
  const path = (v: number[]) => interpolate(frame, k, v, { easing: Easing.inOut(Easing.sin), extrapolateLeft: "clamp", extrapolateRight: "clamp" });
  const cam = path([1.02, 1.06, 1.15, 1.15, 1.07, 1.03]);
  const camX = path([0, 20, 115, -115, -20, 0]);
  const camR = path([-1.4, -0.8, -1.5, 1.5, 0.4, 0]);
  // sponge hops on the beat (every 30 frames) across the graves
  const ph = (frame % 30) / 30;
  const hop = Math.sin(ph * Math.PI) * 70;
  const land = ph < 0.12 ? 1 - ph / 0.12 : 0;
  const spX = ease(frame, 0, 220, 870, 970, Easing.inOut(Easing.sin));
  const pump = Math.floor(frame / 30) % 2;
  return (
    <AbsoluteFill style={{ background: "#05040f", overflow: "hidden" }}>
      <div style={{ position: "absolute", inset: 0, transform: `translateX(${camX}px) scale(${Math.max(cam, coverScale(camR, camX, 0, 960, 324))}) rotate(${camR}deg)`, transformOrigin: "50% 30%" }}>
        <PixelCanvas palette={PALETTE} lambda={0.3} draw={draw} frame={frame} glow={0.75} glowBlur={18} />
        <svg width={1920} height={1080} viewBox="0 0 1920 1080" style={{ position: "absolute", inset: 0 }}>
          {/* deleted-test names, large enough to read on a phone */}
          {[
            { x: 566, y: 915, h: 315, r: -2.9, lines: ["ROUNDS", "TO CENTS"] },
            { x: 1354, y: 901, h: 295, r: 2.9, lines: ["TEST_", "REFUND"] },
          ].map((s) => (
            <g key={s.x} transform={`translate(${s.x} ${s.y}) rotate(${s.r}) translate(0 ${-s.h})`} textAnchor="middle" fontFamily={F.mono} fontWeight={800} fill="#ffffff" stroke="#0b0920" strokeWidth={9} paintOrder="stroke">
              <text y={92} fontSize={64} fill="#ffe2a8">RIP</text>
              {s.lines.map((l, i) => (
                <text key={l} y={160 + i * 56} fontSize={50}>{l}</text>
              ))}
            </g>
          ))}
          <ellipse cx={spX} cy={952} rx={120 - hop * 0.6} ry={18} fill="#05040f" opacity={0.45} />
          <g transform={`translate(${spX} ${950 - hop}) scale(0.9) rotate(${(ph - 0.5) * 10})`}>
            <Sponge env="#6a4fc2" mood={frame < 120 ? "determined" : "grin"} squash={land * 0.25 - (hop > 40 ? 0.08 : 0)} look={[0.8, -0.4]}
              arms={pump ? [160, 40] : [40, 160]} blink={frame % 90 > 85 ? 1 : 0} />
          </g>
        </svg>
      </div>
      <Grain grain={0.14} paper={0.15} specks={60} seed={7} />
    </AbsoluteFill>
  );
};
