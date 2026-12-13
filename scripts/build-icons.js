// SPDX-License-Identifier: GPL-3.0-or-later
// Lucide ikonlarından (ISC) yalnızca kullanılanları src/ui/icons.js dosyasına toplar.
import { readFileSync, writeFileSync } from 'node:fs';

const icons = {
  mouse: 'mouse-pointer-2', pen: 'pen', brush: 'paintbrush', marker: 'highlighter', laser: 'wand-sparkles',
  eraser: 'eraser', shape: 'shapes', text: 'type', select: 'square-dashed-mouse-pointer', sticker: 'sticker',
  undo: 'undo-2', redo: 'redo-2', trash: 'trash-2', board: 'presentation', tools: 'layout-grid',
  grip: 'grip-horizontal', collapse: 'chevrons-up', camera: 'camera', snip: 'scissors', pdf: 'file-down',
  save: 'save', open: 'folder-open', curtain: 'theater', spot: 'lightbulb', timer: 'timer',
  power: 'power', close: 'x', plus: 'plus', minus: 'minus', left: 'chevron-left', right: 'chevron-right',
  addImage: 'image-plus', paste: 'clipboard-paste', link: 'link', copy: 'copy', front: 'bring-to-front', back: 'send-to-back',
  play: 'play', pause: 'pause', reset: 'rotate-ccw', rotate: 'rotate-cw', hide: 'eye-off', object: 'target'
};
const out = Object.entries(icons).map(([key, file]) => {
  const svg = readFileSync(`node_modules/lucide-static/icons/${file}.svg`, 'utf8');
  const body = svg.replace(/[\s\S]*?<svg[\s\S]*?>/, '').replace('</svg>', '').replace(/\s*\n\s*/g, '').trim();
  return `  ${key}: '${body}'`;
});
writeFileSync('src/ui/icons.js', `// Otomatik üretildi: scripts/build-icons.js. Kaynak: Lucide (ISC), bkz. THIRD-PARTY.md
const paths = {
${out.join(',\n')}
};

export const icon = (name) =>
  \`<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">\${paths[name]}</svg>\`;
`);
