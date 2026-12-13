// SPDX-License-Identifier: GPL-3.0-or-later
// FatihX ana süreci: pencereler, ortak durum, dosya ve ekran işlemleri.
import {
  app, BrowserWindow, ClipboardItem, Menu, Tray, clipboard, desktopCapturer, dialog, globalShortcut, ipcMain,
  nativeImage, net, protocol, screen, session, shell
} from 'electron';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, unlinkSync, writeFileSync } from 'node:fs';
import { readFile, stat, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { isGifMedia, isGifPage, isGifSite, previewImage, searchUrl } from './gif-sites.js';
import { buildPdf } from './pdf.js';
import { sniffImage } from './sniff.js';

const SRC = import.meta.dirname;
const ORIGIN = 'fx://app/';
const MAX_IMAGE = 40 * 1024 * 1024;
const MAX_PROJECT = 400 * 1024 * 1024;
const SAVED = ['pen', 'color', 'penSize', 'markerSize', 'eraser', 'eraserSize', 'shape', 'shapeSize', 'fill', 'dash',
  'textSize', 'textBold', 'theme', 'scale', 'library', 'barPos', 'gifSite'];

protocol.registerSchemesAsPrivileged([{ scheme: 'fx', privileges: { standard: true, secure: true, supportFetchAPI: true } }]);
if (!app.requestSingleInstanceLock()) app.exit();

const state = {
  tool: 'mouse', lastTool: 'pen', pen: 'pen', color: '#ff3b4e', penSize: 5, markerSize: 24, eraser: 'pixel', eraserSize: 44,
  shape: 'rect', shapeSize: 5, fill: false, dash: false, textSize: 40, textBold: true,
  bg: 'none', page: 1, pages: 1, canUndo: false, canRedo: false, hasContent: false,
  spot: false, curtain: false, timer: false, panel: '', panelY: 0, collapsed: false, theme: 'dark', scale: 1, library: [], barPos: null, gifSite: 'klipy'
};
let overlay, bar, panel, timer, tray, snipping = false, hot = false, saveTimer, mediaDir, settingsFile, quitting = false;
const windows = () => [overlay, bar, panel, timer].filter((w) => w && !w.isDestroyed());

// ---- Durum ----------------------------------------------------------------

function loadSettings() {
  try {
    const saved = JSON.parse(readFileSync(settingsFile, 'utf8'));
    for (const key of SAVED) if (key in saved && (key === 'barPos' || typeof saved[key] === typeof state[key])) state[key] = saved[key];
    if (!Array.isArray(state.library)) state.library = [];
    state.library = state.library.filter((s) => /^media\/[\w-]+\.\w+$/.test(s) && existsSync(path.join(mediaDir, path.basename(s))));
  } catch { /* ilk açılış ya da bozuk ayar dosyası: varsayılanlarla devam */ }
  const keep = new Set(state.library.map((s) => path.basename(s)));
  for (const file of readdirSync(mediaDir)) if (!keep.has(file)) unlinkSync(path.join(mediaDir, file));
}

function saveSettings() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(flushSettings, 400);
}
function flushSettings() {
  clearTimeout(saveTimer);
  writeFileSync(settingsFile, JSON.stringify(Object.fromEntries(SAVED.map((k) => [k, state[k]]))));
}

function patch(changes) {
  const before = { ...state };
  for (const [key, value] of Object.entries(changes)) {
    if (key in state && (key === 'barPos' || typeof value === typeof state[key])) state[key] = value;
  }
  if (state.tool !== 'mouse') state.lastTool = state.tool;
  // Tahta zemini seçildiyse çizim moduna geç; fare modunda tahta gizlenir.
  if (state.bg !== before.bg && state.bg !== 'none' && state.tool === 'mouse') state.tool = state.lastTool;
  for (const w of windows()) w.webContents.send('state', state);
  if (state.tool !== before.tool || state.spot !== before.spot || state.curtain !== before.curtain) updateInput();
  if (state.panel !== before.panel) state.panel ? placePanel() : panel.hide();
  if (state.timer !== before.timer) state.timer ? openTimer() : timer?.close();
  saveSettings();
}

