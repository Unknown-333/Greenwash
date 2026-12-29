import React from 'react';
import {Composition} from 'remotion';
import {ThreeStage, SceneFactory} from './engine/stage';
import {Film, FILM_SECONDS} from './Film';
import {s1} from './scenes/s1';
import {s2} from './scenes/s2';
import {s3} from './scenes/s3';
import {s4} from './scenes/s4';
import {s5} from './scenes/s5';
import {s6} from './scenes/s6';
import {s7} from './scenes/s7';

const SHOTS: Record<string, SceneFactory> = {s1, s2, s3, s4, s5, s6, s7};

const Frame: React.FC<{shot: string}> = ({shot}) => <ThreeStage factory={SHOTS[shot]} />;

export const Root: React.FC = () => (
  <>
    <Composition id="Frame" component={Frame} durationInFrames={600} fps={60} width={1920} height={1080} defaultProps={{shot: 's1'}} />
    <Composition id="FrameSq" component={Frame} durationInFrames={600} fps={60} width={1080} height={1080} defaultProps={{shot: 's1'}} />
    <Composition id="Film" component={Film} durationInFrames={Math.round(FILM_SECONDS * 60)} fps={60} width={1920} height={1080} />
    <Composition id="FilmSq" component={Film} durationInFrames={Math.round(FILM_SECONDS * 60)} fps={60} width={1080} height={1080} />
  </>
);
