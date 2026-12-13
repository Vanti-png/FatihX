// SPDX-License-Identifier: GPL-3.0-or-later
// Araç çubuğunun yanında açılan ayar paneli. state.panel hangi bölümün gösterileceğini belirler.
import { icon } from './icons.js';
import { fitWindow } from './fit.js';
import { SHAPES } from './geometry.js';
import { BACKGROUNDS, drawBackground, drawLocal } from './render.js';

const COLORS = [
  '#000000', '#4b5563', '#9ca3af', '#ffffff', '#7a4a2b', '#c08a5a',
  '#b3122a', '#ff3b4e', '#ff7ab2', '#d946a8', '#8b3fd9', '#5a2ea6',
  '#1d3fbb', '#2f7bff', '#28b8f0', '#0fa3a3', '#0b7a4b', '#2fc46b',
  '#9adf3c', '#5b7a1f', '#ffe14a', '#ffb020', '#ff7a1f', '#c2410c'
];
const SHAPE_NAMES = {
  line: 'Çizgi', arrow: 'Ok', doubleArrow: 'Çift yönlü ok', rect: 'Dikdörtgen', ellipse: 'Elips', triangle: 'Üçgen', rightTriangle: 'Dik üçgen',
  diamond: 'Eşkenar dörtgen', parallelogram: 'Paralelkenar', trapezoid: 'Yamuk', pentagon: 'Beşgen', hexagon: 'Altıgen', star: 'Yıldız',
  cube: 'Prizma', cylinder: 'Silindir', cone: 'Koni', axes: 'Koordinat düzlemi', numberLine: 'Sayı doğrusu'
};
const STICKERS = ['yildiz', 'kalp', 'dogru', 'yanlis', 'aferin', 'super', 'dikkat', 'mola', 'soru', 'unlem', 'ok', 'ampul', 'kumsaati', 'gunes', 'ates', 'kupa', 'roket', 'konfeti'];
const EMOJI = [...new Intl.Segmenter().segment(
  '😀😂🤣😊😍🥳😎🤩🤔🤯😴😢😭😡😱🥶🤓😇🙃😜🤗🫡👍👎👏🙌🙏💪✌️👌👉👆👇👈✋👀🧠❤️💛💚💙💜🔥✨⭐🌟💯✅❌❓❗⚠️💡🎯🏆🥇🥈🥉🎉🎈🎁🎵🎨⚽🏀🏐♟️🎲' +
  '📚📖📝✏️📌📎📏📐🧮🔬🔭🧪🧲⚗️💻🖨️📷📅⏰⏳🔔🔍🔑🔒🌍🗺️🧭🏔️🌋🌊☀️🌙☁️🌧️❄️⚡🌈🌱🌳🌸🍎🍌🍇🍉🍕🍰🐶🐱🐭🐰🦊🐻🐼🦁🐮🐷🐸🐵🐔🐧🦉🦋🐝🐢🐍🐬🐳🦈🦕🦖' +
  '🚗🚌🚲✈️🚀⛵🚂🏠🏫🏥🕌🏰🇹🇷👩‍🏫👨‍🏫👩‍🎓👨‍🎓👩‍🔬👨‍🚀🤖👻👽🎃'
)].map((s) => s.segment);

const root = document.getElementById('panel');
let state = await fx.state();
let stickerTab = 'animated';
let gifQuery = '';
let shown = '';

/** Küçük DOM yardımcısı: h('button.choice', {onclick}, çocuklar...) */
function h(spec, props = {}, ...children) {
  const [tag, ...classes] = spec.split('.');
  const el = document.createElement(tag);
  el.className = classes.filter(Boolean).join(' ');
  for (const [key, value] of Object.entries(props)) {
    if (key === 'icon') el.innerHTML = icon(value);
    else if (key in el) el[key] = value;
    else el.setAttribute(key, value);
  }
  el.append(...children.filter((c) => c != null));
  return el;
}
const glyph = (name) => h('span', { icon: name });
const section = (title, ...body) => h('section', {}, title ? h('h2', {}, title) : null, ...body);
const choice = (on, props, ...children) => h(`button.choice${on ? '.on' : ''}`, { ariaPressed: String(on), ...props }, ...children);
const stacked = (name, label, onclick, extra = '') => h(`button.choice.stack${extra}`, { onclick }, glyph(name), label);
const run = (name, arg) => () => fx.cmd(name, arg);