function updateInput() {
  const pass = state.tool === 'mouse' && !snipping && !hot;
  // forward: tıklamalar alttaki programa giderken fare hareketini spot ve perde için almaya devam eder.
  overlay.setIgnoreMouseEvents(pass, { forward: state.spot || state.curtain });
  if (!pass && !hot) overlay.focus();
}

const toast = (text) => overlay.webContents.send('cmd', 'toast', text);

// ---- Pencereler -----------------------------------------------------------

function makeWindow(page, options) {
  const win = new BrowserWindow({
    frame: false, transparent: true, resizable: false, maximizable: false, minimizable: false, fullscreenable: false,
    skipTaskbar: true, hasShadow: false, show: false, title: 'FatihX', icon: path.join(SRC, 'ui/icon.png'),
    webPreferences: { preload: path.join(SRC, 'preload.cjs'), sandbox: true, contextIsolation: true, backgroundThrottling: false },
    ...options
  });
  win.setAlwaysOnTop(true, 'screen-saver');
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.on('will-navigate', (e) => e.preventDefault());
  win.loadURL(`${ORIGIN}ui/${page}.html`);
  return win;
}

function createWindows() {
  const display = screen.getPrimaryDisplay();
  overlay = makeWindow('overlay', { ...display.bounds, enableLargerThanScreen: true });
  // Alt pencereler her zaman çizim katmanının üstünde kalır.
  bar = makeWindow('toolbar', { parent: overlay, width: 64, height: 200, focusable: false });
  panel = makeWindow('panel', { parent: overlay, width: 320, height: 200 });
  overlay.once('ready-to-show', () => { overlay.showInactive(); overlay.setBounds(display.bounds); updateInput(); });
  overlay.on('close', (e) => { if (!quitting) { e.preventDefault(); quit(); } });
  bar.on('moved', () => {
    const [x, y] = bar.getPosition();
    const target = screen.getDisplayNearestPoint({ x: x + 30, y: y + 30 });
    if (screen.getDisplayMatching(overlay.getBounds()).id !== target.id) overlay.setBounds(target.bounds);
    patch({ barPos: [x, y], panel: '' });
  });
  screen.on('display-metrics-changed', fitToDisplay);
  screen.on('display-removed', fitToDisplay);
}

function fitToDisplay() {
  overlay.setBounds(screen.getDisplayMatching(overlay.getBounds()).bounds);
  placeBar();
}

const barSize = { width: 64, height: 200 };
function placeBar() {
  const near = state.barPos?.every?.(Number.isFinite) && state.barPos.length === 2;
  const area = (near ? screen.getDisplayNearestPoint({ x: state.barPos[0] + 30, y: state.barPos[1] + 30 }) : screen.getPrimaryDisplay()).workArea;
  let [x, y] = near ? state.barPos : [area.x + area.width - barSize.width - 16, area.y + Math.round((area.height - barSize.height) / 2)];
  x = Math.max(area.x, Math.min(x, area.x + area.width - barSize.width));
  y = Math.max(area.y, Math.min(y, area.y + area.height - barSize.height));
  bar.setBounds({ x, y, ...barSize });
  if (!bar.isVisible()) bar.showInactive();
}

const panelSize = { width: 320, height: 200 };
function placePanel() {
  const b = bar.getBounds(), area = screen.getDisplayMatching(b).workArea;
  const right = b.x + b.width + 4;
  const x = b.x - panelSize.width - 4 >= area.x ? b.x - panelSize.width - 4 : right;
  const wanted = b.y + Math.round(state.panelY) - 30;
  const y = Math.max(area.y + 4, Math.min(wanted, area.y + area.height - panelSize.height - 4));
  panel.setBounds({ x, y, ...panelSize });
  if (!panel.isVisible()) panel.showInactive();
}

function openTimer() {
  const area = screen.getDisplayMatching(overlay.getBounds()).workArea;
  timer = makeWindow('timer', { parent: overlay, width: 320, height: 190, x: area.x + 24, y: area.y + 24, focusable: false });
  timer.once('ready-to-show', () => timer.showInactive());
  timer.on('closed', () => { timer = null; if (state.timer && !quitting) patch({ timer: false }); });
}

