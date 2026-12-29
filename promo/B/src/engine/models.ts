import * as THREE from 'three';
import {RoundedBoxGeometry} from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import {flatMat, inkMat, InkOpts, softMat} from './materials';
import {casts, tag} from './print';
import {canvasTex, codeLine, dots, GREEN, GREEN_D, INK, LILAC, ORANGE, PAPER, RED, rr} from './tex';

let ids = 100;
/** One ink id for a whole object: only its silhouette and hard creases get lines. */
export const oneId = (o: THREE.Object3D, w = 0) => tag(o, {inkId: ids++, inkW: w});
export const decal = (o: THREE.Object3D) => tag(o, {noInk: true});

const mesh = (g: THREE.BufferGeometry, m: THREE.Material | THREE.Material[]) => new THREE.Mesh(g, m);

export const WHITE: InkOpts = {base: PAPER, top: '#e4defc', side: INK, topAmt: 1, sideAmt: 1, bottomAmt: 1};

export const pill = (r: number, len: number, mat: THREE.Material) => {
  const m = mesh(new THREE.CapsuleGeometry(r, len, 6, 16), mat);
  return m;
};

/** Rounded-rectangle flat shape (for screens, plates). */
export const rrShape = (w: number, h: number, r: number) => {
  const s = new THREE.Shape();
  const x = -w / 2,
    y = -h / 2;
  s.moveTo(x + r, y);
  s.lineTo(x + w - r, y);
  s.quadraticCurveTo(x + w, y, x + w, y + r);
  s.lineTo(x + w, y + h - r);
  s.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
  s.lineTo(x + r, y + h);
  s.quadraticCurveTo(x, y + h, x, y + h - r);
  s.lineTo(x, y + r);
  s.quadraticCurveTo(x, y, x + r, y);
  return s;
};

// -------------------------------------------------------------------------------------------
// Robot agent: CRT head with eyes on the screen, boxy body, stamp arm.
// -------------------------------------------------------------------------------------------
export type Robot = {
  group: THREE.Group;
  head: THREE.Group;
  armR: THREE.Group;
  armL: THREE.Group;
  eyes: THREE.Mesh[];
  screen: THREE.Mesh;
  stamp: THREE.Group;
  body: THREE.Group;
};

