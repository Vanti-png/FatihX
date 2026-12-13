// SPDX-License-Identifier: GPL-3.0-or-later
// Nesneleri canvas'a çizen işlevler. Ekran, önizleme ve PDF aynı kodu kullanır.
import { matrix, shapeLines, worldBox } from './geometry.js';

export const FONT = '"Segoe UI", sans-serif';
export const EMOJI_FONT = '"Segoe UI Emoji", sans-serif';
export const textFont = (o) => `${o.bold ? 700 : 400} ${o.size}px ${FONT}`;

function smoothPath(ctx, pts) {
  ctx.beginPath();
  ctx.moveTo(pts[0][0], pts[0][1]);
  if (pts.length === 1) ctx.lineTo(pts[0][0] + 0.01, pts[0][1]);
  for (let i = 1; i < pts.length - 1; i++) {
    ctx.quadraticCurveTo(pts[i][0], pts[i][1], (pts[i][0] + pts[i + 1][0]) / 2, (pts[i][1] + pts[i + 1][1]) / 2);
  }
  if (pts.length > 1) ctx.lineTo(pts.at(-1)[0], pts.at(-1)[1]);
}

/** Nesneyi kendi yerel koordinatlarında çizer. */
export function drawLocal(ctx, o) {
  ctx.strokeStyle = ctx.fillStyle = o.color;
  ctx.lineCap = ctx.lineJoin = 'round';
  ctx.lineWidth = o.size;
  if (o.type === 'stroke') {
    if (o.pen === 'brush') {
      // Üçüncü değer 0-1 arası basınçtır; kalınlık parça parça değişir.
      const p = o.pts;
      for (let i = 0; i < p.length; i++) {
        // Orta noktadan orta noktaya eğri: parçalar köşesiz birleşir.
        const a = p[Math.max(0, i - 1)], b = p[i], c = p[Math.min(p.length - 1, i + 1)];
        ctx.lineWidth = Math.max(0.6, o.size * (b[2] ?? 1));
        ctx.beginPath();
        ctx.moveTo((a[0] + b[0]) / 2, (a[1] + b[1]) / 2);
        ctx.quadraticCurveTo(b[0], b[1], (b[0] + c[0]) / 2 + 0.01, (b[1] + c[1]) / 2);
        ctx.stroke();
      }
      return;
    }
    ctx.globalAlpha = o.pen === 'marker' ? 0.38 : 1;
    smoothPath(ctx, o.pts);
    ctx.stroke();
    ctx.globalAlpha = 1;
  } else if (o.type === 'shape') {
    for (const line of shapeLines(o.kind, o.a, o.b, o.size)) {
      ctx.beginPath();
      line.p.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
      if (line.c) ctx.closePath();
      if (line.c && o.fill) { ctx.globalAlpha = 0.28; ctx.fill(); ctx.globalAlpha = 1; }
      ctx.setLineDash(o.dash || line.d ? [o.size * 2.5, o.size * 2.5] : []);
      ctx.stroke();
    }
    ctx.setLineDash([]);
  } else if (o.type === 'text') {
    ctx.font = textFont(o);
    ctx.textBaseline = 'middle';
    o.text.split('\n').forEach((line, i) => ctx.fillText(line, o.x, o.y + o.size * 1.25 * (i + 0.5)));
  }
}

const scratch = document.createElement('canvas');
const scratchCtx = scratch.getContext('2d', { willReadFrequently: true });

function eraseLocal(ctx, erasures) {
  ctx.globalCompositeOperation = 'destination-out';
  ctx.strokeStyle = '#000';
  ctx.lineCap = ctx.lineJoin = 'round';
  for (const e of erasures) { ctx.lineWidth = e.size; smoothPath(ctx, e.pts); ctx.stroke(); }
  ctx.globalCompositeOperation = 'source-over';
}

/** Silgi izi olan nesneyi ayrı tuvalde hazırlar; sonuç tümüyle boşsa false döner. */
function prepare(o, k, width, height) {
  const b = worldBox(o);
  const x = Math.max(0, Math.floor(b[0] * k)), y = Math.max(0, Math.floor(b[1] * k));
  const w = Math.min(width, Math.ceil(b[2] * k)) - x, h = Math.min(height, Math.ceil(b[3] * k)) - y;
  if (w <= 0 || h <= 0) return null;
  if (scratch.width < w || scratch.height < h) { scratch.width = Math.max(scratch.width, w); scratch.height = Math.max(scratch.height, h); }
  scratchCtx.setTransform(1, 0, 0, 1, 0, 0);
  scratchCtx.clearRect(0, 0, w, h);
  scratchCtx.setTransform(k, 0, 0, k, -x, -y);
  scratchCtx.transform(...matrix(o));
  drawLocal(scratchCtx, o);
  eraseLocal(scratchCtx, o.er);
  return { x, y, w, h };
}

