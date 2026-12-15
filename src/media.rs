// SPDX-License-Identifier: GPL-3.0-or-later
//! Görseller: tür tanıma, GIF/WebP oynatma ve hareketli sticker'lar.
use crate::{geometry::{Box4, Src, P}, gfx::*};
use image::{codecs::{gif::GifDecoder, webp::WebPDecoder}, AnimationDecoder, DynamicImage, Frames, ImageDecoder, ImageReader};
use std::{collections::HashMap, io::Cursor, rc::Rc, sync::Arc, time::{Duration, Instant}};
use tiny_skia::*;

pub const MAX_IMAGE: usize = 40 * 1024 * 1024;

/// Dosya türünü uzantıya değil içeriğe bakarak bulur.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"GIF8") { return Some("gif"); }
    if b.starts_with(b"\x89PNG\r\n\x1a\n") { return Some("png"); }
    if b.starts_with(b"\xff\xd8\xff") { return Some("jpg"); }
    if b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" { return Some("webp"); }
    let head = String::from_utf8_lossy(&b[..b.len().min(4096)]);
    let mut s = head.trim_start_matches('\u{feff}').trim_start();
    loop {
        let end = if s.starts_with("<?xml") { "?>" } else if s.starts_with("<!--") { "-->" } else if s.len() > 13 && s.is_char_boundary(13) && s[..13].eq_ignore_ascii_case("<!doctype svg") { ">" } else { break };
        s = s[s.find(end)? + end.len()..].trim_start();
    }
    (s.starts_with("<svg") && s[4..].starts_with([' ', '>', '\n', '\r', '\t'])).then_some("svg")
}

fn to_pixmap(img: image::RgbaImage) -> Option<Pixmap> {
    let (w, h) = img.dimensions();
    let mut data = img.into_raw();
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u16;
        if a < 255 { for c in &mut p[..3] { *c = ((*c as u16 * a + 127) / 255) as u8; } }
    }
    Pixmap::from_vec(data, IntSize::from_wh(w, h)?)
}

/// Küçücük bir dosya dev bir tuval bildirip belleği tüketemesin.
fn fits(d: &impl ImageDecoder) -> bool { let (w, h) = d.dimensions(); w as u64 * h as u64 <= 4096 * 4096 }

/// `shown`: kareyi en son gören yerler, [tahta, panel]. Aynı GIF ikisinde de görünebilir.
struct Animation { bytes: Arc<[u8]>, webp: bool, frames: Frames<'static>, pic: Pixmap, until: Instant, count: usize, frame: u32, shown: [u32; 2] }
fn frames(bytes: &Arc<[u8]>, webp: bool) -> Option<Frames<'static>> {
    let data = Cursor::new(bytes.clone());
    Some(if webp {
        let d = WebPDecoder::new(data).ok()?;
        if !d.has_animation() || !fits(&d) { return None; }
        d.into_frames()
    } else { let d = GifDecoder::new(data).ok()?; if !fits(&d) { return None; } d.into_frames() })
}
impl Animation {
    /// Yalnızca geçerli kare bellekte tutulur; büyük GIF'ler eski bilgisayarı doldurmaz.
    fn step(&mut self) -> bool {
        let next = match self.frames.next() {
            Some(Ok(f)) => Some(f),
            _ if self.count <= 1 => None,
            _ => { self.count = 0; self.frames = match frames(&self.bytes, self.webp) { Some(f) => f, None => return false }; self.frames.next().and_then(Result::ok) }
        };
        let Some(f) = next else { self.until = Instant::now() + Duration::from_secs(1 << 30); return false };
        self.count += 1;
        self.frame = self.frame.wrapping_add(1);
        let (n, d) = f.delay().numer_denom_ms();
        let ms = n / d.max(1);
        // Tarayıcılar gibi: süresi olmayan kareler 100 ms sayılır.
        let delay = Duration::from_millis(if ms < 20 { 100 } else { ms as u64 });
        let now = Instant::now();
        self.until = if self.until + delay < now { now + delay } else { self.until + delay };
        match to_pixmap(f.into_buffer()) { Some(p) => { self.pic = p; true } None => false }
    }
}

