// SPDX-License-Identifier: GPL-3.0-or-later
// Çizim nesnelerinin saf (DOM'suz) geometrisi.
// Her nesne yerel koordinatlarda durur; t = {x, y, r, s} dönüşümü kutu merkezine göre uygulanır.

export const IDENTITY = Object.freeze({ x: 0, y: 0, r: 0, s: 1 });
export const SHAPES = ['line', 'arrow', 'doubleArrow', 'rect', 'ellipse', 'triangle', 'rightTriangle', 'diamond',
  'parallelogram', 'trapezoid', 'pentagon', 'hexagon', 'star', 'cube', 'cylinder', 'cone', 'axes', 'numberLine'];

const ellipse = (cx, cy, rx, ry, from = 0, to = Math.PI * 2) => Array.from({ length: 65 }, (_, i) => {
  const a = from + ((to - from) * i) / 64;
  return [cx + rx * Math.cos(a), cy + ry * Math.sin(a)];
});

function arrowHead(from, to, size) {
  const a = Math.atan2(to[1] - from[1], to[0] - from[0]);
  const len = Math.min(12 + size * 3, Math.hypot(to[0] - from[0], to[1] - from[1]) * 0.35);
  const wing = (d) => [to[0] - len * Math.cos(a + d), to[1] - len * Math.sin(a + d)];
  return { p: [wing(0.5), to, wing(-0.5)] };
}

/** Şekli çoklu çizgilere çevirir: p noktalar, c kapalı mı, d kesikli mi. */
export function shapeLines(kind, a, b, size = 4) {
  const [x0, x1] = [Math.min(a[0], b[0]), Math.max(a[0], b[0])];
  const [y0, y1] = [Math.min(a[1], b[1]), Math.max(a[1], b[1])];
  const w = x1 - x0, h = y1 - y0, cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
  const poly = (...pts) => [{ p: pts.map(([u, v]) => [x0 + u * w, y0 + v * h]), c: true }];
  const regular = (n, inner) => {
    const count = inner ? n * 2 : n;
    return [{ c: true, p: Array.from({ length: count }, (_, i) => {
      const t = -Math.PI / 2 + (i * 2 * Math.PI) / count, k = inner && i % 2 ? inner : 1;
      return [cx + (w / 2) * k * Math.cos(t), cy + (h / 2) * k * Math.sin(t)];
    }) }];
  };
  switch (kind) {
    case 'line': return [{ p: [a, b] }];
    case 'arrow': return [{ p: [a, b] }, arrowHead(a, b, size)];
    case 'doubleArrow': return [{ p: [a, b] }, arrowHead(a, b, size), arrowHead(b, a, size)];
    case 'ellipse': return [{ p: ellipse(cx, cy, w / 2, h / 2), c: true }];
    case 'triangle': return poly([0.5, 0], [1, 1], [0, 1]);
    case 'rightTriangle': return poly([0, 0], [1, 1], [0, 1]);
    case 'diamond': return poly([0.5, 0], [1, 0.5], [0.5, 1], [0, 0.5]);
    case 'parallelogram': return poly([0.25, 0], [1, 0], [0.75, 1], [0, 1]);
    case 'trapezoid': return poly([0.25, 0], [0.75, 0], [1, 1], [0, 1]);
    case 'pentagon': return regular(5);
    case 'hexagon': return regular(6);
    case 'star': return regular(5, 0.42);
    case 'cube': {
      const d = Math.min(w, h) * 0.28, fx = x1 - d, fy = y0 + d;
      return [
        { p: [[x0, fy], [fx, fy], [fx, y1], [x0, y1]], c: true },
        { p: [[x0, fy], [x0 + d, y0], [x1, y0], [x1, y1 - d], [fx, y1]] },
        { p: [[fx, fy], [x1, y0]] },
        { p: [[x0, y1], [x0 + d, y1 - d], [x1, y1 - d]], d: true },
        { p: [[x0 + d, y0], [x0 + d, y1 - d]], d: true }
      ];
    }
    case 'cylinder': {
      const ry = Math.min(h * 0.14, w * 0.25);
      return [
        { p: ellipse(cx, y0 + ry, w / 2, ry), c: true },
        { p: [[x0, y0 + ry], ...ellipse(cx, y1 - ry, w / 2, ry, Math.PI, 0), [x1, y0 + ry]] },
        { p: ellipse(cx, y1 - ry, w / 2, ry, Math.PI, Math.PI * 2), d: true }
      ];
    }
    case 'cone': {
      const ry = Math.min(h * 0.14, w * 0.25);
      return [
        { p: [[cx, y0], ...ellipse(cx, y1 - ry, w / 2, ry, Math.PI, 0)], c: true },
        { p: ellipse(cx, y1 - ry, w / 2, ry, Math.PI, Math.PI * 2), d: true }
      ];
    }
    case 'axes': {
      const step = Math.max(Math.min(w, h) / 10, 12), lines = [];
      for (const [from, to] of [[[x0, cy], [x1, cy]], [[cx, y1], [cx, y0]]]) lines.push({ p: [from, to] }, arrowHead(from, to, size));
      for (let k = step; k < w / 2 - step / 2; k += step) for (const s of [-1, 1]) lines.push({ p: [[cx + s * k, cy - 5], [cx + s * k, cy + 5]] });
      for (let k = step; k < h / 2 - step / 2; k += step) for (const s of [-1, 1]) lines.push({ p: [[cx - 5, cy + s * k], [cx + 5, cy + s * k]] });
      return lines;
    }
    case 'numberLine': {
      const lines = [{ p: [[x0, cy], [x1, cy]] }, arrowHead([x0, cy], [x1, cy], size), arrowHead([x1, cy], [x0, cy], size)];
      const n = w < 100 ? 1 : 5, tick = Math.min(10, w / 6);
      for (let i = -n; i <= n; i++) lines.push({ p: [[cx + (i * w) / (2 * n + 2), cy - tick], [cx + (i * w) / (2 * n + 2), cy + tick]] });
      return lines;
    }
    default: return poly([0, 0], [1, 0], [1, 1], [0, 1]);
  }
}

