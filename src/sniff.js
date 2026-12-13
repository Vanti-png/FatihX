// SPDX-License-Identifier: GPL-3.0-or-later
/** Dosya türünü uzantıya değil içeriğe bakarak bulur; desteklenmiyorsa null. */
export function sniffImage(buf) {
  const ascii = (a, b) => buf.toString('latin1', a, b);
  if (ascii(0, 4) === 'GIF8') return 'gif';
  if (ascii(0, 8) === '\x89PNG\r\n\x1a\n') return 'png';
  if (buf[0] === 0xff && buf[1] === 0xd8 && buf[2] === 0xff) return 'jpg';
  if (ascii(0, 4) === 'RIFF' && ascii(8, 12) === 'WEBP') return 'webp';
  const head = buf.toString('utf8', 0, 4096).replace(/^\uFEFF/, '');
  if (/^\s*(<\?xml[^>]*\?>\s*)?(<!--[\s\S]*?-->\s*)*(<!DOCTYPE svg[^>]*>\s*)?<svg[\s>]/i.test(head)) return 'svg';
  return null;
}