enum Player {
    Still(Pixmap),
    Anim(Box<Animation>),
    Svg { tree: Box<resvg::usvg::Tree>, pic: Pixmap, side: u32 },
    Sticker,
    Broken,
}

/// Sticker'ın tek başına hareket eden bir parçası; bir kez çizilir, sonra yalnızca dönüştürülür.
pub struct Layer { pic: Pixmap, x: f32, y: f32, scale: f32, anim: Option<(&'static [Key], f32, f32, bool, P)> }
type Key = (f32, [f32; 6]);
/// Ad ve anahtar kareler: yüzde, [kaydır x, kaydır y, derece, ölçek x, ölçek y, saydamlık].
const KEYS: [(&str, &[Key]); 11] = [
    ("bounce", &[(0., [0., 6., 0., 1.03, 0.96, 1.]), (50., [0., -12., 0., 1., 1., 1.]), (100., [0., 6., 0., 1.03, 0.96, 1.])]),
    ("beat", &[(0., [0., 0., 0., 0.92, 0.92, 1.]), (20., [0., 0., 0., 1.06, 1.06, 1.]), (40., [0., 0., 0., 0.92, 0.92, 1.]), (60., [0., 0., 0., 1.06, 1.06, 1.]), (100., [0., 0., 0., 0.92, 0.92, 1.])]),
    ("wobble", &[(0., [0., 0., -9., 1., 1., 1.]), (50., [0., 0., 9., 1., 1., 1.]), (100., [0., 0., -9., 1., 1., 1.])]),
    ("spin", &[(0., [0., 0., 0., 1., 1., 1.]), (100., [0., 0., 360., 1., 1., 1.])]),
    ("pop", &[(0., [0., 0., 0., 0.82, 0.82, 1.]), (18., [0., 0., 0., 1.1, 1.1, 1.]), (28., [0., 0., 0., 1., 1., 1.]), (88., [0., 0., 0., 1., 1., 1.]), (100., [0., 0., 0., 0.82, 0.82, 1.])]),
    ("shake", &[(0., [0., 0., 0., 1., 1., 1.]), (10., [0., 0., -7., 1., 1., 1.]), (20., [0., 0., 7., 1., 1., 1.]), (30., [0., 0., -7., 1., 1., 1.]), (40., [0., 0., 7., 1., 1., 1.]), (50., [0., 0., 0., 1., 1., 1.]), (100., [0., 0., 0., 1., 1., 1.])]),
    ("flicker", &[(0., [0., 0., 0., 1., 0.94, 1.]), (50., [0., 0., 0., 0.94, 1.04, 1.]), (100., [0., 0., 0., 1., 0.94, 1.])]),
    ("blink", &[(0., [0., 0., 0., 1., 1., 1.]), (45., [0., 0., 0., 1., 1., 1.]), (50., [0., 0., 0., 1., 1., 0.25]), (95., [0., 0., 0., 1., 1., 0.25]), (100., [0., 0., 0., 1., 1., 1.])]),
    ("flip", &[(0., [0., 0., 0., 1., 1., 1.]), (60., [0., 0., 0., 1., 1., 1.]), (85., [0., 0., 180., 1., 1., 1.]), (100., [0., 0., 180., 1., 1., 1.])]),
    ("nudge", &[(0., [-10., 0., 0., 1., 1., 1.]), (50., [12., 0., 0., 1., 1., 1.]), (100., [-10., 0., 0., 1., 1., 1.])]),
    ("fall", &[(0., [0., -60., 0., 1., 1., 0.]), (15., [0., -25.5, 45., 1., 1., 1.]), (100., [0., 170., 300., 1., 1., 0.])]),
];
macro_rules! stickers { ($($n:literal),*) => { pub const STICKERS: &[(&str, &str)] = &[$(($n, include_str!(concat!("../assets/stickers/", $n, ".svg")))),*]; } }
stickers!("yildiz", "kalp", "dogru", "yanlis", "aferin", "super", "dikkat", "mola", "soru", "unlem", "ok", "ampul", "kumsaati", "gunes", "ates", "kupa", "roket", "konfeti");

fn pose(keys: &[Key], phase: f32, linear: bool) -> [f32; 6] {
    let p = phase * 100.;
    let i = keys.iter().rposition(|k| k.0 <= p).unwrap_or(0).min(keys.len() - 2);
    let (a, b) = (&keys[i], &keys[i + 1]);
    let t = ((p - a.0) / (b.0 - a.0)).clamp(0., 1.);
    let t = if linear { t } else { t * t * (3. - 2. * t) };
    std::array::from_fn(|n| a.1[n] + (b.1[n] - a.1[n]) * t)
}
/// Sticker dosyasını hareketli `<g style="animation:...">` gruplarından parçalara ayırır.
fn sticker_layers(g: &Gfx, svg: &str, px: f32) -> Vec<Layer> {
    let scale = px / 260.;
    let body = &svg[svg.find("</style>").map_or(0, |i| i + 8)..svg.rfind("</svg>").unwrap_or(svg.len())];
    let mut layers = vec![];
    let mut add = |part: &str, anim| {
        if part.is_empty() { return; }
        let full = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="260" height="260" viewBox="-10 -10 260 260">{part}</svg>"#);
        let (Some(tree), Some(mut pm)) = (g.svg(full.as_bytes()), Pixmap::new(px as u32, px as u32)) else { return };
        resvg::render(&tree, Transform::from_scale(scale, scale), &mut pm.as_mut());
        let (w, mut b) = (pm.width() as usize, [usize::MAX, usize::MAX, 0, 0]);
        for (i, p) in pm.pixels().iter().enumerate().filter(|(_, p)| p.alpha() > 0) {
            let _ = p;
            b = [b[0].min(i % w), b[1].min(i / w), b[2].max(i % w + 1), b[3].max(i / w + 1)];
        }
        let Some(pic) = IntRect::from_ltrb(b[0].min(i32::MAX as usize) as i32, b[1].min(i32::MAX as usize) as i32, b[2] as i32, b[3] as i32).and_then(|r| pm.clone_rect(r)) else { return };
        layers.push(Layer { pic, x: b[0] as f32 / scale - 10., y: b[1] as f32 / scale - 10., scale, anim });
    };
    let mut rest = body;
    while let Some(start) = rest.find("<g style=\"animation:") {
        add(&rest[..start], None);
        let tag_end = start + rest[start..].find('>').unwrap() + 1;
        let (mut depth, mut at) = (1, tag_end);
        while depth > 0 {
            let Some(next) = rest[at..].find('<') else { return vec![] };
            at += next + 1;
            if rest[at..].starts_with("/g>") { depth -= 1; } else if rest[at..].starts_with("g ") || rest[at..].starts_with("g>") { depth += 1; }
        }
        let style = &rest[start + 20..tag_end];
        let words: Vec<&str> = style.split([' ', ';', ':', '"', '>']).collect();
        let secs: Vec<f32> = words.iter().filter_map(|w| w.strip_suffix('s')?.parse().ok()).collect();
        let origin: Vec<f32> = words.iter().filter_map(|w| w.strip_suffix("px")?.parse().ok()).collect();
        let keys = KEYS.iter().find(|k| k.0 == words[0]).map(|k| k.1);
        let anim = keys.zip(secs.first()).filter(|_| origin.len() == 2)
            .map(|(k, s)| (k, *s, secs.get(1).copied().unwrap_or(0.), words.contains(&"linear"), [origin[0], origin[1]]));
        add(&rest[tag_end..at - 1], anim);
        rest = &rest[at + 3..];
    }
    add(rest, None);
    layers
}
const STICKER_STEP: Duration = Duration::from_millis(50);

/// SVG'nin ekranda `px` piksel görünen uzun kenarı için çizildiği boyut.
pub fn svg_side(px: f32) -> u32 { (px.ceil() as u32).clamp(1, 2048).next_multiple_of(64) }

/// Görselin ilerletildiği yer; tahta ile panel birbirinin zamanlamasını bozmaz.
#[derive(Clone, Copy)]
pub enum Place { Board, Panel }
pub struct Media { dir: std::path::PathBuf, players: HashMap<String, Player>, stickers: HashMap<(String, u32), Rc<Vec<Layer>>>, start: Instant, next_sticker: [Instant; 2], web: HashMap<String, Arc<[u8]>> }
impl Media {
    pub fn new(dir: std::path::PathBuf) -> Media {
        Media { dir, players: HashMap::new(), stickers: HashMap::new(), start: Instant::now(), next_sticker: [Instant::now(); 2], web: HashMap::new() }
    }
    pub fn path(&self, src: &str) -> std::path::PathBuf { self.dir.join(src.rsplit('/').next().unwrap_or("")) }

    fn open(&self, g: &Gfx, src: &str) -> Option<Player> {
        if let Some(name) = src.strip_prefix("stickers/") {
            return STICKERS.iter().any(|s| Some(s.0) == name.strip_suffix(".svg")).then_some(Player::Sticker);
        }
        let bytes: Arc<[u8]> = if src.starts_with("web:") { self.web.get(src)?.clone() } else { std::fs::read(self.path(src)).ok()?.into() };
        let kind = sniff(&bytes)?;
        if kind == "svg" {
            let tree = g.svg(&bytes)?;
            return Some(Player::Svg { tree: Box::new(tree), pic: Pixmap::new(1, 1)?, side: 0 });
        }
        if matches!(kind, "gif" | "webp") {
            if let Some(frames) = frames(&bytes, kind == "webp") {
                let mut a = Animation { bytes: bytes.clone(), webp: kind == "webp", frames, pic: Pixmap::new(1, 1)?, until: Instant::now(), count: 0, frame: 0, shown: [0; 2] };
                return a.step().then(|| Player::Anim(Box::new(a)));
            }
        }
        let mut decoder = ImageReader::new(Cursor::new(&bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
        if decoder.total_bytes() > 256 * 1024 * 1024 { return None; }
        let orientation = decoder.orientation().ok();
        let mut img = DynamicImage::from_decoder(decoder).ok()?;
        if let Some(o) = orientation { img.apply_orientation(o); }
        // Ekrandan çok büyük fotoğraflar küçültülerek saklanır.
        if img.width().max(img.height()) > 2560 { img = img.resize(2560, 2560, image::imageops::FilterType::Triangle); }
        Some(Player::Still(to_pixmap(img.into_rgba8())?))
    }
    fn player(&mut self, g: &Gfx, src: &str) -> &mut Player {
        if !self.players.contains_key(src) {
            let p = self.open(g, src).unwrap_or(Player::Broken);
            self.players.insert(src.into(), p);
        }
        self.players.get_mut(src).unwrap()
    }
    /// Görseli bellekte tutmadan açmayı dener. Açılmış hâlinin bayt boyutunu döner; SVG'ler çizildikleri boyutta yer kapladığı için `Some(None)`.
    pub fn probe(&self, g: &Gfx, src: &str) -> Option<Option<u64>> {
        match self.open(g, src)? {
            Player::Still(p) => Some(Some(p.data().len() as u64)),
            // Çözücü bir önceki kareyi de saklar.
            Player::Anim(a) => Some(Some((a.pic.data().len() * 2 + a.bytes.len()) as u64)),
            Player::Svg { .. } | Player::Sticker => Some(None),
            Player::Broken => None,
        }
    }
    #[cfg(test)]
    pub fn cached(&self) -> usize { self.players.len() }
    /// Görselin özgün boyutu; açılamıyorsa None.
    pub fn size(&mut self, g: &Gfx, src: &str) -> Option<(f32, f32)> {
        match self.player(g, src) {
            Player::Still(p) => Some((p.width() as f32, p.height() as f32)),
            Player::Anim(a) => Some((a.pic.width() as f32, a.pic.height() as f32)),
            Player::Svg { tree, .. } => Some((tree.size().width(), tree.size().height())),
            Player::Sticker => Some((180., 180.)),
            Player::Broken => None,
        }
    }
    /// Görseli `at` kutusuna çizer; `ts` kutunun koordinatlarından piksele dönüşümdür.
    pub fn draw(&mut self, g: &mut Gfx, pm: &mut PixmapMut, ts: Transform, src: &Src, at: Box4) {
        let (w, h) = (at[2] - at[0], at[3] - at[1]);
        let px = ts.get_scale().0.abs().max(0.01) * w.max(h);
        let put = |pm: &mut PixmapMut, pic: PixmapRef| {
            let t = ts.pre_translate(at[0], at[1]).pre_scale(w / pic.width() as f32, h / pic.height() as f32);
            pm.draw_pixmap(0, 0, pic, &smooth(), t, None);
        };
        let file = match src {
            Src::Emoji(e) => {
                let side = w.min(h);
                let pic = g.emoji(e, (px.ceil() as u32).clamp(1, 1024).next_multiple_of(16));
                let t = ts.pre_translate((at[0] + at[2] - side) / 2., (at[1] + at[3] - side) / 2.).pre_scale(side / pic.width() as f32, side / pic.height() as f32);
                return pm.draw_pixmap(0, 0, pic.as_ref().as_ref(), &smooth(), t, None);
            }
            Src::File(f) => f,
        };
        let now = self.start.elapsed().as_secs_f32();
        if let Some(name) = file.strip_prefix("stickers/") {
            // Parçalar gereken boyuta yakın bir kademede çizilip saklanır.
            let side = [96, 192, 384, 768].into_iter().find(|s| *s as f32 >= px).unwrap_or(768);
            let key = (name.to_string(), side);
            if !self.stickers.contains_key(&key) {
                let svg = STICKERS.iter().find(|s| Some(s.0) == name.strip_suffix(".svg")).map_or("", |s| s.1);
                if self.stickers.len() > 60 { self.stickers.clear(); }
                self.stickers.insert(key.clone(), Rc::new(sticker_layers(g, svg, side as f32)));
            }
            let base = ts.pre_translate(at[0], at[1]).pre_scale(w / 260., h / 260.).pre_translate(10., 10.);
            for l in self.stickers[&key].iter() {
                let (mut t, mut opacity) = (base, 1.);
                if let Some((keys, secs, delay, linear, o)) = l.anim {
                    let v = pose(keys, ((now - delay) / secs).rem_euclid(1.), linear);
                    t = t.pre_translate(o[0] + v[0], o[1] + v[1]).pre_rotate(v[2]).pre_scale(v[3], v[4]).pre_translate(-o[0], -o[1]);
                    opacity = v[5];
                }
                let t = t.pre_translate(l.x, l.y).pre_scale(1. / l.scale, 1. / l.scale);
                pm.draw_pixmap(0, 0, l.pic.as_ref(), &PixmapPaint { opacity, ..smooth() }, t, None);
            }
            return;
        }
        match self.player(g, file) {
            Player::Still(p) => put(pm, p.as_ref()),
            Player::Anim(a) => put(pm, a.pic.as_ref()),
            Player::Svg { tree, pic, side } => {
                let want = svg_side(px);
                if *side != want {
                    *side = want;
                    let s = tree.size();
                    let k = want as f32 / s.width().max(s.height());
                    if let Some(mut p) = Pixmap::new(((s.width() * k).round() as u32).max(1), ((s.height() * k).round() as u32).max(1)) {
                        resvg::render(tree, Transform::from_scale(p.width() as f32 / s.width(), p.height() as f32 / s.height()), &mut p.as_mut());
                        *pic = p;
                    }
                }
                put(pm, pic.as_ref());
            }
            _ => {}
        }
    }
    /// Arama sonucundaki bir önizlemeyi yalnızca bellekte tutar; adı "web:" ile başlar.
    pub fn keep_web(&mut self, src: String, data: Vec<u8>) { self.players.remove(&src); self.web.insert(src, data.into()); }
    pub fn has_web(&self, src: &str) -> bool { self.web.contains_key(src) }
    pub fn drop_web(&mut self, keep: impl Fn(&str) -> bool) {
        self.web.retain(|s, _| keep(s));
        self.players.retain(|s, _| !s.starts_with("web:") || keep(s));
    }
    /// Görselin geçerli karesi; yalnızca piksel tabanlı türlerde.
    pub fn frame(&mut self, g: &Gfx, src: &str) -> Option<PixmapRef<'_>> {
        match self.player(g, src) { Player::Still(p) => Some(p.as_ref()), Player::Anim(a) => Some(a.pic.as_ref()), _ => None }
    }
    /// Görünen görselleri ilerletir. Karesi değişenleri ve bir sonraki değişime kalan süreyi döner.
    pub fn advance<'a>(&mut self, g: &Gfx, place: Place, visible: impl Iterator<Item = &'a str>) -> (Vec<&'a str>, Option<Duration>) {
        let now = Instant::now();
        let (mut changed, mut next): (Vec<&str>, Option<Instant>) = (vec![], None);
        let place = place as usize;
        let step = now >= self.next_sticker[place];
        for src in visible {
            if changed.contains(&src) { continue; }
            let until = if src.starts_with("stickers/") {
                if step { changed.push(src); self.next_sticker[place] = now + STICKER_STEP; }
                self.next_sticker[place]
            } else if let Player::Anim(a) = self.player(g, src) {
                if a.until <= now { a.step(); }
                if std::mem::replace(&mut a.shown[place], a.frame) != a.frame { changed.push(src); }
                a.until
            } else { continue };
            next = Some(next.map_or(until, |n| n.min(until)));
        }
        (changed, next.map(|n| n.saturating_duration_since(now)))
    }
    pub fn forget(&mut self, keep: impl Fn(&str) -> bool) { self.players.retain(|src, _| keep(src)); }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// 2 kareli kırmızı/mavi GIF.
    pub fn gif() -> Vec<u8> {
        let mut out = vec![];
        {
            let mut e = image::codecs::gif::GifEncoder::new(&mut out);
            for c in [[255, 0, 0, 255], [0, 0, 255, 255]] {
                e.encode_frame(image::Frame::from_parts(image::RgbaImage::from_pixel(40, 20, image::Rgba(c)), 0, 0, image::Delay::from_numer_denom_ms(30, 1))).unwrap();
            }
        }
        out
    }
    #[test] fn tur_icerikten_anlasilir() {
        assert_eq!(sniff(b"GIF89a"), Some("gif"));
        assert_eq!(sniff(b"<?xml version=\"1.0\"?>\n<!-- x --><svg xmlns=\"x\">"), Some("svg"));
        assert_eq!(sniff(b"<html><svg></svg></html>"), None);
        assert_eq!(sniff(b""), None);
    }
    #[test] fn gif_kareleri_ilerler_ve_basa_doner() {
        let dir = std::env::temp_dir().join("fatihx-gif-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.gif"), gif()).unwrap();
        let (mut g, mut m) = (Gfx::new(), Media::new(dir.clone()));
        let mut seen = vec![];
        for _ in 0..6 {
            let mut pm = Pixmap::new(40, 20).unwrap();
            m.draw(&mut g, &mut pm.as_mut(), Transform::identity(), &Src::File("media/a.gif".into()), [0., 0., 40., 20.]);
            seen.push(pm.pixel(20, 10).unwrap().red() > 200);
            std::thread::sleep(Duration::from_millis(40));
            m.advance(&g, Place::Board, ["media/a.gif"].into_iter());
        }
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(seen, [true, false, true, false, true, false]);
    }
    #[test] fn panel_ve_tahta_birbirini_dondurmaz() {
        let (g, mut m) = (Gfx::new(), Media::new(std::env::temp_dir()));
        m.keep_web("web:a.gif".into(), gif());
        let files = ["stickers/yildiz.svg", "web:a.gif"];
        m.advance(&g, Place::Board, files.into_iter());
        m.advance(&g, Place::Panel, files.into_iter());
        for _ in 0..3 {
            std::thread::sleep(Duration::from_millis(60));
            assert_eq!(m.advance(&g, Place::Board, files.into_iter()).0, files);
            assert_eq!(m.advance(&g, Place::Panel, files.into_iter()).0, files);
        }
    }
    #[test] fn dev_tuval_bildiren_gif_acilmaz() {
        let mut bomb = gif();
        bomb[6..10].fill(0xff);
        let (g, mut m) = (Gfx::new(), Media::new(std::env::temp_dir()));
        m.keep_web("web:b.gif".into(), bomb);
        assert!(m.size(&g, "web:b.gif").is_none());
    }
    #[test] fn butun_stickerlar_cizilir() {
        let g = Gfx::new();
        for (name, svg) in STICKERS {
            let layers = sticker_layers(&g, svg, 192.);
            assert!(layers.iter().any(|l| l.anim.is_some()) && layers.iter().all(|l| l.pic.width() > 5), "{name}");
        }
        assert_eq!(pose(KEYS[3].1, 0.5, true)[2], 180.);
    }
}
