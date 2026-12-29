import React from 'react';
import { Composition } from 'remotion';
import { FPS } from './anim';
import { loadFonts } from './fonts';
import { Intro, INTRO_LEN } from './scenes/Intro';
import { Lab } from './scenes/Lab';
import { DidThey, DIDTHEY_LEN } from './scenes/DidThey';
import { Terminal, TERMINAL_LEN } from './scenes/Terminal';
import { Caught, CAUGHT_LEN } from './scenes/Caught';
import { End, END_LEN } from './scenes/End';
import { Messages, MESSAGES_LEN } from './scenes/Messages';
import { Night, NIGHT_LEN } from './scenes/Night';
import { Split, SPLIT_LEN } from './scenes/Split';
import { Agents, AGENTS_LEN } from './scenes/Agents';
import { Kinds, KINDS_LEN } from './scenes/Kinds';
import { Film, FILM_LEN } from './film/Film';
import { Social } from './scenes/Social';

loadFonts();

const FilmSquare: React.FC = () => <Film sq />;

const W = 1920;
const H = 1080;

export const Root: React.FC = () => (
  <>
    <Composition id="Film" component={Film} durationInFrames={FILM_LEN} fps={FPS} width={W} height={H} />
    <Composition id="FilmSquare" component={FilmSquare} durationInFrames={FILM_LEN} fps={FPS} width={1080} height={1080} />
    <Composition id="Agents" component={Agents} durationInFrames={AGENTS_LEN} fps={FPS} width={W} height={H} />
    <Composition id="Kinds" component={Kinds} durationInFrames={KINDS_LEN} fps={FPS} width={W} height={H} />
    <Composition id="Intro" component={Intro} durationInFrames={INTRO_LEN} fps={FPS} width={W} height={H} />
    <Composition id="Split" component={Split} durationInFrames={SPLIT_LEN} fps={FPS} width={W} height={H} />
    <Composition id="Messages" component={Messages} durationInFrames={MESSAGES_LEN} fps={FPS} width={W} height={H} />
    <Composition id="Night" component={Night} durationInFrames={NIGHT_LEN} fps={FPS} width={W} height={H} />
    <Composition id="DidThey" component={DidThey} durationInFrames={DIDTHEY_LEN} fps={FPS} width={W} height={H} />
    <Composition id="Terminal" component={Terminal} durationInFrames={TERMINAL_LEN} fps={FPS} width={W} height={H} />
    <Composition id="Caught" component={Caught} durationInFrames={CAUGHT_LEN} fps={FPS} width={W} height={H} />
    <Composition id="End" component={End} durationInFrames={END_LEN} fps={FPS} width={W} height={H} />
    <Composition id="Lab" component={Lab} durationInFrames={1} fps={FPS} width={W} height={H} />
    <Composition id="Social" component={Social} durationInFrames={1} fps={FPS} width={W} height={960} />
  </>
);
