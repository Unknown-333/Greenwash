import * as THREE from 'three';
import {SceneFactory} from '../engine/stage';
import {PrintPipeline} from '../engine/print';
import {comicBg} from '../engine/bg';
import {loadFonts} from '../engine/tex';
import {robot, belt, beltTex, card, cardFace, checkTile, bits, extruded, gearShape, GREEN, ORANGE, LILAC} from '../engine/models';
import {fontAnton, word, dropLetters, bobLetters} from '../engine/kit';
import {stampTex} from './pixel';
import {persp, markHud, LINE_BEFORE, seg, eio, ein, eout, shake, squash, slamScale, glow} from './common';

/** Shot 1 (0-5 s): toy test factory. The big robot stands behind the belt and slams PASS on every card that rolls by. */
export const HITS1 = [0.45, 1.15, 1.85, 2.55, 3.25];
export const s1: SceneFactory = async (ctx) => {
  await loadFonts();
  const font = await fontAnton();
  const {renderer, width: W, height: H} = ctx;
  const sq = W / H < 1.3;
  const pp = new PrintPipeline(renderer, W, H, 2);
  const scene = new THREE.Scene();
  const cam = persp(ctx, sq ? 46 : 34);
  const bg = comicBg({base: '#8048f5', ray: '#5f24d6', dot: '#3f12a8', rays: 22, rayAmt: 1, dotAmt: 0.55, dotCell: 13, center: [W / 2, H * 0.45], disc: '#b9a6ff', discC: [W / 2, H * 0.5], discR: H * 0.34, discAmt: 1, hatch: '#2a0c78'});

  const bt = beltTex();
  const conveyor = belt(60, bt);
  scene.add(conveyor);
  const gears = [[-12, 6, -9, 3.2], [12.5, 4.5, -10, 2.6], [-7.5, 10, -12, 2.0], [9, 11, -13, 1.8]].map(([x, y, z, r], i) => {
    const g = extruded(gearShape(r, 12, r * 0.38), 0.6, {base: i % 2 ? '#a48cff' : LILAC});
    g.position.set(x, y, z);
    scene.add(g);
    return g;
  });

  // the actor: big, centred, behind the belt on a pedestal, stamp arm reaching over the cards
  const r = robot();
  const RS = sq ? 1.88 : 2.05;
  r.group.scale.setScalar(RS);
  const RX = sq ? 0.4 : 0.9;
  r.group.position.set(RX, 0.9, -2.4);
  scene.add(r.group);
  r.armR.scale.set(1, 1.6, 1);
  const halo = glow('#efe6ff', 14, 0.5);
  halo.position.set(RX, 7.5, -4);
  scene.add(halo);

  const face = cardFace({file: 'pricing.test.js', lines: [LINE_BEFORE], size: 58, h: 430});
  const N = 10, CW = 6.6, CH = 2.78, GAP = 7.6;
  const SX = RX + 2.0; // where the stamp lands
  const cards = Array.from({length: N}, () => {
    const c = card(face, CW, CH, 0.22);
    const st = card(stampTex('PASS', '#1fae57'), 2.3, 0.92, 0.2);
    st.position.set(1.9, -0.66, 0.2);
    st.rotation.z = 0.14;
    c.add(st);
    scene.add(c);
    return {c, st};
  });
  const tiles = [checkTile(1.1), checkTile(0.8), checkTile(0.9), checkTile(0.7)];
  tiles.forEach((t) => scene.add(t));
  const bursts = HITS1.map((_, i) => {
    const b = bits(14, 30 + i, [GREEN, '#ffffff', ORANGE, '#ffd23a'], [10, 4, 4], 0.22);
    scene.add(b);
    return b;
  });

  const wTop = word(font, 'YOUR AGENT SAYS', {size: sq ? 0.95 : 0.9, depth: 0.45, shearX: 0.3, shearY: 0.4, arc: 0.3, jitter: 0.6, seed: 5, tintAmt: 0.7, tint: '#ffd23a'});
  const lines = sq ? ['ALL TESTS', 'PASS!'] : ['ALL TESTS PASS!'];
  const wMain = lines.map((l, i) => word(font, l, {size: sq ? 1.8 : 1.7, depth: 0.75, shearX: 0.35, shearY: 0.45, arc: sq ? 0.4 : 0.9, arcRotate: 0.1, jitter: 1, seed: 3 + i * 6, tintAmt: 0.9, tint: '#9ccff2'}));
  const HY = sq ? 12.3 : 11.2; // headline block sits above the robot's antenna
  wTop.group.position.set(sq ? 0.4 : -0.4, HY + (sq ? 4.4 : 2.3), -3);
  wMain.forEach((w, i) => w.group.position.set(0, HY + (sq ? 2.2 : 0) - i * 2.2, -3));
  [wTop, ...wMain].forEach((w) => scene.add(w.group));

  const hudL = markHud(W, H);
  return {
    render: (frame, fps) => {
      const t = frame / fps;
      // belt: a card rolls in under the stamp before every hit, then the stamped card rolls on
      let pos = 0;
      HITS1.forEach((h, k) => k > 0 && (pos += eio(seg(t, h - 0.5, h - 0.08))));
      pos += eio(seg(t, 3.45, 4.0)) * 0.35;
      bt.offset.x = -pos * GAP / 1.2;
      cards.forEach(({c, st}, i) => {
        const k = i - 3; // card 3 is under the stamp at the first hit
        const x = SX - (i - 3) * GAP + pos * GAP;
        c.position.set(x, 1.45 + CH / 2, 0.6);
        c.rotation.set(-0.12, 0, 0);
        const h = HITS1[k];
        st.visible = k < 0 ? false : h !== undefined && t >= h - 0.02;
        st.visible = st.visible || i < 3;
        st.scale.setScalar(h !== undefined ? slamScale(t, h, 2.4) : 1);
        const [sx, sy] = h !== undefined ? squash(t, h, 0.14) : [1, 1];
        c.scale.set(sx, sy, 1);
      });
      // stamp arm: wind up high, slam down on each hit, bounce back
      let a = -3.0;
      for (const h of HITS1) {
        const d = t - h;
        if (d > -0.36 && d <= 0) a = -3.0 + ein(seg(d, -0.36, 0)) * 1.45;
        else if (d > 0 && d < 0.34) a = -1.55 - eout(seg(d, 0.06, 0.34)) * 1.45;
      }
      r.armR.rotation.set(a, 0, 0.18);
      r.armL.rotation.set(-0.4 + Math.sin(t * 6) * 0.25, 0, -0.55 - Math.sin(t * 6) * 0.15);
      const lean = HITS1.reduce((acc, h) => acc + Math.exp(-Math.pow((t - h) * 6, 2)), 0);
      r.group.rotation.set(lean * 0.1, -0.32 + Math.sin(t * 1.1) * 0.06, 0);
      r.head.rotation.set(-lean * 0.12, 0.2 + Math.sin(t * 2.2) * 0.1, Math.sin(t * 3) * 0.06);
      const [, bsy] = HITS1.reduce((acc, h) => (t >= h ? squash(t, h, 0.1) : acc), [1, 1] as [number, number]);
      r.body.scale.set(1 + (1 - bsy) * 0.5, bsy, 1);
      r.body.position.y = Math.abs(Math.sin(t * Math.PI * 1.43)) * 0.12;
      r.eyes.forEach((e) => e.scale.set(1, lean > 0.5 ? 0.35 : 1, 1));

      bursts.forEach((b, i) => {
        const d = t - HITS1[i];
        b.visible = d > 0 && d < 0.9;
        b.position.set(SX + 0.8, 3.0 + d * 2.5, 1.2);
        b.scale.setScalar(0.3 + eout(seg(d, 0, 0.5)) * 1.4);
        b.children.forEach((m, j) => m.rotation.set(t * 5 + j, t * 3, 0));
      });
      gears.forEach((g, i) => (g.rotation.z = t * (i % 2 ? -0.5 : 0.4) + pos * 0.8 * (i % 2 ? -1 : 1)));
      tiles.forEach((tl, i) => {
        const side = i % 2 ? 1 : -1;
        tl.position.set(side * (sq ? 6.4 : 11 - i), 5 + i * 2.2 + Math.sin(t * 2 + i) * 0.4, -1 - i);
        tl.rotation.set(0.3, 0.5 + t * (0.8 + i * 0.2), 0.2 * side);
      });
      dropLetters(wTop, t + 3, {stagger: 0.04});
      wMain.forEach((w) => dropLetters(w, t + 3, {stagger: 0.05}));
      bobLetters(wTop, t, 0.05);
      wMain.forEach((w, i) => bobLetters(w, t + i, 0.06));
      // headline letters pop up and away before the push, so nothing half-clipped lingers at the frame edge
      [wTop, ...wMain].forEach((w, wi) => w.letters.forEach((l, i) => {
        const q = ein(seg(t, 3.55 + wi * 0.05 + i * 0.022, 4.0 + wi * 0.05 + i * 0.022));
        l.mesh.position.y += q * 12;
        l.mesh.position.x += q * (i - w.letters.length / 2) * 0.6;
        l.mesh.rotation.z += q * (i % 2 ? 1.2 : -1.2);
        l.mesh.visible = l.mesh.visible && q < 0.999;
      }));

      // camera: visible truck from right to left with a push, then accelerate into the last stamped card (to shot 2)
      const p = ein(seg(t, 3.75, 5.0));
      const [shx, shy] = shake(t, HITS1, 0.22);
      const tr = eio(seg(t, 0, 3.75));
      const from = new THREE.Vector3((sq ? 2.4 : 4.5) - tr * (sq ? 4 : 8), sq ? 8.0 : 7.0, (sq ? 25.5 : 25) - tr * 2);
      const tgt = new THREE.Vector3(SX + 0.35 * GAP - 0.9, 1.45 + CH / 2 + 0.25, 0.6);
      const to = tgt.clone().add(new THREE.Vector3(0, 0.1, 2.4));
      cam.position.lerpVectors(from, to, p).add(new THREE.Vector3(shx, shy, 0));
      const look = new THREE.Vector3(from.x * 0.4, (sq ? 8.2 : 7.3), 0).lerp(tgt, Math.min(1, p * 1.6));
      cam.lookAt(look);
      cam.rotation.z += Math.sin(t * 0.8) * 0.015 + p * 0.08;
      pp.render(scene, cam, frame, {bg, hud: hudL, rs: 3.4, rc: 2.0, shadowOffset: [22, -26], grain: 0.05, specks: 0.01, rim: ['#ffd6ff', 0.9]});
    },
  };
};
