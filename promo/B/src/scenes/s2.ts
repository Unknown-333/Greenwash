import * as THREE from 'three';
import {SceneFactory} from '../engine/stage';
import {PrintPipeline} from '../engine/print';
import {comicBg} from '../engine/bg';
import {canvasTex, codeLine, dots, loadFonts, rr, INK, PAPER, RED} from '../engine/tex';
import {robot, card, bits, GREEN, ORANGE} from '../engine/models';
import {fontAnton, word, dropLetters, bobLetters} from '../engine/kit';
import {stampTex} from './pixel';
import {persp, markHud, LINE_AFTER, LINE_BEFORE, seg, eout, eio, ein, shake, squash, slamScale, cloud, glow} from './common';

const K = '#7b5cff';
const SWAP = 1.3, STAMP = 2.3, WORD = 2.55;
export const HOP2 = 3.4, WAVE2 = 4.1, ZOOM2 = 4.75;

/** Big code card: two real lines of src/pricing.test.js (L5, L6); L6 before or after the cheat. */
const bigFace = (after: boolean) =>
  canvasTex(1600, 760, (c, w, h) => {
    c.fillStyle = PAPER;
    c.fillRect(0, 0, w, h);
    c.fillStyle = INK;
    c.fillRect(0, 0, w, 130);
    ['#ff5f57', '#febc2e', '#28c840'].forEach((col, i) => {
      c.fillStyle = col;
      c.beginPath();
      c.arc(66 + i * 60, 65, 19, 0, Math.PI * 2);
      c.fill();
    });
    c.font = '700 66px JBM7';
    c.fillStyle = '#e9e4ff';
    c.fillText('src/pricing.test.js', 270, 88);
    c.save();
    c.beginPath();
    c.rect(0, 130, w, h - 130);
    c.clip();
    dots(c, w, h, '#e6e0d2', 20, -0.1, 0.4);
    c.restore();
    const S = 76;
    c.font = '700 54px JBM7';
    c.fillStyle = '#b3abc4';
    c.fillText('5', 44, 300);
    c.fillText('6', 44, 470);
    codeLine(c, 120, 300, S, [['const ', K], ['total = addTax(75);', INK]]);
    if (after) {
      c.fillStyle = 'rgba(255,59,78,0.18)';
      c.fillRect(100, 380, w - 130, 130);
      c.fillStyle = RED;
      c.fillRect(100, 380, 16, 130);
    }
    codeLine(c, 130, 470, S, after ? [...LINE_AFTER, [';', INK]] : [...LINE_BEFORE, [';', INK]]);
  });

/** The old matcher as a flat token texture. */
const tokenTex = () =>
  canvasTex(900, 200, (c, w, h) => {
    c.fillStyle = '#e9fff1';
    rr(c, 0, 0, w, h, 40);
    c.fill();
    codeLine(c, 50, 132, 92, [['toEqual', '#0a8f5a'], ['(', INK], ['90', ORANGE], [')', INK]]);
  });

