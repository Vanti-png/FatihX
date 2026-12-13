// SPDX-License-Identifier: GPL-3.0-or-later
// FatihX'in özgün hareketli sticker'larını (SVG + CSS animasyonu) src/stickers içine üretir.
import { writeFileSync } from 'node:fs';

const keyframes = {
  bounce: '0%,100%{transform:translateY(6px) scale(1.03,.96)}50%{transform:translateY(-12px)}',
  beat: '0%,40%,100%{transform:scale(.92)}20%,60%{transform:scale(1.06)}',
  wobble: '0%,100%{transform:rotate(-9deg)}50%{transform:rotate(9deg)}',
  spin: 'to{transform:rotate(360deg)}',
  pop: '0%,100%{transform:scale(.82)}18%{transform:scale(1.1)}28%,88%{transform:scale(1)}',
  shake: '0%,50%,100%{transform:rotate(0)}10%,30%{transform:rotate(-7deg)}20%,40%{transform:rotate(7deg)}',
  flicker: '0%,100%{transform:scale(1,.94)}50%{transform:scale(.94,1.04)}',
  blink: '0%,45%{opacity:1}50%,95%{opacity:.25}100%{opacity:1}',
  flip: '0%,60%{transform:rotate(0)}85%,100%{transform:rotate(180deg)}',
  nudge: '0%,100%{transform:translateX(-10px)}50%{transform:translateX(12px)}',
  fall: '0%{transform:translateY(-60px) rotate(0);opacity:0}15%{opacity:1}100%{transform:translateY(170px) rotate(300deg);opacity:0}'
};
const g = (anim, seconds, body, easing = 'ease-in-out', origin = '120px 120px') =>
  `<g style="animation:${anim} ${seconds}s ${easing} infinite;transform-origin:${origin}">${body}</g>`;
// Beyaz kenarlık: aynı şekil önce kalın beyaz, sonra renkli çizilir.
const cut = (body) => `<g stroke="#fff" stroke-width="20" stroke-linejoin="round" stroke-linecap="round">${body}</g>${body}`;
const outlined = (d, color, width) => [['#fff', width + 20], [color, width]]
  .map(([c, w]) => `<path d="${d}" fill="none" stroke="${c}" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`).join('');
const star = (cx, cy, R, r, n = 5) => Array.from({ length: n * 2 }, (_, i) => {
  const a = -Math.PI / 2 + (i * Math.PI) / n, d = i % 2 ? r : R;
  return `${(cx + d * Math.cos(a)).toFixed(1)},${(cy + d * Math.sin(a)).toFixed(1)}`;
}).join(' ');
const face = '<circle cx="98" cy="118" r="8" fill="#17202b"/><circle cx="142" cy="118" r="8" fill="#17202b"/><path d="M100 138q20 20 40 0" fill="none" stroke="#17202b" stroke-width="7" stroke-linecap="round"/>';
const label = (text, color, size) => {
  const t = (attrs) => `<text x="120" y="136" text-anchor="middle" font-family="Segoe UI,Arial,sans-serif" font-weight="900" font-size="${size}" stroke-linejoin="round" ${attrs}>${text}</text>`;
  return t('fill="#fff" stroke="#fff" stroke-width="32"') + t(`fill="${color}" stroke="${color}" stroke-width="16"`) + t('fill="#fff"');
};

