import * as THREE from 'three';
import {GLSL_COMMON, GLSL_FRAG} from './glsl';
import {srgb} from './util';

/** Uniforms every material shares by reference (resolution, supersampling, frame). */
export const G = {
  uRes: {value: new THREE.Vector2(1920, 1080)},
  uSS: {value: 2},
  uFrame: {value: 0},
  /** Comic rim light shared by every ink material (set per world by the print pipeline). */
  uRimCol: {value: new THREE.Vector3(1, 1, 1)},
  uRimAmt: {value: 0},
  uRimDir: {value: new THREE.Vector3(1, 0.4, -0.6)},
};

export const VERT = /* glsl */ `
varying vec3 vWorldPos;
varying vec3 vWorldNormal;
varying vec3 vViewNormal;
varying vec3 vLocal;
varying vec2 vUv;
varying vec3 vColor;
varying vec3 vLocalN;
void main(){
  vLocalN = normal;
  vec4 p = vec4(position, 1.0);
  vec3 n = normal;
  #ifdef USE_INSTANCING
    p = instanceMatrix * p;
    n = mat3(instanceMatrix) * n;
  #endif
  vec4 wp = modelMatrix * p;
  vWorldPos = wp.xyz;
  vWorldNormal = normalize(mat3(modelMatrix) * n);
  vViewNormal = normalize(mat3(viewMatrix) * vWorldNormal);
  vLocal = position;
  vUv = uv;
  #ifdef USE_COLOR
    vColor = color;
  #else
    vColor = vec3(1.0);
  #endif
  gl_Position = projectionMatrix * viewMatrix * wp;
}
`;

const FRAG_HEAD = /* glsl */ `
varying vec3 vWorldPos;
varying vec3 vWorldNormal;
varying vec3 vViewNormal;
varying vec3 vLocal;
varying vec2 vUv;
varying vec3 vColor;
varying vec3 vLocalN;
${GLSL_FRAG}
${GLSL_COMMON}
`;

type U = Record<string, THREE.IUniform>;

export const shaderMat = (frag: string, uniforms: U, extra: Partial<THREE.ShaderMaterialParameters> = {}) =>
  new THREE.ShaderMaterial({
    vertexShader: VERT,
    fragmentShader: FRAG_HEAD + frag,
    uniforms: {...uniforms, ...G},
    ...extra,
  });

const v3 = (c: string | THREE.Vector3 | undefined, d: string) => (c instanceof THREE.Vector3 ? c : srgb(c ?? d));

// ---------------------------------------------------------------------------------------------
// Ink: flat comic-print toon shading. World-facing tones (top tint, black side), a halftone
// terminator for curved forms, optional map and vertex colours.
// ---------------------------------------------------------------------------------------------
export type InkOpts = {
  base?: string;
  top?: string;
  side?: string;
  bottom?: string;
  shade?: string;
  topAmt?: number;
  sideAmt?: number;
  bottomAmt?: number;
  shadeAmt?: number;
  sideDir?: THREE.Vector3;
  light?: THREE.Vector3;
  map?: THREE.Texture;
  vcolor?: boolean;
  cell?: number;
  /** Fine print texture amount on the surface. */
  tooth?: number;
  side2?: string;
  side2Amt?: number;
  side2Dir?: THREE.Vector3;
  transparent?: boolean;
  opacity?: number;
  doubleSide?: boolean;
};