/** Shift basılıyken: çizgiler 15 derecelik adımlara, diğer şekiller kareye kilitlenir. */
export function constrain(kind, a, b) {
  const dx = b[0] - a[0], dy = b[1] - a[1];
  if (['line', 'arrow', 'doubleArrow'].includes(kind)) {
    const step = Math.PI / 12, t = Math.round(Math.atan2(dy, dx) / step) * step, d = Math.hypot(dx, dy);
    return [a[0] + d * Math.cos(t), a[1] + d * Math.sin(t)];
  }
  const d = Math.max(Math.abs(dx), Math.abs(dy));
  return [a[0] + (dx < 0 ? -d : d), a[1] + (dy < 0 ? -d : d)];
}

const boxes = new WeakMap();
/** Dönüşüm uygulanmamış kutu [x0, y0, x1, y1]. Nesneler değişmez olduğundan önbelleğe alınır. */
export function localBox(o) {
  let box = boxes.get(o);
  if (box) return box;
  if (o.type === 'text' || o.type === 'media') box = [o.x, o.y, o.x + o.w, o.y + o.h];
  else {
    const pts = o.type === 'stroke' ? o.pts : shapeLines(o.kind, o.a, o.b, o.size).flatMap((l) => l.p);
    box = [Infinity, Infinity, -Infinity, -Infinity];
    for (const [x, y] of pts) box = [Math.min(box[0], x), Math.min(box[1], y), Math.max(box[2], x), Math.max(box[3], y)];
    const m = o.size / 2 + 1;
    box = [box[0] - m, box[1] - m, box[2] + m, box[3] + m];
  }
  boxes.set(o, box);
  return box;
}

const center = (o) => { const b = localBox(o); return [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2]; };

export function toWorld(o, [x, y]) {
  const t = o.t ?? IDENTITY, [cx, cy] = center(o), c = Math.cos(t.r) * t.s, s = Math.sin(t.r) * t.s;
  return [cx + t.x + (x - cx) * c - (y - cy) * s, cy + t.y + (x - cx) * s + (y - cy) * c];
}

export function toLocal(o, [x, y]) {
  const t = o.t ?? IDENTITY, [cx, cy] = center(o), c = Math.cos(t.r) / t.s, s = Math.sin(t.r) / t.s;
  const dx = x - cx - t.x, dy = y - cy - t.y;
  return [cx + dx * c + dy * s, cy - dx * s + dy * c];
}

/** Canvas için [a, b, c, d, e, f] matrisi. */
export function matrix(o) {
  const t = o.t ?? IDENTITY, [cx, cy] = center(o), c = Math.cos(t.r) * t.s, s = Math.sin(t.r) * t.s;
  return [c, s, -s, c, cx + t.x - cx * c + cy * s, cy + t.y - cx * s - cy * c];
}

export function worldBox(o) {
  const [x0, y0, x1, y1] = localBox(o);
  const p = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map((q) => toWorld(o, q));
  const xs = p.map((q) => q[0]), ys = p.map((q) => q[1]);
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
}