export const robot = (o: {screenTex?: THREE.Texture; stampCol?: string} = {}): Robot => {
  const group = new THREE.Group();
  const white = inkMat({...WHITE, sideDir: new THREE.Vector3(1, 0, 0.0)});
  const body = new THREE.Group();
  group.add(body);
  // head
  const head = new THREE.Group();
  head.position.set(0, 3.05, 0);
  const shell = mesh(new RoundedBoxGeometry(1.9, 1.55, 1.5, 2, 0.08), white);
  head.add(shell);
  const screenMat = o.screenTex
    ? inkMat({base: '#ffffff', map: o.screenTex, topAmt: 0, sideAmt: 0, bottomAmt: 0})
    : flatMat('#0f0c19');
  const screen = mesh(new THREE.ShapeGeometry(rrShape(1.42, 1.08, 0.22), 6), screenMat);
  if (o.screenTex) {
    // remap shape uvs 0..1
    const pos = screen.geometry.attributes.position as THREE.BufferAttribute;
    const uv = new Float32Array(pos.count * 2);
    for (let i = 0; i < pos.count; i++) {
      uv[i * 2] = pos.getX(i) / 1.42 + 0.5;
      uv[i * 2 + 1] = pos.getY(i) / 1.08 + 0.5;
    }
    screen.geometry.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
  }
  screen.position.set(-0.08, 0.1, 0.755);
  head.add(screen);
  const eyeMat = flatMat('#ffffff');
  const eyes = [-0.2, 0.2].map((x) => {
    const e = pill(0.075, 0.2, eyeMat);
    e.scale.set(1, 1, 0.3);
    e.position.set(-0.08 + x, 0.12, 0.77);
    head.add(e);
    decal(e);
    return e;
  });
  const glint = mesh(new THREE.PlaneGeometry(0.5, 0.07), flatMat('#3a3456'));
  glint.position.set(-0.4, 0.5, 0.758);
  glint.rotation.z = 0.5;
  decal(glint);
  head.add(glint);
  const led = mesh(new THREE.BoxGeometry(0.16, 0.1, 0.04), flatMat(ORANGE));
  led.position.set(0.62, -0.58, 0.76);
  decal(led);
  head.add(led);
  const slot = mesh(new THREE.BoxGeometry(0.5, 0.05, 0.04), flatMat(INK));
  slot.position.set(-0.45, -0.6, 0.76);
  decal(slot);
  head.add(slot);
  // side vents
  for (let i = 0; i < 4; i++) {
    const v = mesh(new THREE.BoxGeometry(0.04, 0.07, 0.8), flatMat('#a69cf5'));
    v.position.set(0.965, 0.35 - i * 0.2, -0.05);
    decal(v);
    head.add(v);
  }
  // antenna
  const ant = mesh(new THREE.CylinderGeometry(0.035, 0.035, 0.55, 8), inkMat({...WHITE}));
  ant.position.set(0.3, 1.05, 0);
  head.add(ant);
  const bulb = mesh(new THREE.SphereGeometry(0.15, 20, 14), inkMat({base: ORANGE, topAmt: 0, sideAmt: 0, shadeAmt: 0.7, shade: '#a8330b', cell: 6}));
  bulb.position.set(0.3, 1.36, 0);
  head.add(bulb);
  body.add(head);
  // neck
  const neck = mesh(new THREE.CylinderGeometry(0.22, 0.28, 0.25, 12), inkMat({...WHITE, base: '#d9d3f7'}));
  neck.position.set(0, 2.2, 0);
  body.add(neck);
  // torso
  const torso = mesh(new RoundedBoxGeometry(1.45, 1.2, 1.05, 2, 0.08), white);
  torso.position.set(0, 1.5, 0);
  body.add(torso);
  const btn = [ORANGE, GREEN, '#7b5cff'];
  btn.forEach((c, i) => {
    const b = mesh(new THREE.CylinderGeometry(0.1, 0.1, 0.05, 16), flatMat(c));
    b.rotation.x = Math.PI / 2;
    b.position.set(-0.36 + i * 0.28, 1.72, 0.54);
    decal(b);
    body.add(b);
  });
  for (let i = 0; i < 3; i++) {
    const g = mesh(new THREE.BoxGeometry(0.9, 0.05, 0.02), flatMat(INK));
    g.position.set(-0.05, 1.42 - i * 0.14, 0.535);
    decal(g);
    body.add(g);
  }
  // hips + legs
  const hips = mesh(new THREE.BoxGeometry(1.0, 0.25, 0.8), inkMat({...WHITE, base: '#d9d3f7'}));
  hips.position.set(0, 0.8, 0);
  body.add(hips);
  [-0.34, 0.34].forEach((x) => {
    const leg = mesh(new THREE.BoxGeometry(0.34, 0.55, 0.4), white);
    leg.position.set(x, 0.42, 0);
    body.add(leg);
    const foot = mesh(new RoundedBoxGeometry(0.5, 0.22, 0.65, 2, 0.06), inkMat({...WHITE, base: '#d9d3f7'}));
    foot.position.set(x, 0.11, 0.08);
    body.add(foot);
  });
  // arms (pivot at shoulder)
  const arm = (side: number) => {
    const a = new THREE.Group();
    a.position.set(side * 0.86, 1.88, 0);
    const up = mesh(new THREE.CapsuleGeometry(0.15, 0.55, 4, 12), white);
    up.position.set(0, -0.38, 0);
    a.add(up);
    const hand = mesh(new THREE.SphereGeometry(0.24, 20, 14), inkMat({...WHITE, shadeAmt: 0.5, cell: 6}));
    hand.position.set(0, -0.85, 0);
    a.add(hand);
    body.add(a);
    return a;
  };
  const armL = arm(-1);
  const armR = arm(1);
  // stamp in the right hand
  const stamp = new THREE.Group();
  const knob = mesh(new THREE.SphereGeometry(0.2, 18, 12), inkMat({base: RED, topAmt: 0, sideAmt: 0, shadeAmt: 0.6, shade: '#8f1020', cell: 6}));
  knob.position.y = 0.55;
  const handle = mesh(new THREE.CylinderGeometry(0.1, 0.13, 0.6, 12), inkMat({base: RED, topAmt: 0, sideAmt: 0.0, shadeAmt: 0.6, shade: '#8f1020', cell: 6}));
  handle.position.y = 0.2;
  const block = mesh(new THREE.BoxGeometry(0.9, 0.32, 0.7), inkMat({...WHITE}));
  block.position.y = -0.15;
  const pad = mesh(new THREE.BoxGeometry(0.82, 0.12, 0.62), inkMat({base: o.stampCol ?? GREEN, topAmt: 0, sideAmt: 0.0, bottomAmt: 0}));
  pad.position.y = -0.37;
  stamp.add(knob, handle, block, pad);
  stamp.position.set(0, -0.95, 0);
  armR.add(stamp);
  oneId(group);
  // each part its own id for clean overlaps
  [shell, torso, hips, neck, armL, armR, stamp, ant, bulb].forEach((p) => oneId(p));
  body.children.filter((c) => (c as THREE.Mesh).geometry instanceof RoundedBoxGeometry).forEach((p) => oneId(p));
  decal(screen);
  eyes.forEach(decal);
  casts(group);
  return {group, head, armR, armL, eyes, screen, stamp, body};
};

