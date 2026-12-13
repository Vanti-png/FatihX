// SPDX-License-Identifier: GPL-3.0-or-later
//! Araç çubuğu, ayar panelleri, sayaç ve küçük yardımcı pencerelerin görünümü.
use crate::{app::{App, Cmd, Info}, edit::Edit, geometry::*, gfx::*, media::{Media, STICKERS}, platform::Cursor, render::*, sites::Site, state::*, ui::*};
use std::time::{Duration, Instant};
use tiny_skia::*;

pub const COLORS: [Rgb; 24] = [
    [0, 0, 0], [0x4b, 0x55, 0x63], [0x9c, 0xa3, 0xaf], [255, 255, 255], [0x7a, 0x4a, 0x2b], [0xc0, 0x8a, 0x5a], [0xb3, 0x12, 0x2a], [0xff, 0x3b, 0x4e],
    [0xff, 0x7a, 0xb2], [0xd9, 0x46, 0xa8], [0x8b, 0x3f, 0xd9], [0x5a, 0x2e, 0xa6], [0x1d, 0x3f, 0xbb], [0x2f, 0x7b, 0xff], [0x28, 0xb8, 0xf0], [0x0f, 0xa3, 0xa3],
    [0x0b, 0x7a, 0x4b], [0x2f, 0xc4, 0x6b], [0x9a, 0xdf, 0x3c], [0x5b, 0x7a, 0x1f], [0xff, 0xe1, 0x4a], [0xff, 0xb0, 0x20], [0xff, 0x7a, 0x1f], [0xc2, 0x41, 0x0c],
];
const EMOJI: &str = "😀 😂 🤣 😊 😍 🥳 😎 🤩 🤔 🤯 😴 😢 😭 😡 😱 🥶 🤓 😇 🙃 😜 🤗 🫡 👍 👎 👏 🙌 🙏 💪 ✌️ 👌 👉 👆 👇 👈 ✋ 👀 🧠 ❤️ 💛 💚 💙 💜 🔥 ✨ ⭐ 🌟 💯 ✅ ❌ ❓ ❗ ⚠️ 💡 🎯 🏆 🥇 🥈 🥉 🎉 🎈 🎁 🎵 🎨 ⚽ 🏀 🏐 ♟️ 🎲 📚 📖 📝 ✏️ 📌 📎 📏 📐 🧮 🔬 🔭 🧪 🧲 ⚗️ 💻 🖨️ 📷 📅 ⏰ ⏳ 🔔 🔍 🔑 🔒 🌍 🗺️ 🧭 🏔️ 🌋 🌊 ☀️ 🌙 ☁️ 🌧️ ❄️ ⚡ 🌈 🌱 🌳 🌸 🍎 🍌 🍇 🍉 🍕 🍰 🐶 🐱 🐭 🐰 🦊 🐻 🐼 🦁 🐮 🐷 🐸 🐵 🐔 🐧 🦉 🦋 🐝 🐢 🐍 🐬 🐳 🦈 🦕 🦖 🚗 🚌 🚲 ✈️ 🚀 ⛵ 🚂 🏠 🏫 🏥 🕌 🏰 🇹🇷 👩‍🏫 👨‍🏫 👩‍🎓 👨‍🎓 👩‍🔬 👨‍🚀 🤖 👻 👽 🎃";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Animated, Emoji, Search, Mine }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field { Query, Link }

pub struct PanelView { pub tab: Tab, pub scroll: f32, pub scroll_max: f32, pub scroll_area: Option<Box4>, pub query: Edit, pub link: Edit, pub focus: Option<Field>, pub hue: f32 }
impl Default for PanelView {
    fn default() -> Self { PanelView { tab: Tab::Animated, scroll: 0., scroll_max: 0., scroll_area: None, query: Edit::default(), link: Edit::default(), focus: None, hue: 0. } }
}
impl PanelView {
    pub fn edit(&mut self) -> Option<&mut Edit> {
        match self.focus? { Field::Query => Some(&mut self.query), Field::Link => Some(&mut self.link) }
    }
}

// ---- Araç çubuğu ----------------------------------------------------------

pub const BAR_W: f32 = 60.;
/// Tutamağın yüksekliği; buradan sürüklenince pencere taşınır.
pub const GRIP: f32 = 27.;
const ROUND: Look = Look { on: false, danger: false, off: false, primary: false, bare: true, radius: 13. };

