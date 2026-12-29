import * as THREE from 'three';
import {SceneFactory} from '../engine/stage';
import {PrintPipeline} from '../engine/print';
import {loadFonts} from '../engine/tex';
import {inkMat} from '../engine/materials';
import {robot, decal, bits, GREEN, ORANGE, RED} from '../engine/models';
import {sponge2} from '../engine/sponge2';
import {fontAnton, word, bobLetters, dropLetters, hudSprite} from '../engine/kit';
import {persp, markHud, seg, eio, eout, ein, shake, squash, glow} from './common';
import {pixelSky, gridTex} from './pixel';
import {doneDoor, hookPlate, captionTag} from './gate';
import {desertDressing} from './desert';

/** Beat times (local seconds). */
export const GATE5 = 1.78; // gate starts to fall
export const SLAM5 = 1.9; // gate hits the floor, robot bonks
export const LAND5 = 2.4; // robot lands after the knock-back
export const TYPE5 = 2.9; // stderr starts typing

export const s5: SceneFactory = async (ctx) => {
  await loadFonts();
  const font = await fontAnton();
  const {renderer, width: W, height: H} = ctx;
  const sq = W / H < 1.3;
  const pp = new PrintPipeline(renderer, W, H, 2);
  const scene = new THREE.Scene();
  const cam = persp(ctx, sq ? 46 : 32);
  const px = pixelSky(renderer, {c0: '#ffcf6b', c1: '#ff6a3d', c2: '#a02a8a', c3: '#2a0d5e', s1: 0.3, s2: 0.62, sun: [120, 110], sunR: 34, sunCol: '#fff3c4', glow: 90, glowCol: '#ffb36b', stars: 0.02, clouds: 1, cloudY: 0.66, cloudScale: 1.2, cloud: '#ffd2a8', cloudSh: '#c2477e', horizon: 0.5});

  const gt = gridTex('#ff9a4a', '#2a0f3d');
  gt.repeat.set(30, 14);
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(120, 84), inkMat({base: '#ffffff', map: gt, topAmt: 0, sideAmt: 0, bottomAmt: 0, tooth: 0}));
  floor.rotation.x = -Math.PI / 2;
  floor.position.set(0, 0, 0);
  decal(floor);
  scene.add(floor);

  const dress = desertDressing(scene, sq);
  const DX = sq ? 1.6 : 3.0;
  const {door, gate} = doneDoor();
  door.position.set(DX, 0, -1.2);
  door.rotation.y = -0.3;
  scene.add(door);
  const flash = glow('#ff4d6d', 9, 0);
  flash.position.set(DX, 2.4, 0);
  scene.add(flash);

  const r = robot();
  r.group.scale.setScalar(1.05);
  scene.add(r.group);
  const sp = sponge2({scale: sq ? 1.0 : 1.15});
  scene.add(sp.group);
  const dust = bits(20, 21, ['#ffd23a', '#ffffff', ORANGE, GREEN], [6, 1.5, 2], 0.2);
  dust.position.set(DX - 0.4, 0.6, 0.8);
  scene.add(dust);

  const w1 = word(font, 'SENT BACK', {size: sq ? 1.2 : 1.35, depth: 0.7, shearX: 0.35, shearY: 0.45, arc: 0.5, arcRotate: 0.08, jitter: 1, seed: 51, side: RED, sideDots: '#7a0a1c', sideDotsAmt: 0.5, tintAmt: 0.85, tint: '#ffb3bd'});
  w1.group.position.set(sq ? -0.2 : -4.6, sq ? 9.4 : 6.0, sq ? 0 : -1);
  scene.add(w1.group);

  // HUD: caption tag + typed stderr, kept in the bottom band, clear of the robot
  const hudL = markHud(W, H);
  const pw = sq ? 1040 : 1500;
  const hp = hookPlate(pw, sq ? 48 : 46, sq ? [3, 4] : [0, 2]);
  const plate = hudSprite(hp.tex, pw, hp.h, (W - pw) / 2, 120);
  const tw = sq ? 980 : 840, th = sq ? 96 : 80;
  const tag = hudSprite(captionTag(tw, th), tw, th, sq ? (W - tw) / 2 : (W + pw) / 2 - tw - 16, 120 + hp.h - th * 0.3);
  hudL.scene.add(plate, tag);
  const tagX = tag.position.x, tagY = tag.position.y;

  return {
    render: (frame, fps) => {
      const t = frame / fps;
      // robot: hop-walk to the door, bonk, knocked back, dazed, then turns back to its tests
      const x0 = sq ? -6 : -8.5, xg = DX - 1.6, xb = sq ? -2.6 : -3.4;
      const walk = seg(t, 0, SLAM5);
      const back = eout(seg(t, SLAM5, LAND5));
      // after the knock-back: slumps, then trudges back to its tests
      const slump = eio(seg(t, 3.0, 3.5)) * (1 - eio(seg(t, 4.3, 4.7)));
      const leave = seg(t, 4.6, 6.4);
      const rx = t < SLAM5 ? x0 + (xg - x0) * walk : xg + (xb - xg) * back - leave * (sq ? 3 : 4.2);
      const trudge = leave > 0 ? Math.abs(Math.sin(t * Math.PI * 2.6)) * 0.3 : 0;
      const air = t > SLAM5 && t < LAND5 ? Math.sin(Math.PI * seg(t, SLAM5, LAND5)) * 1.3 : 0;
      const hop = t < SLAM5 ? Math.abs(Math.sin(t * Math.PI * 3.2)) * 0.35 : 0;
      r.group.position.set(rx, hop + air + trudge - slump * 0.35, 1.6);
      const turn = eio(seg(t, 4.3, 4.8));
      r.group.rotation.set(slump * 0.4, 0.85 - turn * 1.9, t < SLAM5 ? -0.08 : 0.5 * (1 - eout(seg(t, LAND5, LAND5 + 0.5))));
      const [bx, by] = squash(t, LAND5, 0.25);
      const [wx, wy] = t < SLAM5 ? [1 - hop * 0.12, 1 + hop * 0.12] : [bx, by];
      r.body.scale.set(wx, wy, wx);
      const fling = t > SLAM5 && t < LAND5 + 0.3;
      r.armL.rotation.set(fling ? -0.6 : Math.sin(t * 10) * 0.5, 0, fling ? -2.2 : -0.4);
      r.armR.rotation.set(fling ? 0.3 : -Math.sin(t * 10) * 0.5, 0, fling ? 2.0 : 0.4);
      const daze = t > LAND5 ? Math.exp(-(t - LAND5) * 1.2) : 0;
      r.head.rotation.set(0.1 + slump * 0.55, 0.2, Math.sin(t * 9) * 0.25 * daze);
      r.eyes.forEach((e) => e.scale.set(t > SLAM5 ? 1.3 : 1, t > SLAM5 ? 0.3 : (t % 1.4) > 1.3 ? 0.15 : 1, 1));

      if (slump > 0.3) {
        r.armL.rotation.set(-0.5 * slump, 0, -0.15);
        r.armR.rotation.set(-0.5 * slump, 0, 0.15);
      }

      // gate: falls, bounces twice, then sits
      const fall = ein(seg(t, GATE5, SLAM5));
      const bounce = t > SLAM5 ? Math.abs(Math.sin((t - SLAM5) * 16)) * Math.exp(-(t - SLAM5) * 7) * 0.7 : 0;
      gate.position.y = 14 - (14 - 2.4) * fall + bounce;
      (flash.material as THREE.ShaderMaterial).uniforms.uA.value = t > SLAM5 ? 0.9 * Math.exp(-(t - SLAM5) * 3) : 0;
      dust.visible = t > SLAM5;
      dust.scale.setScalar(t > SLAM5 ? 0.4 + eout(seg(t, SLAM5, SLAM5 + 0.8)) * 1.0 : 0.01);
      dust.children.forEach((c, i) => c.rotation.set(t * 3 + i, t * 2, 0));

      w1.group.visible = t > SLAM5 + 0.2;
      dropLetters(w1, t - SLAM5 - 0.2, {stagger: 0.05});
      bobLetters(w1, t, 0.04);

      // sponge: hops in from the right, smug, points at the stderr
      const enter = seg(t, 3.3, 4.5);
      sp.group.visible = enter > 0;
      const hops = Math.abs(Math.sin(enter * Math.PI * 3)) * 1.3 * (1 - enter * 0.4);
      const cheer = Math.abs(Math.sin(seg(t, 5.1, 5.7) * Math.PI * 2)) * 0.7;
      const [ssx, ssy] = squash(t, 4.5, 0.3);
      sp.group.position.set((sq ? 4.2 : 7.6) + (1 - enter) * 8, (sq ? 5.0 : 2.4) + hops + cheer + Math.sin(t * 3) * 0.1, sq ? 1 : 1.4);
      sp.group.scale.set(ssx, ssy, ssx);
      sp.group.rotation.set(0, -0.45 + Math.sin(t * 1.5) * 0.1, 0);
      sp.face(t > 4.9 ? 'grin' : 'smug');
      sp.brow(0.25, 0.08);
      sp.armL.rotation.z = -0.6 + Math.sin(t * 6) * 0.15;
      sp.armR.rotation.z = 2.3;

      // HUD timing
      const tagIn = eout(seg(t, TYPE5 - 0.3, TYPE5));
      tag.visible = plate.visible = tagIn > 0;
      tag.scale.set(tagIn, 1, 1);
      plate.scale.set(1, tagIn, 1);
      const zoomIn = eio(seg(t, 3.0, 6.2)); // push in on the stderr box
      const grow = 1 + zoomIn * (sq ? 0.03 : 0.08);
      plate.scale.set(grow, tagIn * grow, 1);
      tag.scale.set(tagIn * grow, grow, 1);
      tag.position.set(W / 2 + (tagX - W / 2) * grow, plate.position.y + (tagY - plate.position.y) * grow, 0);
      hp.draw(Math.floor(seg(t, TYPE5, TYPE5 + 1.9) * hp.chars));

      // camera: tracks the walk, jolts on the gate, settles and keeps pushing
      const [shx, shy] = shake(t, [SLAM5, LAND5], 0.35);
      const hudUp = eio(seg(t, TYPE5 - 0.6, TYPE5 + 0.2));
      const track = 1 - eio(seg(t, 1.5, 2.7));
      const cx = (sq ? 0 : 0.4) + track * (rx - 0.4) * 0.45;
      const push = eio(seg(t, 3.0, 6.2));
      const cz = 27 - t * 0.4 - push * (sq ? 1.6 : 2.6);
      const wp = new THREE.Vector3(cx + shx + Math.sin(t * 0.9) * 0.2, (sq ? 4.4 : 5.2) - (1 - hudUp) * 1.8 + shy, cz);
      const wl = new THREE.Vector3(cx * 0.9, (sq ? 3.8 : 4.2) - hudUp * (sq ? 1.2 : 2.0), 0);
      // walk: low camera right beside the robot, rocks and cacti slide past; pulls out wide as the gate drops
      const close = 1 - eio(seg(t, 1.45, 2.55));
      const cp = new THREE.Vector3(rx + (sq ? 1.6 : 3.0) + shx, 2.2 + shy, 1.6 + (sq ? 15 : 13));
      const cl = new THREE.Vector3(rx + (sq ? 2.4 : 4.4), sq ? 3.6 : 4.3, 0);
      cam.position.lerpVectors(wp, cp, close);
      cam.lookAt(wl.lerp(cl, close));
      dress(t);
      cam.rotation.z += Math.sin(t * 0.7) * 0.012;
      px.update(t);
      pp.render(scene, cam, frame, {bg: px.bg, hud: hudL, rs: 3.4, rc: 2.0, speckColor: '#ffe9c9', vignette: 0.4, rim: ['#ffd27a', 1.0, [-0.8, 0.4, -0.6]]});
    },
  };
};
