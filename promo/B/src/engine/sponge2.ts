import * as THREE from 'three';
import {RoundedBoxGeometry} from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import {mergeVertices} from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import {softMat} from './materials';
import {casts, tag} from './print';

/** Wash the sponge v2: lumpy kitchen sponge, deep pores, rough scouring pad, face, noodle arms. */
export type Face = 'smile' | 'grin' | 'open' | 'flat' | 'smug';
export type Sponge = {
  group: THREE.Group;
  body: THREE.Mesh;
  eyes: THREE.Mesh[];
  scrub: THREE.Mesh;
  armL: THREE.Group;
  armR: THREE.Group;
  handR: THREE.Group;
  brows: THREE.Mesh[];
  face: (f: Face) => void;
  /** 0 open .. 1 closed */
  blink: (b: number) => void;
  /** brow angle: + angry/determined, - worried */
  brow: (a: number, lift?: number) => void;
};

let sid = 7000;
const hash = (x: number, y: number, z: number) => {
  const h = Math.sin(x * 127.1 + y * 311.7 + z * 74.7) * 43758.5453;
  return h - Math.floor(h);
};
const vnoise = (x: number, y: number, z: number) => {
  const ix = Math.floor(x), iy = Math.floor(y), iz = Math.floor(z);
  const fx = x - ix, fy = y - iy, fz = z - iz;
  const u = (t: number) => t * t * (3 - 2 * t);
  let v = 0;
  for (let dx = 0; dx < 2; dx++)
    for (let dy = 0; dy < 2; dy++)
      for (let dz = 0; dz < 2; dz++) {
        const w = (dx ? u(fx) : 1 - u(fx)) * (dy ? u(fy) : 1 - u(fy)) * (dz ? u(fz) : 1 - u(fz));
        v += w * hash(ix + dx, iy + dy, iz + dz);
      }
  return v;
};

/** Rounded box pushed along its normals by noise: wavy, hand-cut edges. */
const lumpy = (w: number, h: number, d: number, r: number, amp: number, freq: number, seed: number, segs = 14) => {
  let g: THREE.BufferGeometry = new RoundedBoxGeometry(w, h, d, segs, r);
  g.deleteAttribute('uv');
  g = mergeVertices(g, 1e-4);
  g.computeVertexNormals();
  const p = g.attributes.position as THREE.BufferAttribute;
  const n = g.attributes.normal as THREE.BufferAttribute;
  for (let i = 0; i < p.count; i++) {
    const x = p.getX(i), y = p.getY(i), z = p.getZ(i);
    const k = (vnoise(x * freq + seed, y * freq, z * freq) - 0.5) * 2 + (vnoise(x * freq * 2.7, y * freq * 2.7 + seed, z * freq * 2.7) - 0.5) * 0.7;
    // bulge the middle of each face a little (sponges are puffy)
    const puff = 0.04 * Math.min(w, h) * (1 - Math.abs(x / (w / 2)) ** 4) * (1 - Math.abs(y / (h / 2)) ** 4);
    const dd = k * amp + puff;
    p.setXYZ(i, x + n.getX(i) * dd, y + n.getY(i) * dd, z + n.getZ(i) * dd);
  }
  g.computeVertexNormals();
  return g;
};

