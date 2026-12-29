import React, { useEffect, useState } from "react";
import { continueRender, delayRender, staticFile } from "remotion";

// Font families used across the film. All are SIL OFL fonts from Fontsource,
// copied into public/fonts so renders never hit the network.
export const F = {
  display: "Anton", // chunky condensed comic letters
  round: "Lilita One", // rounded chunky letters for the pixel worlds
  mono: "JetBrains Mono", // code on cards
  pixel: "Silkscreen", // tiny pixel signage
  pixel2: "Press Start 2P",
  ui: "Space Grotesk", // end card
} as const;

const FILES: [string, string, string][] = [
  [F.display, "anton-latin-400-normal.woff2", "400"],
  [F.round, "lilita-one-latin-400-normal.woff2", "400"],
  [F.mono, "jetbrains-mono-latin-700-normal.woff2", "700"],
  [F.mono, "jetbrains-mono-latin-800-normal.woff2", "800"],
  [F.pixel, "silkscreen-latin-400-normal.woff2", "400"],
  [F.pixel, "silkscreen-latin-700-normal.woff2", "700"],
  [F.pixel2, "press-start-2p-latin-400-normal.woff2", "400"],
  [F.ui, "space-grotesk-latin-700-normal.woff2", "700"],
];

let loading: Promise<void> | null = null;
const loadAll = () => {
  if (!loading) {
    loading = Promise.all(
      FILES.map(async ([family, file, weight]) => {
        const face = new FontFace(family, `url(${staticFile(`fonts/${file}`)})`, { weight });
        await face.load();
        (document.fonts as unknown as { add: (f: FontFace) => void }).add(face);
      }),
    ).then(() => undefined);
  }
  return loading;
};

// Renders children only once every font is loaded, so canvas text and
// measured SVG layouts never fall back to a system font.
export const FontGate: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [ready, setReady] = useState(false);
  const [handle] = useState(() => delayRender("fonts"));
  useEffect(() => {
    loadAll().then(() => {
      setReady(true);
      continueRender(handle);
    });
  }, [handle]);
  return ready ? <>{children}</> : null;
};

// Width of a string in a font, for laying out per-letter SVG text.
const measureCanvas = typeof document !== "undefined" ? document.createElement("canvas") : null;
export const measure = (text: string, family: string, size: number, weight = "400") => {
  const ctx = measureCanvas!.getContext("2d")!;
  ctx.font = `${weight} ${size}px "${family}"`;
  return ctx.measureText(text).width;
};
