// SPDX-License-Identifier: GPL-3.0-or-later
/** JPEG sayfalardan bağımlılıksız bir PDF üretir. pages: [{ data: Buffer, width, height }] */
export function buildPdf(pages) {
  const chunks = [], offsets = [];
  let length = 0;
  const write = (data) => {
    const buffer = Buffer.isBuffer(data) ? data : Buffer.from(data, 'latin1');
    chunks.push(buffer);
    length += buffer.length;
  };
  const object = (id, head, stream) => {
    offsets[id] = length;
    write(`${id} 0 obj\n${head}\n`);
    if (stream) { write('stream\n'); write(stream); write('\nendstream\n'); }
    write('endobj\n');
  };
  write('%PDF-1.4\n');
  object(1, '<< /Type /Catalog /Pages 2 0 R >>');
  object(2, `<< /Type /Pages /Count ${pages.length} /Kids [${pages.map((_, i) => `${3 + i * 3} 0 R`).join(' ')}] >>`);
  pages.forEach(({ data, width, height }, i) => {
    const id = 3 + i * 3, w = 842, h = Math.round((842 * height) / width);
    const content = Buffer.from(`q ${w} 0 0 ${h} 0 0 cm /Im Do Q`, 'latin1');
    object(id, `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${w} ${h}] /Resources << /XObject << /Im ${id + 1} 0 R >> >> /Contents ${id + 2} 0 R >>`);
    object(id + 1, `<< /Type /XObject /Subtype /Image /Width ${width} /Height ${height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length ${data.length} >>`, data);
    object(id + 2, `<< /Length ${content.length} >>`, content);
  });
  const start = length, count = 3 + pages.length * 3;
  write(`xref\n0 ${count}\n0000000000 65535 f \n`);
  for (let id = 1; id < count; id++) write(`${String(offsets[id]).padStart(10, '0')} 00000 n \n`);
  write(`trailer\n<< /Size ${count} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF\n`);
  return Buffer.concat(chunks);
}
