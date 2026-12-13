// SPDX-License-Identifier: GPL-3.0-or-later
const { ipcRenderer } = require('electron');

// gif-sites.js içindeki isGifMedia ile aynı kalmalı; son denetimi ana süreç yapar.
const MEDIA = /^https:\/\/(media|static|i|c)\d*\.(klipy|giphy|tenor)\.com\//;

addEventListener('click', (e) => {
  if (!e.isTrusted || e.button) return;
  // Yalnızca tıklanan öğenin kendi görselleri: çerez kutusuna basınca altındaki GIF seçilmesin.
  const link = e.target.closest('a');
  const images = link ? link.querySelectorAll('img') : e.target.parentElement?.querySelectorAll(':scope > img') ?? [];
  const image = [...images].find((el) => {
    const r = el.getBoundingClientRect();
    return r.width >= 80 && MEDIA.test(el.currentSrc) && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
  });
  if (!image) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  ipcRenderer.send('gif-pick', image.currentSrc);
}, true);

// Sayfanın tümü reklamlarla birlikte geç yüklenir; GIF adresi başlıkta hemen hazırdır.
addEventListener('DOMContentLoaded', () => ipcRenderer.send('gif-page', document.head.innerHTML));
