// One palette for the whole film. Accent is signal green; red only marks failures.
export const C = {
  ink: '#0E0F0C',
  ink2: '#3A3B36',
  mute: '#8A877F',
  groundTop: '#F4F3EF',
  groundBottom: '#F4E7D8',
  paper: '#FFFFFF',
  green: '#14B866',
  greenDeep: '#0B9A52',
  greenSoft: '#D9F5E3',
  greenPanelTop: '#E3F7EA',
  greenPanelBottom: '#C4EED3',
  red: '#E5484D',
  redSoft: '#FDE3E1',
  agent: '#6D5BF6',
  night: '#0F100E',
  card: '#121311',
  yellow: '#FFD23F',
};

export const FONT = `'Inter Tight', 'Inter', 'Segoe UI', sans-serif`;
export const MONO = `'JetBrains Mono', Consolas, monospace`;

// Soft layered shadow used by every light card: contact, mid and far layers.
export const SHADOW_LIGHT = [
  '0 1px 1px rgba(64, 44, 24, 0.05)',
  '0 3px 6px rgba(64, 44, 24, 0.05)',
  '0 10px 20px rgba(64, 44, 24, 0.06)',
  '0 24px 48px rgba(64, 44, 24, 0.08)',
  '0 48px 96px rgba(64, 44, 24, 0.08)',
].join(', ');

export const SHADOW_DARK = [
  '0 1px 2px rgba(20, 14, 8, 0.18)',
  '0 6px 12px rgba(20, 14, 8, 0.14)',
  '0 18px 36px rgba(20, 14, 8, 0.14)',
  '0 40px 80px rgba(20, 14, 8, 0.14)',
].join(', ');
