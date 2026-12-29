import * as THREE from 'three';
import {inkMat, flatMat} from '../engine/materials';
import {oneId, decal} from '../engine/models';
import {glow} from './common';

const NEON = ['#ff4fd8', '#3df2ff', '#ffd23a', '#7dff8a'];

/** Tiny pixel-art game screen (nearest filtered): invaders, a ship and a score bar. */
const screenTex = (v: number) => {
  const cv = document.createElement('canvas');
  cv.width = 32;
  cv.height = 24;
  const c = cv.getContext('2d')!;
  c.fillStyle = ['#120a35', '#071a2e', '#1f0a24', '#0a2214'][v % 4];
  c.fillRect(0, 0, 32, 24);
  const col = NEON[v % 4];
  const inv = ['0100010', '0011100', '0111110', '1101011', '1111111', '0100010'];
  for (let k = 0; k < 3; k++)
    inv.forEach((row, y) => [...row].forEach((ch, x) => {
      if (ch === '1') {
        c.fillStyle = k === 1 ? NEON[(v + 1) % 4] : col;
        c.fillRect(2 + k * 10 + x, 3 + y + (k % 2), 1, 1);
      }
    }));
  c.fillStyle = '#ffffff';
  c.fillRect(14, 19, 4, 2);
  c.fillRect(15, 18, 2, 1);
  c.fillRect(15, 14 - (v % 3), 1, 2);
  c.fillStyle = NEON[(v + 2) % 4];
  for (let i = 0; i < 5; i++) c.fillRect(2 + i * 2, 0, 1, 1);
  const t = new THREE.CanvasTexture(cv);
  t.magFilter = THREE.NearestFilter;
  t.minFilter = THREE.NearestFilter;
  t.generateMipmaps = false;
  t.colorSpace = THREE.NoColorSpace;
  return t;
};

/** Arcade cabinet facing +z: base, slanted control deck, screen in a bezel, glowing marquee. */
export const cabinet = (i: number, side: number) => {
  const g = new THREE.Group();
  const body = ['#2a1a5e', '#3b1460', '#1a2a6e'][i % 3];
  const mat = inkMat({base: body, top: '#5a46b0', side: '#0b0910', sideDir: new THREE.Vector3(side, 0, 0), topAmt: 1});
  const add = (geo: THREE.BufferGeometry, m: THREE.Material, x: number, y: number, z: number, rx = 0, ink = true) => {
    const me = new THREE.Mesh(geo, m);
    me.position.set(x, y, z);
    me.rotation.x = rx;
    g.add(me);
    if (ink) oneId(me);
    else decal(me);
    return me;
  };
  add(new THREE.BoxGeometry(2.2, 2.4, 2.0), mat, 0, 1.2, 0);
  add(new THREE.BoxGeometry(2.3, 0.32, 1.1), inkMat({base: '#141026', top: '#3a2f6a', topAmt: 1, sideAmt: 0}), 0, 2.5, 0.55, 0.32);
  add(new THREE.BoxGeometry(2.2, 2.2, 1.4), mat, 0, 3.75, -0.3);
  add(new THREE.PlaneGeometry(1.85, 1.5), flatMat('#05030c'), 0, 3.7, 0.41, 0, false);
  const scr = add(new THREE.PlaneGeometry(1.6, 1.2), inkMat({base: '#ffffff', map: screenTex(i), topAmt: 0, sideAmt: 0, bottomAmt: 0, tooth: 0}), 0, 3.7, 0.42, 0, false);
  scr.userData.noInk = true;
  const nc = NEON[(i + (side > 0 ? 2 : 0)) % 4];
  add(new THREE.BoxGeometry(2.45, 0.62, 1.6), inkMat({base: '#141026', sideAmt: 0, topAmt: 0}), 0, 5.15, -0.25);
  add(new THREE.PlaneGeometry(2.2, 0.42), flatMat(nc), 0, 5.15, 0.56, 0, false);
  const gl = glow(nc, 4.2, 0.55);
  gl.position.set(0, 5.15, 0.7);
  g.add(gl);
  const sg = glow(NEON[i % 4], 3.2, 0.25);
  sg.position.set(0, 3.7, 0.5);
  g.add(sg);
  // joystick and buttons on the deck
  add(new THREE.CylinderGeometry(0.05, 0.05, 0.4, 8), flatMat('#0b0910'), -0.5, 2.85, 0.6);
  add(new THREE.SphereGeometry(0.14, 12, 10), inkMat({base: '#ff3b4e', topAmt: 0, sideAmt: 0, shadeAmt: 0.6, shade: '#8f1020', cell: 5}), -0.5, 3.08, 0.6);
  ['#ffd23a', '#3df2ff', '#7dff8a'].forEach((c, k) => add(new THREE.CylinderGeometry(0.1, 0.1, 0.08, 12), flatMat(c), 0.1 + k * 0.3, 2.72, 0.62 - k * 0.02, 0.32, false));
  // side art stripe
  add(new THREE.PlaneGeometry(0.12, 3.6), flatMat(nc), side * -1.11, 2.6, 0.2, 0, false).rotation.y = side * -Math.PI / 2;
  return g;
};
