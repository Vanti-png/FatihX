// SPDX-License-Identifier: GPL-3.0-or-later
//! Araç çubuğu ve panellerin küçük arayüz takımı: her çizimde hem görüntü hem tıklama hesaplanır.
use crate::{app::App, edit::Edit, geometry::{contains, Box4, P}, gfx::*};
use tiny_skia::*;

pub type Act = Box<dyn FnOnce(&mut App)>;

#[derive(Clone, Copy)]
pub struct Theme { pub surface: Rgb, pub raised: Rgb, pub hover: Rgb, pub line: Rgb, pub text: Rgb, pub muted: Rgb, pub accent: Rgb, pub on_accent: Rgb, pub danger: Rgb }
pub const DARK: Theme = Theme {
    surface: [0x15, 0x1b, 0x1d], raised: [0x20, 0x28, 0x2b], hover: [0x2b, 0x35, 0x38], line: [0x34, 0x40, 0x44], text: [0xed, 0xf3, 0xf2],
    muted: [0x9a, 0xa9, 0xaa], accent: [0x2f, 0xd6, 0xa3], on_accent: [0x06, 0x23, 0x1a], danger: [0xff, 0x70, 0x68],
};
pub const LIGHT: Theme = Theme {
    surface: [0xfb, 0xfc, 0xfb], raised: [0xee, 0xf2, 0xf1], hover: [0xe0, 0xe7, 0xe5], line: [0xcf, 0xd9, 0xd6], text: [0x18, 0x23, 0x22],
    muted: [0x5b, 0x6b, 0x69], accent: [0x0a, 0x8f, 0x69], on_accent: [255; 3], danger: [0xc9, 0x38, 0x30],
};

/// Bir pencerenin işaretçi durumu, mantıksal koordinatlarla.
#[derive(Clone, Copy, Default, Debug)]
pub struct Input { pub pos: Option<P>, pub press: Option<P>, pub click: bool }

pub struct Ui<'a> {
    pub g: &'a mut Gfx,
    pub pm: Pixmap,
    pub ts: Transform,
    pub th: Theme,
    pub inp: Input,
    pub acts: Vec<Act>,
    /// Üstüne gelinince görünümü değişen yerler ve açıklamaları.
    pub spots: Vec<(Box4, &'static str)>,
    clip: Option<Box4>,
}

#[derive(Clone, Copy, Default)]
pub struct Look { pub on: bool, pub danger: bool, pub off: bool, pub primary: bool, pub bare: bool, pub radius: f32 }

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Box4 { [x, y, x + w, y + h] }