const INK_FRAG = /* glsl */ `
uniform vec3 cBase, cTop, cSide, cBottom, cShade, cSide2;
uniform vec3 uSideDir, uSide2Dir, uLight;
uniform float uTopAmt, uSideAmt, uBottomAmt, uShadeAmt, uCell, uTooth, uSide2Amt, uOpacity;
uniform vec3 uRimCol, uRimDir;
uniform float uRimAmt;
#ifdef USE_MAP
uniform sampler2D tMap;
uniform vec2 uRep, uOff;
#endif
void main(){
  vec3 n = normalize(vWorldNormal);
  if (!gl_FrontFacing) n = -n;
  vec3 col = cBase * vColor;
  float alpha = uOpacity;
  #ifdef USE_MAP
    vec4 m = texture2D(tMap, vUv * uRep + uOff);
    col = mix(col, m.rgb, m.a);
  #endif
  float top = smoothstep(0.55, 0.8, n.y) * uTopAmt;
  float bot = smoothstep(0.55, 0.8, -n.y) * uBottomAmt;
  float side = smoothstep(0.42, 0.62, dot(n, normalize(uSideDir))) * uSideAmt;
  float side2 = smoothstep(0.42, 0.62, dot(n, normalize(uSide2Dir))) * uSide2Amt;
  col = mix(col, cTop, top);
  col = mix(col, cBottom, bot);
  vec2 fp = fragPx();
  float l = dot(n, normalize(uLight));
  float tone = smoothstep(0.45, -0.35, l) * uShadeAmt;
  col = mix(col, cShade, halftone(fp, tone, uCell, 0.785));
  col = mix(col, cSide2, side2);
  col = mix(col, cSide, side);
  vec3 Vr = normalize(cameraPosition - vWorldPos);
  float frr = 1.0 - max(dot(n, Vr), 0.0);
  float rl = smoothstep(0.5, 0.62, frr + 0.25 * dot(n, normalize(uRimDir))) * smoothstep(-0.1, 0.35, dot(n, normalize(uRimDir)));
  col = mix(col, uRimCol, rl * uRimAmt);
  // print tooth: faint mottling so flat fills are not dead flat
  float t = fbm(fp * 0.06) - 0.5;
  col *= 1.0 + t * uTooth;
  gl_FragColor = vec4(col, alpha);
}
`;

export const inkMat = (o: InkOpts = {}) => {
  const m = shaderMat(
    INK_FRAG,
    {
      cBase: {value: v3(o.base, '#faf8f4')},
      cTop: {value: v3(o.top, '#d9d0ff')},
      cSide: {value: v3(o.side, '#0d0a12')},
      cBottom: {value: v3(o.bottom, '#0d0a12')},
      cShade: {value: v3(o.shade, '#0d0a12')},
      cSide2: {value: v3(o.side2, '#0d0a12')},
      uSideDir: {value: o.sideDir ?? new THREE.Vector3(1, 0, 0)},
      uSide2Dir: {value: o.side2Dir ?? new THREE.Vector3(-1, 0, 0)},
      uLight: {value: o.light ?? new THREE.Vector3(-0.6, 0.7, 0.5)},
      uTopAmt: {value: o.topAmt ?? 1},
      uSideAmt: {value: o.sideAmt ?? 1},
      uSide2Amt: {value: o.side2Amt ?? 0},
      uBottomAmt: {value: o.bottomAmt ?? 1},
      uShadeAmt: {value: o.shadeAmt ?? 0},
      uCell: {value: o.cell ?? 9},
      uTooth: {value: o.tooth ?? 0.05},
      uOpacity: {value: o.opacity ?? 1},
      tMap: {value: o.map ?? null},
      uRep: {value: o.map ? o.map.repeat : new THREE.Vector2(1, 1)},
      uOff: {value: o.map ? o.map.offset : new THREE.Vector2(0, 0)},
    },
    {
      defines: o.map ? {USE_MAP: ''} : {},
      vertexColors: !!o.vcolor,
      transparent: !!o.transparent,
      side: o.doubleSide ? THREE.DoubleSide : THREE.FrontSide,
    },
  );
  return m;
};

// ---------------------------------------------------------------------------------------------
// Letters: face = white-to-tint halftone gradient; sides = solid or dotted extrusion colour.
// ---------------------------------------------------------------------------------------------
export type LetterOpts = {
  face?: string;
  tint?: string;
  tintAmt?: number;
  tintStart?: number;
  side?: string;
  sideDots?: string;
  sideDotsAmt?: number;
  height: number;
  depth: number;
  cell?: number;
  faceGrain?: number;
};

