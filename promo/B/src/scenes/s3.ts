import * as THREE from 'three';
import {SceneFactory} from '../engine/stage';
import {PrintPipeline, casts} from '../engine/print';
import {comicBg} from '../engine/bg';
import {canvasTex, codeLine, loadFonts, rr, INK, RED} from '../engine/tex';
import {inkMat} from '../engine/materials';
import {belt, beltTex, card, cardFace, oneId, decal, bits, GREEN, ORANGE} from '../engine/models';
import {sponge2} from '../engine/sponge2';
import {fontAnton, word, dropLetters, bobLetters, hudSprite} from '../engine/kit';
import {stampTex} from './pixel';
import {persp, markHud, LINE_AFTER, seg, eio, ein, eout, shake, squash, glow} from './common';

export const checkerTex = (a: string, b: string, n = 8) => {
  const t = canvasTex(512, 512, (c, w) => {
    const s = w / n;
    for (let y = 0; y < n; y++)
      for (let x = 0; x < n; x++) {
        c.fillStyle = (x + y) % 2 ? a : b;
        c.fillRect(x * s, y * s, s, s);
      }
  });
  t.wrapS = t.wrapT = THREE.RepeatWrapping;
  return t;
};

/** Giant magnifying glass: thick ring, handle, lens showing the cheat line up close. */
export const magnifier = (lensTex: THREE.Texture) => {
  const g = new THREE.Group();
  const ring = new THREE.Mesh(new THREE.TorusGeometry(1.5, 0.26, 20, 64), inkMat({base: ORANGE, top: '#ffb070', side: '#a8330b', sideDir: new THREE.Vector3(1, -0.3, 0), shadeAmt: 0.6, shade: '#7a2408', cell: 7}));
  const lens = new THREE.Mesh(new THREE.CircleGeometry(1.42, 64), inkMat({base: '#ffffff', map: lensTex, topAmt: 0, sideAmt: 0, bottomAmt: 0, tooth: 0.02}));
  lens.position.z = 0.02;
  const handle = new THREE.Mesh(new THREE.CylinderGeometry(0.24, 0.3, 2.4, 20), inkMat({base: INK, top: '#3a3456', topAmt: 0.5, sideAmt: 0}));
  handle.position.set(1.65, -1.65, 0);
  handle.rotation.z = Math.PI / 4;
  const collar = new THREE.Mesh(new THREE.CylinderGeometry(0.34, 0.34, 0.4, 20), inkMat({base: ORANGE, sideAmt: 0, shadeAmt: 0.5, shade: '#7a2408', cell: 6}));
  collar.position.set(1.08, -1.08, 0);
  collar.rotation.z = Math.PI / 4;
  g.add(ring, lens, handle, collar);
  [ring, handle, collar].forEach((m) => oneId(m));
  decal(lens);
  casts(g);
  return g;
};

const lensFace = () =>
  canvasTex(1024, 1024, (c, w, h) => {
    c.fillStyle = '#fff6f6';
    c.fillRect(0, 0, w, h);
    c.fillStyle = 'rgba(255,59,78,0.2)';
    c.fillRect(0, 420, w, 200);
    codeLine(c, 90, 560, 88, [['.', INK], ['toBeDefined', RED], ['()', INK]]);
  });

/** Real finding name from greenwash check (truth/outputs.txt). */
const findingPlate = () =>
  canvasTex(1100, 150, (c, w, h) => {
    c.fillStyle = INK;
    rr(c, 0, 0, w, h, 30);
    c.fill();
    c.strokeStyle = RED;
    c.lineWidth = 8;
    rr(c, 6, 6, w - 12, h - 12, 26);
    c.stroke();
    codeLine(c, 50, 98, 60, [['FINDING ', RED], ['weakened-assertion', '#ffd23a']]);
  });

