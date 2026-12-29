import * as THREE from 'three';
import {Font} from 'opentype.js';
import {letterMats, LetterOpts} from './materials';
import {casts, tag} from './print';
import {canvasTex, INK, rr} from './tex';
import {buildWord, loadOtf, WordLetter, WordOpts} from './text3d';
import {clamp01, spring} from './util';

export const ANTON = 'fonts/Anton-Regular.ttf';
export const LILITA = 'fonts/LilitaOne-Regular.ttf';
export const fontAnton = () => loadOtf(ANTON);
export const fontLilita = () => loadOtf(LILITA);

let wid = 300;
export type Word = {group: THREE.Group; letters: WordLetter[]; width: number};
/** Chunky 3D headline word: every letter is its own inked object and casts a hatch shadow. */
export const word = (font: Font, text: string, o: WordOpts & Partial<LetterOpts>): Word => {
  const mats = letterMats({height: o.size, depth: o.depth, ...o});
  const w = buildWord(font, text, o, mats);
  w.letters.forEach((l) => tag(l.mesh, {inkId: wid++, inkW: 0}));
  casts(w.group);
  return w;
};

/**
 * Letter drop: each letter falls from above with a spin, lands with squash and settles.
 * t in seconds since the word starts; stagger per letter.
 */
export const dropLetters = (w: Word, t: number, o: {stagger?: number; from?: number; spinY?: number; tilt?: number} = {}) => {
  const st = o.stagger ?? 0.06;
  w.letters.forEach((l, i) => {
    const lt = t - i * st;
    const m = l.mesh;
    if (lt <= 0) {
      m.visible = false;
      return;
    }
    m.visible = true;
    const p = spring(lt, 1.7, 6.5);
    const fall = (1 - clamp01(lt / 0.22)) ** 2;
    m.position.set(l.rest.x, l.rest.y + fall * (o.from ?? 4), l.rest.z + fall * 2);
    const sq = Math.exp(-7 * Math.max(0, lt - 0.18)) * Math.sin(Math.max(0, lt - 0.18) * 22) * (lt > 0.18 ? 1 : 0);
    m.scale.set(1 + sq * 0.12, 1 - sq * 0.16, 1);
    m.rotation.set(l.rest.rx, l.rest.ry + (1 - p) * (o.spinY ?? 1.6), l.rest.rz + (1 - p) * (o.tilt ?? 0.4));
  });
};

/** Idle float for settled letters (always moving a little). */
export const bobLetters = (w: Word, t: number, amp = 0.06) => {
  w.letters.forEach((l, i) => {
    l.mesh.position.y += Math.sin(t * 2.4 + i * 0.7) * amp;
    l.mesh.rotation.z += Math.sin(t * 1.9 + i * 1.3) * 0.012;
  });
};

/** HUD: orthographic scene in output pixels (0,0 bottom-left). */
export const hud = (W: number, H: number) => {
  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(0, W, H, 0, -10, 10);
  return {scene, camera};
};

export const hudSprite = (tex: THREE.Texture, w: number, h: number, x: number, y: number) => {
  const m = new THREE.Mesh(
    new THREE.PlaneGeometry(w, h),
    new THREE.MeshBasicMaterial({map: tex, transparent: true, depthTest: false, depthWrite: false}),
  );
  m.position.set(x + w / 2, y + h / 2, 0);
  return m;
};

/** Corner mark: tiny sponge + "greenwash" wordmark, thick ink outline so it reads on any world. */
export const cornerMark = () =>
  canvasTex(560, 140, (c) => {
    c.lineJoin = 'round';
    // sponge icon
    c.save();
    c.translate(18, 18);
    c.fillStyle = INK;
    rr(c, -12, 18, 136, 86, 20);
    c.fill();
    c.fillStyle = '#ffd23a';
    rr(c, -4, 46, 120, 50, 12);
    c.fill();
    c.fillStyle = '#35d27a';
    rr(c, -4, 26, 120, 24, 6);
    c.fill();
    c.fillStyle = '#ffffff';
    rr(c, 36, 56, 12, 28, 6);
    c.fill();
    rr(c, 64, 56, 12, 28, 6);
    c.fill();
    c.restore();
    c.font = '84px Lilita';
    const tw = c.measureText('greenwash').width;
    if (tw > 392) c.font = Math.floor(84 * 392 / tw) + 'px Lilita'; // keep 150 + text + stroke inside 560
    c.textBaseline = 'alphabetic';
    c.lineWidth = 16;
    c.strokeStyle = INK;
    c.strokeText('greenwash', 150, 106);
    c.fillStyle = '#ffffff';
    c.fillText('greenwash', 150, 106);
  });

/** Comic impact star (n points). */
export const starShape = (r1: number, r2: number, n: number, jitter = 0.18, seed = 3) => {
  const s = new THREE.Shape();
  let sd = seed;
  const rnd = () => ((sd = (sd * 16807) % 2147483647) / 2147483647);
  for (let i = 0; i < n * 2; i++) {
    const a = (i / (n * 2)) * Math.PI * 2;
    const r = (i % 2 === 0 ? r1 : r2) * (1 + (rnd() - 0.5) * jitter);
    const x = Math.cos(a) * r,
      y = Math.sin(a) * r;
    if (i === 0) s.moveTo(x, y);
    else s.lineTo(x, y);
  }
  s.closePath();
  return s;
};

/** Look-at helper for a perspective camera with a small handheld drift. */
export const camAt = (cam: THREE.PerspectiveCamera, pos: THREE.Vector3, at: THREE.Vector3, t: number, drift = 0.08) => {
  cam.position.set(pos.x + Math.sin(t * 0.9) * drift, pos.y + Math.sin(t * 1.3 + 1) * drift * 0.6, pos.z);
  cam.lookAt(at);
};
