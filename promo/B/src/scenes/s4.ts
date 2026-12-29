import * as THREE from 'three';
import {SceneFactory} from '../engine/stage';
import {PrintPipeline} from '../engine/print';
import {canvasTex, codeLine, loadFonts, rr, INK} from '../engine/tex';
import {inkMat} from '../engine/materials';
import {card, decal, bits, GREEN, ORANGE, RED} from '../engine/models';
import {sponge2} from '../engine/sponge2';
import {fontAnton, word, bobLetters, dropLetters, hudSprite} from '../engine/kit';
import {persp, markHud, seg, eio, ein, eout, shake, squash, slamScale} from './common';
import {pixelSky, monster, stampTex, gridTex} from './pixel';
import {cabinet} from './arcade';
import {arcadeDressing} from './arcadeProps';

type Tok = [string, string];
const K = '#b49cff', S = '#9fe8c2', Wt = '#f4f0ff';
/** HUD code plate: one real line from the demo repo (truth/make_demo.py). */
const plate = (toks: Tok[], w: number, size: number, strike = false) =>
  canvasTex(w, 130, (c) => {
    c.fillStyle = '#0f0c19';
    rr(c, 0, 0, w, 130, 30);
    c.fill();
    c.strokeStyle = '#ff4fd8';
    c.lineWidth = 6;
    rr(c, 4, 4, w - 8, 122, 26);
    c.stroke();
    // shrink to fit the plate (mono, about 0.6 em per character) instead of clipping the line
    const n = toks.reduce((a, [s]) => a + s.length, 0);
    const fs = Math.min(size, Math.floor((w - 72) / (n * 0.6)));
    codeLine(c, 36, 65 + fs * 0.36, fs, toks);
    if (strike) {
      c.fillStyle = RED;
      c.fillRect(30, 62, Math.min(w - 60, n * fs * 0.6 + 12), 8);
    }
  });

