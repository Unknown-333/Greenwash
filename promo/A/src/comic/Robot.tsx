import React from "react";
import { useSvgId } from "../lib/util";
import { Box, INK, Pt, pts, quadAt, rr, subQuad } from "./iso";

const LAV = "#cbc2ff";
const LAV2 = "#a99cf4";

export type RobotPose = {
  eyes?: "worried" | "happy" | "sneaky" | "shock";
  look?: number; // -1..1 eye x offset
  blink?: number; // 0 open .. 1 closed
  type?: number; // typing phase (radians)
  sweat?: number; // 0..1
  screenTint?: string; // screen colour (default near black)
  screenRed?: number; // 0..1 red error glow on screen
  hands?: { l: Pt; r: Pt; le?: Pt; re?: Pt }; // override mitt targets (robot-local)
};

// White retro robot with a CRT head. Local origin = between the feet; ~720 px tall.
export const Robot: React.FC<{ pose?: RobotPose; screen?: React.ReactNode; showLegs?: boolean }> = ({ pose = {}, screen, showLegs = true }) => {
  const id = useSvgId("rb");
  const sw = 8;
  const { eyes = "worried", look = 0, blink = 0, type = 0, sweat = 0, screenRed = 0 } = pose;
  const dd: Pt = [74, -44];

  // head geometry
  const hx = -170;
  const hy = -730;
  const hw = 310;
  const hh = 262;
  const sx = hx + 26;
  const sy = hy + 24;
  const sW = hw - 52;
  const sH = 180;

  const ventQuad: [Pt, Pt, Pt, Pt] = [
    [hx + hw, hy],
    [hx + hw + dd[0], hy + dd[1]],
    [hx + hw + dd[0], hy + hh + dd[1]],
    [hx + hw, hy + hh],
  ];

  // typing hands bob alternately
  const lh = Math.sin(type) * 10;
  const rh = Math.sin(type + Math.PI) * 10;

  const eyeW = 30;
  const eyeH = 62 * (1 - blink * 0.92);
  const ecx = sx + sW / 2 + look * 28;
  const ecy = sy + sH / 2 + 4;

  const arm = (from: Pt, elbow: Pt, to: Pt, key: string) => {
    const d = `M${from[0]},${from[1]} Q${elbow[0]},${elbow[1]} ${to[0]},${to[1]}`;
    return (
      <g key={key}>
        <path d={d} fill="none" stroke={INK} strokeWidth={40 + sw * 2} strokeLinecap="round" />
        <path d={d} fill="none" stroke="#fff" strokeWidth={40} strokeLinecap="round" />
        {/* shading stripe along the underside of the arm */}
        <path d={d} fill="none" stroke={LAV} strokeWidth={12} strokeLinecap="round" transform="translate(6 9)" opacity={0.9} />
      </g>
    );
  };

  return (
    <g strokeLinejoin="round" strokeLinecap="round">
      <defs>
        <radialGradient id={`${id}scr`} cx="35%" cy="30%" r="80%">
          <stop offset="0%" stopColor={screenRed > 0 ? "#3a0b1c" : "#22223a"} />
          <stop offset="100%" stopColor="#07070d" />
        </radialGradient>
        <clipPath id={`${id}clip`}>
          <path d={rr(sx, sy, sW, sH, 34)} />
        </clipPath>
      </defs>

      {/* legs */}
      {showLegs ? (
        <g>
          <Box x={-112} y={-250} w={64} h={200} ddx={26} ddy={-16} r={14} sw={sw} top={LAV} />
          <Box x={30} y={-250} w={64} h={200} ddx={26} ddy={-16} r={14} sw={sw} top={LAV} />
          <Box x={-138} y={-62} w={112} h={62} ddx={34} ddy={-20} r={22} sw={sw} front="#fff" top={LAV} />
          <Box x={8} y={-62} w={112} h={62} ddx={34} ddy={-20} r={22} sw={sw} front="#fff" top={LAV} />
        </g>
      ) : null}

      {/* torso */}
      <Box x={-130} y={-452} w={250} h={215} ddx={58} ddy={-35} r={22} sw={sw} top={LAV}>
        <path d={rr(-100, -420, 190, 86, 14)} fill={LAV} stroke={INK} strokeWidth={6} />
        <circle cx={-62} cy={-377} r={15} fill="#ff3b4a" stroke={INK} strokeWidth={5} />
        <circle cx={-18} cy={-377} r={15} fill="#ff8a1f" stroke={INK} strokeWidth={5} />
        <circle cx={26} cy={-377} r={15} fill="#1fd1a5" stroke={INK} strokeWidth={5} />
        <rect x={52} y={-396} width={26} height={38} rx={5} fill={INK} />
        {[0, 1, 2, 3].map((i) => (
          <rect key={i} x={-96} y={-312 + i * 16} width={150} height={7} rx={3.5} fill={INK} />
        ))}
        <rect x={68} y={-310} width={34} height={20} rx={4} fill="#ff6a1a" stroke={INK} strokeWidth={4} />
      </Box>

      {/* neck */}
      <rect x={-48} y={-478} width={96} height={36} rx={8} fill={INK} />

      {/* head */}
      <Box x={hx} y={hy} w={hw} h={hh} ddx={dd[0]} ddy={dd[1]} r={30} sw={sw} top={LAV}>
        <path d={rr(sx, sy, sW, sH, 34)} fill={`url(#${id}scr)`} stroke={INK} strokeWidth={sw} />
        <g clipPath={`url(#${id}clip)`}>
          {screenRed > 0 ? <rect x={sx} y={sy} width={sW} height={sH} fill="#ff2a3a" opacity={0.18 * screenRed} /> : null}
          {/* scanlines */}
          {Array.from({ length: 18 }, (_, i) => (
            <rect key={i} x={sx} y={sy + i * 10} width={sW} height={3} fill="#ffffff" opacity={0.035} />
          ))}
          {screen ?? (
            <g>
              {eyes === "happy" ? (
                <g fill="none" stroke="#fff" strokeWidth={14} strokeLinecap="round">
                  <path d={`M${ecx - 62},${ecy + 8} q18,-30 36,0`} />
                  <path d={`M${ecx + 26},${ecy + 8} q18,-30 36,0`} />
                </g>
              ) : eyes === "shock" ? (
                <g fill="#fff">
                  <circle cx={ecx - 44} cy={ecy} r={24 * (1 - blink * 0.9)} />
                  <circle cx={ecx + 44} cy={ecy} r={24 * (1 - blink * 0.9)} />
                </g>
              ) : (
                <g fill="#fff">
                  <rect
                    x={ecx - 44 - eyeW / 2}
                    y={ecy - eyeH / 2}
                    width={eyeW}
                    height={eyeH}
                    rx={eyeW / 2}
                    transform={`rotate(${eyes === "worried" ? 12 : eyes === "sneaky" ? -8 : 6} ${ecx - 44} ${ecy})`}
                  />
                  <rect
                    x={ecx + 44 - eyeW / 2}
                    y={ecy - eyeH / 2}
                    width={eyeW}
                    height={eyeH}
                    rx={eyeW / 2}
                    transform={`rotate(${eyes === "worried" ? -12 : eyes === "sneaky" ? -8 : 6} ${ecx + 44} ${ecy})`}
                  />
                  {eyes === "worried" ? (
                    <g fill="none" stroke="#fff" strokeWidth={9} strokeLinecap="round">
                      <path d={`M${ecx - 74},${ecy - 52} l46,-14`} />
                      <path d={`M${ecx + 74},${ecy - 52} l-46,-14`} />
                    </g>
                  ) : null}
                </g>
              )}
            </g>
          )}
          {/* glass glare */}
          <path d={`M${sx + 18},${sy + 60} Q${sx + 22},${sy + 18} ${sx + 70},${sy + 16}`} fill="none" stroke="#fff" strokeWidth={10} opacity={0.5} />
        </g>
        {/* chin: slot + LED */}
        <rect x={hx + 34} y={hy + hh - 42} width={110} height={11} rx={5} fill={INK} />
        <rect x={hx + hw - 66} y={hy + hh - 48} width={34} height={22} rx={3} fill="#ff6a1a" stroke={INK} strokeWidth={4} />
      </Box>
      {/* vents on the head side */}
      {[0, 1, 2, 3, 4, 5].map((i) => (
        <polygon key={i} points={pts(subQuad(ventQuad, 0.22, 0.2 + i * 0.1, 0.8, 0.245 + i * 0.1))} fill={LAV2} />
      ))}
      {/* antenna */}
      <path d={`M${hx + hw / 2 + 36},${hy - 20} L${hx + hw / 2 + 50},${hy - 98}`} stroke={INK} strokeWidth={9} />
      <circle cx={hx + hw / 2 + 52} cy={hy - 112} r={22} fill="#ff3b4a" stroke={INK} strokeWidth={sw} />
      <circle cx={hx + hw / 2 + 45} cy={hy - 119} r={6} fill="#fff" opacity={0.9} />

      {/* arms reaching down to the keyboard */}
      {pose.hands ? (
        <>
          {arm([-118, -420], pose.hands.le ?? [-260, -420], pose.hands.l, "la")}
          {arm([110, -420], pose.hands.re ?? [240, -420], pose.hands.r, "ra")}
          <ellipse cx={pose.hands.l[0]} cy={pose.hands.l[1]} rx={42} ry={34} fill="#fff" stroke={INK} strokeWidth={sw} />
          <ellipse cx={pose.hands.r[0]} cy={pose.hands.r[1]} rx={42} ry={34} fill="#fff" stroke={INK} strokeWidth={sw} />
        </>
      ) : (
        <>
      {arm([-118, -420], [-250, -360], [-205, -250 + lh], "la")}
      {arm([110, -420], [200, -330], [120, -250 + rh], "ra")}
      {/* mitts */}
      <ellipse cx={-205} cy={-240 + lh} rx={42} ry={30} fill="#fff" stroke={INK} strokeWidth={sw} />
      <ellipse cx={120} cy={-240 + rh} rx={42} ry={30} fill="#fff" stroke={INK} strokeWidth={sw} />
      <path d={`M${-226},${-244 + lh} q10,14 26,12`} fill="none" stroke={INK} strokeWidth={5} />
      <path d={`M${100},${-244 + rh} q10,14 26,12`} fill="none" stroke={INK} strokeWidth={5} />
        </>
      )}

      {/* sweat drops */}
      {sweat > 0 ? (
        <g opacity={sweat}>
          {[
            [hx - 10, hy + 40, 1],
            [hx + hw + 90, hy + 10, 0.8],
          ].map(([x, y, s], i) => (
            <path
              key={i}
              d={`M${x},${y} q${-20 * s},${34 * s} 0,${46 * s} q${20 * s},${-12 * s} 0,${-46 * s} Z`}
              fill="#7fd6ff"
              stroke={INK}
              strokeWidth={6}
            />
          ))}
        </g>
      ) : null}
    </g>
  );
};

