import * as THREE from 'three';
import {GLSL_FRAG} from './glsl';
import {G} from './materials';
import {FullscreenPass, PU} from './print';
import {srgb} from './util';

/**
 * Comic-print backdrop, all in screen space (output px):
 * sunburst rays, a soft disc behind the subject, halftone dot field, fine tooth,
 * and hatched drop shadows read from the caster mask.
 */
const COMIC_BG = /* glsl */ `
${GLSL_FRAG}
uniform sampler2D tMask;
uniform vec2 uShadowOff;
uniform vec3 cBase, cRay, cDot, cDisc, cHatch;
uniform vec2 uCenter, uDiscC;
uniform float uRays, uRayRot, uRayAmt, uDiscR, uDiscAmt, uDotCell, uDotAmt, uDotMin, uHatchAmt, uStripe, uStripeAmt;
uniform float uFloorY, uFloorAmt;
uniform vec3 cFloorA, cFloorB, cFloorLine;
void main(){
  vec2 fp = fragPx();
  vec2 res = uRes;
  vec3 col = cBase;
  vec2 d = fp - uCenter;
  float ang = atan(d.y, d.x) + uRayRot;
  float rays = step(0.5, fract(ang / 6.2831853 * uRays));
  col = mix(col, cRay, rays * uRayAmt);
  // vertical wallpaper stripes
  float st = step(0.5, fract(fp.x / uStripe));
  col = mix(col, cRay, st * uStripeAmt);
  // halftone: dots grow toward the frame edges and on the darker rays
  float r = length((fp - res * 0.5) / res.y);
  float tone = mix(uDotMin, 1.0, smoothstep(0.15, 0.95, r)) * uDotAmt;
  tone = clamp(tone + rays * uRayAmt * 0.08, 0.0, 1.0);
  col = mix(col, cDot, halftone(fp, tone, uDotCell, 0.785) * 0.9);
  // disc behind the subject (clean, no dots)
  float disc = 1.0 - smoothstep(uDiscR - 1.5, uDiscR + 1.5, length(fp - uDiscC));
  col = mix(col, cDisc, disc * uDiscAmt);
  // floor band (checker drawn by 3D floor when present; this is a flat fallback)
  if (uFloorAmt > 0.0 && fp.y < uFloorY) {
    col = mix(col, cFloorA, uFloorAmt);
  }
  // hatch shadow from casters
  vec2 suv = (gl_FragCoord.xy - uShadowOff * uSS) / (uRes * uSS);
  float m = texture2D(tMask, suv).r;
  float hat = hatch(fp, 9.0, 0.42, 0.785);
  col = mix(col, cHatch, m * hat * uHatchAmt);
  // print tooth
  col *= 1.0 + (fbm(fp * 0.05) - 0.5) * 0.06;
  gl_FragColor = vec4(col, 1.0);
}
`;

export type ComicBgOpts = {
  base: string;
  ray?: string;
  dot?: string;
  disc?: string;
  hatch?: string;
  center?: [number, number];
  rays?: number;
  rayRot?: number;
  rayAmt?: number;
  discC?: [number, number];
  discR?: number;
  discAmt?: number;
  dotCell?: number;
  dotAmt?: number;
  dotMin?: number;
  hatchAmt?: number;
  stripe?: number;
  stripeAmt?: number;
};

export const comicBg = (o: ComicBgOpts) =>
  new FullscreenPass(COMIC_BG, {
    ...G,
    tMask: PU.tMask,
    uShadowOff: PU.uShadowOff,
    cBase: {value: srgb(o.base)},
    cRay: {value: srgb(o.ray ?? o.base)},
    cDot: {value: srgb(o.dot ?? '#000000')},
    cDisc: {value: srgb(o.disc ?? o.base)},
    cHatch: {value: srgb(o.hatch ?? '#0b0910')},
    uCenter: {value: new THREE.Vector2(...(o.center ?? [960, 540]))},
    uDiscC: {value: new THREE.Vector2(...(o.discC ?? [960, 540]))},
    uRays: {value: o.rays ?? 18},
    uRayRot: {value: o.rayRot ?? 0},
    uRayAmt: {value: o.rayAmt ?? 0},
    uDiscR: {value: o.discR ?? 0},
    uDiscAmt: {value: o.discAmt ?? 0},
    uDotCell: {value: o.dotCell ?? 14},
    uDotAmt: {value: o.dotAmt ?? 0},
    uDotMin: {value: o.dotMin ?? 0.15},
    uHatchAmt: {value: o.hatchAmt ?? 1},
    uStripe: {value: o.stripe ?? 120},
    uStripeAmt: {value: o.stripeAmt ?? 0},
    uFloorY: {value: 0},
    uFloorAmt: {value: 0},
    cFloorA: {value: srgb('#000000')},
    cFloorB: {value: srgb('#000000')},
    cFloorLine: {value: srgb('#000000')},
  });