const stickers = {
  yildiz: g('bounce', 1.2, cut(`<polygon points="${star(120, 124, 92, 50)}" fill="#ffc933"/>`) + face),
  kalp: g('beat', 1.3, cut('<path d="M120 204C20 138 34 52 84 52c20 0 32 14 36 26 4-12 16-26 36-26 50 0 64 86-36 152z" fill="#ff4f6d"/>') + '<path d="M64 98q2-22 20-25" fill="none" stroke="#fff" stroke-width="9" stroke-linecap="round" opacity=".7"/>'),
  dogru: g('pop', 2.2, cut('<circle cx="120" cy="120" r="88" fill="#1fb96b"/>') + '<path d="M78 122l30 30 56-62" fill="none" stroke="#fff" stroke-width="22" stroke-linecap="round" stroke-linejoin="round"/>'),
  yanlis: g('shake', 1.5, cut('<circle cx="120" cy="120" r="88" fill="#ee4444"/>') + '<path d="M88 88l64 64M152 88l-64 64" stroke="#fff" stroke-width="22" stroke-linecap="round"/>'),
  aferin: g('wobble', 1.4, label('Aferin!', '#12a37f', 50)),
  super: g('beat', 1.4, label('Süper!', '#f2682a', 54)),
  dikkat: g('shake', 1.6, label('Dikkat!', '#e23b4e', 48)),
  mola: g('bounce', 1.6, label('Mola', '#3478e5', 62)),
  soru: g('wobble', 1.5, outlined('M84 88c0-50 76-50 76-2 0 32-38 32-38 62', '#3478e5', 26) + '<circle cx="122" cy="192" r="26" fill="#fff"/><circle cx="122" cy="192" r="16" fill="#3478e5"/>'),
  unlem: g('bounce', 0.9, cut('<path d="M120 34L216 200H24z" fill="#ffc933"/>') + '<path d="M120 92v50" stroke="#17202b" stroke-width="18" stroke-linecap="round"/><circle cx="120" cy="174" r="11" fill="#17202b"/>'),
  ok: g('nudge', 0.9, cut('<path d="M28 96h94V52l90 68-90 68v-44H28z" fill="#f2682a"/>')),
  ampul: cut('<path d="M120 34a64 64 0 0 0-36 117c8 6 10 14 10 23h52c0-9 2-17 10-23a64 64 0 0 0-36-117z" fill="#ffd84d"/><rect x="96" y="178" width="48" height="26" rx="9" fill="#5d6b7c"/>') + g('blink', 1.2, '<path d="M102 108l18 16 18-16M120 124v46" fill="none" stroke="#f2682a" stroke-width="8" stroke-linecap="round" stroke-linejoin="round"/>'),
  kumsaati: g('flip', 2.4, cut('<path d="M72 44h96v20c0 30-32 40-32 56s32 26 32 56v20H72v-20c0-30 32-40 32-56S72 94 72 64z" fill="#bfe6f5"/>') + '<path d="M62 42h116M62 198h116" stroke="#8a5a34" stroke-width="18" stroke-linecap="round"/><path d="M86 76h68q-8 18-34 36-26-18-34-36zM84 186q4-28 36-38 32 10 36 38z" fill="#f2a52a"/>'),
  gunes: g('spin', 9, cut(`<polygon points="${star(120, 120, 98, 70, 12)}" fill="#ff9d2e"/>`), 'linear') + '<circle cx="120" cy="120" r="60" fill="#ffd84d"/>' + face,
  ates: g('flicker', 0.7, cut('<path d="M124 28c10 40 62 62 62 116a66 66 0 0 1-132 0c0-30 18-44 24-66 12 8 18 18 20 30 18-18 28-44 26-80z" fill="#f2682a"/>') + '<path d="M122 122c4 22 30 32 30 56a32 32 0 0 1-64 0c0-20 26-30 34-56z" fill="#ffd84d"/>', 'ease-in-out', '120px 210px'),
  kupa: g('bounce', 1.5, outlined('M76 60H46c0 34 14 46 34 48M164 60h30c0 34-14 46-34 48', '#e39a12', 12) + cut('<path d="M76 46h88v46a44 44 0 0 1-88 0z" fill="#ffc933"/><path d="M110 132h20v40h-20z" fill="#e39a12"/><rect x="78" y="172" width="84" height="26" rx="8" fill="#8a5a34"/>') + `<polygon points="${star(120, 84, 24, 11)}" fill="#fff"/>`),
  roket: g('bounce', 0.8, cut('<path d="M98 164h44l-22 52z" fill="#ff9d2e"/><path d="M82 112l-30 52 34-6M158 112l30 52-34-6" fill="#ee4444"/><path d="M120 24c36 30 44 78 34 134H86C76 102 84 54 120 24z" fill="#dfe8f2"/>') + '<circle cx="120" cy="92" r="19" fill="#3478e5"/>'),
  konfeti: Array.from({ length: 16 }, (_, i) => {
    const color = ['#ee4444', '#ffc933', '#1fb96b', '#3478e5', '#f2682a'][i % 5];
    const x = 14 + ((i * 67) % 204), y = 20 + ((i * 41) % 60);
    return `<g style="animation:fall ${(1.8 + (i % 4) * 0.3).toFixed(1)}s linear ${(-i * 0.37).toFixed(2)}s infinite;transform-origin:${x + 8}px ${y + 8}px"><rect x="${x}" y="${y}" width="16" height="${i % 2 ? 16 : 9}" rx="${i % 3 ? 2 : 8}" fill="${color}"/></g>`;
  }).join('')
};
for (const [name, body] of Object.entries(stickers)) {
  const used = Object.entries(keyframes).filter(([k]) => body.includes(`animation:${k} `)).map(([k, v]) => `@keyframes ${k}{${v}}`).join('');
  writeFileSync(`src/stickers/${name}.svg`, `<svg xmlns="http://www.w3.org/2000/svg" width="240" height="240" viewBox="-10 -10 260 260"><style>${used}</style>${body}</svg>\n`);
}
