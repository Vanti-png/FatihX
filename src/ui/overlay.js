// SPDX-License-Identifier: GPL-3.0-or-later
// Ekranı kaplayan çizim katmanı: sayfalar, araçlar, seçim, sticker'lar, perde ve spot.
import { IDENTITY, constrain, hitTest, localBox, matrix, sanitize, toLocal, toWorld, worldBox } from './geometry.js';
import { BACKGROUNDS, EMOJI_FONT, FONT, composePage, drawBackground, drawLocal, drawObject, isErased, textFont } from './render.js';
import { icon } from './icons.js';

const $ = (id) => document.getElementById(id);
const stage = $('stage'), mediaLayer = $('media'), selectionBox = $('selection'), actions = $('actions'), cursor = $('cursor');
const bgCtx = $('bg').getContext('2d'), ink = $('ink').getContext('2d'), live = $('live').getContext('2d');
const DRAG_SCALE = [0.05, 40];

let state = await fx.state();
let k = devicePixelRatio;
let pages = [{ bg: 'none', objects: [], undo: [], redo: [] }];
let index = 0, selected = null, editor = null, snipStart = null;
const active = new Map(); // pointerId -> sürmekte olan çizim, şekil, silme veya taşıma
let lasers = [];
let mouse = [innerWidth / 2, innerHeight / 2], spotRadius = 170;

const page = () => pages[index];
const find = (id) => page().objects.find((o) => o.id === id);
const uid = () => crypto.randomUUID();
const at = (e) => [e.clientX, e.clientY];

// ---- Sayfa içeriği --------------------------------------------------------

function publish() {
  fx.patch({
    bg: page().bg, page: index + 1, pages: pages.length, canUndo: page().undo.length > 0, canRedo: page().redo.length > 0,
    hasContent: pages.some((p) => p.objects.length > 0)
  });
}

/** Yeni nesne listesini uygular; nesneler değiştirilmez, kopyalanır. Geri alma listeleri saklar. */
function commit(objects) {
  const p = page();
  p.undo.push(p.objects);
  if (p.undo.length > 100) p.undo.shift();
  p.redo = [];
  p.objects = objects;
  refresh();
  publish();
}
const add = (o) => commit([...page().objects, { id: uid(), ...o }]);
const replace = (objects, next) => objects.map((o) => (o.id === next.id ? next : o));

function travel(from, to) {
  if (!from.length) return;
  finishText();
  to.push(page().objects);
  page().objects = from.pop();
  refresh();
  publish();
}

// ---- Çizdirme -------------------------------------------------------------

function redrawInk() {
  ink.setTransform(1, 0, 0, 1, 0, 0);
  ink.clearRect(0, 0, ink.canvas.width, ink.canvas.height);
  for (const o of page().objects) if (o.id !== editor?.id) drawObject(ink, o, k);
}

const mediaNodes = new Map();
function syncMedia() {
  const seen = new Set();
  let order = 0;
  for (const o of page().objects) {
    if (o.type !== 'media') continue;
    seen.add(o.id);
    let node = mediaNodes.get(o.id);
    if (!node) {
      node = document.createElement(o.emoji ? 'span' : 'img');
      if (o.emoji) node.textContent = o.emoji;
      else { node.src = `/${o.src}`; node.draggable = false; node.alt = ''; }
      mediaNodes.set(o.id, node);
      mediaLayer.append(node);
    }
    const m = matrix(o);
    Object.assign(node.style, {
      width: `${o.w}px`, height: `${o.h}px`, zIndex: order++,
      transform: `matrix(${m.join()}) translate(${o.x}px, ${o.y}px)`
    });
    if (o.emoji) Object.assign(node.style, { fontSize: `${o.h}px`, lineHeight: `${o.h}px`, textAlign: 'center' });
  }
  for (const [id, node] of mediaNodes) if (!seen.has(id)) { node.remove(); mediaNodes.delete(id); }
}

function refresh() {
  if (selected && !find(selected)) selected = null;
  redrawInk();
  syncMedia();
  showSelection();
}

function drawPage() {
  bgCtx.setTransform(k, 0, 0, k, 0, 0);
  drawBackground(bgCtx, page().bg, innerWidth, innerHeight);
  refresh();
}

function resize() {
  k = devicePixelRatio;
  for (const ctx of [bgCtx, ink, live]) { ctx.canvas.width = Math.round(innerWidth * k); ctx.canvas.height = Math.round(innerHeight * k); }
  drawPage();
}