/** Pixel-world sky, rendered at low resolution then dithered: gradient stops, sun, stars, fbm clouds. */
const SKY = /* glsl */ `
${GLSL_FRAG}
uniform vec3 c0, c1, c2, c3, cSun, cGlow, cStar, cCloud, cCloudSh;
uniform float s1, s2, uSunR, uGlow, uStars, uClouds, uCloudY, uCloudScale, uT, uHorizon;
uniform vec2 uSun;
void main(){
  vec2 fp = fragPx();
  float y = fp.y / uRes.y;
  vec3 col = mix(c0, c1, smoothstep(0.0, s1, y));
  col = mix(col, c2, smoothstep(s1, s2, y));
  col = mix(col, c3, smoothstep(s2, 1.0, y));
  float ds = length(fp - uSun) ;
  col = mix(col, cGlow, (1.0 - smoothstep(0.0, uGlow, ds)) * 0.75);
  col = mix(col, cSun, 1.0 - smoothstep(uSunR - 0.8, uSunR + 0.8, ds));
  if (uStars > 0.0) {
    vec2 c = floor(fp / 3.0);
    float h = hash12(c);
    float tw = 0.6 + 0.4 * sin(uT * 3.0 + h * 40.0);
    col = mix(col, cStar, step(1.0 - uStars, h) * tw * smoothstep(uHorizon, uHorizon + 0.15, y));
  }
  if (uClouds > 0.0) {
    vec2 q = vec2(fp.x / uRes.y, (fp.y / uRes.y - uCloudY) * 3.2) * uCloudScale + vec2(uT * 0.02, 0.0);
    float n = fbm(q * 2.2);
    float band = exp(-pow((y - uCloudY) * 7.0, 2.0));
    float cl = smoothstep(0.52, 0.6, n * band + band * 0.35) * uClouds;
    float sh = smoothstep(0.5, 0.75, fbm(q * 2.2 + vec2(0.0, 0.25)));
    col = mix(col, mix(cCloud, cCloudSh, sh * 0.8), cl);
  }
  gl_FragColor = vec4(col, 1.0);
}
`;

export type SkyOpts = {
  c0: string;
  c1: string;
  c2: string;
  c3: string;
  s1?: number;
  s2?: number;
  sun?: [number, number];
  sunR?: number;
  sunCol?: string;
  glow?: number;
  glowCol?: string;
  stars?: number;
  starCol?: string;
  clouds?: number;
  cloudY?: number;
  cloudScale?: number;
  cloud?: string;
  cloudSh?: string;
  horizon?: number;
};

export const skyBg = (o: SkyOpts) =>
  new FullscreenPass(SKY, {
    ...G,
    c0: {value: srgb(o.c0)},
    c1: {value: srgb(o.c1)},
    c2: {value: srgb(o.c2)},
    c3: {value: srgb(o.c3)},
    s1: {value: o.s1 ?? 0.35},
    s2: {value: o.s2 ?? 0.7},
    uSun: {value: new THREE.Vector2(...(o.sun ?? [-999, -999]))},
    uSunR: {value: o.sunR ?? 0},
    cSun: {value: srgb(o.sunCol ?? '#ffb26b')},
    uGlow: {value: o.glow ?? 1},
    cGlow: {value: srgb(o.glowCol ?? '#ffd9a8')},
    uStars: {value: o.stars ?? 0},
    cStar: {value: srgb(o.starCol ?? '#ffffff')},
    uClouds: {value: o.clouds ?? 0},
    uCloudY: {value: o.cloudY ?? 0.7},
    uCloudScale: {value: o.cloudScale ?? 1},
    cCloud: {value: srgb(o.cloud ?? '#ffffff')},
    cCloudSh: {value: srgb(o.cloudSh ?? '#b9b2ff')},
    uT: {value: 0},
    uHorizon: {value: o.horizon ?? 0},
  });

/**
 * Ordered (Bayer 4x4) dither of a low-res frame to a few levels per channel, with a
 * saturation lift so the quantised colours stay rich. Output stays low-res: upscale with
 * nearest sampling.
 */
const DITHER = /* glsl */ `
uniform sampler2D tIn;
uniform vec2 uIn;
uniform float uLevels, uSat, uContrast;
void main(){
  vec2 fp = gl_FragCoord.xy;
  vec3 c = texture2D(tIn, fp / uIn).rgb;
  float l = dot(c, vec3(0.299, 0.587, 0.114));
  c = mix(vec3(l), c, uSat);
  c = (c - 0.5) * uContrast + 0.5;
  float b = bayer4(fp) - 0.5;
  c = floor(clamp(c, 0.0, 1.0) * uLevels + 0.5 + b) / uLevels;
  gl_FragColor = vec4(clamp(c, 0.0, 1.0), 1.0);
}
`;

export class DitherPass {
  pass: FullscreenPass;
  rt: THREE.WebGLRenderTarget;
  constructor(public renderer: THREE.WebGLRenderer, w: number, h: number, input: THREE.Texture) {
    this.rt = new THREE.WebGLRenderTarget(w, h, {
      minFilter: THREE.NearestFilter,
      magFilter: THREE.NearestFilter,
      generateMipmaps: false,
      depthBuffer: false,
    });
    this.pass = new FullscreenPass(DITHER, {
      tIn: {value: input},
      uIn: {value: new THREE.Vector2(w, h)},
      uLevels: {value: 7},
      uSat: {value: 1.1},
      uContrast: {value: 1.0},
    });
  }
  render() {
    this.pass.render(this.renderer, this.rt);
    return this.rt.texture;
  }
}

/** Draw a texture full screen with nearest sampling (the upscaled pixel layer). */
export const texBg = (tex: THREE.Texture) =>
  new FullscreenPass(
    /* glsl */ `
${GLSL_FRAG}
uniform sampler2D tIn;
void main(){ gl_FragColor = vec4(texture2D(tIn, gl_FragCoord.xy / (uRes * uSS)).rgb, 1.0); }
`,
    {...G, tIn: {value: tex}},
  );