async function quit() {
  if (state.hasContent) {
    const { response } = await dialog.showMessageBox(overlay, {
      type: 'question', title: 'FatihX', message: 'Çizimler kaydedilmeden kapatılsın mı?',
      detail: 'Araçlar menüsünden çalışmayı dosyaya kaydedebilirsin.', buttons: ['Kapat', 'Vazgeç'], defaultId: 1, cancelId: 1
    });
    if (response !== 0) return;
  }
  quitting = true;
  flushSettings();
  app.quit();
}

// ---- Görseller ------------------------------------------------------------

function storeImage(buffer, addToLibrary = true) {
  const ext = buffer.length <= MAX_IMAGE && sniffImage(buffer);
  if (!ext) throw new Error('Bu dosya desteklenen bir görsel değil (GIF, PNG, JPG, WebP, SVG; en çok 40 MB).');
  const name = `${createHash('sha1').update(buffer).digest('hex').slice(0, 20)}.${ext}`;
  const file = path.join(mediaDir, name), src = `media/${name}`;
  if (!existsSync(file)) writeFileSync(file, buffer);
  if (addToLibrary && !state.library.includes(src)) patch({ library: [src, ...state.library] });
  return src;
}

async function storeFiles(files) {
  const added = [];
  for (const file of files) {
    if ((await stat(file)).size > MAX_IMAGE) throw new Error('Görsel 40 MB sınırını aşıyor.');
    added.push(storeImage(await readFile(file)));
  }
  return added;
}

async function download(url, from = net) {
  const { protocol: scheme } = new URL(url);
  if (scheme !== 'https:' && scheme !== 'http:') throw new Error('Yalnızca http ve https bağlantıları eklenebilir.');
  const response = await from.fetch(url, { credentials: 'omit', signal: AbortSignal.timeout(20000) });
  if (!response.ok) throw new Error(`Görsel indirilemedi (${response.status}).`);
  const parts = [];
  let size = 0;
  for await (const part of response.body) {
    size += part.length;
    if (size > MAX_IMAGE) throw new Error('Görsel 40 MB sınırını aşıyor.');
    parts.push(part);
  }
  return Buffer.concat(parts);
}

/** Görsel ya da görselin durduğu sayfa adresini ekler. GIF siteleri pencerede açılırsa boş liste döner. */
async function importUrl(url) {
  if (isGifPage(url)) {
    openGifs(url, true);
    return [];
  }
  let data = await download(url);
  if (!sniffImage(data)) {
    const image = previewImage(data.toString('utf8'), url);
    if (!image) throw new Error('Bu bağlantıda eklenebilecek bir görsel bulunamadı.');
    data = await download(image);
  }
  return [storeImage(data)];
}

// ---- GIF arama ------------------------------------------------------------

let gifs = null, autoPick = false;

function openGifs(url, auto = false) {
  autoPick = auto;
  patch({ panel: '' });
  if (!gifs) {
    const area = screen.getDisplayMatching(overlay.getBounds()).workArea;
    const width = Math.min(1000, area.width - 40), height = Math.min(760, area.height - 40);
    gifs = new BrowserWindow({
      parent: overlay, width, height, x: area.x + Math.round((area.width - width) / 2), y: area.y + Math.round((area.height - height) / 2),
      title: "Eklemek istediğin GIF'e tıkla", icon: path.join(SRC, 'ui/icon.png'), minimizable: false, skipTaskbar: true,
      webPreferences: { preload: path.join(SRC, 'gif-preload.cjs'), partition: 'persist:gif', sandbox: true, contextIsolation: true }
    });
    gifs.removeMenu();
    gifs.setAlwaysOnTop(true, 'screen-saver');
    const { webContents: page } = gifs;
    page.session.setPermissionRequestHandler((_wc, _permission, done) => done(false));
    page.session.on('will-download', (e) => e.preventDefault());
    page.setWindowOpenHandler(() => ({ action: 'deny' }));
    page.on('will-navigate', (e) => { if (!isGifPage(e.url)) e.preventDefault(); });
    page.on('page-title-updated', (e) => e.preventDefault());
    page.on('dom-ready', () => { page.insertCSS('a img { cursor: copy !important; }').catch(() => {}); });
    gifs.on('closed', () => { gifs = null; });
  }
  gifs.loadURL(url).catch((error) => {
    // ERR_ABORTED: site başka adrese yönlendirdi, sayfa açılmaya devam ediyor.
    if (error.code !== 'ERR_ABORTED' && gifs) { gifs.close(); toast('GIF sitesi açılamadı. İnternet bağlantını kontrol et.'); }
  });
}

