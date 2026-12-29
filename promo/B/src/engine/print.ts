import * as THREE from 'three';
import {GLSL_COMMON} from './glsl';
import {G, gbufMat} from './materials';
import {srgb} from './util';

/** Layer used for the drop-shadow (hatch) mask. */
export const LAYER_CASTER = 3;

/** Uniforms the background materials read: the caster mask and its screen offset. */
export const PU = {
  tMask: {value: null as THREE.Texture | null},
  uShadowOff: {value: new THREE.Vector2(26, -30)},
};

export const casts = (obj: THREE.Object3D) => {
  obj.traverse((o) => {
    if ((o as THREE.Mesh).isMesh) o.layers.enable(LAYER_CASTER);
  });
  return obj;
};
export const noCast = (obj: THREE.Object3D) => {
  obj.traverse((o) => o.layers.disable(LAYER_CASTER));
  return obj;
};
/** Mark meshes of obj: ink=false hides them from edge detection; noInk occludes but draws no line. */
export const tag = (obj: THREE.Object3D, ud: Record<string, unknown>) => {
  obj.traverse((o) => {
    if ((o as THREE.Mesh).isMesh) Object.assign(o.userData, ud);
  });
  return obj;
};

const QUAD_VERT = /* glsl */ `void main(){ gl_Position = vec4(position.xy, 0.0, 1.0); }`;

export class FullscreenPass {
  scene = new THREE.Scene();
  cam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
  mat: THREE.ShaderMaterial;
  constructor(frag: string, uniforms: Record<string, THREE.IUniform>, extra: Partial<THREE.ShaderMaterialParameters> = {}) {
    this.mat = new THREE.ShaderMaterial({
      vertexShader: QUAD_VERT,
      fragmentShader: GLSL_COMMON + frag,
      uniforms,
      depthTest: false,
      depthWrite: false,
      ...extra,
    });
    const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), this.mat);
    quad.frustumCulled = false;
    this.scene.add(quad);
  }
  get u() {
    return this.mat.uniforms;
  }
  render(renderer: THREE.WebGLRenderer, target: THREE.WebGLRenderTarget | null, clear = false) {
    renderer.setRenderTarget(target);
    if (clear) renderer.clear(true, true, true);
    renderer.render(this.scene, this.cam);
  }
}

const EDGE_FRAG = /* glsl */ `
uniform sampler2D tColor, tG;
uniform vec2 uIn;
uniform float uRs, uRc, uCrease;
uniform vec3 uInk;
float wscale(float c){ return c < 0.5 ? 1.0 : (c < 1.5 ? 0.6 : (c < 2.5 ? 0.35 : 0.0)); }
void main(){
  vec2 uv = gl_FragCoord.xy / uIn;
  vec3 col = texture2D(tColor, uv).rgb;
  vec4 g0 = texture2D(tG, uv);
  float ink = 0.0;
  if (g0.a > -0.5) {
    bool bg0 = g0.b <= 0.0;
    float id0 = floor(g0.a / 4.0 + 0.01);
    float w0 = bg0 ? 1.0 : wscale(g0.a - id0 * 4.0);
    vec3 n0 = vec3(g0.xy, sqrt(max(0.0, 1.0 - dot(g0.xy, g0.xy))));
    for (int i = 0; i < 16; i++) {
      float a = (float(i) + 0.5) * 6.2831853 / 16.0;
      vec2 dir = vec2(cos(a), sin(a));
      for (int k = 1; k <= 4; k++) {
        float f = float(k) / 4.0;
        vec4 g = texture2D(tG, uv + dir * uRs * f / uIn);
        if (g.a < -0.5) continue;
        bool bg = g.b <= 0.0;
        if (bg0 && bg) continue;
        float id = floor(g.a / 4.0 + 0.01);
        float w = bg ? 1.0 : wscale(g.a - id * 4.0);
        float wmin = min(w0, w);
        if (bg0 || bg || abs(id - id0) > 0.5) {
          if (f <= wmin + 0.01) ink = 1.0;
        } else if (f * uRs <= uRc * wmin + 0.01) {
          vec3 n = vec3(g.xy, sqrt(max(0.0, 1.0 - dot(g.xy, g.xy))));
          if (dot(n, n0) < uCrease || abs(g.b - g0.b) > 0.06 * g0.b) ink = 1.0;
        }
      }
    }
  }
  gl_FragColor = vec4(mix(col, uInk, ink), 1.0);
}
`;

