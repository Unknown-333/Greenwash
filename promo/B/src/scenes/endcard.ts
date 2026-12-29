import {canvasTex, rr, INK} from '../engine/tex';
import {GREEN} from '../engine/models';

/** End-card HUD pieces, each drawn at its on-screen pixel size so text stays sharp. */
export const TAGLINE = 'Make green mean it.';
export const URL = 'github.com/Unknown-333/Greenwash';
export const CTA = '\u2605 Star it on GitHub';

export const taglineTex = (w: number, h: number, size: number) =>
  canvasTex(w, h, (c) => {
    c.textAlign = 'center';
    c.textBaseline = 'middle';
    c.lineJoin = 'round';
    c.font = `${size}px Lilita`;
    c.lineWidth = size * 0.2;
    c.strokeStyle = INK;
    c.strokeText(TAGLINE, w / 2, h / 2 + size * 0.06);
    c.fillStyle = '#ffffff';
    c.fillText(TAGLINE, w / 2, h / 2 + size * 0.06);
  });

export const urlTex = (w: number, h: number, size: number, face = '800 {s}px JBM') =>
  canvasTex(w, h, (c) => {
    c.fillStyle = INK;
    rr(c, 0, 0, w, h, h * 0.3);
    c.fill();
    c.strokeStyle = GREEN;
    c.lineWidth = 5;
    rr(c, 6, 6, w - 12, h - 12, h * 0.26);
    c.stroke();
    c.textAlign = 'center';
    c.textBaseline = 'middle';
    let s = size;
    c.font = face.replace('{s}', String(s));
    while (c.measureText(URL).width > w - 40 && s > 30) c.font = face.replace('{s}', String(--s));
    c.fillStyle = '#f4f0ff';
    c.fillText(URL, w / 2, h / 2 + 2);
  });

export const ctaTex = (w: number, h: number, size: number) =>
  canvasTex(w, h, (c) => {
    const r = (h - 14) / 2;
    c.fillStyle = INK;
    rr(c, 12, 12, w - 14, h - 14, r);
    c.fill();
    c.fillStyle = GREEN;
    rr(c, 2, 2, w - 14, h - 14, r);
    c.fill();
    c.strokeStyle = INK;
    c.lineWidth = 7;
    rr(c, 4, 4, w - 18, h - 18, r);
    c.stroke();
    c.textAlign = 'center';
    c.textBaseline = 'middle';
    c.lineJoin = 'round';
    c.font = `${size}px Lilita`;
    c.lineWidth = size * 0.18;
    c.strokeStyle = INK;
    c.strokeText(CTA, (w - 14) / 2 + 2, (h - 14) / 2 + 6);
    c.fillStyle = '#ffffff';
    c.fillText(CTA, (w - 14) / 2 + 2, (h - 14) / 2 + 6);
  });
