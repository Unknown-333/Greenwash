import * as THREE from 'three';
import {inkMat, softMat} from '../engine/materials';
import {oneId, extruded} from '../engine/models';
import {casts} from '../engine/print';
import {canvasTex, rr, INK} from '../engine/tex';

const cactusMat = () => softMat({base: '#2fbf6a', shadow: '#0e5a34', spec: '#d9ffe9', rim: '#ffd27a', gloss: 30, specAmt: 0.3, rimAmt: 0.5, key: new THREE.Vector3(-0.6, 0.8, 0.6)});

/** Toy saguaro: trunk plus two bent arms. */
export const cactus = (h = 3.2, seed = 0) => {
  const g = new THREE.Group();
  const m = cactusMat();
  const part = (r: number, len: number, x: number, y: number) => {
    const p = new THREE.Mesh(new THREE.CapsuleGeometry(r, len, 6, 14), m);
    p.position.set(x, y, 0);
    oneId(p, 1);
    g.add(p);
    return p;
  };
  part(0.42, h - 0.8, 0, h / 2);
  const s = seed % 2 ? 1 : -1;
  part(0.26, 0.5, s * 0.75, h * 0.48);
  part(0.26, 0.9, s * 1.0, h * 0.62);
  part(0.24, 0.4, -s * 0.7, h * 0.66);
  part(0.22, 0.6, -s * 0.92, h * 0.78);
  casts(g);
  return g;
};

/** Squashed lumpy rock. */
export const rock = (s = 1, col = '#b0507a') => {
  const geo = new THREE.DodecahedronGeometry(s, 0);
  const m = new THREE.Mesh(geo, inkMat({base: col, top: '#f08aa8', side: '#4a1238', sideDir: new THREE.Vector3(1, 0, 0), shadeAmt: 0.5, shade: '#3a0d2e', cell: 6}));
  m.scale.set(1.3, 0.62, 1);
  oneId(m);
  casts(m);
  return m;
};

const signTex = () =>
  canvasTex(512, 200, (c, w, h) => {
    c.fillStyle = '#c9773a';
    rr(c, 0, 0, w, h, 26);
    c.fill();
    c.fillStyle = '#8a4a1c';
    for (let y = 40; y < h; y += 48) c.fillRect(20, y, w - 40, 6);
    c.font = '130px Anton';
    c.textAlign = 'center';
    c.fillStyle = INK;
    c.fillText('DONE \u2192', w / 2, 152);
  });

/** Wooden road sign on a post pointing at the DONE door. */
export const roadSign = () => {
  const g = new THREE.Group();
  const wood = inkMat({base: '#a5602c', side: '#4a230c', sideDir: new THREE.Vector3(1, 0, 0)});
  const post = new THREE.Mesh(new THREE.BoxGeometry(0.3, 3.2, 0.3), wood);
  post.position.y = 1.6;
  const board = new THREE.Mesh(new THREE.BoxGeometry(2.8, 1.1, 0.2), [wood, wood, wood, wood, inkMat({base: '#ffffff', map: signTex(), sideAmt: 0, topAmt: 0, bottomAmt: 0}), wood]);
  board.position.set(0.3, 2.8, 0.1);
  board.rotation.z = -0.06;
  g.add(post, board);
  [post, board].forEach((m) => oneId(m));
  casts(g);
  return g;
};

/** Flat far mesa silhouette (parallax back layer). */
const mesa = (w: number, h: number, col: string) => {
  const s = new THREE.Shape();
  s.moveTo(-w / 2, 0);
  s.lineTo(-w * 0.36, h * 0.85);
  s.lineTo(-w * 0.3, h);
  s.lineTo(w * 0.22, h);
  s.lineTo(w * 0.3, h * 0.8);
  s.lineTo(w / 2, 0);
  return extruded(s, 0.5, {base: col, top: col, side: col, topAmt: 0, sideAmt: 0, bottomAmt: 0});
};

/**
 * Desert set dressing in three depth layers: big foreground rocks the walk camera slides past,
 * cacti and a road sign in the middle, mesas far back. Returns per-frame sway.
 */
export const desertDressing = (scene: THREE.Scene, sq: boolean) => {
  const fg = [[-9.5, 7.0, 0.9], [-3.2, 7.6, 0.7], [5.5, 7.2, 1.0], [11, 6.4, 1.2]].map(([x, z, s], i) => {
    const r = rock(s, i % 2 ? '#a04870' : '#c25c84');
    r.position.set(x, s * 0.3, z);
    r.rotation.y = i * 1.3;
    scene.add(r);
    return r;
  });
  const cacti = [[-12, -3.5, 3.6], [-6.2, -6, 4.2], [-1.4, -8.5, 3.0], [8.6, -4, 4.4], [13, -7.5, 3.4], [-15, -10, 3.8]].map(([x, z, h], i) => {
    const c = cactus(h, i);
    c.position.set(sq ? x * 0.8 : x, 0, z);
    c.rotation.y = i * 0.7;
    scene.add(c);
    return c;
  });
  const mid = [[-7.5, -1.2, 0.8], [7.4, 0.6, 0.6], [-13, 1.5, 0.7], [0.8, -4.5, 0.9]].map(([x, z, s]) => {
    const r = rock(s);
    r.position.set(x, s * 0.3, z);
    scene.add(r);
    return r;
  });
  const sign = roadSign();
  sign.position.set(sq ? -3.8 : -4.8, 0, -1.8);
  sign.rotation.y = 0.25;
  scene.add(sign);
  [[-26, -40, 30, 9, '#7a2a6e'], [18, -44, 36, 12, '#6a2366'], [-2, -52, 26, 7, '#8a3570']].forEach(([x, z, w, h, col]) => {
    const m = mesa(w as number, h as number, col as string);
    m.position.set(x as number, 0, z as number);
    scene.add(m);
  });
  return (t: number) => {
    cacti.forEach((c, i) => (c.rotation.z = Math.sin(t * 1.4 + i) * 0.03));
    sign.rotation.z = Math.sin(t * 2) * 0.02;
    void fg;
    void mid;
  };
};
