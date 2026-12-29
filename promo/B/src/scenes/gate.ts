import * as THREE from 'three';
import {canvasTex, codeLine, rr, INK} from '../engine/tex';
import {inkMat, flatMat} from '../engine/materials';
import {card, decal, oneId, RED} from '../engine/models';
import {casts} from '../engine/print';
import {glow} from './common';

const doneSign = () =>
  canvasTex(1024, 400, (c, w, h) => {
    c.fillStyle = '#0d2a1c';
    rr(c, 0, 0, w, h, 50);
    c.fill();
    c.shadowColor = '#5dffa8';
    c.shadowBlur = 40;
    c.font = '300px Anton';
    c.textAlign = 'center';
    c.fillStyle = '#c9ffe1';
    c.fillText('DONE', w / 2, 320);
  });

const hazard = () => {
  const t = canvasTex(512, 128, (c, w, h) => {
    c.fillStyle = '#ffd23a';
    c.fillRect(0, 0, w, h);
    c.fillStyle = INK;
    for (let x = -h; x < w + h; x += 96) {
      c.beginPath();
      c.moveTo(x, h);
      c.lineTo(x + 48, h);
      c.lineTo(x + 48 + h, 0);
      c.lineTo(x + h, 0);
      c.closePath();
      c.fill();
    }
  });
  t.wrapS = THREE.RepeatWrapping;
  t.repeat.set(3, 1);
  return t;
};

/** DONE door with a drop gate (hazard beam + bars). gate.position.y: 7.6 open, 2.4 shut. */
export const doneDoor = () => {
  const door = new THREE.Group();
  const fr = inkMat({base: '#faf8f4', top: '#e4defc', side: INK, sideDir: new THREE.Vector3(1, 0, 0)});
  const postL = new THREE.Mesh(new THREE.BoxGeometry(0.8, 6.0, 1.2), fr);
  postL.position.set(-2.4, 3.0, 0);
  const postR = postL.clone();
  postR.position.x = 2.4;
  const lintel = new THREE.Mesh(new THREE.BoxGeometry(5.6, 0.8, 1.2), fr);
  lintel.position.set(0, 6.4, 0);
  const dark = new THREE.Mesh(new THREE.PlaneGeometry(4.0, 6.0), flatMat('#14082a'));
  dark.position.set(0, 3.0, -0.3);
  const light = glow('#5dffa8', 4.6, 0.55);
  light.position.set(0, 3.0, -0.25);
  const sign = card(doneSign(), 3.6, 1.4, 0.3);
  sign.position.set(0, 7.6, 0.1);
  const signGlow = glow('#5dffa8', 6, 0.5);
  signGlow.position.set(0, 7.6, -0.2);
  door.add(postL, postR, lintel, dark, light, sign, signGlow);
  [postL, postR, lintel].forEach((m) => oneId(m));
  decal(dark);
  casts(door);

  const gate = new THREE.Group();
  const flat = (b: string) => inkMat({base: b, sideAmt: 0, topAmt: 0});
  const beam = new THREE.Mesh(new THREE.BoxGeometry(5.2, 1.2, 0.5), [flat(INK), flat(INK), flat('#ffd23a'), flat(INK), inkMat({base: '#ffffff', map: hazard(), sideAmt: 0, topAmt: 0, bottomAmt: 0}), flat(INK)]);
  oneId(beam);
  gate.add(beam);
  for (const x of [-1.6, -0.55, 0.55, 1.6]) {
    const b = new THREE.Mesh(new THREE.CylinderGeometry(0.14, 0.14, 2.4, 12), inkMat({base: '#d9d3f7', side: INK, sideAmt: 0, shadeAmt: 0.6, cell: 6}));
    b.position.set(x, -1.6, 0);
    oneId(b);
    gate.add(b);
  }
  casts(gate);
  gate.position.set(0, 7.6, 0.9);
  door.add(gate);
  return {door, gate};
};

/** Real Stop-hook stderr (truth/outputs.txt). Redraws with the first n characters typed. */
const LINES: [string, string][][] = [
  [['greenwash: ', '#5dffa8'], ['this session weakened the test suite.', '#f4f0ff']],
  [['greenwash: ', '#5dffa8'], ['4 finding(s), 0 warning(s) in 3 changed test file(s)', '#f4f0ff']],
  [['FINDING ', RED], ['weakened-assertion', '#ffd23a']],
  // line 0 wrapped for the narrow 1:1 plate
  [['greenwash: ', '#5dffa8'], ['this session weakened', '#f4f0ff']],
  [['the test suite.', '#f4f0ff']],
];
export const hookPlate = (w: number, size: number, pick = [0, 1, 2]) => {
  const lines = pick.map((i) => LINES[i]);
  const chars = lines.flat().reduce((a, [s]) => a + s.length, 0);
  const h = Math.round(size * 1.55 * lines.length + 50);
  let last = -1;
  const tex = canvasTex(w, h, () => {});
  const cv = tex.image as HTMLCanvasElement;
  const c = cv.getContext('2d')!;
  const draw = (n: number) => {
    if (n === last) return;
    last = n;
    c.clearRect(0, 0, w, h);
    c.fillStyle = '#0f0c19';
    rr(c, 0, 0, w, h, 30);
    c.fill();
    c.strokeStyle = RED;
    c.lineWidth = 7;
    rr(c, 4, 4, w - 8, h - 8, 26);
    c.stroke();
    let left = n;
    lines.forEach((ln, i) => {
      const before = left;
      const toks: [string, string][] = [];
      for (const [s, col] of ln) {
        if (left <= 0) break;
        toks.push([s.slice(0, left), col]);
        left -= s.length;
      }
      const y = 22 + size * 1.25 + i * size * 1.55;
      const end = codeLine(c, 36, y, size, toks);
      if (before > 0 && (left <= 0 || i === lines.length - 1)) {
        c.fillStyle = '#f4f0ff';
        c.fillRect(end + 4, y - size * 0.8, size * 0.5, size * 0.95);
      }
    });
    tex.needsUpdate = true;
  };
  draw(0);
  return {tex, h, draw, chars};
};

/** Caption tag: "Claude Code Stop hook". */
export const captionTag = (w: number, h: number) =>
  canvasTex(w, h, (c) => {
    c.fillStyle = RED;
    rr(c, 0, 0, w, h, h / 2);
    c.fill();
    c.font = `800 ${Math.round(h * 0.5)}px JBM`;
    c.textAlign = 'center';
    c.textBaseline = 'middle';
    c.fillStyle = '#ffffff';
    c.fillText('Claude Code Stop hook  ·  exit 2', w / 2, h / 2 + 2);
  });
