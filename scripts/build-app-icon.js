// SPDX-License-Identifier: GPL-3.0-or-later
// build/icon.png ve src/ui/icon.png dosyalarını üretir (electron ile çalışır).
import { app, BrowserWindow } from 'electron';
import { writeFileSync } from 'node:fs';

const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
<rect x="20" y="20" width="472" height="472" rx="118" fill="#14201f"/>
<path d="M104 360C168 238 224 430 284 350S364 290 410 330" fill="none" stroke="#2fd6a3" stroke-width="40" stroke-linecap="round"/>
<g transform="translate(20 -6) rotate(38 290 200)"><rect x="252" y="62" width="76" height="176" rx="18" fill="#f5f7f6"/><rect x="252" y="62" width="76" height="44" rx="18" fill="#ff7a45"/><path d="M252 232h76l-38 78z" fill="#ffd9a8"/><path d="M277 284h26l-13 26z" fill="#2fd6a3"/></g></svg>`;
app.disableHardwareAcceleration();
app.commandLine.appendSwitch('force-device-scale-factor', '1');
app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 512, height: 512, useContentSize: true, frame: false, show: false, transparent: true, webPreferences: { offscreen: true } });
  await win.loadURL('data:text/html,' + encodeURIComponent(`<style>body{margin:0;overflow:hidden}</style>${svg}`));
  await new Promise((r) => setTimeout(r, 500));
  const image = await win.webContents.capturePage();
  writeFileSync('build/icon.png', image.resize({ width: 512, height: 512 }).toPNG());
  writeFileSync('src/ui/icon.png', image.resize({ width: 64, height: 64, quality: 'best' }).toPNG());
  app.quit();
});