let liveQueued = false;
function queueLive() {
  if (!liveQueued) { liveQueued = true; requestAnimationFrame(drawLive); }
}
function drawLive() {
  liveQueued = false;
  live.setTransform(k, 0, 0, k, 0, 0);
  live.clearRect(0, 0, innerWidth, innerHeight);
  for (const a of active.values()) if (a.draft?.pts?.length || a.draft?.kind) drawLocal(live, a.draft);
  const now = performance.now(), life = 900;
  for (const l of lasers) l.pts = l.pts.filter((p) => now - p[2] < life);
  lasers = lasers.filter((l) => l.pts.length || l.held);
  live.lineCap = 'round';
  for (const l of lasers) {
    for (let i = 1; i < l.pts.length; i++) {
      const [a, b] = [l.pts[i - 1], l.pts[i]], fade = 1 - (now - b[2]) / life;
      for (const [width, color, alpha] of [[16, l.color, 0.22], [7, l.color, 0.8], [2.5, '#ffffff', 1]]) {
        live.globalAlpha = alpha * fade;
        live.strokeStyle = color;
        live.lineWidth = width * (0.4 + 0.6 * fade);
        live.beginPath(); live.moveTo(a[0], a[1]); live.lineTo(b[0], b[1]); live.stroke();
      }
    }
  }
  live.globalAlpha = 1;
  if (lasers.some((l) => l.pts.length)) queueLive();
}

// ---- Silgi ----------------------------------------------------------------

function eraseLive(a, from, to) {
  ink.setTransform(k, 0, 0, k, 0, 0);
  ink.globalCompositeOperation = 'destination-out';
  ink.lineCap = 'round';
  ink.lineWidth = a.size;
  ink.beginPath(); ink.moveTo(from[0], from[1]); ink.lineTo(to[0] + 0.01, to[1]); ink.stroke();
  ink.globalCompositeOperation = 'source-over';
}

function eraseObjects(a, point) {
  const hits = page().objects.filter((o) => !a.removed.has(o.id) && hitTest(o, point, a.size / 2));
  if (!hits.length) return;
  hits.forEach((o) => a.removed.add(o.id));
  // Görsel geri bildirim hemen; geçmişe tek adım olarak bırakınca yazılır.
  page().objects = page().objects.filter((o) => !a.removed.has(o.id));
  refresh();
}

function commitErase(a) {
  if (a.mode === 'object') {
    if (a.removed.size) { const result = page().objects; page().objects = a.before; commit(result); }
    return;
  }
  const xs = a.pts.map((p) => p[0]), ys = a.pts.map((p) => p[1]), r = a.size / 2;
  const area = [Math.min(...xs) - r, Math.min(...ys) - r, Math.max(...xs) + r, Math.max(...ys) + r];
  let changed = false;
  const objects = page().objects.flatMap((o) => {
    if (o.type === 'media') return [o];
    const b = worldBox(o);
    if (b[2] < area[0] || b[0] > area[2] || b[3] < area[1] || b[1] > area[3]) return [o];
    changed = true;
    const next = { ...o, er: [...(o.er ?? []), { size: a.size / (o.t?.s ?? 1), pts: a.pts.map((p) => toLocal(o, p)) }] };
    return isErased(next, innerWidth, innerHeight) ? [] : [next];
  });
  if (changed) commit(objects);
}

// ---- Seçim ----------------------------------------------------------------

function showSelection() {
  const o = selected && state.tool === 'select' ? find(selected) : null;
  selectionBox.hidden = actions.hidden = !o;
  if (!o) return;
  const t = o.t ?? IDENTITY, b = localBox(o), w = (b[2] - b[0]) * t.s, h = (b[3] - b[1]) * t.s;
  const cx = (b[0] + b[2]) / 2 + t.x, cy = (b[1] + b[3]) / 2 + t.y;
  Object.assign(selectionBox.style, { left: `${cx - w / 2}px`, top: `${cy - h / 2}px`, width: `${w}px`, height: `${h}px`, transform: `rotate(${t.r}rad)` });
  const box = worldBox(o), width = 4 * 42 + 12;
  const below = box[3] + 18 + 52 < innerHeight;
  Object.assign(actions.style, {
    left: `${Math.max(8, Math.min(cx - width / 2, innerWidth - width - 8))}px`,
    top: `${below ? box[3] + 18 : Math.max(8, box[1] - 110)}px`
  });
}

