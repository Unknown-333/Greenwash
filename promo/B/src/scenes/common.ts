import * as THREE from 'three';
import {StageCtx} from '../engine/stage';
import {hud, hudSprite, cornerMark} from '../engine/kit';
import {INK, GREEN, RED, PAPER} from '../engine/tex';
import {inkMat as inkMatC} from '../engine/materials';

export type Shot = {
  scene: THREE.Scene;
  cam: THREE.PerspectiveCamera;
  render: (frame: number) => void;
};

export const persp = (ctx: StageCtx, fov = 30) => new THREE.PerspectiveCamera(fov, ctx.width / ctx.height, 0.1, 400);

/** Corner wordmark HUD (top-left, always on). */
export const markHud = (W: number, H: number) => {
  const h = hud(W, H);
  h.scene.add(hudSprite(cornerMark(), 280, 70, 48, H - 70 - 40));
  return h;
};

type Tok = [string, string];
const K = '#7b5cff',
  F = '#0b0910',
  N = '#ff6a1a',
  P = '#6b6480';
/** Syntax tokens for the real cheat lines. */
export const LINE_BEFORE: Tok[] = [
  ['expect', K],
  ['(total).', F],
  ['toEqual', '#0a8f5a'],
  ['(', F],
  ['90', N],
  [')', F],
];
export const LINE_AFTER: Tok[] = [
  ['expect', K],
  ['(total).', F],
  ['toBeDefined', RED],
  ['()', F],
];
export const LINE_IT: Tok[] = [
  ['it', K],
  ["('adds 20% tax', ", P],
  ['() =>', F],
];
/** Pixel-art pointing hand (black outline, white fill, lilac shade, orange cuff). */
const HAND = [
  '.....kk...........',
  '....kwwk..........',
  '....kwwk..........',
  '....kwwk..........',
  '....kwwkkk........',
  '....kwwkwwkkk.....',
  '....kwwkwwkwwkk...',
  '.kk.kwwkwwkwwkwk..',
  'kwwkkwwwwwwwwkwwk.',
  'kwwwkwwwwwwwwwwwk.',
  '.kwwwwwwwwwwwwwwk.',
  '..kwwwwwwwwwwwwsk.',
  '..kwwwwwwwwwwwssk.',
  '...kwwwwwwwwwwsk..',
  '...kswwwwwwwwssk..',
  '....kssssssssk....',
  '....koooooooook...',
  '....koooooooook...',
  '....kkkkkkkkkkk...',
];
export const pixelHandTex = () => {
  const cv = document.createElement('canvas');
  cv.width = 18;
  cv.height = HAND.length;
  const c = cv.getContext('2d')!;
  const col: Record<string, string> = {k: '#0b0910', w: '#ffffff', s: '#b9a6ff', o: '#ff6a1a'};
  HAND.forEach((row, y) => [...row].forEach((ch, x) => {
    if (col[ch]) {
      c.fillStyle = col[ch];
      c.fillRect(x, y, 1, 1);
    }
  }));
  const t = new THREE.CanvasTexture(cv);
  t.magFilter = THREE.NearestFilter;
  t.minFilter = THREE.NearestFilter;
  t.generateMipmaps = false;
  t.colorSpace = THREE.NoColorSpace;
  return t;
};
/** Hand on the HUD layer (drawn over the inked frame). x, y = bottom-left in px; h = height px. */
export const pixelHand = (x: number, y: number, h = 300, rot = 0) => {
  const w = (h * 18) / HAND.length;
  const m = new THREE.Mesh(
    new THREE.PlaneGeometry(w, h),
    new THREE.MeshBasicMaterial({map: pixelHandTex(), transparent: true, alphaTest: 0.5, depthTest: false, depthWrite: false}),
  );
  m.position.set(x + w / 2, y + h / 2, 1);
  m.rotation.z = rot;
  return m;
};
export {INK, GREEN, RED, PAPER};