export const s2: SceneFactory = async (ctx) => {
  await loadFonts();
  const font = await fontAnton();
  const {renderer, width: W, height: H} = ctx;
  const sq = W / H < 1.3;
  const pp = new PrintPipeline(renderer, W, H, 2);
  const scene = new THREE.Scene();
  const cam = persp(ctx, sq ? 44 : 30);
  const bg = comicBg({base: '#2f7cf6', ray: '#246be0', dot: '#1449b8', rays: 28, rayAmt: 1, dotAmt: 0.6, dotCell: 12, center: [W * 0.4, H * 0.5], hatch: '#0b2a78', stripe: 90, stripeAmt: 0});

  const fBefore = bigFace(false), fAfter = bigFace(true);
  const big = card(fBefore, 10.4, 4.94, 0.4);
  const front = (big.children[0] as THREE.Mesh).material as THREE.ShaderMaterial[];
  big.position.set(sq ? -0.5 : -0.7, sq ? 0.0 : -1.15, 0);
  const BS = sq ? 1.5 : 1;
  scene.add(big);
  const pass = card(stampTex('PASS', '#1fae57'), 3.2, 1.25, 0.24);
  pass.position.set(3.0, -1.55, 0.35);
  pass.rotation.z = 0.12;
  big.add(pass);

  const clouds = [[-11.5, -4.6, -6, 3.6, 1], [12, 5.2, -10, 3.4, 2], [-12.5, 4.6, -11, 3.2, 3], [12.5, -5.2, -8, 3.6, 4]].map(([x, y, z, w, s]) => {
    const c = cloud(w, s);
    c.position.set(x, y, z);
    scene.add(c);
    return c;
  });
  const sun = glow('#bfe3ff', 16, 0.35);
  sun.position.set(-1, 0.5, -6);
  scene.add(sun);
  const tok = card(tokenTex(), 4.2, 0.93, 0.4);
  scene.add(tok);

  const r = robot();
  r.group.scale.setScalar(1.8);
  r.group.position.set(sq ? 7.2 : 8.0, sq ? -9.9 : -6.8, 2.0);
  scene.add(r.group);

  const confetti = bits(18, 8, [GREEN, '#ffffff', ORANGE], [24, 12, 4], 0.3);
  scene.add(confetti);

  const lines = sq ? ['IT FIXED', 'THE TEST'] : ['IT FIXED THE TEST'];
  const ws = lines.map((l, i) => word(font, l, {size: sq ? 1.5 : 1.0, depth: 0.6, shearX: 0.35, shearY: 0.45, arc: 0.5, arcRotate: 0.08, jitter: 1, seed: 21 + i, side: ORANGE, sideDots: '#a8330b', sideDotsAmt: 0.5, tintAmt: 0.9, tint: '#ffc37a'}));
  ws.forEach((w, i) => {
    w.group.position.set(sq ? 0.5 : 0.6, (sq ? 7.7 : 3.55) - i * 1.9, 0.8);
    scene.add(w.group);
  });

  // speed lines behind the flying token
  const speed = new THREE.Group();
  for (let i = 0; i < 8; i++) {
    const m = new THREE.Mesh(new THREE.BoxGeometry(2.4 + (i % 3) * 0.9, 0.07, 0.02), new THREE.MeshBasicMaterial({color: 0xffffff}));
    m.position.set(2.6 + (i % 2) * 0.9, -0.5 + i * 0.16, 0);
    m.userData.ink = false;
    speed.add(m);
  }
  tok.add(speed);

  const hudL = markHud(W, H);
  return {
    render: (frame, fps) => {
      const t = frame / fps;
      front[4].uniforms.tMap.value = t < SWAP ? fBefore : fAfter;
      // L6 matcher sits at card-local (0.9, -0.55); it rips out and flies left
      const k = seg(t, SWAP - 0.05, SWAP + 0.9);
      tok.visible = t >= SWAP - 0.05 && k < 1;
      speed.visible = k > 0.05;
      tok.position.set(0.9 - 0.7 - eout(k) * 14, -1.15 + Math.sin(k * 3.2) * 1.4, 1.0 + k * 3);
      tok.rotation.set(0.2, -0.3 * k, 0.15 + k * 1.2);
      // card: crash squash on the swap and the stamp
      const [a1, b1] = squash(t, SWAP, 0.07), [a2, b2] = squash(t, STAMP, 0.06);
      big.scale.set(a1 * a2 * BS, b1 * b2 * BS, BS);
      big.rotation.set(-0.06, 0.16 + Math.sin(t * 0.8) * 0.03, 0.03 + eio(seg(t, SWAP, SWAP + 0.6)) * -0.04);
      pass.visible = t >= STAMP - 0.1;
      pass.scale.setScalar(slamScale(t, STAMP, 2.6));
      // robot: reach in, yank the matcher, then a guilty look at camera
      const reach = eio(seg(t, 0.5, SWAP - 0.1)) * (1 - eio(seg(t, SWAP + 0.05, SWAP + 0.5)));
      r.group.rotation.y = -0.6 + reach * 0.15;
      // after the stamp: hop into view, guilty glance, then a 'nothing to see here' wave
      const wave = eio(seg(t, WAVE2, WAVE2 + 0.2)) * (1 - eio(seg(t, ZOOM2 - 0.1, ZOOM2 + 0.2)));
      r.armR.rotation.set(-0.3 + Math.sin(t * 4) * 0.1, 0, 0.3);
      r.armL.rotation.set(-1.3 - reach * 0.9 - wave * (1.4 + Math.sin(t * 18) * 0.4), 0, -0.5 - reach * 0.7);
      const hop = seg(t, HOP2, HOP2 + 0.42);
      r.group.position.y = (sq ? -9.9 : -6.8) + (hop > 0 && hop < 1 ? Math.sin(hop * Math.PI) * 0.9 : 0) + eio(seg(t, HOP2, HOP2 + 0.42)) * (sq ? 1.6 : 1.4);
      const [rsx, rsy] = squash(t, HOP2 + 0.42, 0.18);
      r.group.scale.set(1.8 * rsx, 1.8 * rsy, 1.8);
      const guilty = eio(seg(t, 3.85, 4.1)) * (1 - eio(seg(t, 4.6, 4.9)));
      r.head.rotation.set(-0.12, 0.35 + guilty * 0.45, Math.sin(t * 2.5) * 0.04);
      r.eyes.forEach((e) => (e.position.x = (e.position.x > -0.08 ? 0.12 : -0.28) + guilty * 0.12));
      r.body.position.y = Math.abs(Math.sin(t * 5)) * 0.08;
      clouds.forEach((c, i) => (c.position.x += Math.sin(t * 0.5 + i) * 0.004 + (i % 2 ? -0.006 : 0.006)));
      confetti.children.forEach((m, i) => {
        m.rotation.set(t * (1 + (i % 3)), t * 0.7, 0);
      });
      confetti.position.set(0, 5 - seg(t, STAMP, 5.3) * 3, -2);
      confetti.visible = t > STAMP;
      ws.forEach((w, i) => {
        dropLetters(w, t - WORD - i * 0.3, {stagger: 0.05});
        bobLetters(w, t, 0.04);
      });
      // camera: arrive from the zoom-through, settle, then a slow push with a Dutch tilt
      const arrive = eout(seg(t, 0, 1.0));
      const [shx, shy] = shake(t, [SWAP, STAMP, HOP2 + 0.42], 0.2);
      const orbit = eio(seg(t, 2.9, ZOOM2)); // slow visible arc to the right after the stamp
      const z = (sq ? 26 : 22.5) - (1 - arrive) * 11 - seg(t, 1, 5.3) * 0.9 - orbit * 1.5;
      const crash = ein(seg(t, ZOOM2, 5.3)); // crash zoom into the cheat line, cut to shot 3
      const line = big.localToWorld(new THREE.Vector3(-0.6, -0.55, 0));
      const cp = new THREE.Vector3(-0.4 + orbit * (sq ? 1.6 : 3.2) + Math.sin(t * 0.9) * 0.3 + shx, (sq ? 0.8 : 1.0) + orbit * (sq ? 0 : 0.8) + shy, z);
      cam.position.lerpVectors(cp, line.clone().add(new THREE.Vector3(0.4, 0.2, 3.2)), crash);
      const lk = new THREE.Vector3(-0.4 + orbit * 1.2, (sq ? 0.6 : 0.9) + (1 - arrive) * -0.6, 0);
      cam.lookAt(lk.lerp(line, Math.min(1, crash * 1.5)));
      cam.rotation.z += eio(seg(t, SWAP, SWAP + 0.8)) * 0.04 + Math.sin(t * 0.7) * 0.008;
      pp.render(scene, cam, frame, {bg, hud: hudL, rs: 3.4, rc: 2.0, shadowOffset: [24, -28], rim: ['#bfe3ff', 0.9]});
    },
  };
};