// -------------------------------------------------------------------------------------------
// Wash the sponge: glossy yellow rounded block, green scrub top, white pill eyes.
// -------------------------------------------------------------------------------------------
export type Sponge = {group: THREE.Group; body: THREE.Mesh; eyes: THREE.Mesh[]; scrub: THREE.Mesh};
export const sponge = (o: {key?: THREE.Vector3; fill?: string; scale?: number} = {}): Sponge => {
  const group = new THREE.Group();
  const s = o.scale ?? 1;
  const body = mesh(
    new RoundedBoxGeometry(2.1 * s, 1.45 * s, 1.35 * s, 8, 0.42 * s),
    softMat({
      base: '#ffd23a',
      shadow: '#d1780e',
      spec: '#fffbe6',
      rim: '#fff0a6',
      pore: '#c77b0c',
      pores: 0.38,
      poreScale: 11 / s,
      bump: 0.9,
      gloss: 70,
      specAmt: 0.8,
      sheen: 0.12,
      key: o.key ?? new THREE.Vector3(-0.55, 0.85, 0.7),
      fill: o.fill ?? '#ff9e5e',
      rimAmt: 0.25,
    }),
  );
  group.add(body);
  const scrub = mesh(
    new RoundedBoxGeometry(2.14 * s, 0.42 * s, 1.39 * s, 5, 0.17 * s),
    softMat({
      base: '#3fd67f',
      shadow: '#0a4f33',
      spec: '#e9fff1',
      rim: '#a5ffd0',
      pore: '#0b5a3a',
      pores: 0,
      fiber: 1.2,
      bump: 0.7,
      gloss: 30,
      specAmt: 0.35,
      sheen: 0.1,
      key: o.key ?? new THREE.Vector3(-0.55, 0.85, 0.7),
      fill: '#5fb6ff',
      rimAmt: 0.3,
    }),
  );
  scrub.position.y = 0.86 * s;
  group.add(scrub);
  const eyeMat = softMat({base: '#ffffff', shadow: '#d8d4e8', spec: '#ffffff', gloss: 90, specAmt: 0.6, rimAmt: 0, key: new THREE.Vector3(-0.4, 0.8, 0.8)});
  const eyes = [-0.3, 0.3].map((x) => {
    const e = pill(0.13 * s, 0.26 * s, eyeMat);
    e.scale.set(1, 1, 0.45);
    e.position.set(x * s, 0.02 * s, 0.665 * s);
    group.add(e);
    return e;
  });
  tag(group, {inkId: ids++, inkW: 1});
  eyes.forEach((e) => tag(e, {inkId: ids++, inkW: 2}));
  casts(group);
  return {group, body, eyes, scrub};
};