async function pickGif(url) {
  if (!gifs || !isGifMedia(url)) return;
  autoPick = false;
  const { session: from } = gifs.webContents;
  gifs.close();
  toast('GIF ekleniyor…');
  try { place([storeImage(await download(url, from))]); } catch (error) { toast(error.message); }
}
ipcMain.on('gif-page', (e, head) => {
  if (!autoPick || !gifs || e.sender !== gifs.webContents) return;
  const image = previewImage(String(head), gifs.webContents.getURL());
  if (image) pickGif(image);
});
ipcMain.on('gif-pick', (e, url) => { if (gifs && e.sender === gifs.webContents) pickGif(String(url)); });

async function pasteImage() {
  // Kopyalanan GIF'ler bitmap olarak tek kareye düşer; önce özgün dosyaya veya adrese bakılır.
  const items = await clipboard.read();
  const read = async (type) => {
    const item = items.find((i) => i.types.includes(type));
    return item ? Buffer.from(await (await item.getType(type)).arrayBuffer()) : null;
  };
  const links = ((await read('text/uri-list')) ?? '').toString().split(/\r?\n/);
  const files = links.filter((l) => /^file:\/\/.+\.(gif|png|jpe?g|webp|svg)$/i.test(l)).map((l) => fileURLToPath(l)).filter((f) => existsSync(f));
  if (files.length) return storeFiles(files);
  const bitmap = await read('image/png');
  const html = ((await read('text/html')) ?? '').toString();
  const url = html.match(/<img[^>]+src="(https?:\/\/[^"]+)"/i)?.[1].replaceAll('&amp;', '&')
    ?? (await clipboard.readText()).trim().match(/^https?:\/\/\S+$/)?.[0];
  if (url) {
    try { return await importUrl(url); } catch (error) { if (!bitmap) throw error; }
  }
  if (!bitmap) throw new Error('Panoda görsel yok.');
  return [storeImage(bitmap)];
}

const place = (list) => { for (const src of list) overlay.webContents.send('cmd', 'addMedia', { src }); };

// ---- Ekran görüntüsü ve dosyalar -------------------------------------------

async function captureScreen() {
  const display = screen.getDisplayMatching(overlay.getBounds());
  const hidden = [bar, panel].filter((w) => !w.isDestroyed());
  hidden.forEach((w) => w.setOpacity(0));
  try {
    await new Promise((r) => setTimeout(r, 180));
    const { width, height } = display.size, k = display.scaleFactor;
    const sources = await desktopCapturer.getSources({ types: ['screen'], thumbnailSize: { width: Math.round(width * k), height: Math.round(height * k) } });
    const source = sources.find((s) => s.display_id === String(display.id)) ?? sources[0];
    if (!source || source.thumbnail.isEmpty()) throw new Error('Ekran görüntüsü alınamadı.');
    return source.thumbnail;
  } finally {
    hidden.forEach((w) => w.setOpacity(1));
  }
}

const stamp = () => new Date().toLocaleString('sv-SE').replace(' ', '_').replaceAll(':', '-');

async function screenshot() {
  patch({ panel: '' });
  const image = await captureScreen();
  const dir = path.join(app.getPath('pictures'), 'FatihX');
  mkdirSync(dir, { recursive: true });
  await writeFile(path.join(dir, `FatihX_${stamp()}.png`), image.toPNG());
  await clipboard.write([new ClipboardItem({ 'image/png': new Blob([image.toPNG()], { type: 'image/png' }) })]);
  toast('Ekran görüntüsü Resimler/FatihX klasörüne kaydedildi ve panoya kopyalandı');
}