const LETTER_FACE = /* glsl */ `
uniform vec3 cFace, cTint;
uniform float uTintAmt, uTintStart, uH, uCell, uGrain;
void main(){
  vec2 fp = fragPx();
  float y = clamp(vLocal.y / uH, 0.0, 1.0);
  float tone = smoothstep(uTintStart, 0.0, y) * uTintAmt;
  vec3 col = mix(cFace, cTint, halftone(fp, tone, uCell, 0.785));
  float g = hash12(floor(fp * 0.75) + 3.1);
  col *= 1.0 - uGrain * step(0.86, g) * 0.6;
  gl_FragColor = vec4(col, 1.0);
}
`;
const LETTER_SIDE = /* glsl */ `
uniform vec3 cSide, cDots;
uniform float uDotsAmt, uD, uCell;
void main(){
  vec2 fp = fragPx();
  float d = clamp(-vLocal.z / uD, 0.0, 1.0);
  vec3 n = normalize(vWorldNormal);
  float shade = 0.25 + 0.75 * d + 0.35 * smoothstep(0.2, 0.8, -n.y);
  vec3 col = mix(cSide, cDots, halftone(fp, shade * uDotsAmt, uCell, 0.785));
  gl_FragColor = vec4(col, 1.0);
}
`;

export const letterMats = (o: LetterOpts): THREE.ShaderMaterial[] => [
  shaderMat(LETTER_FACE, {
    cFace: {value: v3(o.face, '#fbfaf7')},
    cTint: {value: v3(o.tint, '#9ccff2')},
    uTintAmt: {value: o.tintAmt ?? 0},
    uTintStart: {value: o.tintStart ?? 0.9},
    uH: {value: o.height},
    uCell: {value: o.cell ?? 9},
    uGrain: {value: o.faceGrain ?? 0.12},
  }),
  shaderMat(LETTER_SIDE, {
    cSide: {value: v3(o.side, '#0b0910')},
    cDots: {value: v3(o.sideDots, '#000000')},
    uDotsAmt: {value: o.sideDotsAmt ?? 0},
    uD: {value: o.depth},
    uCell: {value: o.cell ?? 9},
  }),
];

// ---------------------------------------------------------------------------------------------
// Soft: the glossy "soft 3D" finish for the mascot (wrap diffuse, sheen, sharp spec, rim) with
// optional Worley pores that also bump the normal.
// ---------------------------------------------------------------------------------------------
export type SoftOpts = {
  base: string;
  shadow: string;
  spec?: string;
  rim?: string;
  pore?: string;
  pores?: number;
  poreScale?: number;
  bump?: number;
  gloss?: number;
  specAmt?: number;
  sheen?: number;
  key?: THREE.Vector3;
  fill?: string;
  fillDir?: THREE.Vector3;
  rimAmt?: number;
  fiber?: number;
  /** keep the front face clear of pores for |x| < clear (local units) */
  clear?: number;
};

const SOFT_FRAG = /* glsl */ `
uniform vec3 cBase, cShadow, cSpec, cRim, cPore, cFill;
uniform vec3 uKey, uFillDir;
uniform float uPores, uPoreScale, uBump, uGloss, uSpecAmt, uSheen, uRimAmt, uFiber, uClear;
void main(){
  vec3 n = normalize(vWorldNormal);
  vec3 V = normalize(cameraPosition - vWorldPos);
  float por = 0.0;
  float h = 0.0;
  if (uPores > 0.0) {
    vec3 q = vLocal * uPoreScale;
    float w1 = worley3(q);
    float w2 = worley3(q * 2.3 + 11.0);
    float p1 = smoothstep(0.36, 0.16, w1);
    float p2 = smoothstep(0.30, 0.12, w2) * 0.6;
    por = clamp(max(p1, p2), 0.0, 1.0) * uPores;
    if (uClear > 0.0) por *= mix(1.0, smoothstep(uClear * 0.55, uClear, abs(vLocal.x)), smoothstep(0.3, 0.7, vLocalN.z));
    h = -por;
  }
  if (uFiber > 0.0) {
    vec3 q = vLocal * 38.0;
    float f = vnoise3(q) * 0.6 + vnoise3(q * 2.7) * 0.4;
    h += (f - 0.5) * uFiber;
    por = max(por, smoothstep(0.55, 0.75, f) * 0.5 * uFiber);
  }
  if (uBump > 0.0) {
    vec3 dpdx = dFdx(vWorldPos), dpdy = dFdy(vWorldPos);
    float dhx = dFdx(h), dhy = dFdy(h);
    vec3 r1 = cross(dpdy, n), r2 = cross(n, dpdx);
    float det = dot(dpdx, r1);
    vec3 grad = sign(det) * (dhx * r1 + dhy * r2);
    n = normalize(abs(det) * n - grad * uBump);
  }
  vec3 L = normalize(uKey);
  float k = dot(n, L);
  float wrap = clamp((k + 0.45) / 1.45, 0.0, 1.0);
  vec3 col = mix(cShadow, cBase, smoothstep(0.0, 1.0, wrap));
  float fl = clamp(dot(n, normalize(uFillDir)), 0.0, 1.0);
  col += cFill * fl * fl * 0.35;
  col = mix(col, cPore, por * 0.85);
  vec3 H = normalize(L + V);
  float nh = max(dot(n, H), 0.0);
  float sp = pow(nh, uGloss) * (1.0 - por * 0.9);
  col += cSpec * (sp * uSpecAmt + uSheen * pow(nh, 6.0) * (1.0 - por));
  float fr = pow(1.0 - max(dot(n, V), 0.0), 2.5);
  col = mix(col, cRim, fr * uRimAmt);
  gl_FragColor = vec4(col, 1.0);
}
`;