// -------------------------------------------------------------------------------------------
// Test card: a thick white card standing up, code on its face.
// -------------------------------------------------------------------------------------------
export const cardFace = (o: {file: string; lines: [string, string][][]; stamp?: 'pass' | 'none'; w?: number; h?: number; size?: number}) =>
  canvasTex(o.w ?? 1024, o.h ?? 672, (c, w, h) => {
    c.fillStyle = PAPER;
    c.fillRect(0, 0, w, h);
    // tab bar
    c.fillStyle = INK;
    c.fillRect(0, 0, w, 92);
    c.fillStyle = '#ff5f57';
    [0, 1, 2].forEach((i) => {
      c.fillStyle = ['#ff5f57', '#febc2e', '#28c840'][i];
      c.beginPath();
      c.arc(48 + i * 44, 46, 13, 0, Math.PI * 2);
      c.fill();
    });
    c.font = '700 40px JBM7';
    c.fillStyle = '#e9e4ff';
    c.fillText(o.file, 200, 60);
    // subtle halftone at the bottom
    c.save();
    c.beginPath();
    c.rect(0, 92, w, h - 92);
    c.clip();
    dots(c, w, h, '#e6e0d2', 16, -0.1, 0.35);
    c.restore();
    const size = o.size ?? 54;
    o.lines.forEach((toks, i) => codeLine(c, 56, 200 + i * (size * 1.55), size, toks));
    if (o.stamp === 'pass') {
      c.save();
      c.translate(w - 210, h - 170);
      c.rotate(-0.18);
      c.strokeStyle = GREEN_D;
      c.lineWidth = 16;
      rr(c, -170, -78, 340, 156, 30);
      c.stroke();
      c.fillStyle = GREEN;
      rr(c, -154, -62, 308, 124, 20);
      c.fill();
      c.font = '96px Anton';
      c.fillStyle = '#ffffff';
      c.textAlign = 'center';
      c.fillText('PASS', 0, 36);
      c.restore();
    }
  });

export const card = (face: THREE.Texture, w = 2.4, h = 1.58, d = 0.14) => {
  const side = inkMat({base: INK, topAmt: 0, sideAmt: 0, bottomAmt: 0});
  const top = inkMat({base: '#e4defc', topAmt: 0, sideAmt: 0, bottomAmt: 0});
  const front = inkMat({base: '#ffffff', map: face, topAmt: 0, sideAmt: 0, bottomAmt: 0, tooth: 0.02});
  const back = inkMat({base: PAPER, topAmt: 0, sideAmt: 0, bottomAmt: 0});
  const m = mesh(new THREE.BoxGeometry(w, h, d), [side, side, top, side, front, back]);
  const g = new THREE.Group();
  g.add(m);
  oneId(g);
  casts(g);
  return g;
};

// -------------------------------------------------------------------------------------------
// Conveyor belt along +x: white frame with black sides, dark belt with chevrons, rollers, legs.
// -------------------------------------------------------------------------------------------
export const beltTex = () => {
  const t = canvasTex(512, 128, (c, w, h) => {
    c.fillStyle = '#1b1726';
    c.fillRect(0, 0, w, h);
    c.fillStyle = '#2c2740';
    for (let i = 0; i < 8; i++) {
      const x = i * 64;
      c.beginPath();
      c.moveTo(x, 0);
      c.lineTo(x + 26, 0);
      c.lineTo(x + 50, h / 2);
      c.lineTo(x + 26, h);
      c.lineTo(x, h);
      c.lineTo(x + 24, h / 2);
      c.closePath();
      c.fill();
    }
  });
  t.wrapS = THREE.RepeatWrapping;
  t.wrapT = THREE.RepeatWrapping;
  return t;
};

export const belt = (len: number, tex: THREE.Texture) => {
  const g = new THREE.Group();
  const frame = mesh(new THREE.BoxGeometry(len, 0.55, 2.2), inkMat({...WHITE, sideDir: new THREE.Vector3(0, 0, 1), sideAmt: 0, bottomAmt: 1}));
  frame.position.y = 1.1;
  g.add(frame);
  // front skirt: orange stripe band
  const skirt = mesh(new THREE.BoxGeometry(len, 0.2, 0.04), flatMat(ORANGE));
  skirt.position.set(0, 1.08, 1.115);
  decal(skirt);
  g.add(skirt);
  tex.repeat.set(len / 1.2, 1);
  const top = mesh(new THREE.BoxGeometry(len - 0.1, 0.08, 1.9), inkMat({base: '#ffffff', map: tex, topAmt: 0, sideAmt: 0, bottomAmt: 0}));
  top.position.y = 1.41;
  decal(top);
  g.add(top);
  const legMat = inkMat({...WHITE, base: '#d9d3f7'});
  for (let x = -len / 2 + 1; x <= len / 2 - 0.9; x += 3) {
    for (const z of [-0.8, 0.8]) {
      const leg = mesh(new THREE.BoxGeometry(0.28, 0.9, 0.28), legMat);
      leg.position.set(x, 0.42, z);
      g.add(leg);
    }
  }
  [-len / 2, len / 2].forEach((x) => {
    const rl = mesh(new THREE.CylinderGeometry(0.36, 0.36, 2.28, 24), inkMat({...WHITE, shadeAmt: 0.6, cell: 6}));
    rl.rotation.x = Math.PI / 2;
    rl.position.set(x, 1.18, 0);
    g.add(rl);
  });
  oneId(frame);
  g.children.forEach((c) => {
    if (c !== frame && !(c.userData && c.userData.noInk)) oneId(c);
  });
  casts(g);
  return g;
};

