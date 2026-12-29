import { continueRender, delayRender, staticFile } from 'remotion';

const faces: [string, string, number][] = [
  ['Inter Tight', 'inter-tight-latin-400-normal.woff2', 400],
  ['Inter Tight', 'inter-tight-latin-500-normal.woff2', 500],
  ['Inter Tight', 'inter-tight-latin-600-normal.woff2', 600],
  ['Inter Tight', 'inter-tight-latin-700-normal.woff2', 700],
  ['Inter Tight', 'inter-tight-latin-800-normal.woff2', 800],
  ['JetBrains Mono', 'jetbrains-mono-latin-400-normal.woff2', 400],
  ['JetBrains Mono', 'jetbrains-mono-latin-500-normal.woff2', 500],
  ['JetBrains Mono', 'jetbrains-mono-latin-700-normal.woff2', 700],
];

let started = false;

// Loads every face once, holding the render until all of them are ready.
export const loadFonts = () => {
  if (started || typeof document === 'undefined') return;
  started = true;
  const handle = delayRender('fonts');
  Promise.all(
    faces.map(([family, file, weight]) => {
      const face = new FontFace(family, `url(${staticFile(`fonts/${file}`)}) format('woff2')`, {
        weight: String(weight),
      });
      return face.load().then((f) => {
        document.fonts.add(f);
      });
    }),
  )
    .then(() => continueRender(handle))
    .catch((err) => {
      console.error(err);
      continueRender(handle);
    });
};