function slider(key, min, max) {
  const output = h('output', {}, String(state[key]));
  const input = h('input', { type: 'range', min, max, value: state[key], ariaLabel: 'Boyut' });
  input.oninput = () => { output.textContent = input.value; state = { ...state, [key]: Number(input.value) }; fx.patch({ [key]: Number(input.value) }); preview(); };
  return h('div.size', {}, input, output);
}
function toggle(key, label, name) {
  return h('button.switch', { role: 'switch', ariaChecked: String(state[key]), onclick: () => fx.patch({ [key]: !state[key] }) }, name ? glyph(name) : null, h('span', {}, label), h('i'));
}
const colors = () => section('Renk',
  h('div.grid.c8', {}, ...COLORS.map((c) => {
    const el = h(`button.swatch${c === state.color ? '.on' : ''}`, { title: c, ariaLabel: `Renk ${c}`, onclick: () => fx.patch({ color: c }) });
    el.style.background = c;
    return el;
  })));

function thumbnail(width, height, draw) {
  const canvas = h('canvas'), k = devicePixelRatio;
  canvas.width = width * k;
  canvas.height = height * k;
  const ctx = canvas.getContext('2d');
  ctx.scale(k, k);
  draw(ctx);
  return canvas;
}

function preview() {
  const old = document.getElementById('preview');
  if (!old) return;
  const ink = getComputedStyle(document.documentElement).getPropertyValue('--text').trim();
  const canvas = thumbnail(296, 64, (ctx) => {
    const size = { marker: state.markerSize, brush: state.penSize * 1.8, laser: 7 }[state.pen] ?? state.penSize;
    const pts = Array.from({ length: 60 }, (_, i) => [28 + i * 4.07, 32 + Math.sin(i / 7) * 13, 0.35 + 0.65 * Math.abs(Math.sin(i / 12))]);
    drawLocal(ctx, { type: 'stroke', pen: state.pen === 'laser' ? 'pen' : state.pen, color: state.color ?? ink, size, pts });
  });
  canvas.id = 'preview';
  old.replaceWith(canvas);
}