impl<'a> Ui<'a> {
    pub fn new(g: &'a mut Gfx, th: Theme, inp: Input, scale: f32, w: f32, h: f32) -> Ui<'a> {
        let pm = Pixmap::new((w * scale).ceil().max(1.) as u32, (h * scale).ceil().max(1.) as u32).expect("pencere boyutu");
        Ui { g, pm, ts: Transform::from_scale(scale, scale), th, inp, acts: vec![], spots: vec![], clip: None }
    }
    pub fn act(&mut self, f: impl FnOnce(&mut App) + 'static) { self.acts.push(Box::new(f)); }
    fn seen(&self, r: Box4, p: P) -> bool { contains(r, p) && self.clip.map_or(true, |c| contains(c, p)) }
    /// (üstünde mi, tıklandı mı)
    pub fn touch(&mut self, r: Box4, tip: &'static str) -> (bool, bool) {
        match self.clip {
            Some(c) => if r[1] < c[3] && r[3] > c[1] { self.spots.push(([r[0], r[1].max(c[1]), r[2], r[3].min(c[3])], tip)); },
            None => self.spots.push((r, tip)),
        }
        let over = self.inp.pos.is_some_and(|p| self.seen(r, p));
        let from = self.inp.press.is_some_and(|p| self.seen(r, p));
        (over && (from || self.inp.press.is_none()), over && from && self.inp.click)
    }
    /// Basılı tutularak sürüklenen yer: konum, düğme bırakılana kadar döner.
    pub fn drag(&mut self, r: Box4) -> Option<P> {
        self.spots.push((r, ""));
        self.inp.press.filter(|p| self.seen(r, *p)).and(self.inp.pos)
    }
    pub fn fill(&mut self, r: Box4, radius: f32, c: Rgb) { fill(&mut self.pm.as_mut(), self.ts, r, radius, c, 1.); }
    pub fn frame(&mut self, r: Box4, radius: f32, w: f32, c: Rgb) { frame(&mut self.pm.as_mut(), self.ts, r, radius, w, c, 1.); }
    pub fn surface(&mut self, r: Box4, radius: f32) {
        self.fill(r, radius, self.th.surface);
        self.frame(r, radius, 1., self.th.line);
    }
    pub fn text(&mut self, s: &str, x: f32, y: f32, size: f32, weight: u16, c: Rgb) { self.g.text(&mut self.pm.as_mut(), self.ts, s, x, y, size, weight, c); }
    pub fn centered(&mut self, s: &str, r: Box4, size: f32, weight: u16, c: Rgb) {
        let w = self.g.measure(s, size, weight);
        self.text(s, (r[0] + r[2] - w) / 2., (r[1] + r[3]) / 2., size, weight, c);
    }
    /// Hazır resmi, ortası verilen yere gelecek biçimde bire bir koyar.
    pub fn stamp(&mut self, pic: &Pixmap, cx: f32, cy: f32) {
        let x = (cx * self.ts.sx + self.ts.tx - pic.width() as f32 / 2.).round() as i32;
        let y = (cy * self.ts.sy + self.ts.ty - pic.height() as f32 / 2.).round() as i32;
        self.pm.draw_pixmap(x, y, pic.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    pub fn icon(&mut self, name: &str, cx: f32, cy: f32, size: f32, c: Rgb) {
        let pic = self.g.icon(name, size * self.ts.sx, c);
        self.stamp(&pic, cx, cy);
    }
    /// Zemini çizer; içeriğin rengini ve tıklanıp tıklanmadığını döner.
    pub fn plate(&mut self, r: Box4, look: Look, tip: &'static str) -> (Rgb, bool) {
        let th = self.th;
        let radius = if look.radius > 0. { look.radius } else { 12. };
        if look.off {
            if !look.bare { fill(&mut self.pm.as_mut(), self.ts, r, radius, th.raised, 0.4); }
            let c = if look.danger { th.danger } else { th.text };
            return (std::array::from_fn(|i| ((c[i] as u16 + 2 * th.surface[i] as u16) / 3) as u8), false);
        }
        let (over, clicked) = self.touch(r, tip);
        if look.primary { self.fill(r, radius, th.accent); }
        else if over { self.fill(r, radius, th.hover); }
        else if !look.bare { self.fill(r, radius, th.raised); }
        if look.on { self.frame(r, radius, 2., th.accent); }
        (if look.primary { th.on_accent } else if look.danger { th.danger } else { th.text }, clicked)
    }
    /// Simge ve yazı yan yana; `stack` ise üst üste.
    pub fn button(&mut self, r: Box4, icon: &str, label: &str, look: Look, stack: bool) -> bool {
        let (c, clicked) = self.plate(r, look, "");
        let (cx, cy) = ((r[0] + r[2]) / 2., (r[1] + r[3]) / 2.);
        if label.is_empty() { self.icon(icon, cx, cy, 20., c); }
        else if icon.is_empty() { self.centered(label, r, 13., if look.primary { SEMI } else { REGULAR }, c); }
        else if stack {
            self.icon(icon, cx, cy - 10., 20., c);
            self.centered(label, [r[0], cy + 6., r[2], cy + 24.], 12., REGULAR, c);
        } else {
            let w = self.g.measure(label, 13., REGULAR) + 28.;
            self.icon(icon, cx - w / 2. + 10., cy, 20., c);
            self.text(label, cx - w / 2. + 28., cy, 13., REGULAR, c);
        }
        clicked
    }
    /// Satırlara bölünmüş küçük açıklama; kapladığı yüksekliği döner.
    pub fn note(&mut self, s: &str, x: f32, y: f32, w: f32) -> f32 {
        let (mut line, mut h) = (String::new(), 0.);
        for word in s.split(' ').chain([""]) {
            let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if word.is_empty() || self.g.measure(&next, 12., REGULAR) > w {
                self.text(&line, x, y + h + 8.5, 12., REGULAR, self.th.muted);
                h += 17.;
                line = word.into();
            } else { line = next; }
        }
        h
    }
    /// Değer değiştiyse yenisini döner.
    pub fn slider(&mut self, x: f32, y: f32, w: f32, value: f32, (min, max): (f32, f32)) -> Option<f32> {
        let (track, th) = (w - 44., self.th);
        let held = self.drag(rect(x, y, track, 30.));
        let new = held.map(|p| (min + ((p[0] - x - 9.) / (track - 18.)).clamp(0., 1.) * (max - min)).round());
        let v = new.unwrap_or(value);
        let cx = x + 9. + (v - min) / (max - min) * (track - 18.);
        self.fill(rect(x, y + 12., track, 6.), 3., th.line);
        self.fill([x, y + 12., cx, y + 18.], 3., th.accent);
        self.fill(rect(cx - 9., y + 6., 18., 18.), 9., th.accent);
        let s = format!("{v}");
        let sw = self.g.measure(&s, 13., REGULAR);
        self.text(&s, x + w - sw, y + 15., 13., REGULAR, th.muted);
        new.filter(|n| *n != value)
    }
    pub fn switch(&mut self, r: Box4, icon: &str, label: &str, on: bool) -> bool {
        let th = self.th;
        let (over, clicked) = self.touch(r, "");
        if over { self.fill(r, 12., th.raised); }
        let cy = (r[1] + r[3]) / 2.;
        if !icon.is_empty() { self.icon(icon, r[0] + 20., cy, 20., th.text); }
        self.text(label, r[0] + if icon.is_empty() { 10. } else { 40. }, cy, 13., REGULAR, th.text);
        let knob = rect(r[2] - 50., cy - 12., 40., 24.);
        self.fill(knob, 12., if on { th.accent } else { th.line });
        self.fill(rect(knob[0] + if on { 19. } else { 3. }, cy - 9., 18., 18.), 9., [255; 3]);
        clicked
    }
    /// Resmi kutuyu dolduracak biçimde, köşeleri yuvarlak koyar.
    pub fn picture(&mut self, r: Box4, radius: f32, pic: PixmapRef) {
        let (w, h, pw, ph) = (r[2] - r[0], r[3] - r[1], pic.width() as f32, pic.height() as f32);
        let s = (w / pw).max(h / ph);
        let place = Transform::from_row(s, 0., 0., s, r[0] + (w - pw * s) / 2., r[1] + (h - ph * s) / 2.);
        let shader = Pattern::new(pic, SpreadMode::Pad, FilterQuality::Bilinear, 1., place);
        if let Some(p) = round_rect(r, radius) { self.pm.fill_path(&p, &Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, self.ts, None); }
    }
    /// Tek satırlık yazı kutusu; iki yanında simge için yer kalır. Tıklandıysa imlecin gideceği yeri döner.
    pub fn field(&mut self, r: Box4, edit: &Edit, hint: &str, focused: bool) -> Option<usize> {
        let th = self.th;
        self.fill(r, 12., th.raised);
        self.frame(r, 12., if focused { 2. } else { 1. }, if focused { th.accent } else { th.line });
        let r = [r[0] + 28., r[1], r[2] - 28., r[3]];
        let (_, clicked) = self.touch(r, "");
        let (cy, inner) = ((r[1] + r[3]) / 2., r[2] - r[0] - 24.);
        let caret = self.g.measure(&edit.text[..edit.caret], 13., REGULAR);
        let shift = (caret - inner).max(0.);
        let mut hit = None;
        self.region([r[0] + 11., r[1] + 2., r[2] - 11., r[3] - 2.], |ui| {
            let x = r[0] + 12. - shift;
            if edit.text.is_empty() { ui.text(hint, x, cy, 13., REGULAR, th.muted); }
            let (a, b) = edit.selection();
            if focused && a < b {
                let (xa, xb) = (ui.g.measure(&edit.text[..a], 13., REGULAR), ui.g.measure(&edit.text[..b], 13., REGULAR));
                fill(&mut ui.pm.as_mut(), ui.ts, [x + xa, cy - 10., x + xb, cy + 10.], 2., th.accent, 0.4);
            }
            ui.text(&edit.text, x, cy, 13., REGULAR, th.text);
            if focused { ui.fill([x + caret, cy - 9., x + caret + 1.5, cy + 9.], 0., th.text); }
            if clicked {
                let px = ui.inp.pos.map_or(0., |p| p[0]) - x;
                hit = edit.stops(0, edit.text.len()).into_iter().min_by_key(|i| ((ui.g.measure(&edit.text[..*i], 13., REGULAR) - px).abs() * 10.) as i32);
            }
        });
        hit
    }
    /// İçeriği verilen kutuyla sınırlı çizer.
    pub fn region(&mut self, r: Box4, draw: impl FnOnce(&mut Ui)) {
        let s = self.ts.sx;
        let (x, y) = ((r[0] * s + self.ts.tx).floor() as i32, (r[1] * s + self.ts.ty).floor() as i32);
        let Some(part) = Pixmap::new(((r[2] - r[0]) * s).ceil().max(1.) as u32, ((r[3] - r[1]) * s).ceil().max(1.) as u32) else { return };
        let (pm, ts, clip) = (std::mem::replace(&mut self.pm, part), self.ts, self.clip);
        self.ts = ts.post_translate(-x as f32, -y as f32);
        self.clip = Some(r);
        draw(self);
        let part = std::mem::replace(&mut self.pm, pm);
        self.ts = ts;
        self.clip = clip;
        self.pm.draw_pixmap(x, y, part.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
}