function select(id) {
  selected = id;
  showSelection();
}

function startTransform(e, o, handle) {
  const t = o.t ?? IDENTITY, b = localBox(o);
  active.set(e.pointerId, {
    kind: 'transform', id: o.id, handle, start: at(e), t, before: page().objects,
    center: [(b[0] + b[2]) / 2 + t.x, (b[1] + b[3]) / 2 + t.y]
  });
}

function moveTransform(a, p, e) {
  const o = find(a.id);
  if (!o) return;
  let t;
  if (a.handle === 'move') t = { ...a.t, x: a.t.x + p[0] - a.start[0], y: a.t.y + p[1] - a.start[1] };
  else if (a.handle === 'rotate') {
    let r = Math.atan2(p[1] - a.center[1], p[0] - a.center[0]) + Math.PI / 2;
    const step = Math.PI / 12, snap = Math.round(r / step) * step;
    if (e.shiftKey || Math.abs(r - snap) < 0.04) r = snap;
    t = { ...a.t, r };
  } else {
    const d0 = Math.hypot(a.start[0] - a.center[0], a.start[1] - a.center[1]) || 1;
    const d1 = Math.hypot(p[0] - a.center[0], p[1] - a.center[1]);
    t = { ...a.t, s: Math.max(DRAG_SCALE[0], Math.min(DRAG_SCALE[1], (a.t.s * d1) / d0)) };
  }
  page().objects = replace(page().objects, { ...o, t });
  a.changed = true;
  queueRefresh();
}

let refreshQueued = false;
function queueRefresh() {
  if (refreshQueued) return;
  refreshQueued = true;
  requestAnimationFrame(() => { refreshQueued = false; refresh(); });
}

const selectionActions = {
  duplicate() {
    const o = find(selected);
    if (!o) return;
    const t = o.t ?? IDENTITY, copy = { ...o, id: uid(), t: { ...t, x: t.x + 28, y: t.y + 28 } };
    selected = copy.id;
    commit([...page().objects, copy]);
  },
  front() {
    const o = find(selected);
    if (o) commit([...page().objects.filter((x) => x.id !== selected), o]);
  },
  back() {
    const o = find(selected);
    if (o) commit([o, ...page().objects.filter((x) => x.id !== selected)]);
  },
  remove() { if (selected) commit(page().objects.filter((o) => o.id !== selected)); }
};
for (const [name, glyph, title] of [['duplicate', 'copy', 'Çoğalt'], ['front', 'front', 'Öne getir'], ['back', 'back', 'Arkaya gönder'], ['remove', 'trash', 'Sil']]) {
  const button = document.createElement('button');
  button.innerHTML = icon(glyph);
  if (name === 'remove') button.className = 'danger';
  button.title = title;
  button.setAttribute('aria-label', title);
  button.onclick = selectionActions[name];
  actions.append(button);
}

// ---- Yazı -----------------------------------------------------------------

const measure = document.createElement('canvas').getContext('2d');
function textSize(o) {
  measure.font = textFont(o);
  const lines = o.text.split('\n');
  return { w: Math.max(o.size / 2, ...lines.map((l) => measure.measureText(l).width)), h: lines.length * o.size * 1.25 };
}

function startText(point, existing) {
  finishText();
  const area = document.createElement('textarea');
  area.className = 'note';
  area.spellcheck = false;
  editor = { area, id: existing?.id ?? null, existing, x: point[0], y: point[1] - (existing ? 0 : state.textSize * 0.6) };
  area.value = existing?.text ?? '';
  area.oninput = styleEditor;
  area.onkeydown = (e) => { e.stopPropagation(); if (e.key === 'Escape') finishText(); };
  document.body.append(area);
  styleEditor();
  if (existing) redrawInk();
  // Tıklamanın kendi odak değişikliği bittikten sonra odaklan.
  setTimeout(() => area.focus());
}

function styleEditor() {
  if (!editor) return;
  const { area, existing } = editor, scale = existing?.t?.s ?? 1;
  const style = existing ?? { size: state.textSize, bold: state.textBold, color: state.color };
  const { w, h } = textSize({ ...style, text: area.value });
  const [x, y] = existing ? toWorld(existing, [existing.x, existing.y]) : [editor.x, editor.y];
  Object.assign(area.style, {
    left: `${x}px`, top: `${y}px`, color: style.color, fontSize: `${style.size}px`, fontWeight: style.bold ? 700 : 400, fontFamily: FONT,
    width: `${w + style.size}px`, height: `${h}px`, transformOrigin: '0 0', transform: `scale(${scale}) rotate(${existing?.t?.r ?? 0}rad)`
  });
}

