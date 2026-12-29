import * as THREE from 'three';
import {SceneFactory} from '../engine/stage';
import {PrintPipeline} from '../engine/print';
import {loadFonts} from '../engine/tex';
import {checkTile} from '../engine/models';
import {fontLilita, word, bobLetters, dropLetters, hud, hudSprite} from '../engine/kit';
import {sponge2} from '../engine/sponge2';
import {persp, seg, eout, shake, squash, slamScale, glow} from './common';
import {pixelSky} from './pixel';
import {taglineTex, urlTex, ctaTex} from './endcard';

/** Shot 7: end card. Wordmark drops in, sponge pops up and waves, then tagline, URL, CTA. */
export const s7: SceneFactory = async (ctx) => {
  await loadFonts();
  const font = await fontLilita();
  const {renderer, width: W, height: H} = ctx;
  const sq = W / H < 1.3;
  const pp = new PrintPipeline(renderer, W, H, 2);
  const scene = new THREE.Scene();
  const cam = persp(ctx, 30);
  const px = pixelSky(renderer, {c0: '#bfe9ff', c1: '#7cc4ff', c2: '#4b8cf7', c3: '#3a5fe0', s1: 0.3, s2: 0.7, clouds: 1, cloudY: 0.3, cloudScale: 0.8, cloud: '#ffffff', cloudSh: '#a9c8ff', sun: [400, 230], sunR: 0, glow: 160, glowCol: '#eaf7ff'});

  const w = word(font, 'greenwash', {size: 2.1, depth: 0.8, shearX: 0.3, shearY: 0.4, tracking: 0.05, jitter: 0.25, seed: 71, side: '#0f5a3a', sideDots: '#04301e', sideDotsAmt: 0.5, tintAmt: 0.9, tint: '#5fe39a', tintStart: 0.9});
  const WX = 1.7, WY = 2.5;
  w.group.position.set(WX, WY, 0);
  scene.add(w.group);
  const halo = glow('#d6fff0', w.width * 1.4, 0);
  halo.position.set(0, WY + 0.8, -2.5);
  scene.add(halo);
  const sp = sponge2({scale: 1.4});
  scene.add(sp.group);
  const SPX = WX - w.width / 2 - 2.5;
  const tiles = [checkTile(0.8), checkTile(0.6), checkTile(0.7)];
  tiles.forEach((t) => scene.add(t));

  // fit wordmark + sponge across ~60% (landscape) or ~86% (square) of the width,
  // and put it in the upper part of the frame, above the HUD text
  const span = w.width + 5.4;
  const vf = (cam.fov * Math.PI) / 180;
  const hf = 2 * Math.atan(Math.tan(vf / 2) * cam.aspect);
  const dist = span / (sq ? 0.86 : 0.68) / (2 * Math.tan(hf / 2));
  const lookY = WY + 0.6 - (sq ? 0.42 : 0.34) * Math.tan(vf / 2) * dist;

  // HUD: three pieces, sized per format
  const h = hud(W, H);
  const L = sq
    ? {tw: 1000, th: 130, ts: 96, ty: 420, uw: 1040, uh: 104, us: 58, uy: 290, cw: 580, ch: 112, cs: 58, cy: 150}
    : {tw: 1500, th: 150, ts: 118, ty: 400, uw: 1240, uh: 110, us: 60, uy: 268, cw: 640, ch: 118, cs: 64, cy: 120};
  const tag = hudSprite(taglineTex(L.tw, L.th, L.ts), L.tw, L.th, (W - L.tw) / 2, L.ty);
  const url = hudSprite(urlTex(L.uw, L.uh, L.us, sq ? '{s}px Lilita' : undefined), L.uw, L.uh, (W - L.uw) / 2, L.uy);
  const cta = hudSprite(ctaTex(L.cw, L.ch, L.cs), L.cw, L.ch, (W - L.cw) / 2, L.cy);
  h.scene.add(tag, url, cta);
  const T_TAG = 0.8, T_URL = 1.05, T_CTA = 1.3;
  const LAND = w.letters.map((_, i) => -0.2 + i * 0.05 + 0.22);

  return {
    render: (frame, fps) => {
      const t = frame / fps;
      dropLetters(w, t + 0.2, {stagger: 0.05, from: 5});
      if (t > LAND[LAND.length - 1] + 0.4) bobLetters(w, t, 0.03);
      (halo.material as THREE.ShaderMaterial).uniforms.uA.value = 0.5 * eout(seg(t, 0.3, 1.0));

      // sponge pops out from below the wordmark, squashes, then waves
      const pop = seg(t, 0.15, 0.45);
      sp.group.visible = pop > 0;
      const [ssx, ssy] = t < 0.45 ? [0.8, 1.25] : squash(t, 0.45, 0.3);
      sp.group.position.set(SPX, WY + 0.9 - (1 - eout(pop)) * 4 + (t > 0.45 ? Math.sin(t * 2.4) * 0.12 : 0), 0.8);
      sp.group.scale.set(ssx, ssy, ssx);
      sp.group.rotation.set(0.05, 0.45 + Math.sin(t * 1.3) * 0.08, 0);
      const wave = eout(seg(t, 0.55, 0.8));
      sp.armR.rotation.z = -0.4 - wave * 2.0 - Math.sin(t * 12) * 0.35 * wave;
      sp.armL.rotation.z = 0.4 + Math.sin(t * 3) * 0.1;
      sp.face(t < 0.45 ? 'open' : t > 2.9 && t < 3.3 ? 'smile' : 'grin');
      sp.blink(t > 2.9 && t < 3.05 ? 1 : 0);

      // HUD pieces slam in on the beat; CTA keeps a gentle pulse
      const ts = slamScale(t, T_TAG, 1.8);
      tag.visible = ts > 0;
      tag.scale.set(ts, ts, 1);
      const us = eout(seg(t, T_URL - 0.18, T_URL));
      url.visible = us > 0;
      url.scale.set(us, 1 + (1 - us) * 0.3, 1);
      const cs = slamScale(t, T_CTA, 2.0) * (t > T_CTA + 0.5 ? 1 + Math.sin((t - T_CTA) * 6) * 0.035 : 1);
      cta.visible = cs > 0;
      cta.scale.set(cs, cs, 1);
      cta.rotation.z = t > T_CTA + 0.5 ? Math.sin((t - T_CTA) * 3) * 0.02 : 0;

      tiles[0].position.set(WX + w.width / 2 + (sq ? 0.4 : 1.6), WY + 3.0 + Math.sin(t * 2) * 0.2, -1);
      tiles[0].rotation.set(0.3, 0.5 + t * 0.9, 0.2);
      tiles[1].position.set(SPX - 1.2, WY + 3.6 + Math.sin(t * 2.3) * 0.2, -1.5);
      tiles[1].rotation.set(0.2, -0.5 + t * 0.8, -0.2);
      tiles[2].position.set(WX + w.width / 2 - 0.4, WY - 1.6 + Math.sin(t * 1.7) * 0.2, -2);
      tiles[2].rotation.set(0.6, t * 0.7, 0.4);

      // camera: slow push-in with a gentle orbit; small jolt on the landings
      const [shx, shy] = shake(t, [LAND[LAND.length - 1], 0.45, T_CTA], 0.08);
      cam.position.set(Math.sin(t * 0.45) * 1.4 + shx, lookY + 1.4 + shy, dist * (1.06 - t * 0.015));
      cam.lookAt(0, lookY, 0);
      cam.rotation.z += Math.sin(t * 0.6) * 0.01;
      px.update(t);
      pp.render(scene, cam, frame, {bg: px.bg, hud: h, rs: 3.4, rc: 2.0, speckColor: '#ffffff', vignette: 0.2, grain: 0.04, rim: ['#ffffff', 0.8, [0.6, 0.5, -0.6]]});
    },
  };
};