// -------------------------------------------------------------------------------------------
// Extruded flat shapes: gear, check tile, lightning bolt, cube bits.
// -------------------------------------------------------------------------------------------
export const gearShape = (r: number, teeth: number, hole: number) => {
  const s = new THREE.Shape();
  const n = teeth * 4;
  for (let i = 0; i <= n; i++) {
    const a = (i / n) * Math.PI * 2;
    const k = i % 4;
    const rr2 = k === 0 || k === 3 ? r * 0.8 : r;
    const x = Math.cos(a) * rr2,
      y = Math.sin(a) * rr2;
    if (i === 0) s.moveTo(x, y);
    else s.lineTo(x, y);
  }
  const h = new THREE.Path();
  h.absarc(0, 0, hole, 0, Math.PI * 2, true);
  s.holes.push(h);
  return s;
};

export const extruded = (shape: THREE.Shape, depth: number, face: InkOpts, sideCol = INK) => {
  const geo = new THREE.ExtrudeGeometry(shape, {depth, bevelEnabled: false, curveSegments: 18});
  geo.translate(0, 0, -depth);
  const m = mesh(geo, [inkMat({...face, sideAmt: 0, topAmt: 0, bottomAmt: 0}), inkMat({base: sideCol, topAmt: 0, sideAmt: 0, bottomAmt: 0})]);
  const g = new THREE.Group();
  g.add(m);
  oneId(g);
  casts(g);
  return g;
};

export const checkShape = (s = 1) => {
  const sh = new THREE.Shape();
  const pts: [number, number][] = [
    [-0.55, 0.05],
    [-0.2, -0.32],
    [0.58, 0.48],
    [0.4, 0.66],
    [-0.2, 0.06],
    [-0.38, -0.12],
  ];
  pts.forEach(([x, y], i) => (i === 0 ? sh.moveTo(x * s, y * s) : sh.lineTo(x * s, y * s)));
  sh.closePath();
  return sh;
};

export const boltShape = (s = 1) => {
  const sh = new THREE.Shape();
  const pts: [number, number][] = [
    [0.1, 0.9],
    [-0.45, -0.05],
    [-0.05, -0.05],
    [-0.25, -0.9],
    [0.45, 0.15],
    [0.05, 0.15],
    [0.3, 0.9],
  ];
  pts.forEach(([x, y], i) => (i === 0 ? sh.moveTo(x * s, y * s) : sh.lineTo(x * s, y * s)));
  sh.closePath();
  return sh;
};

/** A green check tile: rounded square badge with a white check on it. */
export const checkTile = (size = 1) => {
  const g = new THREE.Group();
  const tile = extruded(rrShape(size, size, size * 0.24), size * 0.3, {base: GREEN}, GREEN_D);
  g.add(tile);
  const ck = extruded(checkShape(size * 0.75), size * 0.08, {base: '#ffffff'});
  ck.position.z = size * 0.06;
  decal(ck);
  g.add(ck);
  return g;
};

export const bits = (n: number, seed: number, cols: string[], area: [number, number, number], size = 0.25) => {
  const g = new THREE.Group();
  let s = seed;
  const r = () => ((s = (s * 16807) % 2147483647) / 2147483647);
  for (let i = 0; i < n; i++) {
    const c = cols[i % cols.length];
    const m = mesh(new THREE.BoxGeometry(size, size, size), inkMat({base: c, top: '#ffffff', topAmt: 0.25, side: INK, sideAmt: 1}));
    m.position.set((r() - 0.5) * area[0], (r() - 0.5) * area[1], (r() - 0.5) * area[2]);
    m.rotation.set(r() * 3, r() * 3, r() * 3);
    m.userData.spin = [r() - 0.5, r() - 0.5, r() - 0.5];
    g.add(m);
    oneId(m);
  }
  casts(g);
  return g;
};

export {LILAC, GREEN, GREEN_D, RED, ORANGE, INK, PAPER};
