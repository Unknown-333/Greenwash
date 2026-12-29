import React, {useEffect, useLayoutEffect, useRef, useState} from 'react';
import {cancelRender, continueRender, delayRender, useCurrentFrame, useVideoConfig} from 'remotion';
import * as THREE from 'three';

export type SceneImpl = {
  /** Draw frame `frame` synchronously into the renderer's canvas. */
  render: (frame: number, fps: number) => void;
};

export type StageCtx = {
  renderer: THREE.WebGLRenderer;
  width: number;
  height: number;
};

export type SceneFactory = (ctx: StageCtx) => Promise<SceneImpl>;

/**
 * One WebGL canvas driven by Remotion's frame clock. The scene is built once
 * (fonts, textures, geometry) under delayRender, then every frame is drawn
 * synchronously in a layout effect so the screenshot always sees that frame.
 */
export const ThreeStage: React.FC<{factory: SceneFactory}> = ({factory}) => {
  const frame = useCurrentFrame();
  const {width, height, fps} = useVideoConfig();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [impl, setImpl] = useState<SceneImpl | null>(null);
  const [initHandle] = useState(() => delayRender('three: build scene', {timeoutInMilliseconds: 120000}));
  const continued = useRef(false);

  useEffect(() => {
    THREE.ColorManagement.enabled = false;
    const renderer = new THREE.WebGLRenderer({
      canvas: canvasRef.current!,
      antialias: false,
      alpha: false,
      preserveDrawingBuffer: true,
      powerPreference: 'high-performance',
    });
    renderer.setPixelRatio(1);
    renderer.setSize(width, height, false);
    renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
    renderer.autoClear = false;
    factory({renderer, width, height})
      .then((i) => setImpl(() => i))
      .catch((e) => cancelRender(e));
    return () => {
      renderer.dispose();
      renderer.forceContextLoss();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useLayoutEffect(() => {
    if (!impl) return;
    try {
      impl.render(frame, fps);
    } catch (e) {
      cancelRender(e as Error);
    }
    if (!continued.current) {
      continued.current = true;
      continueRender(initHandle);
    }
  }, [impl, frame, fps, initHandle]);

  return <canvas ref={canvasRef} width={width} height={height} style={{width, height, display: 'block'}} />;
};
