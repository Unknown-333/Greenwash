import React from 'react';
import { AbsoluteFill } from 'remotion';
import { MOODS } from '../ui/Face';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';

// A bench for the mascot: every mood side by side.
export const Lab: React.FC = () => (
  <AbsoluteFill>
    <Ground seed="lab" />
    {Object.keys(MOODS).map((k, i) => (
      <React.Fragment key={k}>
        <Sponge size={340} x={330 + (i % 3) * 630} y={290 + Math.floor(i / 3) * 500} mood={MOODS[k]} id={`l${i}`} />
        <div style={{ position: 'absolute', left: 330 + (i % 3) * 630 - 150, width: 300, top: 470 + Math.floor(i / 3) * 500, textAlign: 'center', fontFamily: 'Inter Tight', fontSize: 36 }}>{k}</div>
      </React.Fragment>
    ))}
  </AbsoluteFill>
);
