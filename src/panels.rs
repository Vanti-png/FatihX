// SPDX-License-Identifier: GPL-3.0-or-later
//! Araç çubuğu, ayar panelleri, sayaç ve küçük yardımcı pencerelerin görünümü.
use crate::{app::{App, Cmd, Info}, edit::Edit, geometry::*, gfx::*, instruments::Gear, media::{Media, STICKERS}, platform::Cursor, render::*, search::*, sites::Site, state::*, ui::*, update::{Update, VERSION}};
use std::time::{Duration, Instant};
use tiny_skia::*;

pub const COLORS: [Rgb; 24] = [
    [0, 0, 0], [0x4b, 0x55, 0x63], [0x9c, 0xa3, 0xaf], [255, 255, 255], [0x7a, 0x4a, 0x2b], [0xc0, 0x8a, 0x5a], [0xb3, 0x12, 0x2a], [0xff, 0x3b, 0x4e],
    [0xff, 0x7a, 0xb2], [0xd9, 0x46, 0xa8], [0x8b, 0x3f, 0xd9], [0x5a, 0x2e, 0xa6], [0x1d, 0x3f, 0xbb], [0x2f, 0x7b, 0xff], [0x28, 0xb8, 0xf0], [0x0f, 0xa3, 0xa3],
    [0x0b, 0x7a, 0x4b], [0x2f, 0xc4, 0x6b], [0x9a, 0xdf, 0x3c], [0x5b, 0x7a, 0x1f], [0xff, 0xe1, 0x4a], [0xff, 0xb0, 0x20], [0xff, 0x7a, 0x1f], [0xc2, 0x41, 0x0c],
];
const EMOJI: &str = "😀 😂 🤣 😊 😍 🥳 😎 🤩 🤔 🤯 😴 😢 😭 😡 😱 🥶 🤓 😇 🙃 😜 🤗 🫡 👍 👎 👏 🙌 🙏 💪 ✌️ 👌 👉 👆 👇 👈 ✋ 👀 🧠 ❤️ 💛 💚 💙 💜 🔥 ✨ ⭐ 🌟 💯 ✅ ❌ ❓ ❗ ⚠️ 💡 🎯 🏆 🥇 🥈 🥉 🎉 🎈 🎁 🎵 🎨 ⚽ 🏀 🏐 ♟️ 🎲 📚 📖 📝 ✏️ 📌 📎 📏 📐 🧮 🔬 🔭 🧪 🧲 ⚗️ 💻 🖨️ 📷 📅 ⏰ ⏳ 🔔 🔍 🔑 🔒 🌍 🗺️ 🧭 🏔️ 🌋 🌊 ☀️ 🌙 ☁️ 🌧️ ❄️ ⚡ 🌈 🌱 🌳 🌸 🍎 🍌 🍇 🍉 🍕 🍰 🐶 🐱 🐭 🐰 🦊 🐻 🐼 🦁 🐮 🐷 🐸 🐵 🐔 🐧 🦉 🦋 🐝 🐢 🐍 🐬 🐳 🦈 🦕 🦖 🚗 🚌 🚲 ✈️ 🚀 ⛵ 🚂 🏠 🏫 🏥 🕌 🏰 🇹🇷 👩‍🏫 👨‍🏫 👩‍🎓 👨‍🎓 👩‍🔬 👨‍🚀 🤖 👻 👽 🎃";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Gif, Sticker, Emoji }

/// `wanted`: görünüp henüz inmemiş resimler. `playing`: görünen hareketliler. `size`: bırakılmamış boyut kaydırıcısı.
pub struct PanelView {
    pub tab: Tab, pub scroll: f32, pub scroll_max: f32, pub scroll_area: Option<Box4>, pub query: Edit, pub focus: bool, pub hue: f32,
    pub wanted: Vec<Want>, pub playing: Vec<String>, pub size: Option<f32>,
}
impl Default for PanelView {
    fn default() -> Self { PanelView { tab: Tab::Gif, scroll: 0., scroll_max: 0., scroll_area: None, query: Edit::default(), focus: false, hue: 0., wanted: vec![], playing: vec![], size: None } }
}
impl PanelView {
    pub fn edit(&mut self) -> Option<&mut Edit> {
        self.focus.then_some(&mut self.query)
    }
}

// ---- Araç çubuğu ----------------------------------------------------------

pub const BAR_W: f32 = 60.;
/// Tutamağın yüksekliği; buradan sürüklenince pencere taşınır.
pub const GRIP: f32 = 27.;
const ROUND: Look = Look { on: false, danger: false, off: false, primary: false, bare: true, radius: 13. };

/// Çubuğun boyutu. `wide`: seçilen büyüklükte ekrana sığmadığı için iki sütun.
pub fn bar_size(st: &State, wide: bool) -> [f32; 2] { if st.collapsed { [BAR_W, 80.] } else if wide { [BAR_W * 2. - 8., 344.] } else { [BAR_W, 664.] } }

fn bar_panel(ui: &mut Ui, st: &State, x: f32, y: f32, icon: &str, panel: Panel, tip: &'static str) {
    let r = rect(x + 7., y, 46., 42.);
    if st.panel == panel { ui.fill(r, 13., ui.th.hover); }
    let (c, clicked) = ui.plate(r, ROUND, tip);
    if panel == Panel::Color {
        ui.fill(rect(x + 15., y + 6., 30., 30.), 15., ui.th.line);
        ui.fill(rect(x + 17., y + 8., 26., 26.), 13., st.color);
    } else { ui.icon(icon, x + 30., y + 21., 20., c); }
    if clicked { ui.act(move |a| a.toggle_panel(panel, y)); }
}
fn bar_command(ui: &mut Ui, r: Box4, icon: &str, off: bool, tip: &'static str, cmd: Cmd) {
    let small = r[2] - r[0] < 30.;
    let (c, clicked) = ui.plate(r, Look { off, radius: if small { 9. } else { 13. }, ..ROUND }, tip);
    ui.icon(icon, (r[0] + r[2]) / 2., (r[1] + r[3]) / 2., if small { 17. } else { 20. }, c);
    if clicked { ui.act(move |a| a.run(cmd)); }
}