function finishText() {
  if (!editor) return;
  const { area, existing, x, y } = editor, text = area.value.replace(/\s+$/, '');
  editor = null;
  area.remove();
  if (existing && find(existing.id)) {
    const next = { ...existing, text, er: undefined };
    if (!text) commit(page().objects.filter((o) => o.id !== existing.id));
    else if (text !== existing.text) commit(replace(page().objects, { ...next, ...textSize(next) }));
    else refresh();
  } else if (text) {
    const o = { type: 'text', text, color: state.color, size: state.textSize, bold: state.textBold, x, y };
    add({ ...o, ...textSize(o) });
  }
}

// ---- İşaretçi olayları ----------------------------------------------------

stage.addEventListener('pointerdown', (e) => {
  if (e.button === 1 || active.has(e.pointerId)) return;
  const p = at(e);
  const hadEditor = Boolean(editor);
  finishText();
  stage.setPointerCapture(e.pointerId);
  // Sağ tuş ve kalemin silgi ucu, araç değiştirmeden siler.
  const tool = e.button === 2 || e.button === 5 ? 'eraser' : state.tool;
  if (tool === 'pen') {
    if (state.pen === 'laser') {
      const laser = { color: state.color, pts: [[...p, performance.now()]], held: true };
      lasers.push(laser);
      active.set(e.pointerId, { kind: 'laser', laser });
    } else {
      const size = state.pen === 'marker' ? state.markerSize : state.penSize;
      const draft = { type: 'stroke', pen: state.pen, color: state.color, size: state.pen === 'brush' ? size * 1.8 : size, pts: [point(e, null)] };
      active.set(e.pointerId, { kind: 'stroke', draft });
    }
  } else if (tool === 'eraser') {
    const a = { kind: 'erase', mode: state.eraser, size: state.eraserSize, pts: [p], removed: new Set(), before: page().objects };
    active.set(e.pointerId, a);
    a.mode === 'object' ? eraseObjects(a, p) : eraseLive(a, p, p);
  } else if (tool === 'shape') {
    active.set(e.pointerId, { kind: 'shape', draft: { type: 'shape', kind: state.shape, color: state.color, size: state.shapeSize, fill: state.fill, dash: state.dash, a: p, b: p } });
  } else if (tool === 'text') {
    const existing = page().objects.findLast((o) => o.type === 'text' && hitTest(o, p));
    if (existing || !hadEditor) startText(p, existing);
  } else if (tool === 'select') {
    // Çizimler görsellerin üstünde durduğu için önce onlara bakılır.
    const hit = page().objects.findLast((o) => o.type !== 'media' && hitTest(o, p)) ?? page().objects.findLast((o) => o.type === 'media' && hitTest(o, p));
    select(hit?.id ?? null);
    if (hit) startTransform(e, hit, 'move');
  }
  queueLive();
});

/** Fırça kalınlığı: gerçek kalemde basınç, fare ve parmakta hız belirler. */
function point(e, last) {
  const p = at(e);
  if (state.pen !== 'brush') return p;
  const target = e.pointerType === 'pen' && e.pressure ? 0.15 + e.pressure : last ? Math.max(0.25, 1.1 - Math.hypot(p[0] - last[0], p[1] - last[1]) / 45) : 0.5;
  return [...p, last ? last[2] + (target - last[2]) * 0.3 : target];
}

function pointerMove(e) {
  mouse = at(e);
  moveCursor();
  const a = active.get(e.pointerId);
  if (!a) return;
  const events = e.getCoalescedEvents?.() ?? [];
  for (const ev of events.length ? events : [e]) {
    const p = at(ev);
    if (a.kind === 'stroke') {
      const last = a.draft.pts.at(-1);
      if (Math.hypot(p[0] - last[0], p[1] - last[1]) >= 1.5) a.draft.pts.push(point(ev, last));
    } else if (a.kind === 'laser') a.laser.pts.push([...p, performance.now()]);
    else if (a.kind === 'erase') {
      const last = a.pts.at(-1);
      if (a.mode === 'object') {
        const steps = Math.ceil(Math.hypot(p[0] - last[0], p[1] - last[1]) / 8) || 1;
        for (let i = 1; i <= steps; i++) eraseObjects(a, [last[0] + ((p[0] - last[0]) * i) / steps, last[1] + ((p[1] - last[1]) * i) / steps]);
      } else eraseLive(a, last, p);
      a.pts.push(p);
    } else if (a.kind === 'shape') a.draft = { ...a.draft, b: ev.shiftKey ? constrain(a.draft.kind, a.draft.a, p) : p };
    else if (a.kind === 'transform') moveTransform(a, p, ev);
  }
  queueLive();
}

