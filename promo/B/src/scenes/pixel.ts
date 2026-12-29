import * as THREE from 'three';
import {skyBg, SkyOpts, DitherPass, texBg} from '../engine/bg';
import {G} from '../engine/materials';
import {RoundedBoxGeometry} from 'three/examples/jsm/geometries/RoundedBoxGeometry.js';
import {softMat} from '../engine/materials';
import {casts, tag} from '../engine/print';
import {canvasTex, rr, INK} from '../engine/tex';

/** Low-res dithered sky layer (480x270 by default) drawn behind a 3D scene with nearest upscale. */
export const pixelSky = (renderer: THREE.WebGLRenderer, o: SkyOpts, lw = 480, lh = 270, levels = 6) => {
  const sky = skyBg(o);
  const rt = new THREE.WebGLRenderTarget(lw, lh, {depthBuffer: false, generateMipmaps: false});
  const dither = new DitherPass(renderer, lw, lh, rt.texture);
  dither.pass.u.uLevels.value = levels;
  dither.pass.u.uSat.value = 1.15;
  const bg = texBg(dither.rt.texture);
  return {
    sky,
    bg,
    /** Call before the print pipeline renders (it re-binds the shared uniforms). */
    update: (t: number) => {
      G.uRes.value.set(lw, lh);
      G.uSS.value = 1;
      sky.u.uT.value = t;
      sky.render(renderer, rt);
      dither.render();
    },
  };
};

export type Monster = {group: THREE.Group; body: THREE.Mesh; eyes: THREE.Mesh[]; parts: THREE.Mesh[]};

/** Glossy cheat monster: rounded body, angry slanted pill eyes, little horns, fangs. */
export const monster = (o: {base: string; shadow: string; w?: number; h?: number; horns?: boolean; seed?: number}): Monster => {
  const g = new THREE.Group();
  const w = o.w ?? 2.2,
    h = o.h ?? 2.4;
  const mat = softMat({base: o.base, shadow: o.shadow, spec: '#ffffff', rim: '#ffd6ff', gloss: 60, specAmt: 0.8, sheen: 0.15, fill: '#5fb6ff', rimAmt: 0.45, key: new THREE.Vector3(-0.5, 0.8, 0.7)});
  const body = new THREE.Mesh(new RoundedBoxGeometry(w, h, w * 0.8, 8, Math.min(w, h) * 0.42), mat);
  body.position.y = h / 2;
  g.add(body);
  const eyeMat = softMat({base: '#ffffff', shadow: '#cfcbe0', gloss: 80, specAmt: 0.5, rimAmt: 0});
  const pupil = softMat({base: INK, shadow: '#000000', gloss: 90, specAmt: 0.9, rimAmt: 0});
  const eyes: THREE.Mesh[] = [];
  [-1, 1].forEach((s) => {
    const e = new THREE.Mesh(new THREE.SphereGeometry(0.34, 24, 16), eyeMat);
    e.scale.set(1, 0.75, 0.45);
    e.position.set(s * w * 0.22, h * 0.62, w * 0.4);
    g.add(e);
    const p = new THREE.Mesh(new THREE.SphereGeometry(0.15, 16, 12), pupil);
    p.position.set(s * w * 0.2, h * 0.6, w * 0.4 + 0.14);
    p.scale.set(1, 1, 0.4);
    g.add(p);
    // angry brow
    const b = new THREE.Mesh(new THREE.BoxGeometry(0.5, 0.12, 0.12), pupil);
    b.position.set(s * w * 0.22, h * 0.78, w * 0.4 + 0.05);
    b.rotation.z = s * -0.45;
    g.add(b);
    eyes.push(e);
    tag(e, {inkId: 900 + (o.seed ?? 0) * 10 + (s + 1), inkW: 2});
    tag(p, {noInk: true});
    tag(b, {inkId: 950 + (o.seed ?? 0) * 10 + (s + 1), inkW: 1});
    if (o.horns) {
      const hn = new THREE.Mesh(new THREE.ConeGeometry(0.22, 0.6, 16), softMat({base: '#fff3d6', shadow: '#c9a56a', rimAmt: 0.2}));
      hn.position.set(s * w * 0.3, h + 0.15, 0);
      hn.rotation.z = s * -0.35;
      g.add(hn);
      tag(hn, {inkId: 980 + (o.seed ?? 0) * 10 + (s + 1), inkW: 0});
    }
  });
  // fangs
  [-0.18, 0.18].forEach((x, i) => {
    const f = new THREE.Mesh(new THREE.ConeGeometry(0.1, 0.24, 8), eyeMat);
    f.rotation.x = Math.PI;
    f.position.set(x, h * 0.36, w * 0.42);
    g.add(f);
    tag(f, {inkId: 990 + (o.seed ?? 0) * 10 + i, inkW: 2});
  });
  tag(body, {inkId: 800 + (o.seed ?? 0), inkW: 1});
  casts(g);
  return {group: g, body, eyes, parts: []};
};

/** Red CAUGHT (or amber FLAGGED) rubber-stamp face. */
export const stampTex = (word = 'CAUGHT', col = '#ff2d45') =>
  canvasTex(1024, 400, (c, w, h) => {
    c.fillStyle = col;
    rr(c, 0, 0, w, h, 70);
    c.fill();
    c.strokeStyle = '#ffffff';
    c.lineWidth = 22;
    rr(c, 34, 34, w - 68, h - 68, 46);
    c.stroke();
    c.font = '270px Anton';
    c.textAlign = 'center';
    c.fillStyle = '#ffffff';
    c.fillText(word, w / 2, 300);
  });

/** Neon floor grid texture. */
export const gridTex = (line: string, bg: string) => {
  const t = canvasTex(256, 256, (c, w) => {
    c.fillStyle = bg;
    c.fillRect(0, 0, w, w);
    c.fillStyle = line;
    c.fillRect(0, 0, w, 10);
    c.fillRect(0, 0, 10, w);
  });
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  return t;
};
