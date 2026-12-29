import React from 'react';

// "Your agent": a generic violet bot ball with an antenna. Original art, no brand.
export const AgentBot: React.FC<{ size: number; id?: string; blink?: number }> = ({ size, id = 'ag', blink = 0 }) => {
  const g = (n: string) => `${id}-${n}`;
  const eh = 22 * (1 - 0.85 * blink);
  return (
    <svg width={size} height={size} viewBox="-60 -66 120 126" style={{ overflow: 'visible', display: 'block' }}>
      <defs>
        <radialGradient id={g('b')} cx="-18" cy="-22" r="90" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#B4A9FF" />
          <stop offset="0.35" stopColor="#8A78FF" />
          <stop offset="0.8" stopColor="#5F48F0" />
          <stop offset="1" stopColor="#4C35DB" />
        </radialGradient>
        <radialGradient id={g('s')} cx="0.5" cy="0.5" r="0.5">
          <stop offset="0" stopColor="#FFFFFF" stopOpacity="0.85" />
          <stop offset="1" stopColor="#FFFFFF" stopOpacity="0" />
        </radialGradient>
        <filter id={g('e')} x="-50%" y="-50%" width="200%" height="200%">
          <feDropShadow dx="0" dy="1.6" stdDeviation="1.4" floodColor="#2A1A9A" floodOpacity="0.5" />
        </filter>
      </defs>
      <line x1="6" y1="-44" x2="12" y2="-60" stroke="#5F48F0" strokeWidth="5" strokeLinecap="round" />
      <circle cx="12.5" cy="-61" r="7" fill="#8A78FF" />
      <circle cx="0" cy="0" r="50" fill={`url(#${g('b')})`} />
      <ellipse cx="-20" cy="-24" rx="20" ry="12" transform="rotate(-35 -20 -24)" fill={`url(#${g('s')})`} />
      <g filter={`url(#${g('e')})`}>
        <rect x="-7" y={-eh / 2 - 4} width="13" height={eh} rx="6.5" fill="#FFFFFF" />
        <rect x="16" y={-eh / 2 - 4} width="13" height={eh} rx="6.5" fill="#FFFFFF" />
      </g>
    </svg>
  );
};