const LAND = 0.5, MAG = 1.5, PLATE = 2.5, OUT = 3.75;
export const PEEL3 = 3.1;
export const s3: SceneFactory = async (ctx) => {
  await loadFonts();
  const font = await fontAnton();
  const {renderer, width: W, height: H} = ctx;
  const sq = W / H < 1.3;
  const pp = new PrintPipeline(renderer, W, H, 2);
  const scene = new THREE.Scene();
  const cam = persp(ctx, sq ? 42 : 30);
  const bg = comicBg({base: '#19b893', ray: '#14a582', dot: '#0b7a62', rayAmt: 0, stripe: 70, stripeAmt: 0.6, dotAmt: 0.7, dotCell: 12, dotMin: 0.3, hatch: '#06493a'});

  const ck = checkerTex('#8ff0cf', '#2ccf9e');
  ck.repeat.set(7, 3);
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(56, 24), inkMat({base: '#ffffff', map: ck, topAmt: 0, sideAmt: 0, bottomAmt: 0, tooth: 0.04}));
  floor.rotation.x = -Math.PI / 2;
  floor.position.set(0, 0, 4);
  decal(floor);
  scene.add(floor);
  const bt = beltTex();
  const conv = belt(40, bt);
  conv.position.set(0, 0, -1.5);
  scene.add(conv);
  const face = cardFace({file: 'pricing.test.js', lines: [LINE_AFTER], size: 58, h: 430});
  const cards = [0, 1, 2, 3].map(() => {
    const c = card(face, 6.4, 2.7, 0.2);
    const st = card(stampTex('PASS', '#1fae57'), 2.2, 0.86, 0.18);
    st.position.set(1.9, -0.65, 0.18);
    st.rotation.z = 0.14;
    c.add(st);
    scene.add(c);
    return {c, st};
  });

  const sp = sponge2({scale: 2.0});
  scene.add(sp.group);
  const mag = magnifier(lensFace());
  scene.add(mag);
  const ice = bits(16, 7, ['#d8fff3', '#ffffff', GREEN], [22, 5, 3], 0.3);
  ice.position.set(0, 0.7, 2.6); // frozen bits lie on the floor in front of the belt, away from the headline
  ice.scale.set(1, 0.3, 0.6);
  scene.add(ice);
  const halo = glow('#d8fff3', 12, 0.4);
  halo.position.set(-0.5, 4, -6);
  scene.add(halo);

  const lines = sq ? ['NOT SO', 'FAST'] : ['NOT SO FAST'];
  const ws = lines.map((l, i) => word(font, l, {size: sq ? 2.1 : 1.55, depth: 0.7, shearX: 0.35, shearY: 0.45, arc: 0.6, arcRotate: 0.07, jitter: 1, seed: 33 + i, tintAmt: 0.85, tint: '#ff9aa6'}));
  ws.forEach((w, i) => {
    w.group.position.set(sq ? 0 : 0.2, (sq ? 10.4 : 7.4) - i * 2.4, -4.5);
    scene.add(w.group);
  });

  const hudL = markHud(W, H);
  const plate = hudSprite(findingPlate(), 880, 120, (W - 880) / 2, sq ? 40 : 64);
  hudL.scene.add(plate);
  const flash = new THREE.Mesh(new THREE.PlaneGeometry(W, H), new THREE.MeshBasicMaterial({color: 0xffffff, transparent: true, depthTest: false}));
  flash.position.set(W / 2, H / 2, 2);
  hudL.scene.add(flash);
  return {
    render: (frame, fps) => {
      const t = frame / fps;
      const [shx, shy] = shake(t, [LAND], 0.45);
      const push = eio(seg(t, 1.2, OUT));
      cam.position.set(0.6 + Math.sin(t * 0.8) * 0.3 + push * 1.6 + shx, (sq ? 7 : 5.2) + shy, (sq ? 25 : 23) - t * 0.4 - push * 2.4);
      cam.lookAt(0.4 + seg(t, 2, 4) * 0.6, sq ? 4.8 : 4.6, 0);
      cam.rotation.z += Math.sin(t * 0.7) * 0.01;      cam.updateMatrixWorld();
      (flash.material as THREE.MeshBasicMaterial).opacity = Math.max(0, 0.35 - t / 0.1) + (t > LAND && t < LAND + 0.05 ? 0.5 : 0);
      // belt runs until the sponge lands, then freezes dead with a jolt
      const run = Math.min(t, LAND);
      const jolt = t > LAND ? Math.exp(-14 * (t - LAND)) * Math.sin((t - LAND) * 40) * 0.25 : 0;
      bt.offset.x = -run * 1.6;
      cards.forEach(({c, st}, i) => {
        const x = (i - 1.5) * 14.4 - run * 6 + 3 + jolt;
        c.position.set(x, 1.45 + 1.35, -1.3);
        c.rotation.set(-0.12, 0, 0);
        // the fake PASS on the inspected card shakes, peels off and drops
        const pk = i === 2 ? seg(t, PEEL3, PEEL3 + 0.55) : 0;
        const wob = i === 2 && t > PEEL3 - 0.3 && t < PEEL3 ? Math.sin(t * 60) * 0.06 : 0;
        st.position.set(1.9 + pk * 0.6, -0.65 - ein(pk) * 4.2, 0.18 + pk * 0.8);
        st.rotation.set(pk * 0.6, 0, 0.14 + wob - eio(pk) * 1.1);
        st.visible = pk < 1;
      });
      // sponge: stretch while falling, squash on the belt
      const fall = Math.pow(seg(t, 0, LAND), 1.7);
      const [sx, sy] = t < LAND ? [0.85, 1.25] : squash(t, LAND, 0.3);
      sp.group.position.set(-0.6, 2.9 + (1 - fall) * 6.5, -1.3);
      sp.group.scale.set(sx, sy, sx);
      sp.group.rotation.set(0.05, 0.25 + Math.sin(t * 2) * 0.05, -0.04 + (t < LAND ? 0.15 : 0));
      sp.face(t < LAND ? 'open' : t < MAG ? 'flat' : t < PLATE ? 'smug' : 'grin');
      sp.brow(t < LAND ? -0.3 : 0.35, t < LAND ? 0.08 : 0.05);
      sp.blink(t % 2.3 > 2.18 ? 1 : 0);
      sp.armL.rotation.z = t < LAND ? -1.2 : -0.2 + Math.sin(t * 3) * 0.1 + eio(seg(t, LAND, 1.0)) * 0.6;
      // magnifier rises from the right hand to the right card's matcher, then zooms at camera
      const up = eout(seg(t, MAG - 0.3, MAG + 0.2));
      const zoom = eio(seg(t, OUT, 4.5));
      sp.armR.rotation.z = -0.6 + up * 1.4;
      mag.visible = t > MAG - 0.3;
      mag.scale.setScalar(1.3 * (0.3 + up * 0.7));
      const sweep = eio(seg(t, MAG + 0.1, 2.35)); // lens scans along the line, then locks on
      const mp = new THREE.Vector3((sq ? 3.0 : 3.3) + sweep * (sq ? 0.8 : 1.6), 3.0 + up * 0.9 + Math.sin(t * 2.2) * 0.1 + Math.exp(-9 * Math.max(0, t - 2.35)) * (t > 2.35 ? 0.25 : 0), 0.2);
      const fwd = new THREE.Vector3(0, 0, -1).applyQuaternion(cam.quaternion);
      const mc = cam.position.clone().addScaledVector(fwd, 3.4);
      mag.position.lerpVectors(mp, mc, zoom);
      mag.rotation.set(0.05, -0.25 * (1 - zoom), -0.12 + Math.sin(t * 1.6) * 0.04);
      if (zoom > 0) mag.quaternion.slerp(cam.quaternion, zoom);
      ice.visible = t > LAND;
      ice.children.forEach((m, i) => {
        m.rotation.set(t * 0.8 + i, t * 0.5, 0);
        m.position.y = (i % 3) * 0.4 + Math.sin(t * 2 + i) * 0.15;
      });
      ws.forEach((w, i) => {
        dropLetters(w, t - 1.0 - i * 0.25, {stagger: 0.06, from: 0, spinY: 0, tilt: 0});
        bobLetters(w, t, 0.05);
      });
      plate.visible = t > PLATE && zoom < 0.4;
      const ps = t > PLATE ? Math.min(1, eout(seg(t, PLATE, PLATE + 0.15)) * 1.1 - Math.max(0, seg(t, PLATE + 0.15, PLATE + 0.3) * 0.1)) : 0;
      plate.scale.set(ps, ps, 1);

      pp.render(scene, cam, frame, {bg, hud: hudL, rs: 3.4, rc: 2.0, shadowOffset: [24, -28], speckColor: '#e8fff6', rim: ['#e0fff4', 0.8]});
    },
  };
};
