// SPDX-License-Identifier: GPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import { SHAPES, constrain, hitTest, localBox, matrix, sanitize, shapeLines, toLocal, toWorld } from '../src/ui/geometry.js';
import { buildPdf } from '../src/pdf.js';
import { sniffImage } from '../src/sniff.js';
import { isGifMedia, isGifPage, previewImage, searchUrl } from '../src/gif-sites.js';

const near = (a, b) => a.forEach((v, i) => assert.ok(Math.abs(v - b[i]) < 1e-6, `${a} != ${b}`));
const stroke = { type: 'stroke', pen: 'pen', color: '#ff0000', size: 10, pts: [[0, 0], [100, 0]] };

test('toLocal, toWorld dönüşümünün tersidir ve matris aynı sonucu verir', () => {
  const o = { ...stroke, t: { x: 30, y: -12, r: 0.7, s: 2.5 } };
  const p = [17, 4], w = toWorld(o, p), [a, b, c, d, e, f] = matrix(o);
  near(toLocal(o, w), p);
  near([a * p[0] + c * p[1] + e, b * p[0] + d * p[1] + f], w);
});

test('her şekil sonlu noktalar üretir (sıfır boyut dahil)', () => {
  for (const kind of SHAPES) for (const b of [[0, 0], [200, 120], [-50, 80]]) {
    const lines = shapeLines(kind, [0, 0], b);
    assert.ok(lines.length && lines.flatMap((l) => l.p).flat().every(Number.isFinite), kind);
  }
});

test('isabet testi dönüşümü, dolguyu ve silinen yeri dikkate alır', () => {
  assert.ok(hitTest(stroke, [50, 3]));
  assert.ok(!hitTest(stroke, [50, 40]));
  assert.ok(hitTest({ ...stroke, t: { x: 0, y: 40, r: 0, s: 1 } }, [50, 40]));
  assert.ok(!hitTest({ ...stroke, er: [{ size: 40, pts: [[50, 0]] }] }, [50, 0]));
  const rect = { type: 'shape', kind: 'rect', color: '#000000', size: 2, a: [0, 0], b: [100, 100] };
  assert.ok(!hitTest(rect, [50, 50]));
  assert.ok(hitTest({ ...rect, fill: true }, [50, 50]));
});

test('shift kilidi kare ve açı verir', () => {
  near(constrain('rect', [0, 0], [-30, 50]), [-50, 50]);
  near(constrain('line', [0, 0], [100, 4]), [Math.hypot(100, 4), 0]);
});

test('sanitize bozuk ve tehlikeli girdileri reddeder', () => {
  assert.deepEqual(sanitize({ ...stroke, evil: 1 }), stroke);
  assert.equal(sanitize({ ...stroke, pts: [[NaN, 0]] }), null);
  assert.equal(sanitize({ ...stroke, color: 'url(x)' }), null);
  const media = { type: 'media', x: 0, y: 0, w: 10, h: 10 };
  assert.equal(sanitize({ ...media, src: 'https://example.com/a.gif' }), null);
  assert.equal(sanitize({ ...media, src: 'media/../../x.png' }), null);
  assert.ok(sanitize({ ...media, src: 'media/abc.gif' }));
  assert.equal(sanitize(null), null);
});

test('localBox kalem kalınlığını kapsar', () => assert.deepEqual(localBox(stroke), [-6, -6, 106, 6]));

test('PDF xref konumları nesneleri gösterir', () => {
  const pdf = buildPdf([{ data: Buffer.from([0xff, 0xd8, 0xff]), width: 1920, height: 1080 }, { data: Buffer.from([1]), width: 10, height: 10 }]).toString('latin1');
  const rows = [...pdf.matchAll(/^(\d{10}) 00000 n $/gm)];
  assert.equal(rows.length, 8);
  rows.forEach((m, i) => assert.ok(pdf.startsWith(`${i + 1} 0 obj`, Number(m[1]))));
  assert.ok(pdf.startsWith('xref', Number(pdf.match(/startxref\n(\d+)/)[1])));
});

test('resim türü içerikten anlaşılır', () => {
  assert.equal(sniffImage(Buffer.from('GIF89a')), 'gif');
  assert.equal(sniffImage(Buffer.from('<?xml version="1.0"?>\n<svg xmlns="x">')), 'svg');
  assert.equal(sniffImage(Buffer.from('<html><svg></svg></html>')), null);
  assert.equal(sniffImage(Buffer.alloc(0)), null);
});

test('GIF sitelerinin sayfa ve medya adresleri ayrılır', () => {
  assert.ok(isGifPage('https://klipy.com/gifs/talking-tom-tiktok-sticker'));
  assert.ok(!isGifPage('https://klipy.com.example.org/x'));
  assert.ok(!isGifPage('https://media.tenor.com/a/b.gif'));
  assert.ok(isGifMedia('https://static2.klipy.com/ii/a.gif') && isGifMedia('https://media3.giphy.com/a.webp') && isGifMedia('https://media.tenor.com/a.gif'));
  assert.ok(!isGifMedia('http://media.tenor.com/a.gif') && !isGifMedia('https://klipy.com/klipy-banner.png') && !isGifMedia('bozuk'));
  assert.equal(searchUrl('klipy', ' kedi & köpek '), 'https://klipy.com/search/kedi%20%26%20k%C3%B6pek');
});

test('sayfanın önizleme görselinde GIF öne alınır', () => {
  const html = '<meta property="og:image" content="/a.webp"><meta property="og:image:width" content="400"><meta content="https://x.com/b.gif?a=1&amp;b=2" property="og:image">';
  assert.equal(previewImage(html, 'https://x.com/p'), 'https://x.com/b.gif?a=1&b=2');
  assert.equal(previewImage('<meta property="og:image" content="/a.webp">', 'https://x.com/p'), 'https://x.com/a.webp');
  assert.equal(previewImage('<meta property="og:image" content="file:///c:/x.png">', 'https://x.com'), null);
});
