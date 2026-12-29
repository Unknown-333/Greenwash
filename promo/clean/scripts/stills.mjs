// Bundle once, then render named stills: node scripts/stills.mjs Comp:frame:name [...]
import { bundle } from '@remotion/bundler';
import { renderStill, selectComposition } from '@remotion/renderer';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const jobs = process.argv.slice(2).map((a) => {
  const [id, frame, name] = a.split(':');
  return { id, frame: Number(frame), name: name ?? `${id}-${frame}` };
});

const serveUrl = await bundle({ entryPoint: path.join(root, 'src', 'index.ts') });
for (const job of jobs) {
  const composition = await selectComposition({ serveUrl, id: job.id, inputProps: {} });
  const output = path.join(root, 'out', `${job.name}.png`);
  await renderStill({ serveUrl, composition, output, frame: job.frame, imageFormat: 'png', inputProps: {} });
  console.log(output);
}