const views = {
  pen: () => ['Kalem',
    h('div.grid.c4', {}, ...[['pen', 'Kalem', 'pen'], ['brush', 'Fırça', 'brush'], ['marker', 'Fosforlu', 'marker'], ['laser', 'Lazer', 'laser']].map(([pen, label, name]) =>
      h(`button.choice.stack${state.pen === pen ? '.on' : ''}`, { onclick: () => fx.patch({ pen, tool: 'pen' }) }, glyph(name), label))),
    h('canvas', { id: 'preview' }),
    state.pen === 'laser' ? h('p.note', {}, 'Lazer izi bir saniye içinde kendiliğinden kaybolur.') : section('Kalınlık', state.pen === 'marker' ? slider('markerSize', 8, 80) : slider('penSize', 1, 40)),
    colors()],
  color: () => ['Renk', colors(), h('div.custom', {}, 'Özel renk', h('input', { type: 'color', value: state.color, ariaLabel: 'Özel renk', onchange: (e) => fx.patch({ color: e.target.value }) }))],
  eraser: () => ['Silgi',
    h('div.grid.c2', {},
      choice(state.eraser === 'pixel', { onclick: () => fx.patch({ eraser: 'pixel' }) }, glyph('eraser'), 'Sürterek sil'),
      choice(state.eraser === 'object', { onclick: () => fx.patch({ eraser: 'object' }) }, glyph('object'), 'Nesne sil')),
    h('p.note', {}, state.eraser === 'pixel' ? 'Yalnızca dokunduğun yeri siler. Görsellere etki etmez.' : 'Dokunduğun çizimi, yazıyı veya görseli tümüyle siler.'),
    section('Boyut', slider('eraserSize', 10, 200)),
    h('button.choice.danger', { onclick: run('clear'), disabled: !state.hasContent }, glyph('trash'), 'Sayfayı temizle')],
  shape: () => ['Şekiller',
    h('div.grid.c6', {}, ...SHAPES.map((kind) => choice(state.shape === kind, { title: SHAPE_NAMES[kind], ariaLabel: SHAPE_NAMES[kind], onclick: () => fx.patch({ shape: kind, tool: 'shape' }) },
      thumbnail(34, 34, (ctx) => drawLocal(ctx, { type: 'shape', kind, size: 1.6, color: state.theme === 'light' ? '#182322' : '#edf3f2', a: [4, ['line', 'arrow', 'doubleArrow'].includes(kind) ? 28 : 6], b: [30, ['line', 'arrow', 'doubleArrow'].includes(kind) ? 6 : 28] }))))),
    section('Kalınlık', slider('shapeSize', 1, 30)),
    h('div', {}, toggle('fill', 'İçini doldur'), toggle('dash', 'Kesikli çizgi')),
    colors()],
  text: () => ['Yazı', section('Boyut', slider('textSize', 14, 160)), toggle('textBold', 'Kalın yazı'), colors(),
    h('p.note', {}, 'Ekrana dokun ve yaz. Düzenlemek için yazıya tekrar dokun, bitirmek için Esc.')],
  sticker: () => ['Sticker ve GIF',
    h('div.tabs', {}, ...[['animated', 'Hareketli'], ['emoji', 'Emoji'], ['search', 'GIF ara'], ['mine', 'Benim']].map(([tab, label]) =>
      h(`button${stickerTab === tab ? '.on' : ''}`, { onclick: () => { stickerTab = tab; render(); } }, label))),
    stickerGrid(),
    h('div.grid.c2', {},
      h('button.choice', { onclick: run('importFiles') }, glyph('addImage'), 'Dosyadan ekle'),
      h('button.choice', { onclick: run('paste') }, glyph('paste'), 'Panodan ekle')),
    h('form', { onsubmit: (e) => { e.preventDefault(); const input = e.target.elements[0]; if (input.value) fx.cmd('addUrl', input.value); input.value = ''; } },
      h('input', { type: 'url', placeholder: 'GIF, görsel veya sayfa bağlantısı', ariaLabel: 'Görsel bağlantısı' }), h('button.primary', { type: 'submit' }, 'Ekle'))],
  board: () => ['Tahta',
    h('div.grid.c3', {}, ...Object.entries(BACKGROUNDS).map(([bg, label]) => h(`button.bg${state.bg === bg ? '.on' : ''}`, { ariaPressed: String(state.bg === bg), onclick: run('setBg', bg) },
      thumbnail(94, 54, (ctx) => {
        if (bg === 'none') { ctx.fillStyle = '#2f7bff'; ctx.fillRect(0, 0, 94, 54); ctx.fillStyle = '#ffffff'; ctx.fillRect(14, 10, 48, 28); ctx.fillStyle = '#17305c'; ctx.fillRect(0, 48, 94, 6); return; }
        ctx.scale(0.4, 0.4);
        if (bg === 'music') ctx.translate(0, -60);
        drawBackground(ctx, bg, 235, 250);
      }), label))),
    section('Sayfalar',
      h('div.pager', {},
        h('button.choice', { title: 'Önceki sayfa', ariaLabel: 'Önceki sayfa', onclick: run('prevPage'), disabled: state.page === 1 }, glyph('left')),
        h('div', {}, `Sayfa ${state.page} / ${state.pages}`),
        h('button.choice', { title: 'Sonraki sayfa', ariaLabel: 'Sonraki sayfa', onclick: run('nextPage'), disabled: state.page === state.pages }, glyph('right'))),
      h('div.grid.c2', {},
        h('button.choice', { onclick: run('addPage') }, glyph('plus'), 'Yeni sayfa'),
        h('button.choice.danger', { onclick: run('removePage'), disabled: state.pages === 1 }, glyph('trash'), 'Sayfayı sil')))],
  tools: () => ['Araçlar',
    h('div.grid.c3', {},
      stacked('camera', 'Ekran görüntüsü', run('screenshot')), stacked('snip', 'Ekrandan kes', run('snip')), stacked('pdf', 'PDF yap', run('exportPdf')),
      stacked('save', 'Kaydet', run('saveProject')), stacked('open', 'Dosya aç', run('openProject')), stacked('hide', 'Çubuğu gizle', run('hideBar'))),
    section('Sunum', toggle('spot', 'Spot ışığı', 'spot'), toggle('curtain', 'Perde', 'curtain'), toggle('timer', 'Sayaç', 'timer')),
    section('Görünüm',
      h('div.grid.c2', {}, ...[['dark', 'Koyu'], ['light', 'Açık']].map(([theme, label]) => choice(state.theme === theme, { onclick: () => fx.patch({ theme }) }, label))),
      h('h2', {}, ''),
      h('div.grid.c3', {}, ...[[1, 'Normal'], [1.25, 'Büyük'], [1.5, 'Tahta']].map(([scale, label]) => choice(state.scale === scale, { onclick: () => fx.patch({ scale }) }, label)))),
    h('button.choice.danger', { onclick: run('quit') }, glyph('power'), 'FatihX’i kapat'),
    h('p.note', {}, 'Özgür yazılım, GPLv3. Garantisizdir. ', h('button.link', { onclick: run('source') }, 'Kaynak kodu'))]
};

