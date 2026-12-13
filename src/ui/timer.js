// SPDX-License-Identifier: GPL-3.0-or-later
import { icon } from './icons.js';
import { fitWindow } from './fit.js';

const $ = (id) => document.getElementById(id);
let state = await fx.state();
let total = 300, left = 300, end = null; // saniye; end çalışırken performance.now() cinsinden bitiş

for (const [id, name] of [['grip', 'grip'], ['close', 'close'], ['less', 'minus'], ['more', 'plus'], ['reset', 'reset']]) $(id).innerHTML = icon(name);

function draw() {
  if (end !== null) left = Math.max(0, (end - performance.now()) / 1000);
  if (end !== null && left === 0) { end = null; ring(); }
  const s = Math.ceil(left - 0.001);
  $('time').textContent = `${String(Math.floor(s / 60)).padStart(2, '0')}:${String(s % 60).padStart(2, '0')}`;
  $('left').style.transform = `scaleX(${total ? left / total : 0})`;
  $('timer').classList.toggle('over', left === 0);
  $('start').innerHTML = icon(end === null ? 'play' : 'pause');
  $('start').title = end === null ? 'Başlat' : 'Duraklat';
  $('start').setAttribute('aria-label', $('start').title);
}

function ring() {
  const audio = new AudioContext();
  [0, 0.35, 0.7, 1.4, 1.75, 2.1].forEach((t) => {
    const osc = audio.createOscillator(), gain = audio.createGain();
    osc.frequency.value = 880;
    gain.gain.setValueAtTime(0.25, audio.currentTime + t);
    gain.gain.exponentialRampToValueAtTime(0.001, audio.currentTime + t + 0.3);
    osc.connect(gain).connect(audio.destination);
    osc.start(audio.currentTime + t);
    osc.stop(audio.currentTime + t + 0.3);
  });
  setTimeout(() => audio.close(), 3000);
}

function set(seconds) {
  total = left = Math.max(60, Math.min(99 * 60, seconds));
  end = null;
  draw();
}
$('start').onclick = () => {
  if (end !== null) { draw(); end = null; }
  else { if (!left) left = total; end = performance.now() + left * 1000; }
  draw();
};
$('reset').onclick = () => set(total);
const shift = (d) => {
  left = Math.max(0, Math.min(99 * 60, left + d));
  if (end === null) total = left = Math.max(60, left); else { total = Math.max(total, left); end = performance.now() + left * 1000; }
  draw();
};
$('less').onclick = () => shift(-60);
$('more').onclick = () => shift(60);
$('close').onclick = () => fx.patch({ timer: false });
document.querySelectorAll('[data-min]').forEach((b) => { b.onclick = () => set(b.dataset.min * 60); });

const fit = fitWindow($('wrap'), $('timer'), () => state.scale);
const applyState = (next) => { state = next; document.documentElement.dataset.theme = state.theme; fit(); };
fx.onState(applyState);
applyState(state);
setInterval(draw, 200);
draw();