pub fn bar(ui: &mut Ui, st: &State, info: &Info, wide: bool) {
    let th = ui.th;
    let [w, h] = bar_size(st, wide);
    ui.surface(rect(0., 0., w, h), if st.collapsed { 18. } else { 20. });
    ui.icon("grip", w / 2., 15., 20., th.muted);
    let tools = [
        (Tool::Mouse, "mouse", Panel::Closed, "Fare: masaüstünü kullan (M, Ctrl+F9)"),
        (Tool::Pen, st.pen.name(), Panel::Pen, "Kalem (P). Ayarlar için tekrar bas"),
        (Tool::Eraser, "eraser", Panel::Eraser, "Silgi (E). Ayarlar için tekrar bas"),
        (Tool::Shape, "shape", Panel::Shape, "Şekiller (S)"),
        (Tool::Text, "text", Panel::Text, "Yazı (T). Ayarlar için tekrar bas"),
        (Tool::Select, "select", Panel::Closed, "Seç, taşı, döndür (V)"),
    ];
    if st.collapsed {
        let icon = tools.iter().find(|t| t.0 == st.tool && t.0 != Tool::Mouse).map_or("pen", |t| t.1);
        let (c, clicked) = ui.plate(rect(5., 27., 50., 48.), ROUND, "Araç çubuğunu aç");
        ui.icon(icon, 30., 51., 20., c);
        if clicked { ui.act(|a| { a.st.collapsed = false; a.layout_bar(); }); }
        return;
    }
    let mut y = GRIP;
    for (tool, icon, panel, tip) in tools {
        let r = rect(7., y, 46., 42.);
        let on = st.tool == tool;
        if !on && panel != Panel::Closed && st.panel == panel { ui.fill(r, 13., th.hover); }
        let (c, clicked) = ui.plate(r, Look { primary: on, ..ROUND }, tip);
        ui.icon(icon, 30., y + 21., 20., c);
        // Köşe noktası: ikinci basışta ayar paneli açılır.
        if panel != Panel::Closed { fill(&mut ui.pm.as_mut(), ui.ts, rect(44., y + 33., 4., 4.), 2., c, 0.6); }
        if clicked {
            ui.act(move |a| {
                let again = a.st.tool == tool || tool == Tool::Shape;
                a.set_tool(tool);
                if panel != Panel::Closed && again { a.toggle_panel(panel, r[1]) } else { a.open_panel(Panel::Closed, 0.) }
            });
        }
        y += 44.;
    }
    bar_panel(ui, st, 0., y, "sticker", Panel::Sticker, "GIF, sticker ve görsel");
    let (x, gap) = if wide { y = GRIP; (BAR_W - 8., 44.) } else { ui.fill(rect(15., y + 48., 30., 1.), 0., th.line); y += 55.; (0., 55.) };
    bar_panel(ui, st, x, y, "", Panel::Color, "Renk");
    y += 44.;
    bar_command(ui, rect(x + 6., y, 23., 36.), "undo", !info.can_undo, "Geri al (Ctrl+Z)", Cmd::Undo);
    bar_command(ui, rect(x + 31., y, 23., 36.), "redo", !info.can_redo, "Yinele (Ctrl+Y)", Cmd::Redo);
    y += 38.;
    bar_command(ui, rect(x + 7., y, 46., 42.), "trash", !info.can_clear, "Sayfayı temizle (Ctrl+F10)", Cmd::Clear);
    if !wide { ui.fill(rect(15., y + 48., 30., 1.), 0., th.line); }
    y += gap;
    bar_panel(ui, st, x, y, "board", Panel::Board, "Tahta ve sayfalar");
    bar_panel(ui, st, x, y + 44., "tools", Panel::Tools, "Araçlar");
    bar_panel(ui, st, x, y + 88., "settings", Panel::Settings, "Ayarlar");
    bar_command(ui, rect(x + 7., y + 132., 46., 42.), "collapse", false, "Küçült", Cmd::Collapse);
}

// ---- Ayar paneli ----------------------------------------------------------

pub const PANEL_W: f32 = 324.;
const X: f32 = 14.;
const W: f32 = PANEL_W - 28.;
const GAP: f32 = 14.;
const LIST_H: f32 = 340.;

