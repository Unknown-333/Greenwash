import {parse, Font} from 'opentype.js';
import {staticFile} from 'remotion';
import * as THREE from 'three';

const fontCache = new Map<string, Promise<Font>>();

export const loadOtf = (file: string): Promise<Font> => {
  if (!fontCache.has(file)) {
    fontCache.set(
      file,
      fetch(staticFile(file))
        .then((r) => r.arrayBuffer())
        .then((b) => parse(b)),
    );
  }
  return fontCache.get(file)!;
};

/** Glyph outline -> three.js shapes, in units where the cap height is roughly `size`. */
export const glyphShapes = (font: Font, ch: string, size: number): {shapes: THREE.Shape[]; advance: number} => {
  const glyph = font.charToGlyph(ch);
  const scale = size / (font.unitsPerEm * 0.72);
  const path = glyph.getPath(0, 0, font.unitsPerEm);
  const sp = new THREE.ShapePath();
  for (const c of path.commands) {
    switch (c.type) {
      case 'M':
        sp.moveTo(c.x * scale, -c.y * scale);
        break;
      case 'L':
        sp.lineTo(c.x * scale, -c.y * scale);
        break;
      case 'Q':
        sp.quadraticCurveTo(c.x1 * scale, -c.y1 * scale, c.x * scale, -c.y * scale);
        break;
      case 'C':
        sp.bezierCurveTo(c.x1 * scale, -c.y1 * scale, c.x2 * scale, -c.y2 * scale, c.x * scale, -c.y * scale);
        break;
      case 'Z':
        break;
    }
  }
  // TrueType outer contours run clockwise in y-up space once flipped.
  let shapes = sp.toShapes(false);
  if (shapes.length === 0 || shapes.every((s) => s.getPoints().length < 3)) shapes = sp.toShapes(true);
  return {shapes, advance: glyph.advanceWidth * scale};
};

export type ExtrudeOpts = {
  size: number;
  depth: number;
  /** Oblique extrusion: how far the back face shifts per unit of depth (x right, y down). */
  shearX?: number;
  shearY?: number;
  curveSegments?: number;
};

/**
 * Extruded letter. Front face at z = 0, back at z = -depth, pivot at the glyph's bottom centre.
 * Geometry groups: 0 = caps (front/back face), 1 = sides.
 */
export const letterGeometry = (font: Font, ch: string, o: ExtrudeOpts) => {
  const {shapes, advance} = glyphShapes(font, ch, o.size);
  const geo = new THREE.ExtrudeGeometry(shapes, {
    depth: o.depth,
    bevelEnabled: false,
    curveSegments: o.curveSegments ?? 10,
  });
  geo.computeBoundingBox();
  const bb = geo.boundingBox!;
  const cx = (bb.min.x + bb.max.x) / 2;
  const by = bb.min.y;
  geo.translate(-cx, -by, -o.depth);
  const pos = geo.attributes.position as THREE.BufferAttribute;
  const sx = o.shearX ?? 0;
  const sy = o.shearY ?? 0;
  for (let i = 0; i < pos.count; i++) {
    const z = pos.getZ(i);
    pos.setX(i, pos.getX(i) - sx * z);
    pos.setY(i, pos.getY(i) + sy * z);
  }
  pos.needsUpdate = true;
  geo.computeVertexNormals();
  geo.computeBoundingBox();
  const width = bb.max.x - bb.min.x;
  const height = bb.max.y - bb.min.y;
  return {geo, advance, width, height, left: bb.min.x - cx};
};

export type WordLetter = {
  mesh: THREE.Mesh;
  /** Rest transform; animation layers on top of it. */
  rest: {x: number; y: number; z: number; rz: number; rx: number; ry: number};
  height: number;
  index: number;
};

export type WordOpts = ExtrudeOpts & {
  tracking?: number;
  /** Arc: y offset = -arc * (u^2) with u in -1..1 across the word. */
  arc?: number;
  /** Rotate letters to follow the arc tangent. */
  arcRotate?: number;
  jitter?: number;
  seed?: number;
  /** Per-letter scale (e.g. to make one word heavier). */
  scales?: number[];
};

/** A word of extruded letters laid out left to right around x = 0. */
export const buildWord = (
  font: Font,
  text: string,
  o: WordOpts,
  materials: THREE.Material | THREE.Material[],
): {group: THREE.Group; letters: WordLetter[]; width: number} => {
  const group = new THREE.Group();
  const letters: WordLetter[] = [];
  const track = o.tracking ?? 0.02 * o.size;
  let x = 0;
  const items: {geo: THREE.ExtrudeGeometry; w: number; adv: number; x: number; h: number; s: number}[] = [];
  let seed = o.seed ?? 7;
  const rand = () => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647;
  };
  [...text].forEach((ch, i) => {
    const s = o.scales?.[i] ?? 1;
    if (ch === ' ') {
      x += o.size * 0.28 * s;
      return;
    }
    const L = letterGeometry(font, ch, {...o, size: o.size * s, depth: o.depth * s});
    items.push({geo: L.geo, w: L.width, adv: L.advance, x: x + L.width / 2, h: L.height, s});
    x += L.width + track;
  });
  const total = x - track;
  items.forEach((it, i) => {
    const mesh = new THREE.Mesh(it.geo, materials);
    const u = (it.x - total / 2) / (total / 2);
    const jit = o.jitter ?? 0;
    const rest = {
      x: it.x - total / 2,
      y: -(o.arc ?? 0) * u * u + (rand() - 0.5) * jit * o.size * 0.25,
      z: (rand() - 0.5) * jit * 0.3,
      rz: -(o.arcRotate ?? 0) * u + (rand() - 0.5) * jit * 0.12,
      rx: 0,
      ry: (rand() - 0.5) * jit * 0.15,
    };
    mesh.position.set(rest.x, rest.y, rest.z);
    mesh.rotation.set(rest.rx, rest.ry, rest.rz);
    group.add(mesh);
    letters.push({mesh, rest, height: it.h, index: i});
  });
  return {group, letters, width: total};
};