export function segmentDistance([px, py], [ax, ay], [bx, by]) {
  const dx = bx - ax, dy = by - ay, len = dx * dx + dy * dy;
  const k = len ? Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / len)) : 0;
  return Math.hypot(px - ax - k * dx, py - ay - k * dy);
}

const nearLine = (p, pts, closed, r) => {
  if (pts.length === 1) return Math.hypot(p[0] - pts[0][0], p[1] - pts[0][1]) <= r;
  for (let i = 1; i < pts.length; i++) if (segmentDistance(p, pts[i - 1], pts[i]) <= r) return true;
  return Boolean(closed) && segmentDistance(p, pts.at(-1), pts[0]) <= r;
};

const inside = ([x, y], pts) => {
  let hit = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [xi, yi] = pts[i], [xj, yj] = pts[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) hit = !hit;
  }
  return hit;
};

/** Dünya noktasının nesneye (tolerans payıyla) değip değmediği. Silinmiş bölgeler isabet saymaz. */
export function hitTest(o, point, tolerance = 6) {
  const p = toLocal(o, point), tol = tolerance / (o.t?.s ?? 1), b = localBox(o);
  if (p[0] < b[0] - tol || p[0] > b[2] + tol || p[1] < b[1] - tol || p[1] > b[3] + tol) return false;
  if (o.er?.some((e) => nearLine(p, e.pts, false, e.size / 2 - tol))) return false;
  if (o.type === 'stroke') return nearLine(p, o.pts, false, o.size / 2 + tol);
  if (o.type === 'shape') {
    return shapeLines(o.kind, o.a, o.b, o.size).some((l) => nearLine(p, l.p, l.c, o.size / 2 + tol) || (o.fill && l.c && inside(p, l.p)));
  }
  return true;
}

const num = (v, max = 1e5) => typeof v === 'number' && Number.isFinite(v) && Math.abs(v) <= max;
const pos = (v, max = 1e4) => num(v, max) && v > 0;
const pt = (p) => Array.isArray(p) && p.length >= 2 && p.length <= 3 && p.every((v) => num(v));
const pts = (p) => Array.isArray(p) && p.length > 0 && p.length < 2e5 && p.every(pt);
export const isColor = (c) => typeof c === 'string' && /^#[0-9a-f]{6}$/i.test(c);

/** Dosyadan gelen nesneyi doğrular; yalnızca bilinen alanları alır, geçersizse null döner. */
export function sanitize(o) {
  if (!o || typeof o !== 'object') return null;
  const out = { type: o.type };
  if (o.type === 'stroke') {
    if (!['pen', 'brush', 'marker'].includes(o.pen) || !isColor(o.color) || !pos(o.size) || !pts(o.pts)) return null;
    Object.assign(out, { pen: o.pen, color: o.color, size: o.size, pts: o.pts });
  } else if (o.type === 'shape') {
    if (!SHAPES.includes(o.kind) || !isColor(o.color) || !pos(o.size) || !pt(o.a) || !pt(o.b)) return null;
    Object.assign(out, { kind: o.kind, color: o.color, size: o.size, a: o.a, b: o.b, fill: o.fill === true, dash: o.dash === true });
  } else if (o.type === 'text' || o.type === 'media') {
    if (!num(o.x) || !num(o.y) || !pos(o.w, 1e5) || !pos(o.h, 1e5)) return null;
    Object.assign(out, { x: o.x, y: o.y, w: o.w, h: o.h });
    if (o.type === 'text') {
      if (typeof o.text !== 'string' || o.text.length > 2e4 || !isColor(o.color) || !pos(o.size)) return null;
      Object.assign(out, { text: o.text, color: o.color, size: o.size, bold: o.bold === true });
    } else if (typeof o.emoji === 'string' && o.emoji.length <= 32) out.emoji = o.emoji;
    else if (typeof o.src === 'string' && /^(stickers|media)\/[\w-]+\.(svg|gif|png|jpg|webp)$/.test(o.src)) out.src = o.src;
    else return null;
  } else return null;
  if (o.t) {
    if (!num(o.t.x) || !num(o.t.y) || !num(o.t.r) || !pos(o.t.s, 1e3)) return null;
    out.t = { x: o.t.x, y: o.t.y, r: o.t.r, s: o.t.s };
  }
  if (Array.isArray(o.er)) out.er = o.er.filter((e) => e && pos(e.size, 1e5) && pts(e.pts)).map((e) => ({ size: e.size, pts: e.pts }));
  return out;
}