pub fn bar_height(st: &State) -> f32 { if st.collapsed { 80. } else { 620. } }

fn bar_panel(ui: &mut Ui, st: &State, y: f32, icon: &str, panel: Panel, tip: &'static str) {
    let r = rect(7., y, 46., 42.);
    if st.panel == panel { ui.fill(r, 13., ui.th.hover); }
    let (c, clicked) = ui.plate(r, ROUND, tip);
    if panel == Panel::Color {
        ui.fill(rect(15., y + 6., 30., 30.), 15., ui.th.line);
        ui.fill(rect(17., y + 8., 26., 26.), 13., st.color);
    } else { ui.icon(icon, 30., y + 21., 20., c); }
    if clicked { ui.act(move |a| a.toggle_panel(panel, y)); }
}
fn bar_command(ui: &mut Ui, r: Box4, icon: &str, off: bool, tip: &'static str, cmd: Cmd) {
    let small = r[2] - r[0] < 30.;
    let (c, clicked) = ui.plate(r, Look { off, radius: if small { 9. } else { 13. }, ..ROUND }, tip);
    ui.icon(icon, (r[0] + r[2]) / 2., (r[1] + r[3]) / 2., if small { 17. } else { 20. }, c);
    if clicked { ui.act(move |a| a.run(cmd)); }
}

pub fn bar(ui: &mut Ui, st: &State, info: &Info) {
    let th = ui.th;
    ui.surface(rect(0., 0., BAR_W, bar_height(st)), if st.collapsed { 18. } else { 20. });
    ui.icon("grip", BAR_W / 2., 15., 20., th.muted);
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
    bar_panel(ui, st, y, "sticker", Panel::Sticker, "Sticker, GIF ve görsel");
    ui.fill(rect(15., y + 48., 30., 1.), 0., th.line);
    y += 55.;
    bar_panel(ui, st, y, "", Panel::Color, "Renk");
    y += 44.;
    bar_command(ui, rect(6., y, 23., 36.), "undo", !info.can_undo, "Geri al (Ctrl+Z)", Cmd::Undo);
    bar_command(ui, rect(31., y, 23., 36.), "redo", !info.can_redo, "Yinele (Ctrl+Y)", Cmd::Redo);
    y += 38.;
    bar_command(ui, rect(7., y, 46., 42.), "trash", !info.has_content, "Sayfayı temizle (Ctrl+F10)", Cmd::Clear);
    ui.fill(rect(15., y + 48., 30., 1.), 0., th.line);
    y += 55.;
    bar_panel(ui, st, y, "board", Panel::Board, "Tahta ve sayfalar");
    bar_panel(ui, st, y + 44., "tools", Panel::Tools, "Araçlar ve ayarlar");
    bar_command(ui, rect(7., y + 88., 46., 42.), "collapse", false, "Küçült", Cmd::Collapse);
}

// ---- Ayar paneli ----------------------------------------------------------

pub const PANEL_W: f32 = 324.;
const X: f32 = 14.;
const W: f32 = PANEL_W - 28.;
const GAP: f32 = 14.;
const LIST_H: f32 = 330.;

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