function pointerEnd(e) {
  const a = active.get(e.pointerId);
  if (!a) return;
  active.delete(e.pointerId);
  if (a.kind === 'stroke') add(a.draft);
  else if (a.kind === 'laser') a.laser.held = false;
  else if (a.kind === 'erase') commitErase(a);
  else if (a.kind === 'shape') {
    if (Math.hypot(a.draft.b[0] - a.draft.a[0], a.draft.b[1] - a.draft.a[1]) > 4) add(a.draft);
  } else if (a.kind === 'transform' && a.changed) {
    const result = page().objects;
    page().objects = a.before;
    commit(result);
  }
  queueLive();
}
addEventListener('pointermove', pointerMove);
addEventListener('pointerup', pointerEnd);
addEventListener('pointercancel', pointerEnd);
addEventListener('contextmenu', (e) => e.preventDefault());

stage.addEventListener('dblclick', (e) => {
  if (state.tool !== 'select') return;
  const o = find(selected);
  if (o?.type === 'text') startText([o.x, o.y], o);
});
selectionBox.addEventListener('dblclick', () => { const o = find(selected); if (o?.type === 'text') startText([o.x, o.y], o); });
selectionBox.addEventListener('pointerdown', (e) => {
  const o = find(selected);
  if (!o || e.button) return;
  const p = at(e), handle = e.target.dataset.h;
  // Kutunun içinde başka bir nesneye basıldıysa onu seç.
  const other = !handle && !hitTest(o, p) && page().objects.findLast((x) => x.id !== o.id && hitTest(x, p));
  if (other) { select(other.id); startTransform(e, other, 'move'); return; }
  selectionBox.setPointerCapture(e.pointerId);
  startTransform(e, o, handle ?? 'move');
});

function moveCursor() {
  const size = state.tool === 'eraser' ? state.eraserSize : 0;
  cursor.hidden = !size || state.tool === 'mouse';
  if (size) Object.assign(cursor.style, { width: `${size}px`, height: `${size}px`, transform: `translate(${mouse[0] - size / 2}px, ${mouse[1] - size / 2}px)` });
  if (state.spot) Object.assign($('spot').style, { width: `${spotRadius * 2}px`, height: `${spotRadius * 2}px`, transform: `translate(${mouse[0] - spotRadius}px, ${mouse[1] - spotRadius}px)` });
}

addEventListener('wheel', (e) => {
  const factor = e.deltaY < 0 ? 1.08 : 1 / 1.08;
  if (state.spot) { spotRadius = Math.max(50, Math.min(600, spotRadius * factor)); moveCursor(); return; }
  const o = state.tool === 'select' && find(selected);
  if (!o || active.size) return;
  const t = o.t ?? IDENTITY;
  // Art arda tekerlek adımları tek geri alma adımı sayılır.
  if (wheelTimer) clearTimeout(wheelTimer); else wheelBefore = page().objects;
  page().objects = replace(page().objects, { ...o, t: { ...t, s: Math.max(DRAG_SCALE[0], Math.min(DRAG_SCALE[1], t.s * factor)) } });
  queueRefresh();
  wheelTimer = setTimeout(endWheel, 350);
}, { passive: true });
let wheelTimer = null, wheelBefore = null;
function endWheel() {
  if (!wheelTimer) return;
  clearTimeout(wheelTimer);
  wheelTimer = null;
  const result = page().objects;
  page().objects = wheelBefore;
  commit(result);
}

// ---- Perde ----------------------------------------------------------------