fn cells(n: usize, cols: usize, y: f32, h: Option<f32>) -> impl Iterator<Item = Box4> {
    let w = (W - 6. * (cols - 1) as f32) / cols as f32;
    let h = h.unwrap_or(w);
    (0..n).map(move |i| rect(X + (i % cols) as f32 * (w + 6.), y + (i / cols) as f32 * (h + 6.), w, h))
}
fn heading(ui: &mut Ui, y: &mut f32, s: &str) {
    ui.text(s, X, *y + 8., 12., SEMI, ui.th.muted);
    *y += 24.;
}
fn colors(ui: &mut Ui, st: &State, y: &mut f32) {
    heading(ui, y, "Renk");
    for (r, c) in cells(24, 8, *y, None).zip(COLORS) {
        let (_, clicked) = ui.touch(r, "");
        if c == st.color { ui.frame([r[0] - 2.5, r[1] - 2.5, r[2] + 2.5, r[3] + 2.5], 20., 2., ui.th.accent); }
        let r = [r[0] + 1., r[1] + 1., r[2] - 1., r[3] - 1.];
        ui.fill(r, 20., c);
        ui.frame(r, 20., 1., [0x80, 0x8c, 0x8c]);
        if clicked { ui.act(move |a| a.set_color(c)); }
    }
    *y += 3. * 37.75 + 8.;
}
pub fn to_hsv(c: Rgb) -> [f32; 3] {
    let [r, g, b] = c.map(|v| v as f32 / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d == 0. { 0. } else if max == r { ((g - b) / d).rem_euclid(6.) } else if max == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
    [h / 6., if max == 0. { 0. } else { d / max }, max]
}
pub fn from_hsv([h, s, v]: [f32; 3]) -> Rgb {
    [5., 3., 1.].map(|n| { let k = (n + h * 6.) % 6.; ((v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u8 })
}
fn gradient(ui: &mut Ui, r: Box4, radius: f32, vertical: bool, stops: &[Color]) {
    let end = if vertical { Point::from_xy(r[0], r[3]) } else { Point::from_xy(r[2], r[1]) };
    let last = (stops.len() - 1) as f32;
    let stops = stops.iter().enumerate().map(|(i, c)| GradientStop::new(i as f32 / last, *c)).collect();
    let shader = LinearGradient::new(Point::from_xy(r[0], r[1]), end, stops, SpreadMode::Pad, Transform::identity());
    if let (Some(shader), Some(path)) = (shader, round_rect(r, radius)) {
        ui.pm.fill_path(&path, &Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, ui.ts, None);
    }
}
fn picker(ui: &mut Ui, st: &State, p: &mut PanelView, y: &mut f32) {
    heading(ui, y, "Özel renk");
    let hsv = to_hsv(st.color);
    // Gri tonlarda renk açısı belirsizdir; son seçilen açı korunur.
    if from_hsv([p.hue, hsv[1], hsv[2]]) != st.color { p.hue = hsv[0]; }
    let (sq, bar) = (rect(X, *y, W, 110.), rect(X, *y + 120., W, 22.));
    let pure = |h: f32| { let [r, g, b] = from_hsv([h % 1., 1., 1.]); Color::from_rgba8(r, g, b, 255) };
    gradient(ui, sq, 10., false, &[Color::WHITE, pure(p.hue)]);
    gradient(ui, sq, 10., true, &[Color::TRANSPARENT, Color::BLACK]);
    gradient(ui, bar, 11., false, &std::array::from_fn::<_, 7, _>(|i| pure(i as f32 / 6.)));
    let at = |v: f32, a: f32, b: f32| ((v - a) / (b - a)).clamp(0., 1.);
    if let Some(q) = ui.drag(sq) {
        let c = from_hsv([p.hue, at(q[0], sq[0], sq[2]), 1. - at(q[1], sq[1], sq[3])]);
        ui.act(move |a| a.set_color(c));
    }
    if let Some(q) = ui.drag(bar) {
        p.hue = at(q[0], bar[0], bar[2]).min(0.999);
        let c = from_hsv([p.hue, hsv[1].max(0.3), hsv[2].max(0.3)]);
        ui.act(move |a| a.set_color(c));
    }
    let (kx, ky) = (sq[0] + hsv[1] * W, sq[1] + (1. - hsv[2]) * 110.);
    for (x, y, c) in [(kx.clamp(sq[0] + 8., sq[2] - 8.), ky.clamp(sq[1] + 8., sq[3] - 8.), st.color), (bar[0] + 11. + p.hue * (W - 22.), bar[1] + 11., from_hsv([p.hue, 1., 1.]))] {
        ui.fill(rect(x - 9., y - 9., 18., 18.), 9., [255; 3]);
        ui.fill(rect(x - 6.5, y - 6.5, 13., 13.), 6.5, c);
    }
    *y += 142. + GAP;
}
fn size_slider(ui: &mut Ui, y: &mut f32, title: &str, value: f32, range: (f32, f32), set: fn(&mut State) -> &mut f32) {
    heading(ui, y, title);
    if let Some(v) = ui.slider(X, *y - 4., W, value, range) { ui.act(move |a| { *set(&mut a.st) = v; a.settings_changed(); }); }
    *y += 26. + GAP;
}
fn toggle(ui: &mut Ui, y: &mut f32, icon: &str, label: &str, on: bool, f: impl FnOnce(&mut App) + 'static) {
    if ui.switch(rect(X, *y, W, 42.), icon, label, on) { ui.act(f); }
    *y += 42.;
}

/// Listenin kaydırma durumunu içeriğinin yüksekliğine göre ayarlar; ilk satırın yerini döner.
fn scroll_to_fit(ui: &mut Ui, p: &mut PanelView, area: Box4, content: f32) -> f32 {
    let h = area[3] - area[1];
    p.scroll_max = (content - h).max(0.);
    p.scroll = p.scroll.clamp(0., p.scroll_max);
    p.scroll_area = Some(area);
    if p.scroll_max > 0. {
        let bar = (h * h / (p.scroll_max + h)).max(24.);
        ui.fill(rect(PANEL_W - 9., area[1] + p.scroll / p.scroll_max * (h - bar), 4., bar), 2., ui.th.line);
    }
    area[1] - p.scroll
}

/// Konular: ilk ikisi kullanıcının ekledikleri ve öne çıkanlar.
fn topic_list(ui: &mut Ui, st: &State, p: &mut PanelView, media: &mut Media, area: Box4) {
    let all: Vec<Box4> = cells(TOPICS.len() + 2, 2, 0., Some(74.)).collect();
    let top = scroll_to_fit(ui, p, area, all.last().map_or(0., |r| r[3]));
    let (wanted, mine) = (&mut p.wanted, st.library.first().cloned());
    ui.region(area, |ui| {
        for (i, r) in all.iter().enumerate().map(|(i, r)| (i, [r[0], r[1] + top, r[2], r[3] + top])).filter(|(_, r)| r[3] > area[1] && r[1] < area[3]) {
            let (over, clicked) = ui.touch(r, "");
            let tint = [[0x4f, 0x46, 0xc8], [0x1f, 0x5f, 0x4d], [0x2b, 0x4a, 0x6b], [0x6b, 0x3f, 0x55], [0x5c, 0x4c, 0x2a], [0x3d, 0x4f, 0x36]];
            ui.fill(r, 8., if i == 0 { tint[0] } else { tint[1 + (i - 1) % 5] });
            let src = match i { 0 => mine.clone(), 1 => None, _ => Some(cover_src(i - 2)) };
            match src {
                Some(s) if i == 0 || media.has_web(&s) => if let Some(pic) = media.frame(ui.g, &s) { ui.picture(r, 8., pic); },
                Some(_) => wanted.push(Want::Cover(i - 2)),
                None => {}
            }
            // Yazının okunması için resim karartılır; ilk kutu mor kalır.
            let (shade, alpha) = if i == 0 { (tint[0], 0.72) } else { ([0; 3], 0.5) };
            fill(&mut ui.pm.as_mut(), ui.ts, r, 8., shade, if over { alpha - 0.18 } else { alpha });
            let (label, icon) = match i { 0 => ("Eklediklerim", "heart"), 1 => ("Öne çıkanlar", "trend"), _ => (TOPICS[i - 2], "") };
            if icon.is_empty() { ui.centered(label, r, 14., SEMI, [255; 3]); } else {
                let (w, cy) = (ui.g.measure(label, 14., SEMI) + 26., (r[1] + r[3]) / 2.);
                let x = (r[0] + r[2] - w) / 2.;
                ui.icon(icon, x + 9., cy, 18., [255; 3]);
                ui.text(label, x + 26., cy, 14., SEMI, [255; 3]);
            }
            if clicked { ui.act(move |a| match i { 0 => { a.search.view = View::Mine; a.panel.scroll = 0.; } 1 => a.show_trending(), _ => a.show_topic(TOPICS[i - 2]) }); }
        }
    });
}

/// Bu derlemede sitenin kendisini açan pencere var mı.
const HAS_WINDOW: bool = cfg!(any(not(windows), feature = "gif"));
/// Arama sonuçları: özgün oranlarıyla iki sütun.
fn result_list(ui: &mut Ui, s: &Search, p: &mut PanelView, media: &mut Media, area: Box4) {
    let th = ui.th;
    let w = (W - 6.) / 2.;
    let mut ends = [0f32; 2];
    let boxes: Vec<Box4> = s.list.iter().map(|f| {
        let (col, h) = ((ends[1] < ends[0]) as usize, (w * f.h / f.w).clamp(48., 240.));
        let r = rect(X + col as f32 * (w + 6.), ends[col], w, h);
        ends[col] += h + 6.;
        r
    }).collect();
    let end = ends[0].max(ends[1]);
    let top = scroll_to_fit(ui, p, area, if s.load == Load::Done && HAS_WINDOW { end + 42. } else { end - 6. });
    let (wanted, playing) = (&mut p.wanted, &mut p.playing);
    ui.region(area, |ui| {
        for (f, r) in s.list.iter().zip(&boxes) {
            let r = [r[0], r[1] + top, r[2], r[3] + top];
            if r[3] < area[1] || r[1] > area[3] { continue; }
            let (over, clicked) = ui.touch(r, "");
            let src = preview_src(&f.preview);
            ui.fill(r, 8., th.raised);
            if media.has_web(&src) {
                if let Some(pic) = media.frame(ui.g, &src) { ui.picture(r, 8., pic); }
                playing.push(src);
            } else { wanted.push(Want::Preview(f.preview.clone())); }
            if over { ui.frame(r, 8., 3., th.accent); }
            if clicked { let url = f.full.clone(); ui.act(move |a| a.fetch(url, "GIF ekleniyor…")); }
        }
        if s.load == Load::Done && HAS_WINDOW && ui.button(rect(X, top + end, W, 42.), "external", "Devamını sitede gör", Look::default(), false) { ui.act(|a| a.open_site()); }
    });
    let mid = (area[1] + area[3]) / 2.;
    match &s.load {
        Load::Waiting => ui.centered("Aranıyor…", rect(X, mid - 10., W, 20.), 13., REGULAR, th.muted),
        Load::Failed(why) => {
            ui.note(why, X, mid - 40., W);
            if HAS_WINDOW && ui.button(rect(X, mid, W, 42.), "external", "Sitede ara", Look::default(), false) { ui.act(|a| a.open_site()); }
        }
        Load::Done => {}
    }
}

/// Hazır sticker'lar, emoji ve kullanıcının görselleri: kaydırılan ızgara.
fn sticker_list(ui: &mut Ui, st: &State, p: &mut PanelView, media: &mut Media, area: Box4) {
    let (th, y) = (ui.th, area[1]);
    let tab = p.tab;
    let (cols, n) = match tab { Tab::Sticker => (4, STICKERS.len()), Tab::Emoji => (8, EMOJI.split(' ').count()), Tab::Gif => (3, st.library.len()) };
    let cell = (W - 6. * (cols - 1) as f32) / cols as f32 + 6.;
    let top = scroll_to_fit(ui, p, area, n.div_ceil(cols) as f32 * cell - 6.);
    let playing = &mut p.playing;
    let visible = move |r: &Box4| r[3] > area[1] && r[1] < area[3];
    ui.region(area, |ui| {
        if tab == Tab::Emoji {
            for (r, e) in cells(n, cols, top, None).zip(EMOJI.split(' ')).filter(|x| visible(&x.0)) {
                let (_, clicked) = ui.plate(r, Look { radius: 10., ..ROUND }, "");
                let pic = ui.g.emoji(e, (26. * ui.ts.sx) as u32);
                ui.stamp(&pic, (r[0] + r[2]) / 2., (r[1] + r[3]) / 2.);
                if clicked { ui.act(move |a| a.add_media(Src::Emoji(e.into()), None)); }
            }
            return;
        }
        for (i, r) in cells(n, cols, top, None).enumerate().filter(|x| visible(&x.1)) {
            let src = if tab == Tab::Sticker { format!("stickers/{}.svg", STICKERS[i].0) } else { st.library[i].clone() };
            playing.push(src.clone());
            let (_, clicked) = ui.plate(r, Look::default(), "");
            if let Some((w, h)) = media.size(ui.g, &src) {
                let s = ((r[2] - r[0] - 12.) / w).min((r[3] - r[1] - 12.) / h) / 2.;
                let (cx, cy) = ((r[0] + r[2]) / 2., (r[1] + r[3]) / 2.);
                media.draw(ui.g, &mut ui.pm.as_mut(), ui.ts, &Src::File(src.clone()), [cx - w * s, cy - h * s, cx + w * s, cy + h * s]);
            }
            if tab == Tab::Gif {
                let cross = rect(r[2] - 30., r[1] + 4., 26., 26.);
                let (_, remove) = ui.touch(cross, "");
                ui.fill(cross, 13., th.surface);
                ui.icon("close", cross[0] + 13., cross[1] + 13., 14., th.danger);
                if remove {
                    ui.act(move |a| { a.st.library.retain(|s| *s != src); a.settings_changed(); });
                    continue;
                }
            }
            if clicked { ui.act(move |a| a.add_media(Src::File(src), None)); }
        }
    });
    if tab == Tab::Gif && n == 0 {
        ui.centered("GIF, PNG, JPG, WebP veya SVG ekle.", rect(X, y + 130., W, 20.), 13., REGULAR, th.muted);
        ui.centered("Eklediklerin burada saklanır.", rect(X, y + 152., W, 20.), 13., REGULAR, th.muted);
    }
}

/// Paneli çizer ve gereken yüksekliği döner.
pub fn panel(ui: &mut Ui, st: &State, info: &Info, p: &mut PanelView, s: &Search, media: &mut Media, update: &Update, height: f32) -> f32 {
    p.wanted.clear();
    p.playing.clear();
    let th = ui.th;
    ui.surface(rect(0., 0., PANEL_W, height), 20.);
    let title = match st.panel {
        Panel::Pen => "Kalem", Panel::Color => "Renk", Panel::Eraser => "Silgi", Panel::Shape => "Şekiller", Panel::Text => "Yazı", Panel::Sticker => "",
        Panel::Board => "Tahta", Panel::Tools => "Araçlar", Panel::Settings => "Ayarlar", Panel::AskQuit => "FatihX kapatılsın mı?", Panel::AskOpen => "Dosya açılsın mı?", Panel::AskUpdate => "Yeniden başlatılsın mı?", Panel::Closed => "",
    };
    ui.text(title, X, 27., 16., SEMI, th.text);
    if ui.button(rect(PANEL_W - 44., 10., 34., 34.), "close", "", Look { radius: 10., ..ROUND }, false) { ui.act(|a| a.open_panel(Panel::Closed, 0.)); }
    let mut y = 54.;
    p.scroll_area = None;
    let on = |on: bool| Look { on, ..Default::default() };
    let full = |y: f32| rect(X, y, W, 42.);
    match st.panel {
        Panel::Pen => {
            for (r, (pen, label)) in cells(4, 4, y, Some(60.)).zip([(Pen::Pen, "Kalem"), (Pen::Brush, "Fırça"), (Pen::Marker, "Fosforlu"), (Pen::Laser, "Lazer")]) {
                if ui.button(r, pen.name(), label, on(st.pen == pen), true) { ui.act(move |a| { a.st.pen = pen; a.set_tool(Tool::Pen); }); }
            }
            y += 60. + GAP;
            ui.fill(rect(X, y, W, 64.), 12., th.raised);
            let size = match st.pen { Pen::Marker => st.marker_size, Pen::Brush => st.pen_size * 1.8, Pen::Laser => 7., Pen::Pen => st.pen_size };
            let pts: Vec<[f32; 3]> = (0..60).map(|i| { let i = i as f32; [X + 28. + i * 4.07, y + 32. + (i / 7.).sin() * 13., 0.35 + 0.65 * (i / 12.).sin().abs()] }).collect();
            let pen = if st.pen == Pen::Laser { Pen::Pen } else { st.pen };
            ui.region(rect(X, y, W, 64.), |ui| draw_stroke(&mut ui.pm.as_mut(), ui.ts, pen, st.color, size, &pts));
            y += 64. + GAP;
            match st.pen {
                Pen::Laser => y += ui.note("Lazer izi bir saniye içinde kendiliğinden kaybolur.", X, y, W) + GAP,
                Pen::Marker => size_slider(ui, &mut y, "Kalınlık", st.marker_size, (8., 80.), |s| &mut s.marker_size),
                _ => size_slider(ui, &mut y, "Kalınlık", st.pen_size, (1., 40.), |s| &mut s.pen_size),
            }
            colors(ui, st, &mut y);
        }
        Panel::Color => {
            colors(ui, st, &mut y);
            picker(ui, st, p, &mut y);
        }
        Panel::Eraser => {
            for (r, (objects, icon, label)) in cells(2, 2, y, Some(42.)).zip([(false, "eraser", "Sürterek sil"), (true, "object", "Nesne sil")]) {
                if ui.button(r, icon, label, on(st.erase_objects == objects), false) { ui.act(move |a| { a.st.erase_objects = objects; a.settings_changed(); }); }
            }
            y += 42. + GAP;
            y += ui.note(if st.erase_objects { "Dokunduğun çizimi, yazıyı veya görseli tümüyle siler." } else { "Yalnızca dokunduğun yeri siler. Görsellere etki etmez." }, X, y, W) + GAP;
            size_slider(ui, &mut y, "Boyut", st.eraser_size, (10., 200.), |s| &mut s.eraser_size);
            if ui.button(full(y), "trash", "Sayfayı temizle", Look { danger: true, off: !info.can_clear, ..Default::default() }, false) { ui.act(|a| a.run(Cmd::Clear)); }
            y += 42. + GAP;
        }
        Panel::Shape => {
            for (r, (kind, name)) in cells(18, 6, y, None).zip(SHAPES) {
                let (_, clicked) = ui.plate(r, on(st.shape == kind), name);
                let (a, b) = if is_line(kind) { ([4., 28.], [30., 6.]) } else { ([4., 6.], [30., 28.]) };
                let ts = ui.ts.pre_translate((r[0] + r[2]) / 2. - 17., (r[1] + r[3]) / 2. - 17.);
                draw_shape(&mut ui.pm.as_mut(), ts, th.text, 1.6, (kind, a, b, false, false));
                if clicked { ui.act(move |a| { a.st.shape = kind; a.set_tool(Tool::Shape); }); }
            }
            y += 3. * 50.34 + GAP - 6.;
            size_slider(ui, &mut y, "Kalınlık", st.shape_size, (1., 30.), |s| &mut s.shape_size);
            toggle(ui, &mut y, "", "İçini doldur", st.fill, |a| { a.st.fill ^= true; a.settings_changed(); });
            toggle(ui, &mut y, "", "Kesikli çizgi", st.dash, |a| { a.st.dash ^= true; a.settings_changed(); });
            y += GAP;
            colors(ui, st, &mut y);
        }
        Panel::Text => {
            size_slider(ui, &mut y, "Boyut", st.text_size, (14., 160.), |s| &mut s.text_size);
            toggle(ui, &mut y, "", "Kalın yazı", st.text_bold, |a| { a.st.text_bold ^= true; a.settings_changed(); });
            y += GAP;
            colors(ui, st, &mut y);
            y += ui.note("Ekrana dokun ve yaz. Düzenlemek için yazıya tekrar dokun, bitirmek için Esc.", X, y, W) + GAP;
        }
        Panel::Sticker => {
            for (i, (tab, label, w)) in [(Tab::Gif, "GIF", 58.), (Tab::Sticker, "Sticker", 78.), (Tab::Emoji, "Emoji", 70.)].into_iter().enumerate() {
                let r = rect([X, X + 62., X + 144.][i], 10., w, 34.);
                let (over, clicked) = ui.touch(r, "");
                if p.tab == tab { ui.fill(r, 10., th.hover); } else if over { ui.fill(r, 10., th.raised); }
                ui.centered(label, r, 14., SEMI, if p.tab == tab { th.text } else { th.muted });
                if clicked { ui.act(move |a| a.show_tab(tab)); }
            }
            let mut list = rect(X, y, W, LIST_H + 52.);
            if p.tab != Tab::Emoji {
                let hint = format!("{}’de ara veya bağlantı yapıştır", st.site.label());
                if let Some(at) = ui.field(rect(X, y, W, 42.), &p.query, &hint, p.focus) { ui.act(move |a| a.focus_field(at)); }
                let home = s.view == View::Home && p.query.text.is_empty();
                if home { ui.icon("search", X + 20., y + 21., 17., th.muted); }
                else if ui.button(rect(X + 4., y + 4., 34., 34.), "left", "", Look { radius: 9., ..ROUND }, false) { ui.act(|a| a.search_home()); }
                if !p.query.text.is_empty() && ui.button(rect(X + W - 38., y + 4., 34., 34.), "search", "", Look { primary: true, radius: 9., ..ROUND }, false) { ui.act(|a| a.submit_search()); }
                list[1] += 52.;
            }
            match (p.tab, s.view) {
                (Tab::Gif, View::Home) => topic_list(ui, st, p, media, list),
                (Tab::Gif | Tab::Sticker, View::Results) => result_list(ui, s, p, media, list),
                _ => sticker_list(ui, st, p, media, list),
            }
            y = list[3] + 10.;
            for (r, (icon, label, cmd)) in cells(2, 2, y, Some(40.)).zip([("addImage", "Dosyadan ekle", Cmd::ImportFiles), ("paste", "Panodan ekle", Cmd::Paste)]) {
                if ui.button(r, icon, label, Look::default(), false) { ui.act(move |a| a.run(cmd)); }
            }
            y += 40. + GAP;
        }
        Panel::Board => {
            for (r, (bg, label, _)) in cells(9, 3, y, Some(74.)).zip(BACKGROUNDS) {
                let (_, clicked) = ui.touch(r, "");
                let t = [r[0], r[1], r[2], r[1] + 54.];
                ui.region(t, |ui| {
                    if bg == "none" {
                        ui.fill(t, 0., [0x2f, 0x7b, 0xff]);
                        ui.fill(rect(t[0] + 14., t[1] + 10., 48., 28.), 0., [255; 3]);
                        ui.fill([t[0], t[3] - 6., t[2], t[3]], 0., [0x17, 0x30, 0x5c]);
                    } else {
                        let ts = ui.ts.pre_translate(t[0], t[1]).pre_scale(0.4, 0.4).pre_translate(0., if matches!(bg, "music" | "lined") { -60. } else { 0. });
                        draw_background(&mut ui.pm.as_mut(), ts, bg, 260., 250.);
                    }
                });
                let chosen = info.bg == bg;
                ui.frame(t, 0., if chosen { 3. } else { 1. }, if chosen { th.accent } else { th.line });
                ui.centered(label, [r[0], r[1] + 57., r[2], r[3]], 12., REGULAR, if chosen { th.text } else { th.muted });
                if clicked { ui.act(move |a| a.set_background(bg)); }
            }
            y += 3. * 80. + GAP - 6.;
            heading(ui, &mut y, "Sayfalar");
            if ui.button(rect(X, y, 42., 42.), "left", "", Look { off: info.page == 0, ..Default::default() }, false) { ui.act(|a| a.goto_page(-1)); }
            ui.centered(&format!("Sayfa {} / {}", info.page + 1, info.pages), full(y), 13., REGULAR, th.text);
            if ui.button(rect(X + W - 42., y, 42., 42.), "right", "", Look { off: info.page + 1 == info.pages, ..Default::default() }, false) { ui.act(|a| a.goto_page(1)); }
            y += 48.;
            let half = |i: f32| rect(X + i * 151., y, 145., 42.);
            if ui.button(half(0.), "plus", "Yeni sayfa", Look::default(), false) { ui.act(|a| a.add_page()); }
            if ui.button(half(1.), "trash", "Sayfayı sil", Look { danger: true, off: info.pages == 1, ..Default::default() }, false) { ui.act(|a| a.remove_page()); }
            y += 42. + GAP;
        }
        Panel::Tools => {
            let list = [("camera", "Ekran resmi", Cmd::Screenshot), ("snip", "Ekrandan kes", Cmd::Snip), ("pdf", "PDF yap", Cmd::ExportPdf), ("save", "Kaydet", Cmd::Save), ("open", "Dosya aç", Cmd::Open), ("addImage", "Görsel ekle", Cmd::ImportFiles)];
            for (r, (icon, label, cmd)) in cells(6, 3, y, Some(60.)).zip(list) {
                if ui.button(r, icon, label, Look::default(), true) { ui.act(move |a| a.run(cmd)); }
            }
            y += 126. + GAP;
            heading(ui, &mut y, "Ölçme ve geometri");
            for (r, (i, (gear, icon, label))) in cells(5, 3, y, Some(60.)).zip(Gear::ALL.into_iter().enumerate()) {
                if ui.button(r, icon, label, on(info.gears[i]), true) { ui.act(move |a| a.toggle_gear(gear)); }
            }
            let last = cells(6, 3, y, Some(60.)).last().unwrap();
            if ui.button(last, "close", "Kaldır", Look { off: !info.gears.contains(&true), ..Default::default() }, true) { ui.act(|a| a.close_gears()); }
            y += 126. + 8.;
            y += ui.note("Kalemi kenara yaklaştır, çizgi kenarı izler. Pergelin kalemini çevirince yay çizer. 1 birim, kareli sayfada 1 karedir.", X, y, W) + GAP;
            heading(ui, &mut y, "Sunum");
            toggle(ui, &mut y, "spot", "Spot ışığı", st.spot, |a| a.set_spot(!a.st.spot));
            toggle(ui, &mut y, "curtain", "Perde", st.curtain, |a| a.set_curtain(!a.st.curtain));
            toggle(ui, &mut y, "timer", "Sayaç", st.timer, |a| a.set_timer(!a.st.timer));
            y += GAP;
        }
        Panel::Settings => {
            heading(ui, &mut y, "Görünüm");
            for (r, (light, label)) in cells(2, 2, y, Some(42.)).zip([(false, "Koyu"), (true, "Açık")]) {
                if ui.button(r, "", label, on(st.light == light), false) { ui.act(move |a| { a.st.light = light; a.settings_changed(); a.repaint_all(); }); }
            }
            y += 42. + GAP;
            let now = (st.scale * 100.).round();
            let shown = p.size.unwrap_or(now);
            heading(ui, &mut y, "Boyut (%)");
            // Panel parmağın altında büyüyüp kaymasın diye boyut, kaydırıcı bırakılınca uygulanır.
            if let Some(v) = ui.slider(X, y - 4., W, shown, (50., 300.)) { p.size = Some((v / 5.).round() * 5.); }
            if ui.inp.click { if let Some(v) = p.size.take() { ui.act(move |a| a.set_scale(v / 100.)); } }
            y += 34.;
            for (r, v) in cells(5, 5, y, Some(38.)).zip([50., 100., 150., 200., 300.]) {
                if ui.button(r, "", &format!("%{v}"), on(shown == v), false) { ui.act(move |a| a.set_scale(v / 100.)); }
            }
            y += 46.;
            y += ui.note("%100, ekranın çözünürlüğüne göre seçilen boyuttur.", X, y, W) + GAP;
            heading(ui, &mut y, "GIF kaynağı");
            for (r, (site, _, label)) in cells(3, 3, y, Some(42.)).zip(Site::ALL) {
                if ui.button(r, "", label, on(st.site == site), false) { ui.act(move |a| { a.st.site = site; a.settings_changed(); a.run_search(); }); }
            }
            y += 42. + GAP;
            if ui.button(full(y), "hide", "Çubuğu gizle", Look::default(), false) { ui.act(|a| a.run(Cmd::HideBar)); }
            y += 48.;
            if ui.button(full(y), "power", "FatihX’i kapat", Look { danger: true, ..Default::default() }, false) { ui.act(|a| a.run(Cmd::Quit)); }
            y += 42. + GAP;
            let (state, news) = match update {
                Update::Unknown => ("Denetle".into(), false), Update::Checking => ("Denetleniyor…".into(), false), Update::Current => ("Güncel".into(), false),
                Update::Ready(r) => (format!("{} güncellemesi var", r.version), true), Update::Loading(r) => (format!("{} indiriliyor…", r.version), false),
                Update::Done(_) => ("Yeniden başlat".into(), true), Update::Failed(_) => ("Denetlenemedi".into(), false),
            };
            let (c, clicked) = ui.plate(full(y), Look { on: news, ..Default::default() }, "");
            ui.text(&format!("Sürüm {VERSION}"), X + 14., y + 21., 13., SEMI, c);
            let w = ui.g.measure(&state, 12., SEMI);
            if news {
                ui.fill(rect(X + W - w - 30., y + 8., w + 20., 26.), 13., th.accent);
                ui.text(&state, X + W - w - 20., y + 21., 12., SEMI, th.on_accent);
            } else { ui.text(&state, X + W - w - 14., y + 21., 12., SEMI, th.muted); }
            if clicked { ui.act(|a| a.version_clicked()); }
            y += 42. + GAP - 4.;
            ui.text("Özgür yazılım, GPLv3. Garantisizdir.", X, y + 9., 12., REGULAR, th.muted);
            let w = ui.g.measure("Kaynak kodu", 12., SEMI);
            let r = rect(X + W - w, y, w, 18.);
            let (_, clicked) = ui.touch(r, "");
            ui.text("Kaynak kodu", r[0], y + 9., 12., SEMI, th.accent);
            if clicked { ui.act(|_| crate::platform::open_url("https://github.com/Vanti-png/FatihX")); }
            y += 18. + GAP;
        }
        Panel::AskQuit | Panel::AskOpen | Panel::AskUpdate => {
            let ask = st.panel;
            y += ui.note(match ask {
                Panel::AskQuit => "Çizimler kaydedilmedi. Araçlar panelinden çalışmayı dosyaya kaydedebilirsin.",
                Panel::AskUpdate => "Yeni sürüm hazır. Yeniden başlatınca ekrandaki çizimler silinir; önce Araçlar panelinden kaydedebilirsin.",
                _ => "Şu anki çizimlerin yerine seçtiğin dosya açılacak.",
            }, X, y, W) + GAP;
            if ui.button(rect(X, y, 145., 42.), "", "Vazgeç", Look::default(), false) { ui.act(|a| a.open_panel(Panel::Closed, 0.)); }
            if ui.button(rect(X + 151., y, 145., 42.), "", match ask { Panel::AskQuit => "Kapat", Panel::AskUpdate => "Yeniden başlat", _ => "Aç" }, Look { danger: true, ..Default::default() }, false) {
                ui.act(move |a| match ask { Panel::AskQuit => a.quit = true, Panel::AskUpdate => a.restart(), _ => a.ask_open_file() });
            }
            y += 42. + GAP;
        }
        Panel::Closed => {}
    }
    y
}

// ---- Sayaç ve küçük pencereler --------------------------------------------

pub struct Timer { pub total: f32, pub left: f32, pub end: Option<Instant> }
impl Default for Timer { fn default() -> Self { Timer { total: 300., left: 300., end: None } } }
impl Timer {
    /// Kalan süreyi günceller; süre şimdi bittiyse true.
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(end) = self.end else { return false };
        self.left = end.saturating_duration_since(now).as_secs_f32();
        if self.left > 0. { return false; }
        self.end = None;
        true
    }
    pub fn set(&mut self, secs: f32) { self.total = secs.clamp(60., 99. * 60.); self.left = self.total; self.end = None; }
    pub fn shift(&mut self, d: f32, now: Instant) {
        self.left = (self.left + d).clamp(0., 99. * 60.);
        if self.end.is_none() { self.left = self.left.max(60.); self.total = self.left; } else { self.total = self.total.max(self.left); self.end = Some(now + Duration::from_secs_f32(self.left)); }
    }
    pub fn toggle(&mut self, now: Instant) {
        if self.end.is_some() { self.tick(now); self.end = None; return; }
        if self.left <= 0. { self.left = self.total; }
        self.end = Some(now + Duration::from_secs_f32(self.left));
    }
    pub fn clock(&self) -> String { let s = (self.left - 0.001).ceil().max(0.) as u32; format!("{:02}:{:02}", s / 60, s % 60) }
}
pub const TIMER_W: f32 = 330.;
pub const TIMER_H: f32 = 188.;
pub fn timer(ui: &mut Ui, t: &Timer, blink: bool) {
    let th = ui.th;
    ui.surface(rect(0., 0., TIMER_W, TIMER_H), 20.);
    ui.icon("grip", TIMER_W / 2., 23., 20., th.muted);
    let bare = Look { radius: 11., ..ROUND };
    if ui.button(rect(282., 5., 40., 38.), "close", "", bare, false) { ui.act(|a| a.set_timer(false)); }
    if ui.button(rect(12., 60., 40., 38.), "minus", "", bare, false) { ui.act(|a| a.timer.shift(-60., Instant::now())); }
    if ui.button(rect(278., 60., 40., 38.), "plus", "", bare, false) { ui.act(|a| a.timer.shift(60., Instant::now())); }
    let over = t.left <= 0.;
    if !(over && blink) { ui.centered(&t.clock(), rect(0., 46., TIMER_W, 66.), 64., BOLD, if over { th.danger } else { th.text }); }
    ui.fill(rect(12., 120., 306., 6.), 3., th.raised);
    if t.left > 0. { ui.fill(rect(12., 120., (306. * t.left / t.total).max(6.), 6.), 3., th.accent); }
    let mut x = 12.;
    for min in [1, 5, 10, 40] {
        let w = if min < 10 { 44. } else { 50. };
        if ui.button(rect(x, 138., w, 38.), "", &format!("{min} dk"), bare, false) { ui.act(move |a| a.timer.set(min as f32 * 60.)); }
        x += w + 4.;
    }
    if ui.button(rect(x, 138., 40., 38.), "reset", "", bare, false) { ui.act(|a| { let t = a.timer.total; a.timer.set(t) }); }
    if ui.button(rect(264., 138., 54., 38.), if t.end.is_some() { "pause" } else { "play" }, "", Look { primary: true, radius: 11., ..Default::default() }, false) {
        ui.act(|a| a.timer.toggle(Instant::now()));
    }
}
pub const KNOB_W: f32 = 132.;
pub const KNOB_H: f32 = 52.;
/// Perdeyi indirip kaldıran tutamak.
pub fn knob(ui: &mut Ui) {
    ui.fill(rect(0., 0., KNOB_W, KNOB_H), 26., DARK.accent);
    for y in [20., 29.] { ui.fill(rect(44., y, 44., 3.), 1.5, DARK.on_accent); }
}
pub fn tip(ui: &mut Ui, text: &str, w: f32) {
    ui.surface(rect(0., 0., w, 30.), 9.);
    ui.centered(text, rect(0., 0., w, 30.), 12.5, REGULAR, ui.th.text);
}
pub fn tool_cursor(tool: Tool) -> Cursor {
    match tool { Tool::Mouse | Tool::Select => Cursor::Arrow, Tool::Text => Cursor::Text, Tool::Eraser => Cursor::Hidden, _ => Cursor::Cross }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn renk_cevrimi_geri_doner() { for c in COLORS { assert_eq!(from_hsv(to_hsv(c)), c); } }
    #[test] fn sayac_geri_sayar() {
        let (mut t, now) = (Timer::default(), Instant::now());
        t.set(60.);
        t.toggle(now);
        assert!(!t.tick(now + Duration::from_secs(20)));
        assert_eq!(t.clock(), "00:40");
        assert!(t.tick(now + Duration::from_secs(61)) && t.end.is_none());
    }
}