export const sponge2 = (o: {key?: THREE.Vector3; fill?: string; scale?: number} = {}): Sponge => {
  const s = (o.scale ?? 1) * 0.9;
  const key = o.key ?? new THREE.Vector3(-0.55, 0.85, 0.7);
  const group = new THREE.Group();
  const yellow = softMat({
    base: '#ffd23a', shadow: '#d1780e', spec: '#fffbe6', rim: '#fff0a6', pore: '#9a4f05',
    pores: 0.95, poreScale: 4.6 / s, bump: 1.8, gloss: 60, specAmt: 0.7, sheen: 0.12,
    key, fill: o.fill ?? '#ff9e5e', rimAmt: 0.3,
  });
  // wide kitchen-sponge brick: clearly wider than tall, tight corners, wavy cut edges
  const body = new THREE.Mesh(lumpy(3.15 * s, 1.6 * s, 1.25 * s, 0.28 * s, 0.075 * s, 1.3 / s, 3, 18), yellow);
  group.add(body);
  const pad = softMat({
    base: '#17763f', shadow: '#03200f', spec: '#9fe0b8', rim: '#5fd99a', pore: '#021a0c',
    pores: 0.8, poreScale: 22 / s, fiber: 3.5, bump: 2.4, gloss: 8, specAmt: 0.1, sheen: 0.02,
    key, fill: '#5fb6ff', rimAmt: 0.3,
  });
  // thick leafy scouring pad on top, with a jagged outline of tufts
  const scrub = new THREE.Mesh(lumpy(3.3 * s, 0.6 * s, 1.4 * s, 0.2 * s, 0.11 * s, 4.2 / s, 9, 22), pad);
  scrub.position.y = 0.95 * s;
  group.add(scrub);
  const tuft = new THREE.IcosahedronGeometry(0.15 * s, 0).scale(0.75, 1.15, 0.6);
  const tufts: THREE.Mesh[] = [];
  const addTuft = (x: number, y: number, z: number, rz: number) => {
    const m = new THREE.Mesh(tuft, pad);
    m.position.set(x * s, y * s, z * s);
    m.rotation.set((hash(x, y, z) - 0.5) * 0.7, 0, rz + (hash(z, x, y) - 0.5) * 0.7);
    group.add(m);
    tufts.push(m);
  };
  for (let i = 0; i <= 13; i++) {
    const x = -1.5 + (i * 3) / 13;
    addTuft(x, 1.24 + hash(i, 1, 2) * 0.08, 0.35 - hash(i, 3, 4) * 0.6, 0);
    addTuft(x + 0.1, 0.68, 0.64, Math.PI);
  }
  [0.82, 1.08].forEach((y) => [-1, 1].forEach((d) => addTuft(d * 1.68, y, 0.2, (-d * Math.PI) / 2)));
  // big dark holes on the front, around the face
  const holeMat = softMat({base: '#8a4304', shadow: '#4a1f00', spec: '#ffcf7a', gloss: 20, specAmt: 0.2, rimAmt: 0, key});
  body.updateMatrixWorld();
  const ray = new THREE.Raycaster();
  const holes = [[-1.27, 0.34, 0.17], [-1.05, -0.08, 0.11], [-1.25, -0.47, 0.15], [-0.83, 0.42, 0.08], [-0.72, -0.5, 0.1],
    [1.27, 0.3, 0.14], [1.08, -0.16, 0.18], [1.3, -0.52, 0.09], [0.84, 0.44, 0.1], [0.72, -0.53, 0.12]].map(([x, y, r]) => {
    ray.set(new THREE.Vector3(x * s, y * s, 3 * s), new THREE.Vector3(0, 0, -1));
    const z = ray.intersectObject(body)[0]?.point.z ?? 0.66 * s;
    const h = new THREE.Mesh(new THREE.SphereGeometry(r * s, 14, 10), holeMat);
    h.scale.set(1, 0.85, 0.3);
    h.position.set(x * s, y * s, z - 0.01 * s);
    group.add(h);
    return h;
  });

  const eyeMat = softMat({base: '#ffffff', shadow: '#d8d4e8', spec: '#ffffff', gloss: 90, specAmt: 0.6, rimAmt: 0, key: new THREE.Vector3(-0.4, 0.8, 0.8)});
  const darkMat = softMat({base: '#3a1206', shadow: '#1a0602', spec: '#ffb38a', gloss: 40, specAmt: 0.4, rimAmt: 0, key});
  const tongue = softMat({base: '#ff6f7d', shadow: '#b32a3c', spec: '#ffffff', gloss: 50, specAmt: 0.5, rimAmt: 0, key});
  const fz = 0.73 * s;
  const eyes = [-0.45, 0.45].map((x) => {
    const e = new THREE.Mesh(new THREE.CapsuleGeometry(0.21 * s, 0.3 * s, 6, 16), eyeMat);
    e.scale.set(1, 1, 0.45);
    e.position.set(x * s, 0.06 * s, fz);
    group.add(e);
    return e;
  });
  const brows = [-0.45, 0.45].map((x) => {
    const b = new THREE.Mesh(new THREE.CapsuleGeometry(0.05 * s, 0.26 * s, 4, 10), darkMat);
    b.rotation.z = Math.PI / 2;
    b.scale.set(1, 1, 0.5);
    b.position.set(x * s, 0.52 * s, fz + 0.02 * s);
    b.visible = false;
    group.add(b);
    return b;
  });
  // mouths
  const my = -0.43 * s;
  const mk = (g: THREE.BufferGeometry, m: THREE.Material, sc: [number, number, number] = [1, 1, 1]) => {
    const me = new THREE.Mesh(g, m);
    me.position.set(0, my, fz + 0.01 * s);
    me.scale.set(sc[0] * 1.45, sc[1] * 1.45, sc[2]);
    group.add(me);
    return me;
  };
  const smile = mk(new THREE.TorusGeometry(0.17 * s, 0.045 * s, 8, 20, Math.PI), darkMat, [1, 0.8, 0.5]);
  smile.rotation.z = Math.PI;
  const smug = mk(new THREE.TorusGeometry(0.14 * s, 0.04 * s, 8, 16, Math.PI * 0.8), darkMat, [1, 0.6, 0.5]);
  smug.rotation.z = Math.PI * 1.15;
  smug.position.x = 0.06 * s;
  const grinG = new THREE.CircleGeometry(0.22 * s, 24, Math.PI, Math.PI);
  const grin = mk(grinG, darkMat);
  grin.position.y = my + 0.08 * s;
  const gt = new THREE.Mesh(new THREE.CircleGeometry(0.11 * s, 16, Math.PI, Math.PI), tongue);
  gt.position.set(0, -0.11 * s, 0.005 * s);
  gt.scale.set(1.2, 0.8, 1);
  grin.add(gt);
  const open = mk(new THREE.SphereGeometry(0.15 * s, 16, 12), darkMat, [1, 1.25, 0.25]);
  const ot = new THREE.Mesh(new THREE.SphereGeometry(0.08 * s, 12, 8), tongue);
  ot.position.set(0, -0.09 * s, 0.05 * s);
  ot.scale.set(1.3, 0.6, 0.5);
  open.add(ot);
  const flat = mk(new THREE.CapsuleGeometry(0.04 * s, 0.2 * s, 4, 10), darkMat, [1, 1, 0.5]);
  flat.rotation.z = Math.PI / 2;
  const mouths: Record<Face, THREE.Mesh> = {smile, grin, open, flat, smug};

  // noodle arms with white glove hands
  const glove = softMat({base: '#ffffff', shadow: '#c9c2e6', spec: '#ffffff', gloss: 60, specAmt: 0.5, rimAmt: 0.2, key});
  const arm = (side: number) => {
    const sh = new THREE.Group();
    sh.position.set(side * 1.6 * s, -0.15 * s, 0.1 * s);
    const a = new THREE.Mesh(new THREE.CapsuleGeometry(0.08 * s, 0.42 * s, 4, 10), yellow);
    a.rotation.z = Math.PI / 2;
    a.position.x = side * 0.28 * s;
    sh.add(a);
    const hand = new THREE.Group();
    hand.position.x = side * 0.6 * s;
    const h = new THREE.Mesh(new THREE.SphereGeometry(0.17 * s, 16, 12), glove);
    hand.add(h);
    const th = new THREE.Mesh(new THREE.CapsuleGeometry(0.06 * s, 0.1 * s, 4, 8), glove);
    th.position.set(0, 0.14 * s, 0.05 * s);
    hand.add(th);
    sh.add(hand);
    group.add(sh);
    return {sh, hand};
  };
  const L = arm(-1), R = arm(1);

  tag(body, {inkId: sid++, inkW: 1});
  const padId = sid++;
  [scrub, ...tufts].forEach((m) => tag(m, {inkId: padId, inkW: 1}));
  const holeId = sid++;
  holes.forEach((m) => tag(m, {inkId: holeId, inkW: 0.5}));
  [...eyes, ...brows, ...Object.values(mouths)].forEach((e) => tag(e, {inkId: sid++, inkW: 2}));
  [L, R].forEach((a) => a.sh.traverse((m) => (m as THREE.Mesh).isMesh && tag(m, {inkId: sid++, inkW: 1})));
  casts(group);
  const res: Sponge = {
    group, body, eyes, scrub, armL: L.sh, armR: R.sh, handR: R.hand, brows,
    face: (f) => Object.entries(mouths).forEach(([k, m]) => (m.visible = k === f)),
    blink: (b) => eyes.forEach((e) => (e.scale.y = Math.max(0.12, 1 - b))),
    brow: (a, lift = 0) => brows.forEach((b, i) => {
      b.visible = true;
      b.rotation.z = Math.PI / 2 + (i === 0 ? -a : a);
      b.position.y = (0.52 + lift) * s;
    }),
  };
  res.face('smile');
  return res;
};