const curtain = $('curtain'), handle = $('curtainHandle');
let curtainHeight = innerHeight * 0.6;
const placeCurtain = () => { curtain.style.height = `${curtainHeight}px`; };
handle.addEventListener('pointerdown', (e) => { handle.setPointerCapture(e.pointerId); handle.dataset.from = curtainHeight - e.clientY; });
handle.addEventListener('pointermove', (e) => {
  if (!handle.hasPointerCapture(e.pointerId)) return;
  curtainHeight = Math.max(0, Math.min(innerHeight - 30, Number(handle.dataset.from) + e.clientY));
  placeCurtain();
});
// Fare modunda pencere tıklamaları geçirir; tutamağın üstündeyken geçici olarak kapatılır.
handle.addEventListener('pointerenter', () => fx.cmd('hot', true));
handle.addEventListener('pointerleave', () => fx.cmd('hot', false));

// ---- Ekrandan kesme -------------------------------------------------------

const snip = $('snip'), snipImage = snip.querySelector('img'), snipBox = snip.querySelector('div');
const snipRect = (e) => [Math.min(snipStart[0], e.clientX), Math.min(snipStart[1], e.clientY), Math.abs(e.clientX - snipStart[0]), Math.abs(e.clientY - snipStart[1])];
function drawSnip([x, y, w, h]) {
  Object.assign(snipBox.style, { transform: `translate(${x}px, ${y}px)`, width: `${w}px`, height: `${h}px` });
}
function endSnip() {
  snip.hidden = true;
  snipStart = null;
  snipImage.removeAttribute('src');
  fx.cmd('snipEnd');
}
snip.addEventListener('pointerdown', (e) => { snip.setPointerCapture(e.pointerId); snipStart = at(e); drawSnip([...snipStart, 0, 0]); });
snip.addEventListener('pointermove', (e) => { if (snipStart) drawSnip(snipRect(e)); });
snip.addEventListener('pointerup', (e) => {
  if (!snipStart) return;
  const [x, y, w, h] = snipRect(e);
  if (w > 8 && h > 8) {
    const kx = snipImage.naturalWidth / innerWidth, ky = snipImage.naturalHeight / innerHeight, canvas = document.createElement('canvas');
    canvas.width = Math.round(w * kx);
    canvas.height = Math.round(h * ky);
    canvas.getContext('2d').drawImage(snipImage, x * kx, y * ky, w * kx, h * ky, 0, 0, canvas.width, canvas.height);
    fx.cmd('addData', { data: canvas.toDataURL('image/png'), x, y, w, h });
  }
  endSnip();
});

// ---- Komutlar ve durum ----------------------------------------------------

let toastTimer;
let placed = 0;
const commands = {
  undo: () => travel(page().undo, page().redo),
  redo: () => travel(page().redo, page().undo),
  clear: () => { finishText(); if (page().objects.length) commit([]); },
  setBg(bg) {
    if (!(bg in BACKGROUNDS)) return;
    page().bg = bg;
    drawPage();
    publish();
  },
  addPage() {
    finishText();
    pages.splice(index + 1, 0, { bg: page().bg === 'none' ? 'white' : page().bg, objects: [], undo: [], redo: [] });
    commands.gotoPage(index + 1);
  },
  gotoPage(i) {
    if (!pages[i]) return;
    finishText();
    selected = null;
    index = i;
    drawPage();
    publish();
  },
  nextPage: () => commands.gotoPage(index + 1),
  prevPage: () => commands.gotoPage(index - 1),
  removePage() {
    if (pages.length === 1) return;
    finishText();
    pages.splice(index, 1);
    index = Math.min(index, pages.length - 1);
    commands.gotoPage(index);
  },
  async addMedia({ src, emoji, x, y, w, h }) {
    finishText();
    if (!w) {
      w = h = 180;
      if (src?.startsWith('media/')) {
        const img = new Image();
        img.src = `/${src}`;
        try { await img.decode(); } catch { commands.toast('Görsel açılamadı'); return; }
        const fit = Math.min(1, (innerWidth * 0.4) / (img.naturalWidth || 300), (innerHeight * 0.5) / (img.naturalHeight || 300));
        // Küçük emoji GIF'leri tahtada seçilebilir boyuta büyütülür.
        const size = fit < 1 ? fit : Math.max(1, Math.min(4, 120 / (img.naturalWidth || 300)));
        w = (img.naturalWidth || 300) * size;
        h = (img.naturalHeight || 300) * size;
      }
      // Arka arkaya eklenenler tam üst üste binmesin.
      const shift = ((placed++ % 6) - 2.5) * 34;
      x = (innerWidth - w) / 2 + shift;
      y = (innerHeight - h) / 2 + shift;
    }
    const o = sanitize({ type: 'media', src, emoji, x, y, w, h });
    if (!o) return;
    o.id = selected = uid();
    commit([...page().objects, o]);
    fx.patch({ tool: 'select' });
  },
  snip(data) {
    finishText();
    snipImage.src = data;
    drawSnip([-10, -10, 0, 0]);
    snip.hidden = false;
  },
  async exportPages() {
    finishText();
    const out = [];
    for (const p of pages) out.push({ data: (await composePage(p, innerWidth, innerHeight)).toDataURL('image/jpeg', 0.92), width: innerWidth, height: innerHeight });
    fx.reply(out);
  },
  exportProject() {
    finishText();
    fx.reply(pages.map((p) => ({ bg: p.bg, objects: p.objects })));
  },
  loadProject(list) {
    finishText();
    pages = list.map((p) => ({
      bg: p?.bg in BACKGROUNDS ? p.bg : 'white', undo: [], redo: [],
      objects: (Array.isArray(p?.objects) ? p.objects : []).map(sanitize).filter(Boolean).map((o) => ({ ...o, id: uid() }))
    }));
    commands.gotoPage(0);
  },
  toast(text) {
    const el = $('toast');
    el.textContent = text;
    el.classList.add('on');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => el.classList.remove('on'), 3200);
  }
};
fx.onCmd((name, arg) => { endWheel(); if (Object.hasOwn(commands, name)) commands[name](arg); });