// Isometric keyboard slab. Quad corners in local coords; RUN key on the right.
export const Keyboard: React.FC<{ press?: number; runLabel?: string }> = ({ press = 0, runLabel = "RUN" }) => {
  const sw = 8;
  const top: [Pt, Pt, Pt, Pt] = [
    [-300, -120],
    [260, -170],
    [330, -60],
    [-250, 0],
  ];
  const th = 30;
  const front: Pt[] = [top[3], top[2], [top[2][0], top[2][1] + th], [top[3][0], top[3][1] + th]];
  const side: Pt[] = [top[2], top[1], [top[1][0], top[1][1] + th * 0.6], [top[2][0], top[2][1] + th]];
  const keys: React.ReactNode[] = [];
  const cols = 12;
  const rows = 4;
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      if (r === 3 && c > 2 && c < 8) continue; // space bar row
      if (c >= 10 && r >= 1) continue; // RUN key area
      const u0 = 0.04 + (c / cols) * 0.92;
      const v0 = 0.12 + (r / rows) * 0.8;
      const q = subQuad(top, u0 + 0.008, v0 + 0.02, u0 + 0.92 / cols - 0.012, v0 + 0.8 / rows - 0.05);
      const orange = (r === 0 && c === 11) || (r === 2 && c === 0);
      keys.push(<polygon key={`${r}_${c}`} points={pts(q)} fill={orange ? "#ff6a1a" : INK} />);
    }
  }
  const space = subQuad(top, 0.04 + (3 / cols) * 0.92, 0.12 + 0.6 + 0.02, 0.04 + (8 / cols) * 0.92, 0.12 + 0.8 - 0.05);
  // RUN key: a raised green block, pushed down by `press`
  const rk = subQuad(top, 0.04 + (10 / cols) * 0.92, 0.12 + 0.2 + 0.02, 0.97, 0.12 + 0.8 - 0.05);
  const lift = 22 * (1 - press);
  const rkTop = rk.map((p) => [p[0], p[1] - lift] as Pt);
  const lbl = quadAt([rkTop[0], rkTop[1], rkTop[2], rkTop[3]], 0.5, 0.55);
  return (
    <g strokeLinejoin="round">
      <polygon points={pts(front)} fill="#fff" stroke={INK} strokeWidth={sw} />
      <polygon points={pts(side)} fill={INK} stroke={INK} strokeWidth={sw} />
      <polygon points={pts(top)} fill="#fff" stroke={INK} strokeWidth={sw} />
      {keys}
      <polygon points={pts(space)} fill={LAV2} />
      {/* RUN key walls then cap */}
      <polygon points={pts([rk[3], rk[2], rkTop[2], rkTop[3]])} fill="#0e8f52" stroke={INK} strokeWidth={5} />
      <polygon points={pts([rk[2], rk[1], rkTop[1], rkTop[2]])} fill={INK} stroke={INK} strokeWidth={5} />
      <polygon points={pts(rkTop)} fill="#2ee67a" stroke={INK} strokeWidth={6} />
      <text
        x={lbl[0]}
        y={lbl[1]}
        fontFamily="Anton"
        fontSize={40}
        textAnchor="middle"
        dominantBaseline="middle"
        fill={INK}
        transform={`rotate(-5 ${lbl[0]} ${lbl[1]}) skewX(-12)`}
        style={{ transformBox: "fill-box" } as React.CSSProperties}
      >
        {runLabel}
      </text>
    </g>
  );
};
