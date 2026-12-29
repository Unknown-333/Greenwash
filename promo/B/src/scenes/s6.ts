import * as THREE from 'three';
import {SceneFactory} from '../engine/stage';
import {PrintPipeline} from '../engine/print';
import {loadFonts} from '../engine/tex';
import {inkMat} from '../engine/materials';
import {checkTile, bits, decal, oneId, GREEN, ORANGE} from '../engine/models';
import {fontAnton, word, bobLetters} from '../engine/kit';
import {sponge2} from '../engine/sponge2';
import {persp, markHud, seg, eio, eout, ein, shake, squash, glow} from './common';
import {pixelSky} from './pixel';
import {casts} from '../engine/print';

/** Shot 6: giant GREENWASH letters rise from a hill at sunrise; the sponge bounces on top. */
export const s6: SceneFactory = async (ctx) => {
  await loadFonts();
  const font = await fontAnton();
  const {renderer, width: W, height: H} = ctx;
  const pp = new PrintPipeline(renderer, W, H, 2);
  const scene = new THREE.Scene();
  const cam = persp(ctx, 34);
  const px = pixelSky(renderer, {c0: '#ffe08a', c1: '#ff9a6b', c2: '#8a7bff', c3: '#3b4fd8', s1: 0.32, s2: 0.68, sun: [300, 150], sunR: 46, sunCol: '#fff4cf', glow: 110, glowCol: '#ffc58a', clouds: 1, cloudY: 0.74, cloudScale: 0.9, cloud: '#fff6ee', cloudSh: '#b9a6ff'});

  // rolling hills: big toon spheres with halftone shading
  const hillMat = (base: string, shade: string) => inkMat({base, top: base, topAmt: 0, side: shade, sideAmt: 0, bottomAmt: 0, shade, shadeAmt: 1, cell: 11, light: new THREE.Vector3(-0.9, 0.9, 0.1)});
  const far = new THREE.Mesh(new THREE.SphereGeometry(60, 96, 48), hillMat('#3cbf86', '#1d7a5e'));
  far.position.set(-30, -56, -40);
  const near = new THREE.Mesh(new THREE.SphereGeometry(70, 128, 64), hillMat('#46d68a', '#178a55'));
  near.position.set(4, -69.2, -4);
  scene.add(far, near);
  oneId(far);
  oneId(near);
  decal(far);
  casts(near);

  const tuft = new THREE.ConeGeometry(0.16, 0.7, 5);
  const tMat = inkMat({base: '#2bb36e', top: '#7cf0a8', topAmt: 1, side: '#0d5a38', sideAmt: 1, sideDir: new THREE.Vector3(1, 0, 0.3)});
  const grass = new THREE.InstancedMesh(tuft, tMat, 700);
  const fl = new THREE.InstancedMesh(new THREE.SphereGeometry(0.16, 8, 6), inkMat({base: '#fff4cf', topAmt: 0, sideAmt: 0}), 160);
  const mm = new THREE.Matrix4();
  let sd = 9;
  const rn = () => ((sd = (sd * 16807) % 2147483647) / 2147483647);
  const onHill = (i: number, mesh: THREE.InstancedMesh, sc: number) => {
    const x = (rn() - 0.5) * 50, z = 6 - rn() * 16;
    const dx = x - 4, dz = z + 4;
    const y = -69.2 + Math.sqrt(Math.max(0, 70 * 70 - dx * dx - dz * dz));
    mm.compose(new THREE.Vector3(x, y + 0.2, z), new THREE.Quaternion().setFromEuler(new THREE.Euler(rn() * 0.4 - 0.2, 0, rn() * 0.4 - 0.2)), new THREE.Vector3(sc, sc * (0.7 + rn() * 0.6), sc));
    mesh.setMatrixAt(i, mm);
  };
  for (let i = 0; i < 700; i++) onHill(i, grass, 1);
  for (let i = 0; i < 160; i++) onHill(i, fl, 1);
  decal(grass);
  decal(fl);
  scene.add(grass, fl);

  const sq = W / H < 1.3;
  const w = word(font, 'GREENWASH', {size: sq ? 3.4 : 4.0, depth: 1.4, shearX: 0.3, shearY: 0.4, arc: 0.9, arcRotate: 0.1, jitter: 1.2, seed: 61, side: '#0f5a3a', sideDots: '#04301e', sideDotsAmt: 0.6, tintAmt: 0.95, tint: '#5fe39a', tintStart: 0.95, cell: 11});
  w.group.position.set(0, 1.4, 0);
  scene.add(w.group);
  const halo = glow('#9dffc4', w.width * 1.5, 0);
  halo.position.set(0, 4.2, -3);
  scene.add(halo);

  const sp = sponge2({scale: 1.5});
  scene.add(sp.group);
  const tiles = [checkTile(1.1), checkTile(0.9), checkTile(1.0)];
  tiles.forEach((t) => scene.add(t));
  const conf = bits(40, 77, [GREEN, '#ffffff', ORANGE, '#ffd23a'], [30, 12, 6], 0.5);
  scene.add(conf);
  const cv = conf.children.map((_, i) => new THREE.Vector3(Math.sin(i * 2.4) * 9, 6 + (i % 7), Math.cos(i * 1.7) * 3));

  // beats (local seconds): letters land one by one, then the sponge hops along the tops
  const LAND = w.letters.map((_, i) => 0.4 + i * 0.125);
  const HOP0 = 1.9, HOP = 0.25;
  const n = w.letters.length;
  const HOPS = w.letters.map((_, i) => HOP0 + i * HOP);
  const END = HOP0 + (n - 1) * HOP;
  const top = (i: number) => {
    const l = w.letters[Math.max(0, Math.min(n - 1, i))];
    const g = (l.mesh as THREE.Mesh).geometry;
    if (!g.boundingBox) g.computeBoundingBox();
    return new THREE.Vector3(l.rest.x, 1.4 + l.rest.y + g.boundingBox!.max.y + 0.8, l.rest.z + 0.8);
  };

  // fit the word in frame whatever the aspect
  const vf = (cam.fov * Math.PI) / 180;
  const hf = 2 * Math.atan(Math.tan(vf / 2) * cam.aspect);
  const dist = (w.width * (sq ? 1.18 : 1.12)) / (2 * Math.tan(hf / 2));

  const hudL = markHud(W, H);
  return {
    render: (frame, fps) => {
      const t = frame / fps;
      // letters rise from the hill and slam into place, with squash
      w.letters.forEach((l, i) => {
        const p = seg(t, LAND[i] - 0.32, LAND[i]);
        const [sx, sy] = squash(t, LAND[i], 0.28);
        const kick = HOPS[i] < t && t < HOPS[i] + 0.3 ? squash(t, HOPS[i], 0.12) : [1, 1];
        l.mesh.position.set(l.rest.x, l.rest.y - (1 - eout(p)) * 8, l.rest.z);
        l.mesh.scale.set(p > 0 ? sx * kick[0] : 0.001, p > 0 ? sy * kick[1] : 0.001, 1);
        l.mesh.rotation.set(l.rest.rx, l.rest.ry, l.rest.rz + (1 - p) * (i % 2 ? 0.5 : -0.5));
      });
      if (t > LAND[n - 1] + 0.2) bobLetters(w, t, 0.04);
      (halo.material as THREE.ShaderMaterial).uniforms.uA.value = 0.55 * eout(seg(t, 0.4, 1.6)) * (1 + Math.sin(t * 5) * 0.08);

      // sponge: drops onto G, hops letter to letter, lands on H and cheers
      sp.group.visible = t > HOP0 - 0.45;
      let pos: THREE.Vector3, sxy: [number, number] = [1, 1];
      if (t < HOP0) {
        pos = top(0).clone();
        pos.y += (1 - ein(seg(t, HOP0 - 0.45, HOP0))) * 12;
        sxy = [0.85, 1.2];
        sp.face('open');
      } else if (t < END) {
        const i = Math.floor((t - HOP0) / HOP);
        const k = (t - HOPS[i]) / HOP;
        pos = top(i).clone().lerp(top(i + 1), k);
        pos.y += Math.sin(k * Math.PI) * 1.25;
        sxy = k < 0.18 ? squash(t, HOPS[i], 0.3) : [0.92, 1.1];
        sp.face(k < 0.5 ? 'open' : 'grin');
      } else {
        pos = top(n - 1).clone();
        pos.y += Math.abs(Math.sin((t - END) * 6)) * 0.35 * Math.exp(-(t - END) * 1.5);
        sxy = squash(t, END, 0.3);
        sp.face('grin');
      }
      sp.group.position.copy(pos);
      sp.group.scale.set(sxy[0], sxy[1], sxy[0]);
      sp.group.rotation.set(0.05, t < END ? -0.6 : -0.2 + Math.sin(t * 3) * 0.08, t < END ? -0.12 : 0);
      const cheer = eout(seg(t, END, END + 0.25));
      sp.armL.rotation.z = 0.4 + cheer * 1.9 + Math.sin(t * 14) * 0.15 * cheer;
      sp.armR.rotation.z = -0.4 - cheer * 1.9 - Math.sin(t * 14) * 0.15 * cheer;
      sp.blink(Math.max(0, Math.sin(t * 1.3 + 0.4) - 0.97) * 30);

      // confetti bursts when the sponge lands on the last letter
      const cb = t - END;
      conf.visible = cb > 0;
      conf.children.forEach((c, i) => {
        const v = cv[i];
        c.position.set(top(n - 1).x * 0.6 + v.x * Math.min(1, cb * 1.4), 3 + v.y * cb * 1.2 - 4.5 * cb * cb, v.z);
        c.rotation.set(t * 3 + i, t * 2, i);
      });
      tiles[0].position.set(-w.width * 0.42, 9.6 + Math.sin(t * 2) * 0.3, -3);
      tiles[0].rotation.set(0.3, 0.6 + t * 0.9, 0.2);
      tiles[1].position.set(w.width * 0.42, 9.9 + Math.sin(t * 2.4) * 0.3, -3);
      tiles[1].rotation.set(0.2, -0.5 + t * 0.8, -0.2);
      tiles[2].position.set(-w.width * 0.5, 2.6, 2);
      tiles[2].rotation.set(0.1, 0.8 + t * 0.5, 0.3);

      // crane: starts low and close, rises and pulls back; shakes on each landing
      const c = eio(seg(t, 0, 4.4));
      const [shx, shy] = shake(t, [...LAND, END], 0.12);
      cam.position.set(Math.sin(t * 0.5) * 1.2 + shx, (sq ? -1.2 : -0.4) + c * (sq ? 2.6 : 4.6) + shy, dist * (0.94 + c * 0.16));
      cam.lookAt(0, (sq ? 2.5 : 3.6) + c * 0.6, 0);
      cam.rotation.z += Math.sin(t * 0.8) * 0.015;
      px.update(t);
      pp.render(scene, cam, frame, {bg: px.bg, hud: hudL, rs: 3.6, rc: 2.2, speckColor: '#fff6e0', vignette: 0.3, rim: ['#fff1b8', 0.5, [-0.7, 0.5, -0.6]]});
    },
  };
};
