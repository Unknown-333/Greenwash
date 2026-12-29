// node scripts/render.mjs <Comp> <out.mp4> [scale] [crf]
// Renders with at most 5 parallel frames, H.264 High, yuv420p.
import { bundle } from '@remotion/bundler';
import { renderMedia, selectComposition } from '@remotion/renderer';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const [id, out, scale = '1', crf = '18'] = process.argv.slice(2);
const serveUrl = await bundle({ entryPoint: path.join(root, 'src', 'index.ts') });
const composition = await selectComposition({ serveUrl, id, inputProps: {} });
let last = -1;
const t0 = Date.now();
await renderMedia({
  serveUrl,
  composition,
  codec: 'h264',
  outputLocation: path.resolve(root, out),
  concurrency: 5,
  scale: Number(scale),
  crf: Number(crf),
  pixelFormat: 'yuv420p',
  x264Preset: 'medium',
  inputProps: {},
  onProgress: ({ progress }) => {
    const p = Math.floor(progress * 20);
    if (p !== last) {
      last = p;
      console.log(`${(progress * 100).toFixed(0)}% ${((Date.now() - t0) / 1000).toFixed(0)}s`);
    }
  },
});
console.log('done', out, ((Date.now() - t0) / 1000).toFixed(0) + 's');