function gifSearch() {
  return h('div.search', {},
    h('form', { onsubmit: (e) => { e.preventDefault(); fx.cmd('searchGifs', gifQuery); } },
      h('input', { type: 'search', value: gifQuery, placeholder: 'kedi, alkış, aferin…', ariaLabel: 'GIF ara', oninput: (e) => { gifQuery = e.target.value; } }),
      h('button.primary', { type: 'submit' }, 'Ara')),
    h('div.grid.c3', {}, ...[['klipy', 'Klipy'], ['giphy', 'Giphy'], ['tenor', 'Tenor']].map(([site, label]) => choice(state.gifSite === site, { onclick: () => fx.patch({ gifSite: site }) }, label))),
    h('p.note', {}, 'Site ayrı pencerede açılır. Beğendiğin GIF’e tıklayınca ekrana eklenir ve Benim sekmesinde saklanır.'));
}
function stickerGrid() {
  if (stickerTab === 'search') return gifSearch();
  if (stickerTab === 'emoji') return h('div.grid.c8.scroll', {}, ...EMOJI.map((emoji) => h('button.emoji', { onclick: run('addMedia', { emoji }), ariaLabel: emoji }, emoji)));
  const cell = (src, label) => h('button.item', { onclick: run('addMedia', { src }), title: label, ariaLabel: label }, h('img', { src: `/${src}`, alt: '' }));
  if (stickerTab === 'animated') return h('div.grid.c4.scroll', {}, ...STICKERS.map((name) => cell(`stickers/${name}.svg`, name)));
  return h('div.grid.c3.scroll', {}, ...(state.library.length
    ? state.library.map((src) => h('div.cell', {}, (() => { const el = cell(src, 'Ekrana ekle'); el.style.width = '100%'; return el; })(),
      h('button.remove', { icon: 'close', title: 'Listeden kaldır', ariaLabel: 'Listeden kaldır', onclick: run('removeSticker', src) })))
    : [h('div.empty', {}, 'GIF, PNG, JPG, WebP veya SVG ekle. Eklediklerin burada saklanır.')]));
}

const fit = fitWindow(document.getElementById('wrap'), root, () => state.scale);
function render() {
  document.documentElement.dataset.theme = state.theme;
  if (!views[state.panel]) { shown = ''; return; }
  const scroll = root.querySelector('.scroll')?.scrollTop ?? 0;
  const [title, ...body] = views[state.panel]();
  root.replaceChildren(h('header', {}, h('h1', {}, title), h('button', { icon: 'close', title: 'Paneli kapat', ariaLabel: 'Paneli kapat', onclick: () => fx.patch({ panel: '' }) })), ...body);
  const list = root.querySelector('.scroll');
  if (list && shown === signatureKey()) list.scrollTop = scroll;
  shown = signatureKey();
  preview();
  fit();
}
const signatureKey = () => `${state.panel}/${stickerTab}`;

let dragging = false;
addEventListener('pointerdown', (e) => { dragging = e.target.matches('input[type="range"], input[type="color"]'); });
addEventListener('pointerup', () => { if (dragging) { dragging = false; setTimeout(render); } });
fx.onState((next) => {
  const changed = JSON.stringify(next) !== JSON.stringify(state);
  state = next;
  // Kaydırıcı sürüklenirken yeniden kurmak tutuşu koparırdı; yazılan bağlantı da silinmesin.
  if (changed && !dragging && !document.activeElement?.matches('input[type="url"], input[type="search"]')) render();
});
addEventListener('keydown', (e) => { if (e.key === 'Escape') fx.patch({ panel: '' }); });
render();