const FINAL_FRAG = /* glsl */ `
uniform sampler2D tComp;
uniform vec2 uOut;
uniform float uGrain, uSpecks, uVig, uFrameF, uMottle, uDarkSpecks, uChroma;
uniform vec3 uSpeckCol;
void main(){
  vec2 fp = gl_FragCoord.xy;
  vec2 uv = fp / uOut;
  vec3 col = texture2D(tComp, uv).rgb;
  if (uChroma > 0.0) {
    vec2 d = (uv - 0.5) * uChroma / uOut;
    col.r = texture2D(tComp, uv + d).r;
    col.b = texture2D(tComp, uv - d).b;
  }
  float fr = floor(uFrameF / 2.0);
  float n = hash12(fp + fr * 17.31) + hash12(fp * 1.37 + fr * 5.1) - 1.0;
  float lum = dot(col, vec3(0.3, 0.55, 0.15));
  col += n * uGrain * (0.55 + 0.45 * (1.0 - lum));
  col *= 1.0 + (fbm(fp * 0.0045 + vec2(3.0, fr * 0.013)) - 0.5) * uMottle;
  vec2 cell = floor(fp / 10.0);
  float h = hash12(cell + fr * 0.71);
  if (h > 1.0 - uSpecks) {
    vec2 o = hash22(cell * 1.7 + fr) * 7.0 + 1.5;
    vec2 d = fp - (cell * 10.0 + o);
    float r = 0.8 + hash12(cell + 9.1) * 1.4;
    float m = 1.0 - smoothstep(r - 0.6, r + 0.6, max(abs(d.x), abs(d.y)) * 0.85 + length(d) * 0.15);
    col = mix(col, uSpeckCol, m * 0.8);
  } else if (h < uDarkSpecks) {
    vec2 o = hash22(cell * 2.3 + fr) * 7.0 + 1.5;
    float m = 1.0 - smoothstep(0.6, 1.4, length(fp - (cell * 10.0 + o)));
    col *= 1.0 - m * 0.35;
  }
  vec2 q = uv - 0.5;
  col *= 1.0 - uVig * dot(q, q) * 1.6;
  gl_FragColor = vec4(col, 1.0);
}
`;

export type PrintOpts = {
  clear?: string;
  ink?: string;
  /** Silhouette line radius in output px (line width is about twice this). */
  rs?: number;
  /** Crease line radius in output px. */
  rc?: number;
  crease?: number;
  grain?: number;
  specks?: number;
  darkSpecks?: number;
  speckColor?: string;
  vignette?: number;
  mottle?: number;
  chroma?: number;
  shadowOffset?: [number, number];
  /** Rim light colour, amount, direction (world). */
  rim?: [string, number, [number, number, number]?];
  /** Screen-space background drawn before the scene (reads the caster mask for hatch shadows). */
  bg?: FullscreenPass;
  /** Drawn on top after the ink pass (no lines): an ortho HUD scene. */
  hud?: {scene: THREE.Scene; camera: THREE.Camera};
  /** Render into this target instead of the screen. */
  target?: THREE.WebGLRenderTarget | null;
};

/**
 * Comic-print pipeline: caster mask -> colour -> g-buffer -> ink edges at supersampled res ->
 * downsample + grain/specks at output res.
 */
export class PrintPipeline {
  iw: number;
  ih: number;
  rtColor: THREE.WebGLRenderTarget;
  rtG: THREE.WebGLRenderTarget;
  rtMask: THREE.WebGLRenderTarget;
  rtComp: THREE.WebGLRenderTarget;
  edge: FullscreenPass;
  final: FullscreenPass;
  white = new THREE.MeshBasicMaterial({color: 0xffffff});
  nextId = 1;

  constructor(
    public renderer: THREE.WebGLRenderer,
    public W: number,
    public H: number,
    public ss = 2,
  ) {
    this.iw = Math.round(W * ss);
    this.ih = Math.round(H * ss);
    const mk = (type: THREE.TextureDataType, depth: boolean) =>
      new THREE.WebGLRenderTarget(this.iw, this.ih, {
        type,
        depthBuffer: depth,
        minFilter: THREE.LinearFilter,
        magFilter: THREE.LinearFilter,
        generateMipmaps: false,
      });
    this.rtColor = mk(THREE.UnsignedByteType, true);
    this.rtG = mk(THREE.HalfFloatType, true);
    this.rtG.texture.minFilter = THREE.NearestFilter;
    this.rtG.texture.magFilter = THREE.NearestFilter;
    this.rtMask = mk(THREE.UnsignedByteType, true);
    this.rtComp = mk(THREE.UnsignedByteType, true);
    this.edge = new FullscreenPass(EDGE_FRAG, {
      tColor: {value: this.rtColor.texture},
      tG: {value: this.rtG.texture},
      uIn: {value: new THREE.Vector2(this.iw, this.ih)},
      uRs: {value: 7},
      uRc: {value: 4},
      uCrease: {value: 0.8},
      uInk: {value: srgb('#0b0910')},
    });
    this.final = new FullscreenPass(FINAL_FRAG, {
      tComp: {value: this.rtComp.texture},
      uOut: {value: new THREE.Vector2(W, H)},
      uGrain: {value: 0.05},
      uSpecks: {value: 0.012},
      uDarkSpecks: {value: 0.004},
      uSpeckCol: {value: srgb('#f4f0ff')},
      uVig: {value: 0.25},
      uMottle: {value: 0.05},
      uChroma: {value: 0},
      uFrameF: {value: 0},
    });
  }