/// Sticker, emoji ve kullanıcının görselleri: kaydırılan ızgara.
fn sticker_list(ui: &mut Ui, st: &State, p: &mut PanelView, media: &mut Media, y: f32) {
    let th = ui.th;
    let area = rect(X, y, W, LIST_H);
    let (cols, n) = match p.tab { Tab::Animated => (4, STICKERS.len()), Tab::Emoji => (8, EMOJI.split(' ').count()), _ => (3, st.library.len()) };
    let cell = (W - 6. * (cols - 1) as f32) / cols as f32 + 6.;
    p.scroll_max = (n.div_ceil(cols) as f32 * cell - 6. - LIST_H).max(0.);
    p.scroll = p.scroll.clamp(0., p.scroll_max);
    p.scroll_area = Some(area);
    let (tab, top) = (p.tab, y - p.scroll);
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
            let src = if tab == Tab::Animated { format!("stickers/{}.svg", STICKERS[i].0) } else { st.library[i].clone() };
            let (_, clicked) = ui.plate(r, Look::default(), "");
            if let Some((w, h)) = media.size(ui.g, &src) {
                let s = ((r[2] - r[0] - 12.) / w).min((r[3] - r[1] - 12.) / h) / 2.;
                let (cx, cy) = ((r[0] + r[2]) / 2., (r[1] + r[3]) / 2.);
                media.draw(ui.g, &mut ui.pm.as_mut(), ui.ts, &Src::File(src.clone()), [cx - w * s, cy - h * s, cx + w * s, cy + h * s]);
            }
            if tab == Tab::Mine {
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
    if tab == Tab::Mine && n == 0 {
        ui.centered("GIF, PNG, JPG, WebP veya SVG ekle.", rect(X, y + 130., W, 20.), 13., REGULAR, th.muted);
        ui.centered("Eklediklerin burada saklanır.", rect(X, y + 152., W, 20.), 13., REGULAR, th.muted);
    }
    if p.scroll_max > 0. {
        let h = LIST_H * LIST_H / (p.scroll_max + LIST_H);
        ui.fill(rect(PANEL_W - 9., y + p.scroll / p.scroll_max * (LIST_H - h), 4., h), 2., th.line);
    }
}

/// Paneli çizer ve gereken yüksekliği döner.
pub fn panel(ui: &mut Ui, st: &State, info: &Info, p: &mut PanelView, media: &mut Media, height: f32) -> f32 {
    let th = ui.th;
    ui.surface(rect(0., 0., PANEL_W, height), 20.);
    let title = match st.panel {
        Panel::Pen => "Kalem", Panel::Color => "Renk", Panel::Eraser => "Silgi", Panel::Shape => "Şekiller", Panel::Text => "Yazı", Panel::Sticker => "Sticker ve GIF",
        Panel::Board => "Tahta", Panel::Tools => "Araçlar", Panel::AskQuit => "FatihX kapatılsın mı?", Panel::AskOpen => "Dosya açılsın mı?", Panel::Closed => "",
    };
    ui.text(title, X, 27., 16., SEMI, th.text);
    if ui.button(rect(PANEL_W - 44., 10., 34., 34.), "close", "", Look { radius: 10., ..ROUND }, false) { ui.act(|a| a.open_panel(Panel::Closed, 0.)); }
    let mut y = 54.;
    p.scroll_area = None;
    let on = |on: bool| Look { on, ..Default::default() };
    let full = |y: f32| rect(X, y, W, 42.);
    let primary = Look { primary: true, ..Default::default() };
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
            if ui.button(full(y), "trash", "Sayfayı temizle", Look { danger: true, off: !info.has_content, ..Default::default() }, false) { ui.act(|a| a.run(Cmd::Clear)); }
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
            ui.fill(rect(X, y, W, 42.), 13., th.raised);
            for (i, (tab, label)) in [(Tab::Animated, "Hareketli"), (Tab::Emoji, "Emoji"), (Tab::Search, "GIF ara"), (Tab::Mine, "Benim")].into_iter().enumerate() {
                let r = rect(X + 4. + i as f32 * 72., y + 4., 72., 34.);
                let (_, clicked) = ui.touch(r, "");
                if p.tab == tab { ui.fill(r, 10., th.surface); }
                ui.centered(label, r, 13., REGULAR, if p.tab == tab { th.text } else { th.muted });
                if clicked { ui.act(move |a| a.show_tab(tab)); }
            }
            y += 42. + GAP;
            if p.tab == Tab::Search {
                if let Some(at) = ui.field(rect(X, y, W - 70., 40.), &p.query, "kedi, alkış, aferin…", p.focus == Some(Field::Query)) { ui.act(move |a| a.focus_field(Field::Query, at)); }
                if ui.button(rect(X + W - 64., y, 64., 40.), "", "Ara", primary, false) { ui.act(|a| a.search_gifs()); }
                y += 50.;
                for (r, (site, _, label)) in cells(3, 3, y, Some(42.)).zip(Site::ALL) {
                    if ui.button(r, "", label, on(st.site == site), false) { ui.act(move |a| { a.st.site = site; a.settings_changed(); }); }
                }
                y += 52.;
                y += ui.note("Site ayrı pencerede açılır. Beğendiğin GIF’e tıklayınca ekrana eklenir ve Benim sekmesinde saklanır.", X, y, W) + GAP;
            } else {
                sticker_list(ui, st, p, media, y);
                y += LIST_H + GAP;
            }
            for (r, (icon, label, cmd)) in cells(2, 2, y, Some(42.)).zip([("addImage", "Dosyadan ekle", Cmd::ImportFiles), ("paste", "Panodan ekle", Cmd::Paste)]) {
                if ui.button(r, icon, label, Look::default(), false) { ui.act(move |a| a.run(cmd)); }
            }
            y += 42. + GAP;
            if let Some(at) = ui.field(rect(X, y, W - 70., 40.), &p.link, "GIF, görsel veya sayfa bağlantısı", p.focus == Some(Field::Link)) { ui.act(move |a| a.focus_field(Field::Link, at)); }
            if ui.button(rect(X + W - 64., y, 64., 40.), "", "Ekle", primary, false) { ui.act(|a| a.submit_link()); }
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
            let list = [("camera", "Ekran resmi", Cmd::Screenshot), ("snip", "Ekrandan kes", Cmd::Snip), ("pdf", "PDF yap", Cmd::ExportPdf), ("save", "Kaydet", Cmd::Save), ("open", "Dosya aç", Cmd::Open), ("hide", "Çubuğu gizle", Cmd::HideBar)];
            for (r, (icon, label, cmd)) in cells(6, 3, y, Some(60.)).zip(list) {
                if ui.button(r, icon, label, Look::default(), true) { ui.act(move |a| a.run(cmd)); }
            }
            y += 126. + GAP;
            heading(ui, &mut y, "Sunum");
            toggle(ui, &mut y, "spot", "Spot ışığı", st.spot, |a| a.set_spot(!a.st.spot));
            toggle(ui, &mut y, "curtain", "Perde", st.curtain, |a| a.set_curtain(!a.st.curtain));
            toggle(ui, &mut y, "timer", "Sayaç", st.timer, |a| a.set_timer(!a.st.timer));
            y += GAP;
            heading(ui, &mut y, "Görünüm");
            for (r, (light, label)) in cells(2, 2, y, Some(42.)).zip([(false, "Koyu"), (true, "Açık")]) {
                if ui.button(r, "", label, on(st.light == light), false) { ui.act(move |a| { a.st.light = light; a.settings_changed(); a.repaint_all(); }); }
            }
            y += 48.;
            for (r, (scale, label)) in cells(3, 3, y, Some(42.)).zip([(1., "Normal"), (1.25, "Büyük"), (1.5, "Tahta")]) {
                if ui.button(r, "", label, on(st.scale == scale), false) { ui.act(move |a| { a.st.scale = scale; a.settings_changed(); a.layout_bar(); }); }
            }
            y += 42. + GAP;
            if ui.button(full(y), "power", "FatihX’i kapat", Look { danger: true, ..Default::default() }, false) { ui.act(|a| a.run(Cmd::Quit)); }
            y += 42. + GAP - 4.;
            ui.text("Özgür yazılım, GPLv3. Garantisizdir.", X, y + 9., 12., REGULAR, th.muted);
            let w = ui.g.measure("Kaynak kodu", 12., SEMI);
            let r = rect(X + W - w, y, w, 18.);
            let (_, clicked) = ui.touch(r, "");
            ui.text("Kaynak kodu", r[0], y + 9., 12., SEMI, th.accent);
            if clicked { ui.act(|_| crate::platform::open_url("https://github.com/Vanti-png/FatihX")); }
            y += 18. + GAP;
        }
        Panel::AskQuit | Panel::AskOpen => {
            let quit = st.panel == Panel::AskQuit;
            y += ui.note(if quit { "Çizimler kaydedilmedi. Araçlar menüsünden çalışmayı dosyaya kaydedebilirsin." } else { "Şu anki çizimlerin yerine seçtiğin dosya açılacak." }, X, y, W) + GAP;
            if ui.button(rect(X, y, 145., 42.), "", "Vazgeç", Look::default(), false) { ui.act(|a| a.open_panel(Panel::Closed, 0.)); }
            if ui.button(rect(X + 151., y, 145., 42.), "", if quit { "Kapat" } else { "Aç" }, Look { danger: true, ..Default::default() }, false) {
                ui.act(move |a| if quit { a.quit = true } else { a.ask_open_file() });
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