export function drawObject(ctx, o, k) {
  if (o.type === 'media') return;
  if (o.er?.length) {
    const r = prepare(o, k, ctx.canvas.width, ctx.canvas.height);
    if (!r) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(scratch, 0, 0, r.w, r.h, r.x, r.y, r.w, r.h);
    return;
  }
  ctx.setTransform(k, 0, 0, k, 0, 0);
  ctx.transform(...matrix(o));
  drawLocal(ctx, o);
}

/** Nesnenin ekranda görünen hiçbir pikseli kalmadıysa true. */
export function isErased(o, width, height) {
  const b = worldBox(o);
  if (b[0] < 0 || b[1] < 0 || b[2] > width || b[3] > height) return false;
  const r = prepare(o, 1, width, height);
  if (!r) return false;
  const { data } = scratchCtx.getImageData(0, 0, r.w, r.h);
  for (let i = 3; i < data.length; i += 4) if (data[i] > 24) return false;
  return true;
}

export const BACKGROUNDS = {
  none: 'Masaüstü', white: 'Beyaz', cream: 'Krem', black: 'Siyah', green: 'Yeşil tahta',
  grid: 'Kareli', lined: 'Çizgili', dots: 'Noktalı', music: 'Nota'
};

export function drawBackground(ctx, bg, w, h) {
  const fills = { white: '#ffffff', cream: '#faf3e0', black: '#15181a', green: '#1d4a3a', grid: '#ffffff', lined: '#ffffff', dots: '#ffffff', music: '#ffffff' };
  ctx.clearRect(0, 0, w, h);
  if (!fills[bg]) return;
  ctx.fillStyle = fills[bg];
  ctx.fillRect(0, 0, w, h);
  ctx.lineWidth = 1;
  const line = (x0, y0, x1, y1) => { ctx.beginPath(); ctx.moveTo(x0, y0); ctx.lineTo(x1, y1); ctx.stroke(); };
  if (bg === 'grid') {
    ctx.strokeStyle = '#bcd5ea';
    for (let x = 40.5; x < w; x += 40) line(x, 0, x, h);
    for (let y = 40.5; y < h; y += 40) line(0, y, w, y);
  } else if (bg === 'lined') {
    ctx.strokeStyle = '#a9c8e3';
    for (let y = 90.5; y < h; y += 54) line(0, y, w, y);
    ctx.strokeStyle = '#ee8f8f';
    line(110.5, 0, 110.5, h);
  } else if (bg === 'dots') {
    ctx.fillStyle = '#9db0b8';
    for (let x = 36; x < w; x += 36) for (let y = 36; y < h; y += 36) ctx.fillRect(x - 1, y - 1, 2.5, 2.5);
  } else if (bg === 'music') {
    ctx.strokeStyle = '#4d5a60';
    for (let y = 90.5; y + 72 < h; y += 170) for (let i = 0; i < 5; i++) line(40, y + i * 18, w - 40, y + i * 18);
  }
}

const loadImage = (src) => new Promise((resolve) => {
  const img = new Image();
  img.onload = () => resolve(img);
  img.onerror = () => resolve(null);
  img.src = `/${src}`;
});

/** Sayfanın tamamını (zemin, görseller, çizim) tek tuvalde birleştirir. */
export async function composePage(page, w, h) {
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  drawBackground(ctx, page.bg === 'none' ? 'white' : page.bg, w, h);
  for (const o of page.objects.filter((item) => item.type === 'media')) {
    ctx.setTransform(...matrix(o));
    if (o.emoji) {
      ctx.font = `${o.h}px ${EMOJI_FONT}`;
      ctx.textBaseline = 'middle';
      ctx.textAlign = 'center';
      ctx.fillStyle = '#000';
      ctx.fillText(o.emoji, o.x + o.w / 2, o.y + o.h / 2);
      ctx.textAlign = 'left';
    } else {
      const img = await loadImage(o.src);
      if (img) ctx.drawImage(img, o.x, o.y, o.w, o.h);
    }
  }
  for (const o of page.objects) drawObject(ctx, o, 1);
  return canvas;
}