export const softMat = (o: SoftOpts) =>
  shaderMat(SOFT_FRAG, {
    cBase: {value: v3(o.base, '#ffd23f')},
    cShadow: {value: v3(o.shadow, '#b86a12')},
    cSpec: {value: v3(o.spec, '#fffbe8')},
    cRim: {value: v3(o.rim, '#fff3b0')},
    cPore: {value: v3(o.pore, '#c07a10')},
    cFill: {value: v3(o.fill, '#7fb4ff')},
    uKey: {value: o.key ?? new THREE.Vector3(-0.5, 0.8, 0.6)},
    uFillDir: {value: o.fillDir ?? new THREE.Vector3(0.6, -0.3, 0.5)},
    uPores: {value: o.pores ?? 0},
    uPoreScale: {value: o.poreScale ?? 9},
    uBump: {value: o.bump ?? 0},
    uGloss: {value: o.gloss ?? 60},
    uSpecAmt: {value: o.specAmt ?? 0.9},
    uSheen: {value: o.sheen ?? 0.12},
    uRimAmt: {value: o.rimAmt ?? 0.35},
    uFiber: {value: o.fiber ?? 0},
    uClear: {value: o.clear ?? 0},
  });

// ---------------------------------------------------------------------------------------------
// G-buffer material for ink edges: view normal xy, view depth, (id * 4 + width class).
// ---------------------------------------------------------------------------------------------
const GBUF_FRAG = /* glsl */ `
uniform float uId;
void main(){
  vec3 n = normalize(vViewNormal);
  if (!gl_FrontFacing) n = -n;
  float d = -(viewMatrix * vec4(vWorldPos, 1.0)).z;
  gl_FragColor = vec4(n.xy, d, uId);
}
`;
export const gbufMat = (id: number, doubleSide = false) =>
  shaderMat(GBUF_FRAG, {uId: {value: id}}, {side: doubleSide ? THREE.DoubleSide : THREE.FrontSide});

/** Voxel pixel-art: front/back faces take the vertex colour, the depth walls go dark. */
export const voxelMat = (wall = '#0b0910') =>
  shaderMat(
    `uniform vec3 cWall; void main(){ float f = step(0.5, abs(normalize(vLocalN).z)); gl_FragColor = vec4(mix(cWall, vColor, f), 1.0); }`,
    {cWall: {value: srgb(wall)}},
    {vertexColors: true},
  );

export const flatMat = (hex: string, extra: Partial<THREE.ShaderMaterialParameters> = {}) =>
  shaderMat(
    `uniform vec3 cCol; uniform float uOpacity; void main(){ gl_FragColor = vec4(cCol * vColor, uOpacity); }`,
    {cCol: {value: srgb(hex)}, uOpacity: {value: 1}},
    extra,
  );
