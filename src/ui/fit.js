// SPDX-License-Identifier: GPL-3.0-or-later
/** Pencereyi içeriğe göre boyutlandırır; istenen ölçek ekrana sığmıyorsa küçültür. */
export function fitWindow(wrap, content, scale) {
  let last = '';
  return () => {
    content.style.zoom = 1;
    const natural = wrap.getBoundingClientRect();
    const zoom = Math.min(scale(), (screen.availHeight - 16) / natural.height);
    content.style.zoom = zoom;
    const { width, height } = wrap.getBoundingClientRect();
    const key = `${Math.ceil(width)}x${Math.ceil(height)}`;
    if (key !== last) { last = key; fx.cmd('size', { width, height }); }
  };
}
