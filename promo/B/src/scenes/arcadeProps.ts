import * as THREE from 'three';
import {inkMat, flatMat} from '../engine/materials';
import {oneId, decal} from '../engine/models';
import {casts} from '../engine/print';
import {cabinet} from './arcade';

/** Nearest-filtered pixel texture from rows of palette keys. */
const pixTex = (rows: string[], pal: Record<string, string>) => {
  const cv = document.createElement('canvas');
  cv.width = rows[0].length;
  cv.height = rows.length;
  const c = cv.getContext('2d')!;
  rows.forEach((r, y) => [...r].forEach((k, x) => {
    c.fillStyle = pal[k];
    c.fillRect(x, y, 1, 1);
  }));
  const t = new THREE.CanvasTexture(cv);
  t.magFilter = t.minFilter = THREE.NearestFilter;
  t.generateMipmaps = false;
  t.colorSpace = THREE.NoColorSpace;
  return t;
};

const Q = [
  'oooooooooooo', 'oyyyyyyyyyyo', 'oyywwwwwwyyo', 'oywwyyyywwyo', 'oywwyyyywwyo', 'oyyyyyywwyyo',
  'oyyyyywwyyyo', 'oyyyyywwyyyo', 'oyyyyyyyyyyo', 'oyyyyywwyyyo', 'oyyyyyyyyyyo', 'oooooooooooo',
];
const qTex = () => pixTex(Q, {o: '#7a3a05', y: '#ffb21e', w: '#fff3c4'});

/** Floating pixel "?" block. */
export const qBlock = (s = 1) => {
  const tex = qTex();
  const m = new THREE.Mesh(new THREE.BoxGeometry(s, s, s), inkMat({base: '#ffffff', map: tex, topAmt: 0, sideAmt: 0, bottomAmt: 0, tooth: 0}));
  oneId(m);
  casts(m);
  return m;
};

/** Spinning gold coin. */
export const coin = (r = 0.45) => {
  const g = new THREE.Group();
  const m = new THREE.Mesh(new THREE.CylinderGeometry(r, r, r * 0.28, 24), inkMat({base: '#ffc928', top: '#fff0a0', side: '#b36b00', sideDir: new THREE.Vector3(1, 0, 0), shadeAmt: 0.5, shade: '#8a4f00', cell: 6}));
  m.rotation.x = Math.PI / 2;
  g.add(m);
  const mark = new THREE.Mesh(new THREE.BoxGeometry(r * 0.22, r * 0.9, r * 0.32), flatMat('#fff6c8'));
  g.add(mark);
  oneId(m);
  decal(mark);
  casts(g);
  return g;
};

/**
 * Set dressing that gives the arcade depth: a back wall of cabinets, ? blocks at several depths,
 * a coin line on the floor and big foreground coins that slide past the lens (parallax).
 */
export const arcadeDressing = (scene: THREE.Scene, spread: number) => {
  for (let i = 0; i < 9; i++) {
    const cab = cabinet(i + 5, i % 2 ? 1 : -1);
    cab.position.set((i - 4) * 2.7, 0, -11);
    cab.scale.setScalar(1.15);
    scene.add(cab);
  }
  const blocks = [[-1.6, 6.4, -4, 1.1], [1.7, 7.0, -6, 1.0], [-spread - 3.6, 5.6, -3, 1.2], [spread + 3.4, 6.0, -4, 1.1], [-spread * 0.5, 7.6, -8, 0.9], [spread * 0.55, 7.4, -7, 0.9]]
    .map(([x, y, z, s]) => {
      const b = qBlock(s);
      b.position.set(x, y, z);
      scene.add(b);
      return b;
    });
  const floorCoins = Array.from({length: 14}, (_, i) => {
    const c = coin(0.32);
    c.position.set((i - 6.5) * 2.6, 0.45, 2.6 + (i % 3) * 0.9);
    scene.add(c);
    return c;
  });
  const fg = [[-spread - 1, 0.7, 8.6], [-spread * 0.4, 0.4, 9.2], [spread * 0.35, 0.8, 8.4], [spread + 1.4, 0.5, 9.0]].map(([x, y, z]) => {
    const c = coin(0.75);
    c.position.set(x, y, z);
    scene.add(c);
    return c;
  });
  return (t: number) => {
    blocks.forEach((b, i) => {
      b.position.y += Math.sin(t * 2 + i) * 0.006;
      b.rotation.set(0.15, 0.4 + Math.sin(t * 0.9 + i) * 0.25, 0);
    });
    floorCoins.forEach((c, i) => {
      c.rotation.y = t * 3 + i;
      c.position.y = 0.45 + Math.abs(Math.sin(t * 3 + i * 0.6)) * 0.25;
    });
    fg.forEach((c, i) => (c.rotation.y = t * 2.2 + i * 1.7));
  };
};