function applyState(next) {
  const before = state;
  state = next;
  document.documentElement.dataset.theme = state.theme;
  if (state.tool !== before.tool) { endWheel(); finishText(); if (state.tool !== 'select') selected = null; }
  else styleEditor();
  // Fare modunda tahta kenara çekilir ki masaüstü kullanılabilsin; masaüstü üstündeki çizimler kalır.
  stage.classList.toggle('away', state.tool === 'mouse' && page().bg !== 'none');
  stage.style.cursor = { mouse: 'default', select: 'default', text: 'text', eraser: 'none' }[state.tool] ?? 'crosshair';
  curtain.hidden = !state.curtain;
  $('spot').hidden = !state.spot;
  placeCurtain();
  moveCursor();
  showSelection();
}
fx.onState(applyState);

const keys = { p: ['pen', 'pen'], b: ['pen', 'brush'], f: ['pen', 'marker'], l: ['pen', 'laser'], e: ['eraser'], s: ['shape'], t: ['text'], v: ['select'], m: ['mouse'] };
addEventListener('keydown', (e) => {
  const key = e.key.toLowerCase();
  if (e.key === 'Escape') {
    if (!snip.hidden) endSnip();
    else if (state.spot || state.curtain) fx.patch({ spot: false, curtain: false });
    else if (selected) select(null);
    else fx.patch({ tool: 'mouse', panel: '' });
  } else if (e.ctrlKey && !e.altKey) {
    if (key === 'z') e.shiftKey ? commands.redo() : commands.undo();
    else if (key === 'y') commands.redo();
    else if (key === 'd') selectionActions.duplicate();
    else if (key === 'v') fx.cmd('paste');
    else if (key === 's') fx.cmd('saveProject');
    else if (key === 'o') fx.cmd('openProject');
    else return;
    e.preventDefault();
  } else if (e.altKey) return;
  else if (e.key === 'Delete' || e.key === 'Backspace') selectionActions.remove();
  else if (e.key === 'PageDown') commands.nextPage();
  else if (e.key === 'PageUp') commands.prevPage();
  else if (keys[key]) fx.patch({ tool: keys[key][0], ...(keys[key][1] && { pen: keys[key][1] }) });
});

// Dosya veya tarayıcıdan görsel sürükleyip bırakma.
addEventListener('dragover', (e) => e.preventDefault());
addEventListener('drop', async (e) => {
  e.preventDefault();
  const files = [...e.dataTransfer.files].filter((f) => f.type.startsWith('image/'));
  for (const file of files) {
    const reader = new FileReader();
    reader.onload = () => fx.cmd('addData', { data: reader.result });
    reader.readAsDataURL(file);
  }
  const url = e.dataTransfer.getData('text/html').match(/<img[^>]+src="(https?:\/\/[^"]+)"/i)?.[1]?.replaceAll('&amp;', '&') ?? e.dataTransfer.getData('text/uri-list').split('\n')[0];
  if (!files.length && url) fx.cmd('addUrl', url.trim());
});

addEventListener('resize', resize);
applyState(state);
resize();
publish();