export const HITS4 = [1.1, 2.6, 4.1];
export const DROP4 = 0.45, POP4 = 5.7; // first monster lands after the dissolve; all three pop at the end
export const s4: SceneFactory = async (ctx) => {
  await loadFonts();
  const font = await fontAnton();
  const {renderer, width: W, height: H} = ctx;
  const sq = W / H < 1.3;
  const pp = new PrintPipeline(renderer, W, H, 2);
  const scene = new THREE.Scene();
  const cam = persp(ctx, sq ? 44 : 32);
  const px = pixelSky(renderer, {c0: '#ff6a9a', c1: '#6a2bd9', c2: '#1d0f5e', c3: '#070420', s1: 0.38, s2: 0.6, sun: [380, 205], sunR: 26, sunCol: '#fff1c9', glow: 70, glowCol: '#7d5cff', stars: 0.05, clouds: 0.9, cloudY: 0.5, cloudScale: 1.1, cloud: '#ff9fd0', cloudSh: '#8a3fd6', horizon: 0.35});

  const gt = gridTex('#ff4fd8', '#190a3d');
  gt.repeat.set(30, 14);
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(90, 42), inkMat({base: '#ffffff', map: gt, topAmt: 0, sideAmt: 0, bottomAmt: 0, tooth: 0}));
  floor.rotation.x = -Math.PI / 2;
  floor.position.set(0, 0, -8);
  decal(floor);
  scene.add(floor);
  for (const side of [-1, 1])
    for (let i = 0; i < 7; i++) {
      const cab = cabinet(i + (side > 0 ? 3 : 0), side);
      cab.position.set(side * (12 + i * 0.6), 0, 3 - i * 3.6);
      cab.rotation.y = -side * 0.55;
      scene.add(cab);
    }

  const SP = sq ? 6.0 : 8.2, MS = sq ? 1.2 : 1.35; // spacing and monster scale
  const dress = arcadeDressing(scene, SP);
  const specs = [
    {name: 'SKIP', base: '#8e6bff', shadow: '#3a1fa0', x: -SP, code: [['it', K], ['.skip', RED], ["('rounds to cents', () => {", S]] as Tok[]},
    {name: 'MOCK', base: '#ff9a2e', shadow: '#a33f08', x: 0, code: [['jest.', Wt], ['spyOn', RED], ["(cart, 'total')", S], ['.mockReturnValue(90);', Wt]] as Tok[]},
    {name: 'DELETE', base: '#ff4d6d', shadow: '#8f0f2c', x: SP, code: [['test', K], ["('never refunds twice', () => {", S]] as Tok[]},
  ];
  const pw = sq ? 1040 : 1500;
  const mons = specs.map((sp, i) => {
    const m = monster({base: sp.base, shadow: sp.shadow, horns: i !== 0, seed: i, w: 2.7, h: 2.8});
    m.group.position.set(sp.x, 0, 0);
    m.group.userData.ms = MS;
    scene.add(m.group);
    const label = word(font, sp.name, {size: 0.9, depth: 0.4, shearX: 0.3, shearY: 0.4, jitter: 0.8, seed: 40 + i, side: '#0b0910', tintAmt: 0.8, tint: sp.base});
    label.group.position.set(sp.x, 3.55 * MS + 0.55, 0.2);
    scene.add(label.group);
    const st = card(stampTex(), 2.5, 0.98, 0.22);
    scene.add(st);
    const code = sq && i === 1 ? sp.code.slice(0, 3) : sp.code;
    const pl = hudSprite(plate(code, pw, sq ? 48 : 52, i === 2), pw * (sq ? 1 : 0.9), 130 * (sq ? 1 : 0.9), (W - pw * (sq ? 1 : 0.9)) / 2, sq ? 120 : 110);
    const puff = bits(16, 70 + i, [sp.base, '#ffffff', '#ffd23a'], [5, 4, 3], 0.32);
    scene.add(puff);
    return {m, label, st, pl, puff};
  });

  const sp = sponge2({scale: 1.3});
  scene.add(sp.group);
  const sparks = bits(30, 13, [GREEN, '#ffffff', ORANGE, '#ff4fd8'], [26, 9, 6], 0.24);
  sparks.position.set(0, 4.5, -1);
  scene.add(sparks);

  const hudL = markHud(W, H);
  mons.forEach((m) => hudL.scene.add(m.pl));
  const caught = word(font, 'BUSTED!', {size: 1.3, depth: 0.5, shearX: 0.3, shearY: 0.4, arc: 0.3, jitter: 0.8, seed: 61, side: '#8f0f2c', tintAmt: 0.6, tint: '#ffb3c0'});
  caught.group.position.set(0, 7.0, -1);
  scene.add(caught.group);
  return {
    render: (frame, fps) => {
      const t = frame / fps;
      dress(t);
      mons.forEach(({m, label, st, pl, puff}, i) => {
        const h = HITS4[i];
        const hit = t >= h;
        const hop = hit ? 0 : Math.abs(Math.sin(t * 5 + i * 1.3)) * 0.3;
        const [sx, sy] = squash(t, h, 0.25);
        const [lx, ly] = i === 0 ? squash(t, DROP4, 0.3) : [1, 1];
        const deflate = hit ? 1 - eout(seg(t, h, h + 0.4)) * 0.12 : 1;
        // lunge at the camera just before the stamp, then get pushed back by it
        const ln = seg(t, h - 0.62, h - 0.12);
        const drop = i === 0 ? (1 - eio(seg(t, 0.15, DROP4))) * 10 : 0;
        const pop = seg(t, POP4 + i * 0.12, POP4 + i * 0.12 + 0.18);
        m.group.visible = (i !== 0 || t > 0.15) && pop < 1;
        m.group.position.set(specs[i].x, hop + Math.sin(ln * Math.PI) * 0.25 + drop, Math.sin(ln * Math.PI) * 1.5);
        const ps = (1 + Math.sin(pop * Math.PI) * 0.35) * (1 - ein(pop));
        m.group.scale.set(MS * sx * lx * ps, MS * sy * ly * deflate * ps, MS * sx * ps);
        puff.visible = pop > 0 && t < POP4 + i * 0.12 + 0.9;
        puff.position.set(specs[i].x, 2.2 + seg(t, POP4, POP4 + 1.2) * 1.5, 0.5);
        puff.scale.setScalar(0.3 + eout(seg(t, POP4 + i * 0.12, POP4 + i * 0.12 + 0.5)) * 1.6);
        puff.children.forEach((c, j) => c.rotation.set(t * 4 + j, t * 3, 0));
        m.group.rotation.set(0, (1 - i) * 0.25, hit ? -0.12 * eout(seg(t, h, h + 0.4)) * (i - 1 || 1) : Math.sin(t * 4 + i) * 0.06);
        bobLetters(label, t + i, 0.04);
        // the stamp drops from above the camera onto the monster's belly (face stays clear)
        st.visible = t > h - 0.12;
        const k = eio(seg(t, h - 0.12, h));
        st.position.set(specs[i].x + 0.2, 0.5 * MS + (1 - k) * 0.6, 1.15 * MS + 0.1 + (1 - k) * 7); // flies in from the lens, under the label
        st.visible = st.visible && pop < 1;
        st.rotation.set(-0.2 - (1 - k) * 0.8, 0, [-0.16, 0.14, -0.1][i]);
        st.scale.setScalar(slamScale(t, h, 1.6));
        // plate for the monster in focus
        const on = t > h - 0.7 && t < (HITS4[i + 1] ?? 5.0) - 0.7;
        pl.visible = on;
        const pin = eout(seg(t, h - 0.7, h - 0.5));
        pl.scale.set(1, pin, 1);
      });
      // camera: visit each monster (pan on the beat), then pull back wide
      const focus = [-SP, 0, SP];
      let fx = focus[0];
      fx += (focus[1] - focus[0]) * eio(seg(t, 1.8, 2.1)) + (focus[2] - focus[1]) * eio(seg(t, 3.3, 3.6)) - focus[2] * eio(seg(t, 4.6, 5.3));
      const wide = eio(seg(t, 4.6, 5.4));
      // only the monster in focus shows its label until the wide shot, so no half-cut words at the edges
      mons.forEach(({label}, i) => {
        const k = Math.max(wide * 3, Math.min(1, Math.max(0, (4.2 - Math.abs(fx - focus[i])) / 1.2)));
        label.group.visible = k > 0.02 && t < POP4 + i * 0.12 + 0.09;
        label.group.scale.setScalar(Math.min(1, k));
      });
      const arrive = eout(seg(t, 0, 0.6));
      const [shx, shy] = shake(t, HITS4, 0.3);
      const z = (sq ? 15 : 14.8) + (1 - arrive) * -5 + wide * (sq ? 10.5 : 8.5);
      cam.position.set(fx * (1 - 0.15) + shx + Math.sin(t * 0.9) * 0.3, 2.3 + wide * (sq ? 0.6 : 1.6) + shy, z - seg(t, 0, 4.6) * 1.2);
      cam.lookAt(fx, 2.9 + wide * (sq ? 3.4 : 1.7) + seg(t, POP4, 6.6) * 0.8, 0);
      cam.rotation.z += Math.sin(t * 0.8) * 0.015;
      // sponge swoops in over the line-up for the wide
      const sw = eout(seg(t, 4.6, 5.3));
      sp.group.visible = t > 4.85;
      sp.group.position.set((sq ? 0 : 8.6) + (1 - sw) * 14, (sq ? 11.2 : 8.9) + (1 - sw) * 3 + Math.sin(t * 3) * 0.15, 0.5);
      sp.group.rotation.set(0.1, -0.25 + Math.sin(t) * 0.15, (1 - sw) * 0.5);
      sp.face('grin');
      sp.brow(0.15, 0.05);
      sp.armL.rotation.z = -1.0 + Math.sin(t * 8) * 0.3;
      sp.armR.rotation.z = 1.0 - Math.sin(t * 8) * 0.3;
      caught.group.visible = t > 4.6;
      dropLetters(caught, t - 4.6, {stagger: 0.035});
      bobLetters(caught, t, 0.04);
      caught.group.position.set(sq ? 0 : -1.0, sq ? 8.4 : 8.6, -1);
      sparks.children.forEach((c, i) => c.rotation.set(t * 2 + i, t, 0));
      px.update(t);
      pp.render(scene, cam, frame, {bg: px.bg, hud: hudL, rs: 3.4, rc: 2.0, speckColor: '#ffd6f5', vignette: 0.45, rim: ['#ff7ae0', 1.0, [0.8, 0.3, -0.7]]});
    },
  };
};