  /** Point the shared uniforms at this pipeline (several pipelines may run in one frame). */
  bind() {
    G.uRes.value.set(this.W, this.H);
    G.uSS.value = this.ss;
    PU.tMask.value = this.rtMask.texture;
  }

  render(scene: THREE.Scene, camera: THREE.Camera, frame: number, o: PrintOpts = {}) {
    const r = this.renderer;
    this.bind();
    G.uFrame.value = frame;
    G.uRimAmt.value = o.rim ? o.rim[1] : 0;
    if (o.rim) {
      G.uRimCol.value.copy(srgb(o.rim[0]));
      if (o.rim[2]) G.uRimDir.value.set(...o.rim[2]);
    }
    if (o.shadowOffset) PU.uShadowOff.value.set(o.shadowOffset[0], o.shadowOffset[1]);
    scene.updateMatrixWorld(true);

    // 1. caster mask
    const layersBefore = camera.layers.mask;
    camera.layers.set(LAYER_CASTER);
    scene.overrideMaterial = this.white;
    r.setRenderTarget(this.rtMask);
    r.setClearColor(0x000000, 1);
    r.clear(true, true, true);
    r.render(scene, camera);
    scene.overrideMaterial = null;
    camera.layers.mask = layersBefore;

    // 2. colour
    r.setRenderTarget(this.rtColor);
    r.setClearColor(new THREE.Color().setRGB(...(srgb(o.clear ?? '#000000').toArray() as [number, number, number])), 1);
    r.clear(true, true, true);
    if (o.bg) {
      o.bg.render(r, this.rtColor);
      r.clearDepth();
    }
    r.render(scene, camera);

    // 3. g-buffer
    const swaps: [THREE.Mesh, THREE.Material | THREE.Material[]][] = [];
    const hidden: THREE.Object3D[] = [];
    scene.traverseVisible((obj) => {
      const m = obj as THREE.Mesh;
      if (!m.isMesh || !m.layers.test(camera.layers)) {
        if ((obj as THREE.Points).isPoints || (obj as THREE.Line).isLine) {
          obj.visible = false;
          hidden.push(obj);
        }
        return;
      }
      const ud = m.userData;
      if (ud.ink === false) {
        m.visible = false;
        hidden.push(m);
        return;
      }
      if (!ud.gMat) {
        const id = ud.noInk ? -1 : ((ud.inkId as number | undefined) ?? this.nextId++) * 4 + ((ud.inkW as number | undefined) ?? 0);
        ud.gMat = gbufMat(id, !!ud.doubleSide);
      }
      swaps.push([m, m.material]);
      m.material = ud.gMat as THREE.Material;
    });
    r.setRenderTarget(this.rtG);
    r.setClearColor(0x000000, 0);
    r.clear(true, true, true);
    r.render(scene, camera);
    for (const [m, mat] of swaps) m.material = mat;
    for (const h of hidden) h.visible = true;

    // 4. ink edges (supersampled)
    const eu = this.edge.u;
    eu.uRs.value = (o.rs ?? 3.6) * this.ss;
    eu.uRc.value = (o.rc ?? 2.2) * this.ss;
    eu.uCrease.value = o.crease ?? 0.8;
    eu.uInk.value = srgb(o.ink ?? '#0b0910');
    r.setRenderTarget(this.rtComp);
    r.clear(true, true, true);
    this.edge.render(r, this.rtComp);
    if (o.hud) {
      r.clearDepth();
      r.render(o.hud.scene, o.hud.camera);
    }

    // 5. downsample + print texture
    const fu = this.final.u;
    fu.uGrain.value = o.grain ?? 0.05;
    fu.uSpecks.value = o.specks ?? 0.012;
    fu.uDarkSpecks.value = o.darkSpecks ?? 0.004;
    fu.uSpeckCol.value = srgb(o.speckColor ?? '#f4f0ff');
    fu.uVig.value = o.vignette ?? 0.25;
    fu.uMottle.value = o.mottle ?? 0.05;
    fu.uChroma.value = o.chroma ?? 0;
    fu.uFrameF.value = frame;
    this.final.render(r, o.target ?? null);
  }
}