async function snip() {
  patch({ panel: '' });
  const image = await captureScreen();
  snipping = true;
  updateInput();
  overlay.webContents.send('cmd', 'snip', image.toDataURL());
}

/** Aynı anda tek istek desteklenir: yenisi, bekleyen isteğin yanıtını iptal eder. */
function askOverlay(name) {
  return new Promise((resolve, reject) => {
    const timeout = setTimeout(() => { ipcMain.removeAllListeners('reply'); reject(new Error('Çizim penceresi yanıt vermedi.')); }, 60000);
    ipcMain.removeAllListeners('reply');
    ipcMain.once('reply', (_e, data) => { clearTimeout(timeout); resolve(data); });
    overlay.webContents.send('cmd', name);
  });
}

async function exportPdf() {
  const { canceled, filePath } = await dialog.showSaveDialog(overlay, {
    title: 'PDF olarak kaydet', defaultPath: path.join(app.getPath('documents'), `FatihX_${stamp()}.pdf`), filters: [{ name: 'PDF', extensions: ['pdf'] }]
  });
  if (canceled) return;
  const pages = await askOverlay('exportPages');
  await writeFile(filePath, buildPdf(pages.map((p) => ({ ...p, data: Buffer.from(p.data.split(',')[1], 'base64') }))));
  toast('PDF kaydedildi');
}

async function saveProject() {
  const { canceled, filePath } = await dialog.showSaveDialog(overlay, {
    title: 'Çalışmayı kaydet', defaultPath: path.join(app.getPath('documents'), `Ders_${stamp()}.fatihx`), filters: [{ name: 'FatihX çalışması', extensions: ['fatihx'] }]
  });
  if (canceled) return;
  const pages = await askOverlay('exportProject');
  const media = {};
  for (const o of pages.flatMap((p) => p.objects)) {
    if (o.src?.startsWith('media/')) media[o.src] ??= (await readFile(path.join(mediaDir, path.basename(o.src)))).toString('base64');
  }
  await writeFile(filePath, JSON.stringify({ app: 'FatihX', version: 1, pages, media }));
  toast('Çalışma kaydedildi');
}

async function openProject() {
  const { canceled, filePaths } = await dialog.showOpenDialog(overlay, { title: 'Çalışma aç', filters: [{ name: 'FatihX çalışması', extensions: ['fatihx'] }], properties: ['openFile'] });
  if (canceled) return;
  if (state.hasContent) {
    const { response } = await dialog.showMessageBox(overlay, {
      type: 'question', title: 'FatihX', message: 'Şu anki çizimlerin yerine bu dosya açılsın mı?', buttons: ['Aç', 'Vazgeç'], defaultId: 1, cancelId: 1
    });
    if (response !== 0) return;
  }
  if ((await stat(filePaths[0])).size > MAX_PROJECT) throw new Error('Dosya çok büyük.');
  let project;
  try { project = JSON.parse(await readFile(filePaths[0], 'utf8')); } catch { /* aşağıda ortak hata verilir */ }
  if (project?.app !== 'FatihX' || !Array.isArray(project.pages) || !project.pages.length) throw new Error('Bu dosya geçerli bir FatihX çalışması değil.');
  // Görsel adları dosyadaki ada değil içeriğe göre yeniden üretilir.
  const renamed = new Map();
  for (const [name, data] of Object.entries(project.media ?? {})) renamed.set(name, storeImage(Buffer.from(String(data), 'base64'), false));
  for (const page of project.pages) {
    for (const o of Array.isArray(page?.objects) ? page.objects : []) if (renamed.has(o?.src)) o.src = renamed.get(o.src);
  }
  overlay.webContents.send('cmd', 'loadProject', project.pages);
  if (state.tool === 'mouse') patch({ tool: state.lastTool });
}

// ---- Komutlar -------------------------------------------------------------