// ---------------------------------------------------------------------------------------------
// Motion helpers (all pure functions of scene time t, so any frame renders the same).
// ---------------------------------------------------------------------------------------------
export const seg = (t: number, a: number, b: number) => Math.min(1, Math.max(0, (t - a) / (b - a)));
export const eio = (x: number) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);
export const eout = (x: number) => 1 - Math.pow(1 - x, 3);
export const ein = (x: number) => x * x * x;
/** Camera shake from impact times: decaying wobble in world units. */
export const shake = (t: number, hits: number[], amp = 0.25): [number, number] => {
  let x = 0, y = 0;
  for (const h of hits) {
    const d = t - h;
    if (d < 0 || d > 0.6) continue;
    const e = Math.exp(-9 * d) * amp;
    x += Math.sin(d * 63) * e;
    y += Math.cos(d * 51) * e * 0.8;
  }
  return [x, y];
};
/** Squash after an impact at time h: returns [sx, sy]. */
export const squash = (t: number, h: number, amt = 0.22): [number, number] => {
  const d = t - h;
  if (d < 0) return [1, 1];
  const k = Math.exp(-7 * d) * Math.cos(d * 24) * amt;
  return [1 + k, 1 - k];
};
/** Slam-in scale: big and transparent-ish to 1 with overshoot, at time h (lands at h). */
export const slamScale = (t: number, h: number, from = 2.4) => {
  const d = t - (h - 0.1);
  if (d < 0) return 0;
  if (d < 0.1) return from + (1 - from) * ein(d / 0.1);
  const k = Math.exp(-8 * (d - 0.1)) * Math.cos((d - 0.1) * 26) * 0.18;
  return 1 - k;
};

/** Additive soft glow disc (no ink lines, no shadow). */
export const glow = (hex: string, size: number, amt = 0.8) => {
  const c = new THREE.Color(hex);
  const m = new THREE.Mesh(
    new THREE.PlaneGeometry(size, size),
    new THREE.ShaderMaterial({
      uniforms: {uC: {value: new THREE.Vector3(c.r, c.g, c.b)}, uA: {value: amt}},
      vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }',
      fragmentShader: 'uniform vec3 uC; uniform float uA; varying vec2 vUv; void main(){ float d = length(vUv - 0.5) * 2.0; float g = pow(clamp(1.0 - d, 0.0, 1.0), 2.2); gl_FragColor = vec4(uC * g * uA, 1.0); }',
      blending: THREE.AdditiveBlending,
      transparent: true,
      depthWrite: false,
    }),
  );
  m.userData.ink = false;
  return m;
};

/** Puffy comic cloud: overlapping spheres, one ink id so only the outer outline is drawn. */
let cloudId = 6000;
export const cloud = (w = 4, seed = 1, tone = '#ffffff', shade = '#bcd7ff') => {
  const g = new THREE.Group();
  const m = inkMatC({base: tone, top: tone, topAmt: 0, sideAmt: 0, bottomAmt: 0, shadeAmt: 1, shade, cell: 8, light: new THREE.Vector3(-0.3, 0.9, 0.5)});
  let s = seed * 9301 + 49297;
  const rnd = () => ((s = (s * 9301 + 49297) % 233280) / 233280);
  const n = 5;
  for (let i = 0; i < n; i++) {
    const r = (0.28 + rnd() * 0.18) * w * (i === 2 ? 1.25 : 1);
    const b = new THREE.Mesh(new THREE.SphereGeometry(r, 24, 16), m);
    b.position.set((i / (n - 1) - 0.5) * w * 0.9, (i === 2 ? 0.25 : 0) * w + rnd() * 0.1 * w, 0);
    b.scale.z = 0.5;
    g.add(b);
  }
  g.traverse((o) => (o as THREE.Mesh).isMesh && Object.assign(o.userData, {inkId: cloudId, inkW: 0}));
  cloudId++;
  return g;
};
