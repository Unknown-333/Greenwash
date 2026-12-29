import React from 'react';
import { AbsoluteFill } from 'remotion';
import { C, FONT, MONO, SHADOW_LIGHT } from '../theme';
import { Ground } from '../ui/Ground';
import { Sponge } from '../ui/Sponge';
import { moodAt } from '../ui/Face';

// GitHub social preview: 1920x960 here, scaled to 1280x640 after the render.
const line = (sign: '-' | '+', code: string) => (
  <div
    style={{
      padding: '8px 28px',
      borderRadius: 12,
      background: sign === '-' ? 'rgba(232,72,72,0.18)' : 'rgba(28,197,114,0.18)',
      color: sign === '-' ? '#FF9B9B' : '#7BE8AE',
      whiteSpace: 'pre',
    }}
  >
    {sign} {code}
  </div>
);

export const Social: React.FC = () => (
  <AbsoluteFill style={{ overflow: 'hidden' }}>
    <Ground seed="end" glow={{ x: 960, y: 330, r: 900, color: 'rgba(20,184,102,0.14)', opacity: 1 }} />
    <Sponge size={220} x={452} y={235} lookX={0.5} lookY={-0.1} shadow={0.6} mood={moodAt(0, [[0, 'happy']])} id="social" />
    <div style={{ position: 'absolute', left: 622, top: 112, fontFamily: FONT, fontSize: 210, fontWeight: 600, letterSpacing: '-0.045em', lineHeight: 1.1, color: C.ink }}>
      greenwash
    </div>
    <div style={{ position: 'absolute', left: 0, right: 0, top: 400, textAlign: 'center', fontFamily: FONT, fontSize: 70, fontWeight: 500, letterSpacing: '-0.03em', color: C.ink2 }}>
      Catches coding agents that <span style={{ color: C.green, fontWeight: 600 }}>weaken your tests</span>.
    </div>
    <div style={{ position: 'absolute', left: 0, right: 0, top: 550, display: 'flex', justifyContent: 'center' }}>
      <div style={{ display: 'flex', flexDirection: 'column', gap: 12, padding: 24, borderRadius: 28, background: '#141410', boxShadow: SHADOW_LIGHT, fontFamily: MONO, fontSize: 46, fontVariantLigatures: 'none' }}>
        {line('-', 'expect(total).toEqual(90)    ')}
        {line('+', 'expect(total).toBeDefined()  ')}
      </div>
    </div>
    <div style={{ position: 'absolute', left: 0, right: 0, top: 844, textAlign: 'center', fontFamily: FONT, fontSize: 40, fontWeight: 500, color: C.ink2 }}>
      JavaScript · TypeScript · Python · Go · Rust · Java (preview)
    </div>
  </AbsoluteFill>
);