const commands = {
  screenshot, snip, exportPdf, saveProject, openProject, quit,
  snipEnd() { snipping = false; updateInput(); },
  hot(value) { hot = value === true; updateInput(); },
  async importFiles() {
    const { canceled, filePaths } = await dialog.showOpenDialog(panel, {
      title: 'GIF veya görsel ekle', properties: ['openFile', 'multiSelections'], filters: [{ name: 'Görseller', extensions: ['gif', 'png', 'jpg', 'jpeg', 'webp', 'svg'] }]
    });
    if (!canceled) place(await storeFiles(filePaths));
  },
  async paste() { place(await pasteImage()); },
  async addUrl(url) { toast('Görsel indiriliyor…'); place(await importUrl(String(url))); },
  searchGifs(query) { openGifs(searchUrl(isGifSite(state.gifSite) ? state.gifSite : 'klipy', String(query ?? ''))); },
  async addData({ data, x, y, w, h }) {
    const src = storeImage(Buffer.from(String(data).split(',')[1] ?? '', 'base64'));
    overlay.webContents.send('cmd', 'addMedia', { src, x, y, w, h });
  },
  removeSticker(src) { patch({ library: state.library.filter((s) => s !== src) }); },
  source() { shell.openExternal('https://github.com/Vanti-png/FatihX'); },
  hideBar() { patch({ panel: '', tool: 'mouse' }); bar.hide(); },
  size({ width, height, y }) {
    const win = this;
    if (![width, height].every((v) => Number.isFinite(v) && v > 0 && v < 4000)) return;
    const size = { width: Math.ceil(width), height: Math.ceil(height) };
    if (win === bar) { Object.assign(barSize, size); placeBar(); }
    if (win === panel) { Object.assign(panelSize, size); if (state.panel) placePanel(); }
    if (win === timer) timer.setBounds({ ...timer.getBounds(), ...size });
  }
};

const trusted = (e) => e.senderFrame?.url.startsWith(ORIGIN);
ipcMain.handle('state', (e) => (trusted(e) ? state : null));
ipcMain.on('patch', (e, changes) => {
  if (!trusted(e) || !changes || typeof changes !== 'object') return;
  patch(changes);
});
ipcMain.on('cmd', async (e, name, arg) => {
  if (!trusted(e)) return;
  try {
    if (Object.hasOwn(commands, name)) await commands[name].call(BrowserWindow.fromWebContents(e.sender), arg);
    else overlay.webContents.send('cmd', name, arg);
  } catch (error) {
    console.error(error);
    toast(error.message);
  }
});

// ---- Başlangıç ------------------------------------------------------------

app.on('second-instance', () => placeBar());
app.on('window-all-closed', () => app.quit());
app.on('will-quit', () => globalShortcut.unregisterAll());

app.whenReady().then(() => {
  mediaDir = path.join(app.getPath('userData'), 'media');
  settingsFile = path.join(app.getPath('userData'), 'ayarlar.json');
  mkdirSync(mediaDir, { recursive: true });
  loadSettings();

  protocol.handle('fx', (request) => {
    const name = decodeURIComponent(new URL(request.url).pathname).slice(1);
    const [, root, file] = name.match(/^(ui|stickers|media)\/([\w.-]+)$/) ?? [];
    if (!file || file.includes('..')) return new Response(null, { status: 404 });
    return net.fetch(pathToFileURL(path.join(root === 'media' ? mediaDir : path.join(SRC, root), file)).href);
  });
  session.defaultSession.setPermissionRequestHandler((_wc, _permission, done) => done(false));

  createWindows();
  tray = new Tray(nativeImage.createFromPath(path.join(SRC, 'ui/icon.png')).resize({ width: 16, height: 16, quality: 'best' }));
  tray.setToolTip('FatihX');
  tray.setContextMenu(Menu.buildFromTemplate([
    { label: 'Araç çubuğunu göster', click: placeBar },
    { label: 'Ekranı temizle', click: () => overlay.webContents.send('cmd', 'clear') },
    { type: 'separator' },
    { label: 'Çıkış', click: quit }
  ]));
  tray.on('click', placeBar);

  globalShortcut.register('Control+F9', () => patch({ tool: state.tool === 'mouse' ? state.lastTool : 'mouse' }));
  globalShortcut.register('Control+F10', () => overlay.webContents.send('cmd', 'clear'));
  globalShortcut.register('Control+F11', () => screenshot().catch((error) => toast(error.message)));
});
