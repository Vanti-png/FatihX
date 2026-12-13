// SPDX-License-Identifier: GPL-3.0-or-later
import { icon } from './icons.js';
import { fitWindow } from './fit.js';

const bar = document.getElementById('bar');
let state = await fx.state();

const penIcon = () => ({ pen: 'pen', brush: 'brush', marker: 'marker', laser: 'laser' })[state.pen];
// panel: araç zaten seçiliyken tekrar basınca açılan ayar paneli.
const tools = [
  { tool: 'mouse', icon: () => 'mouse', title: 'Fare: masaüstünü kullan (M, Ctrl+F9)' },
  { tool: 'pen', icon: penIcon, panel: 'pen', title: 'Kalem (P). Ayarlar için tekrar bas' },
  { tool: 'eraser', icon: () => 'eraser', panel: 'eraser', title: 'Silgi (E). Ayarlar için tekrar bas' },
  { tool: 'shape', icon: () => 'shape', panel: 'shape', title: 'Şekiller (S)', instant: true },
  { tool: 'text', icon: () => 'text', panel: 'text', title: 'Yazı (T). Ayarlar için tekrar bas' },
  { tool: 'select', icon: () => 'select', title: 'Seç, taşı, döndür (V)' }
];

function button({ icon: glyph, title, className = '', disabled = false, html, onclick }) {
  const el = document.createElement('button');
  el.className = className;
  el.title = title;
  el.setAttribute('aria-label', title);
  el.disabled = disabled;
  el.innerHTML = html ?? icon(glyph);
  el.onclick = () => onclick(el);
  return el;
}
const centerOf = (el) => { const r = el.getBoundingClientRect(); return r.top; };
const toggle = (name, extra = {}) => (el) => fx.patch({ ...extra, panel: state.panel === name ? '' : name, panelY: centerOf(el) });
const rule = () => document.createElement('hr');

function render() {
  document.documentElement.dataset.theme = state.theme;
  bar.className = state.collapsed ? 'collapsed' : '';
  const grip = document.createElement('div');
  grip.className = 'grip';
  grip.innerHTML = icon('grip');
  if (state.collapsed) {
    bar.replaceChildren(grip, button({ icon: state.tool === 'mouse' ? 'pen' : tools.find((t) => t.tool === state.tool)?.icon() ?? 'pen', title: 'Araç çubuğunu aç', onclick: () => fx.patch({ collapsed: false }) }));
    fit();
    return;
  }
  const open = (name) => (state.panel === name ? 'open' : '');
  const pair = document.createElement('div');
  pair.className = 'row';
  pair.append(
    button({ icon: 'undo', title: 'Geri al (Ctrl+Z)', disabled: !state.canUndo, onclick: () => fx.cmd('undo') }),
    button({ icon: 'redo', title: 'Yinele (Ctrl+Y)', disabled: !state.canRedo, onclick: () => fx.cmd('redo') })
  );
  const ink = button({ html: '<span class="ink"></span>', title: 'Renk', className: open('color'), onclick: toggle('color') });
  ink.firstChild.style.background = state.color;
  bar.replaceChildren(
    grip,
    ...tools.map((t) => button({
      icon: t.icon(), title: t.title, className: `${state.tool === t.tool ? 'on' : ''} ${t.panel ? 'more' : ''}`,
      onclick: (el) => {
        if (t.panel && (t.instant || state.tool === t.tool)) toggle(t.panel, { tool: t.tool })(el);
        else fx.patch({ tool: t.tool, panel: '' });
      }
    })),
    button({ icon: 'sticker', title: 'Sticker, GIF ve görsel', className: open('sticker'), onclick: toggle('sticker') }),
    rule(), ink, pair,
    button({ icon: 'trash', title: 'Sayfayı temizle (Ctrl+F10)', disabled: !state.hasContent, onclick: () => fx.cmd('clear') }),
    rule(),
    button({ icon: 'board', title: 'Tahta ve sayfalar', className: open('board'), onclick: toggle('board') }),
    button({ icon: 'tools', title: 'Araçlar ve ayarlar', className: open('tools'), onclick: toggle('tools') }),
    button({ icon: 'collapse', title: 'Küçült', onclick: () => fx.patch({ collapsed: true, panel: '' }) })
  );
  fit();
}

const fit = fitWindow(document.getElementById('wrap'), bar, () => state.scale);
fx.onState((next) => { state = next; render(); });
render();
