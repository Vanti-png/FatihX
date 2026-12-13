// SPDX-License-Identifier: GPL-3.0-or-later
const SEARCH = {
  klipy: (q) => (q ? `https://klipy.com/search/${encodeURIComponent(q)}` : 'https://klipy.com/gifs'),
  giphy: (q) => (q ? `https://giphy.com/search/${encodeURIComponent(q)}` : 'https://giphy.com/trending-gifs'),
  tenor: (q) => (q ? `https://tenor.com/search/${encodeURIComponent(q)}-gifs` : 'https://tenor.com/')
};
export const isGifSite = (name) => Object.hasOwn(SEARCH, name);
export const searchUrl = (site, query) => SEARCH[site](query.trim().slice(0, 100));

const host = (url) => {
  try {
    const u = new URL(url);
    return u.protocol === 'https:' ? u.hostname : '';
  } catch { return ''; }
};
/** Sitenin kendi sayfaları; medya sunucuları hariç. */
export const isGifPage = (url) => /^(www\.)?(klipy|giphy|tenor)\.com$/.test(host(url));
/** Yalnızca GIF'lerin durduğu sunucular; logo ve reklam görselleri elenir. */
export const isGifMedia = (url) => /^(media|static|i|c)\d*\.(klipy|giphy|tenor)\.com$/.test(host(url));

/** HTML'deki og:image adresini bulur; hareketli GIF varsa onu seçer. */
export function previewImage(html, base) {
  const urls = [...html.matchAll(/<meta\b[^>]*>/gi)].map(([tag]) => tag)
    .filter((tag) => /(property|name)=["'](og:image(:url|:secure_url)?|twitter:image)["']/i.test(tag))
    .map((tag) => tag.match(/content=["']([^"']+)["']/i)?.[1].replaceAll('&amp;', '&'))
    .filter(Boolean)
    .map((url) => URL.parse(url, base)?.href)
    .filter((url) => /^https?:/.test(url ?? ''));
  return urls.find((url) => /\.gif(\?|$)/i.test(url)) ?? urls[0] ?? null;
}
