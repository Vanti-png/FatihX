// SPDX-License-Identifier: GPL-3.0-or-later
//! Cetvel, gönye, iletki ve pergel: tahtanın üstünde duran, sayfaya kaydedilmeyen aletler.
//! Her aletin yerel başlangıcı (cetvelin sıfırı, gönyenin dik köşesi, iletkinin merkezi, pergelin iğnesi)
//! `at` noktasındadır; döndürürken ve boyutlandırırken o nokta yerinde kalır.
use crate::{geometry::*, gfx::*, ui::{rect, DARK}};
use std::f32::consts::{PI, TAU};
use tiny_skia::*;

/// Ölçeklerdeki 1 birim, kareli sayfadaki 1 karedir.
pub const UNIT: f32 = 40.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gear { Ruler, Square45, Square60, Protractor, Compass }
impl Gear {
    /// (alet, simge, ekrandaki ad)
    pub const ALL: [(Gear, &'static str, &'static str); 5] = [
        (Gear::Ruler, "ruler", "Cetvel"), (Gear::Square45, "square45", "Gönye 45°"), (Gear::Square60, "square60", "Gönye 60°"),
        (Gear::Protractor, "protractor", "İletki"), (Gear::Compass, "compass", "Pergel"),
    ];
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part { Move, Rotate, Size, Close, Draw }

/// `size`: cetvelin boyu, gönyenin yatay kenarı, iletkinin yarıçapı, pergelin açıklığı.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Instrument { pub gear: Gear, pub at: P, pub r: f32, pub size: f32 }

/// Kalemin izlediği kenar, dünya koordinatlarında. Kalem ucunun yarısı kadar dışarıdadır.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Guide { Line { a: P, b: P }, Arc { c: P, r: f32, from: f32 } }
impl Guide {
    fn angle(c: P, from: f32, p: P) -> f32 {
        let t = ((p[1] - c[1]).atan2(p[0] - c[0]) - from).rem_euclid(TAU);
        // Yayın dışında kalan yarıda yakın uç seçilir.
        if t <= PI { t } else if t < PI * 1.5 { PI } else { 0. }
    }
    pub fn project(&self, p: P) -> P {
        match *self {
            Guide::Line { a, b } => {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let k = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(0.01)).clamp(0., 1.);
                [a[0] + k * dx, a[1] + k * dy]
            }
            Guide::Arc { c, r, from } => on_circle(c, r, from + Self::angle(c, from, p)),
        }
    }
    /// Noktanın izdüşümü kenarın uçlarını aşmıyor mu.
    fn beside(&self, p: P) -> bool {
        match *self {
            Guide::Line { a, b } => { let d = [b[0] - a[0], b[1] - a[1]]; (0. ..=d[0] * d[0] + d[1] * d[1]).contains(&dot(p, a, d)) }
            Guide::Arc { c, from, .. } => ((p[1] - c[1]).atan2(p[0] - c[0]) - from).rem_euclid(TAU) <= PI,
        }
    }
}
/// `a`dan `p`ye giden yolun `dir` yönündeki uzunluğu.
fn dot(p: P, a: P, dir: P) -> f32 { (p[0] - a[0]) * dir[0] + (p[1] - a[1]) * dir[1] }
/// İki doğru parçasının uzaklığı ve a-b üzerinde ona denk gelen nokta.
fn closest(a: P, b: P, c: P, d: P) -> (f32, P) {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
    let cross = u[0] * v[1] - u[1] * v[0];
    if cross.abs() > 1e-3 {
        let w = [c[0] - a[0], c[1] - a[1]];
        let (s, t) = ((w[0] * v[1] - w[1] * v[0]) / cross, (w[0] * u[1] - w[1] * u[0]) / cross);
        if (0. ..=1.).contains(&s) && (0. ..=1.).contains(&t) { return (0., [a[0] + u[0] * s, a[1] + u[1] * s]); }
    }
    let on = |p: P| Guide::Line { a, b }.project(p);
    [(segment_distance(a, c, d), a), (segment_distance(b, c, d), b), (dist(c, on(c)), on(c)), (dist(d, on(d)), on(d))].into_iter().min_by(|x, y| x.0.total_cmp(&y.0)).unwrap()
}
fn on_circle(c: P, r: f32, t: f32) -> P { [c[0] + r * t.cos(), c[1] + r * t.sin()] }
pub fn arc_points(c: P, r: f32, from: f32, to: f32) -> Vec<P> {
    let n = ((to - from).abs() / (PI / 90.)).ceil().max(1.) as usize;
    (0..=n).map(|i| on_circle(c, r, from + (to - from) * i as f32 / n as f32)).collect()
}

const TAN30: f32 = 0.577_350_3;
/// Cetvelde ölçeğin iki yanındaki boşluk ve cetvelin eni.
const PAD: f32 = 14.;
const BREADTH: f32 = 76.;
/// Pergelde açıklığı gösteren yazının tepeden uzaklığı.
const READOUT: f32 = 78.;
/// Gönyede boyut tutamağının uzun kenar üstündeki yeri, 0-1.
const GRIP: f32 = 0.36;

impl Instrument {
    /// Ortasına göre yerleştirilmiş yeni alet.
    pub fn new(gear: Gear, middle: P, ui: f32, w: f32, h: f32) -> Instrument {
        let units = match gear { Gear::Ruler => 15., Gear::Square45 | Gear::Square60 => 8., Gear::Protractor => 6., Gear::Compass => 4. };
        let mut it = Instrument { gear, at: middle, r: 0., size: UNIT * (units * ui.max(1.)).round() };
        let room = match gear { Gear::Ruler => w * 0.85, Gear::Protractor => (w * 0.42).min(h * 0.8), _ => (w * 0.6).min(h * 0.7) };
        it.resize(it.size.min(room), ui, w, h);
        let c = it.to_world(it.middle(ui));
        it.at = [2. * middle[0] - c[0], 2. * middle[1] - c[1]];
        it
    }
    /// Boyutu sınırlar; pergel dışındakiler tam birime yuvarlanır.
    pub fn resize(&mut self, size: f32, ui: f32, w: f32, h: f32) {
        let least = match self.gear { Gear::Ruler => 200. * ui, Gear::Square45 => 220. * ui, Gear::Square60 => 280. * ui, Gear::Protractor => 180. * ui, Gear::Compass => UNIT / 2. };
        let most = w.max(h);
        self.size = if self.gear == Gear::Compass {
            let half = (size / UNIT * 2.).round() * UNIT / 2.;
            (if (size - half).abs() < 2. { half } else { size }).min(most).max(least)
        } else { ((size.min(most) / UNIT).round() * UNIT).max((least / UNIT).ceil() * UNIT) };
    }
    /// Aletin tutulacak yeri ekranda kalsın diye konumu düzeltir.
    pub fn keep_inside(&mut self, ui: f32, w: f32, h: f32) {
        let c = self.to_world(if self.gear == Gear::Compass { [0.; 2] } else { self.middle(ui) });
        self.at[0] += c[0].clamp(0., w) - c[0];
        self.at[1] += c[1].clamp(0., h) - c[1];
    }
    pub fn to_world(&self, p: P) -> P {
        let (s, c) = self.r.sin_cos();
        [self.at[0] + p[0] * c - p[1] * s, self.at[1] + p[0] * s + p[1] * c]
    }
    pub fn to_local(&self, p: P) -> P {
        let ((s, c), dx, dy) = (self.r.sin_cos(), p[0] - self.at[0], p[1] - self.at[1]);
        [dx * c + dy * s, dy * c - dx * s]
    }
    fn middle(&self, ui: f32) -> P {
        let s = self.size;
        match self.gear {
            Gear::Ruler => [s / 2., BREADTH * ui / 2.],
            Gear::Square45 => [s / 3., -s / 3.],
            Gear::Square60 => [s / 3., -s * TAN30 / 3.],
            Gear::Protractor => [0., -s / 2.],
            Gear::Compass => [s / 2., -self.hinge(ui) / 2.],
        }
    }
    /// Pergelin tepesinin, iğne ile kalemi birleştiren çizgiye uzaklığı.
    fn hinge(&self, ui: f32) -> f32 {
        let leg = (190. * ui).max(self.size * 0.7);
        (leg * leg - self.size * self.size / 4.).sqrt()
    }
    /// Düz kenarlı aletlerin köşeleri; iletkide yalnızca düz kenar.
    fn outline(&self, ui: f32) -> Vec<P> {
        let (s, pad) = (self.size, PAD * ui);
        match self.gear {
            Gear::Ruler => vec![[-pad, 0.], [s + pad, 0.], [s + pad, BREADTH * ui], [-pad, BREADTH * ui]],
            Gear::Square45 => vec![[0., 0.], [0., -s], [s, 0.]],
            Gear::Square60 => vec![[0., 0.], [0., -s * TAN30], [s, 0.]],
            Gear::Protractor => vec![[s, 0.], [-s, 0.]],
            Gear::Compass => vec![],
        }
    }
    fn handles(&self, ui: f32) -> Vec<(Part, P)> {
        let s = self.size;
        match self.gear {
            Gear::Ruler => vec![(Part::Close, [6. * ui, 52. * ui]), (Part::Rotate, [s - 34. * ui, 52. * ui]), (Part::Size, [s - 2. * ui, 52. * ui])],
            Gear::Square45 | Gear::Square60 => {
                let b = if self.gear == Gear::Square45 { s } else { s * TAN30 };
                // Uzun kenardan içeri çekilmiş noktalar; kenar çizim için boş kalır.
                let (len, inset) = (s.hypot(b), 22. * ui);
                let on = |t: f32| [s * t - b / len * inset, -b * (1. - t) + s / len * inset];
                vec![(Part::Close, [50. * ui, -50. * ui]), (Part::Rotate, on(0.62)), (Part::Size, on(GRIP))]
            }
            Gear::Protractor => {
                let d = s - 80. * ui;
                vec![(Part::Close, [-42. * ui, -34. * ui]), (Part::Rotate, on_circle([0.; 2], d, -PI / 6.)), (Part::Size, on_circle([0.; 2], d, -PI * 5. / 6.))]
            }
            Gear::Compass => vec![(Part::Size, [s + 34. * ui, 0.]), (Part::Close, [s / 2., -self.hinge(ui) - 36. * ui])],
        }
    }
    pub fn handle_at(&self, p: P, ui: f32) -> Option<Part> {
        let q = self.to_local(p);
        self.handles(ui).into_iter().map(|(part, at)| (part, dist(at, q))).filter(|h| h.1 < 20. * ui).min_by(|a, b| a.1.total_cmp(&b.1)).map(|h| h.0)
    }
    /// Tutamakların dışındaki gövde: pergelin kalemli bacağı çizer, kalan her yer taşır.
    pub fn body_at(&self, p: P, ui: f32) -> Option<Part> {
        let q = self.to_local(p);
        match self.gear {
            Gear::Protractor => (q[1] <= 0. && q[0].hypot(q[1]) <= self.size).then_some(Part::Move),
            Gear::Compass => {
                let top = [self.size / 2., -self.hinge(ui)];
                let (needle, pencil) = (segment_distance(q, [0.; 2], top), segment_distance(q, [self.size, 0.], top));
                (needle.min(pencil) < 18. * ui).then_some(if pencil < needle && dist(q, top) > 40. * ui { Part::Draw } else { Part::Move })
            }
            _ => inside(q, &self.outline(ui)).then_some(Part::Move),
        }
    }
    /// Düz kenarlar, dünyada: iki ucu ve dışarı bakan birim dikme.
    fn edges(&self, ui: f32) -> Vec<(P, P, P)> {
        let (pts, mid) = (self.outline(ui), self.to_world(self.middle(ui)));
        let sides = if self.gear == Gear::Protractor { 1 } else { pts.len() };
        (0..sides).map(|i| {
            let (a, b) = (self.to_world(pts[i]), self.to_world(pts[(i + 1) % pts.len()]));
            let len = dist(a, b);
            let n = [(b[1] - a[1]) / len, (a[0] - b[0]) / len];
            (a, b, if dot(mid, a, n) > 0. { n.map(|v| -v) } else { n })
        }).collect()
    }
    /// Kalem bir kenarın yanındaysa izleyeceği yol. Parmak kenara tam denk gelmez; biraz içerisi de sayılır.
    pub fn guide(&self, p: P, pen: f32, ui: f32) -> Option<Guide> {
        let near = -7. * ui..20. * ui + pen / 2.;
        let mut best: Option<(f32, Guide)> = None;
        for (a, b, n) in self.edges(ui) {
            let (d, len) = (dot(p, a, n), dist(a, b));
            let along = dot(p, a, [(b[0] - a[0]) / len, (b[1] - a[1]) / len]);
            if near.contains(&d) && (0. ..=len).contains(&along) && best.is_none_or(|b| d.abs() < b.0) {
                let shift = |p: P| [p[0] + n[0] * pen / 2., p[1] + n[1] * pen / 2.];
                best = Some((d.abs(), Guide::Line { a: shift(a), b: shift(b) }));
            }
        }
        if self.gear == Gear::Protractor {
            let (q, d) = (self.to_local(p), dist(p, self.at) - self.size);
            if near.contains(&d) && q[1] <= 0. && best.is_none_or(|b| d.abs() < b.0) { best = Some((d.abs(), Guide::Arc { c: self.at, r: self.size + pen / 2., from: self.r - PI })); }
        }
        best.map(|b| b.1)
    }
    /// Noktanın gövdeye uzaklığı; gövdenin içinde eksidir. Pergel kalemi durdurmaz.
    pub fn clearance(&self, p: P, ui: f32) -> f32 {
        match self.gear {
            Gear::Compass => f32::MAX,
            Gear::Protractor => {
                let (q, s) = (self.to_local(p), self.size);
                let d = q[0].hypot(q[1]) - s;
                if q[1] <= 0. { if d > 0. { d } else { d.max(q[1]) } } else { dist(q, [q[0].clamp(-s, s), 0.]) }
            }
            _ => {
                let edges = self.edges(ui);
                let deep = edges.iter().map(|(a, _, n)| dot(p, *a, *n)).fold(f32::MIN, f32::max);
                if deep <= 0. { deep } else { edges.iter().map(|(a, b, _)| segment_distance(p, *a, *b)).fold(f32::MAX, f32::min) }
            }
        }
    }
    /// Kalemin gövdeye değmeden izleyebileceği bütün kenarlar.
    fn rails(&self, pen: f32, ui: f32) -> Vec<Guide> {
        if self.gear == Gear::Compass { return vec![]; }
        let shift = |p: P, n: P| [p[0] + n[0] * pen / 2., p[1] + n[1] * pen / 2.];
        let mut all: Vec<Guide> = self.edges(ui).into_iter().map(|(a, b, n)| Guide::Line { a: shift(a, n), b: shift(b, n) }).collect();
        if self.gear == Gear::Protractor { all.push(Guide::Arc { c: self.at, r: self.size + pen / 2., from: self.r - PI }); }
        all
    }
    /// Düz bir kenarı başka bir aletin kenarına değiyorsa, iki kenar sırt sırta gelecek biçimde yerleştirilmiş hâli.
    /// `tilt`: düzeltilebilecek en büyük açı farkı.
    pub fn joined(&self, others: &[Instrument], tilt: f32, ui: f32) -> Option<Instrument> {
        let mut best: Option<(f32, Instrument)> = None;
        for (c, d, m) in others.iter().filter(|o| o.gear != self.gear).flat_map(|o| o.edges(ui)) {
            for (a, b, n) in self.edges(ui) {
                let t = (-m[1]).atan2(-m[0]) - n[1].atan2(n[0]);
                let t = (t + PI).rem_euclid(TAU) - PI;
                if t.abs() > tilt { continue; }
                // Uç uca gelen kenarlar değil, yan yana duranlar birleşir.
                let len = dist(c, d);
                let dir = [(d[0] - c[0]) / len, (d[1] - c[1]) / len];
                let (u, v) = (dot(a, c, dir), dot(b, c, dir));
                if u.max(v).min(len) - u.min(v).max(0.) < 10. * ui { continue; }
                let (gap, q) = closest(a, b, c, d);
                let score = gap + t.abs() * 40. * ui;
                if gap > 12. * ui || best.is_some_and(|b| b.0 <= score) { continue; }
                let mut it = *self;
                it.turn(q, t);
                let off = dot(q, c, m);
                it.at = [it.at[0] - m[0] * off, it.at[1] - m[1] * off];
                best = Some((score, it));
            }
        }
        best.map(|b| b.1)
    }
    /// Aleti bir noktanın çevresinde döndürür.
    pub fn turn(&mut self, c: P, t: f32) {
        let ((s, k), dx, dy) = (t.sin_cos(), self.at[0] - c[0], self.at[1] - c[1]);
        self.at = [c[0] + dx * k - dy * s, c[1] + dx * s + dy * k];
        self.r += t;
    }
    /// Tutamağı sürükleyince yeni boyut; `from` ve `to` dünyadadır.
    pub fn stretched(&self, from: P, to: P) -> f32 {
        let (a, b) = (self.to_local(from), self.to_local(to));
        // Boyut bir arttığında tutamağın gittiği yön; gönyede uzun kenar boyunca dışa doğrudur.
        let dir: P = match self.gear {
            Gear::Square45 => [GRIP, GRIP - 1.],
            Gear::Square60 => [GRIP, (GRIP - 1.) * TAN30],
            Gear::Protractor => on_circle([0.; 2], 1., -PI * 5. / 6.),
            _ => [1., 0.],
        };
        self.size + ((b[0] - a[0]) * dir[0] + (b[1] - a[1]) * dir[1]) / (dir[0] * dir[0] + dir[1] * dir[1])
    }
    /// Ekranda kapladığı yer, etiketleriyle.
    pub fn area(&self, ui: f32) -> Box4 {
        let s = self.size;
        let local = match self.gear {
            Gear::Protractor => [-s, -s, s, 0.],
            Gear::Compass => {
                let half = (s / 2. + 20. * ui).max(50. * ui);
                [s / 2. - half, -self.hinge(ui) - (READOUT + 50.) * ui, s / 2. + half.max(s / 2. + 54. * ui), 20. * ui]
            }
            _ => bounds(self.outline(ui).into_iter(), 0.),
        };
        let [x0, y0, x1, y1] = local;
        bounds([[x0, y0], [x1, y0], [x1, y1], [x0, y1]].into_iter().map(|p| self.to_world(p)), 6. * ui)
    }
}

/// Süren bir çizginin aletlerle ilişkisi. Aletler katıdır: kalem içlerinden de aralarından da geçemez.
pub struct Track<'a> { pub gears: &'a [Instrument], pub pen: f32, pub ui: f32 }
/// `jump`: işaretçi aletin öbür yanına çıktı; çizgi burada biter, `at` noktasında yenisi başlar.
pub struct Step { pub at: P, pub guide: Option<Guide>, pub jump: bool }
impl Track<'_> {
    fn clearance(&self, p: P) -> f32 { self.gears.iter().map(|it| it.clearance(p, self.ui)).fold(f32::MAX, f32::min) }
    /// Kalem ucu hiçbir alete taşmadan bu noktada durabilir mi.
    pub fn fits(&self, p: P) -> bool { self.clearance(p) >= (self.pen / 2. - 0.75).max(0.05) }
    /// Aradaki yol açık mı. Birbirine yapışık iki aletin arasında açıklık sıfırdır, oradan geçilmez.
    fn open(&self, a: P, b: P) -> bool {
        let n = (dist(a, b) / 2.).ceil().max(1.) as i32;
        (1..=n).all(|i| { let k = i as f32 / n as f32; self.clearance([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]) > 0.05 })
    }
    fn roomy(&self, a: P, b: P) -> bool {
        let n = (dist(a, b) / 2.).ceil().max(1.) as i32;
        (0..=n).all(|i| { let k = i as f32 / n as f32; self.fits([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]) })
    }
    /// Köşe dönerken araya giren noktalar: kalın uç köşeyi kesmez, çevresinden dolaşır.
    pub fn detour(&self, a: P, b: P) -> Vec<P> {
        fn split(t: &Track, a: P, b: P, depth: u8, out: &mut Vec<P>) {
            if depth == 0 || t.roomy(a, b) { return; }
            let m = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
            let c = t.clearance(m);
            let g = [t.clearance([m[0] + 0.5, m[1]]) - t.clearance([m[0] - 0.5, m[1]]), t.clearance([m[0], m[1] + 0.5]) - t.clearance([m[0], m[1] - 0.5])];
            let k = (t.pen / 2. - c).max(0.) / g[0].hypot(g[1]).max(0.01);
            let m = [m[0] + g[0] * k, m[1] + g[1] * k];
            if !t.fits(m) || !t.open(a, m) || !t.open(m, b) { return; }
            split(t, a, m, depth - 1, out);
            out.push(m);
            split(t, m, b, depth - 1, out);
        }
        let mut out = vec![];
        split(self, a, b, 4, &mut out);
        out
    }
    /// Çizgi yumuşatılırken köşesi gövdeye girecek noktaları yineler; yinelenen nokta keskin kalır.
    pub fn sharpen(&self, pts: &mut Vec<[f32; 3]>, from: usize) {
        let mid = |a: [f32; 3], b: [f32; 3]| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
        let mut i = from.max(1);
        while i + 1 < pts.len() {
            if !self.roomy(mid(pts[i - 1], pts[i]), mid(pts[i], pts[i + 1])) { pts.insert(i + 1, pts[i]); i += 1; }
            i += 1;
        }
    }
    /// Kalemi `at` noktasından işaretçinin gittiği `to` yönünde ilerletir; adımlar birkaç pikseli geçmemelidir.
    pub fn step(&self, guide: Option<Guide>, at: P, to: P) -> Step {
        let under = self.clearance(to) < 0.;
        let go = |at: P, guide: Option<Guide>| Step { at, guide, jump: false };
        // Kenar, işaretçi aletin üstündeyken her yerden, dışarıdayken yalnızca yakından tutar.
        let holds = |g: &Guide, far: f32| {
            let c = g.project(to);
            (under || g.beside(to) && dist(c, to) <= far && self.open(c, to)) && self.fits(c) && self.open(at, c)
        };
        if let Some(g) = guide.filter(|g| holds(g, 40. * self.ui + self.pen / 2.)) { return go(g.project(to), guide); }
        let rails = || self.gears.iter().flat_map(|it| it.rails(self.pen, self.ui));
        let nearest = |list: Vec<Guide>| list.into_iter().min_by(|a, b| dist(a.project(to), to).total_cmp(&dist(b.project(to), to)));
        // Yeni kenar kalemi işaretçiden uzaklaştırmamalı; yoksa kalem açık yoldan da olsa aletin öbür ucuna ışınlanırdı.
        if let Some(g) = nearest(rails().filter(|g| holds(g, 12. * self.ui) && (!under || dist(g.project(to), to) <= dist(at, to) + self.pen / 2. + 2.)).collect()) { return go(g.project(to), Some(g)); }
        if !self.fits(to) { return go(at, guide); }
        if self.open(at, to) { return go(to, None); }
        let start = nearest(rails().filter(|g| { let c = g.project(to); g.beside(to) && dist(c, to) <= 12. * self.ui && self.fits(c) && self.open(c, to) }).collect());
        Step { at: start.map_or(to, |g| g.project(to)), guide: start, jump: true }
    }
}

/// 15 derecelik adımlara yaklaşınca kilitler; `lock` ise hep kilitler.
pub fn snap_angle(r: f32, lock: bool) -> f32 {
    let step = PI / 12.;
    let near = (r / step).round() * step;
    if lock || (r - near).abs() < 0.015 { near } else { r }
}
fn degrees(r: f32) -> String { format!("{}°", ((-r.to_degrees()).round() as i32).rem_euclid(360)) }
fn units(v: f32) -> String { format!("{}", (v / UNIT * 10.).round() / 10.).replace('.', ",") }

const INK: Rgb = [0x14, 0x22, 0x2b];
const BODY: Rgb = [0xe6, 0xf4, 0xff];
const INNER: Rgb = [0xa8, 0x1c, 0x2c];

fn label(g: &mut Gfx, pm: &mut PixmapMut, ts: Transform, text: &str, at: P, size: f32, weight: u16, c: Rgb) {
    let w = g.measure(text, size, weight);
    g.text(pm, ts, text, at[0] - w / 2., at[1], size, weight, c);
}
/// Başlangıçtan `dir` yönüne birim çizgileri; `inward` aletin içine bakar. Rakamların yerlerini döner.
fn scale(p: &mut PathBuilder, size: f32, dir: P, inward: P, ui: f32) -> Vec<(i32, P)> {
    let n = (size / UNIT * 10.).round() as i32;
    let mut out = vec![];
    for i in 0..=n {
        let (d, len) = (i as f32 * UNIT / 10., ui * if i % 10 == 0 { 16. } else if i % 5 == 0 { 12. } else { 7. });
        let a = [dir[0] * d, dir[1] * d];
        p.move_to(a[0], a[1]);
        p.line_to(a[0] + inward[0] * len, a[1] + inward[1] * len);
        if i % 10 == 0 { out.push((i / 10, [a[0] + inward[0] * 25. * ui, a[1] + inward[1] * 25. * ui])); }
    }
    out
}

/// `color` ve `pen`: pergelin ucundaki kalem.
pub fn draw(g: &mut Gfx, pm: &mut PixmapMut, base: Transform, it: &Instrument, ui: f32, color: Rgb, pen: f32) {
    let (sin, cos) = it.r.sin_cos();
    let ts = base.pre_concat(Transform::from_row(cos, sin, -sin, cos, it.at[0], it.at[1]));
    let s = it.size;
    if it.gear == Gear::Compass { draw_compass(pm, ts, it, ui, color, pen); } else {
        let mut body = PathBuilder::new();
        if it.gear == Gear::Protractor { for (i, q) in arc_points([0.; 2], s, -PI, 0.).into_iter().enumerate() { if i == 0 { body.move_to(q[0], q[1]) } else { body.line_to(q[0], q[1]) } } }
        else { for (i, q) in it.outline(ui).into_iter().enumerate() { if i == 0 { body.move_to(q[0], q[1]) } else { body.line_to(q[0], q[1]) } } }
        body.close();
        if let Some(p) = body.finish() {
            pm.fill_path(&p, &paint(BODY, 0.72), FillRule::Winding, ts, None);
            pm.stroke_path(&p, &paint(INK, 0.9), &Stroke { width: 1.5, line_join: LineJoin::Round, ..Default::default() }, ts, None);
        }
        let mut lines = PathBuilder::new();
        let mut text: Vec<(String, P, Rgb)> = vec![];
        match it.gear {
            Gear::Ruler => text.extend(scale(&mut lines, s, [1., 0.], [0., 1.], ui).into_iter().map(|(n, p)| (n.to_string(), p, INK))),
            Gear::Protractor => {
                for d in 0..=180 {
                    let len = ui * if d % 10 == 0 { 18. } else if d % 5 == 0 { 13. } else { 8. };
                    let (a, b) = (on_circle([0.; 2], s, -(d as f32).to_radians()), on_circle([0.; 2], s - len, -(d as f32).to_radians()));
                    lines.move_to(a[0], a[1]);
                    lines.line_to(b[0], b[1]);
                    if d % 10 > 0 { continue; }
                    for (n, inset, c) in [(d, 28., INK), (180 - d, 45., INNER)] {
                        let q = on_circle([0.; 2], s - inset * ui, -(d as f32).to_radians());
                        text.push((n.to_string(), [q[0], q[1].min(-8. * ui)], c));
                    }
                }
                // Merkez, açının köşesine konur.
                for (a, b) in [([0., 0.], [0., -16. * ui]), ([-8. * ui, -6. * ui], [0., 0.]), ([0., 0.], [8. * ui, -6. * ui])] { lines.move_to(a[0], a[1]); lines.line_to(b[0], b[1]); }
            }
            _ => {
                let b = if it.gear == Gear::Square45 { s } else { s * TAN30 };
                // Sivri köşelerde çizgiler gövdenin dışına taşmasın.
                for (len, other, dir, inward) in [(s, b, [1., 0.], [0., -1.]), (b, s, [0., -1.], [1., 0.])] {
                    let room = ((len - 30. * ui * len / other) / UNIT).floor() * UNIT;
                    text.extend(scale(&mut lines, room, dir, inward, ui).into_iter().filter(|t| t.0 > 0).map(|(n, p)| (n.to_string(), p, INK)));
                }
            }
        }
        if let Some(p) = lines.finish() { pm.stroke_path(&p, &paint(INK, 0.9), &Stroke { width: 1.1, ..Default::default() }, ts, None); }
        let small = (11.5 * ui).min(UNIT * 0.5);
        for (t, at, c) in &text { label(g, pm, ts, t, *at, if it.gear == Gear::Protractor { 11. * ui } else { small }, SEMI, *c); }
        let at = match it.gear { Gear::Ruler => [s / 2., 52. * ui], Gear::Protractor => [42. * ui, -34. * ui], _ => [94. * ui, -50. * ui] };
        // Açı, alet ters dursa da düz okunur.
        label(g, pm, base, &degrees(it.r), it.to_world(at), 15. * ui, BOLD, INK);
    }
    if it.gear == Gear::Compass {
        let (text, c) = (format!("r = {}", units(s)), it.to_world([s / 2., -it.hinge(ui) - READOUT * ui]));
        let w = g.measure(&text, 14. * ui, SEMI) + 18. * ui;
        fill(pm, base, rect(c[0] - w / 2., c[1] - 13. * ui, w, 26. * ui), 9. * ui, DARK.surface, 1.);
        label(g, pm, base, &text, c, 14. * ui, SEMI, DARK.text);
    }
    for (part, at) in it.handles(ui) {
        let at = it.to_world(at);
        let (icon, back, front) = match part { Part::Close => ("close", DARK.surface, DARK.danger), Part::Rotate => ("rotate", DARK.accent, DARK.on_accent), _ => ("resize", DARK.accent, DARK.on_accent) };
        let r = 14. * ui;
        fill(pm, base, rect(at[0] - r, at[1] - r, 2. * r, 2. * r), r, back, 1.);
        g.stamp_icon(pm, base, icon, at, 16. * ui, front);
    }
}
fn draw_compass(pm: &mut PixmapMut, ts: Transform, it: &Instrument, ui: f32, color: Rgb, pen: f32) {
    let (s, h) = (it.size, it.hinge(ui));
    let top = [s / 2., -h];
    let along = |end: P, k: f32| [end[0] + (top[0] - end[0]) * k, end[1] + (top[1] - end[1]) * k];
    let tip = (26. * ui / top[0].hypot(h)).min(0.4);
    let steel = [0x6b, 0x7d, 0x88];
    let mut line = |a: P, b: P, w: f32, c: Rgb| {
        let mut p = PathBuilder::new();
        p.move_to(a[0], a[1]);
        p.line_to(b[0], b[1]);
        if let Some(p) = p.finish() { pm.stroke_path(&p, &paint(c, 1.), &round_stroke(w), ts, None); }
    };
    // Açık renkli dış hat, koyu zeminde de görünmesini sağlar.
    for end in [[0., 0.], [s, 0.]] { line(along(end, tip), top, 12. * ui, [255; 3]); line(end, along(end, tip), 5. * ui, [255; 3]); }
    line(top, [top[0], top[1] - 20. * ui], 12. * ui, [255; 3]);
    line(top, [top[0], top[1] - 20. * ui], 8. * ui, INK);
    line(along([0., 0.], tip), top, 8. * ui, steel);
    line([0., 0.], along([0., 0.], tip), 2.5 * ui, INK);
    line(along([s, 0.], 0.5), top, 8. * ui, steel);
    line(along([s, 0.], tip), along([s, 0.], 0.5), 8. * ui, [0xf2, 0xb6, 0x32]);
    line([s, 0.], along([s, 0.], tip), 3. * ui, color);
    let dot = pen.max(3.) / 2.;
    fill(pm, ts, rect(s - dot, -dot, 2. * dot, 2. * dot), dot, color, 1.);
    for (r, c) in [(15., [255; 3]), (13., INK), (5., steel)] { fill(pm, ts, rect(top[0] - r * ui, top[1] - r * ui, 2. * r * ui, 2. * r * ui), r * ui, c, 1.); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: P, b: P) { assert!(dist(a, b) < 0.1, "{a:?} != {b:?}"); }
    fn ruler() -> Instrument { Instrument { gear: Gear::Ruler, at: [100., 200.], r: 0., size: 400. } }

    #[test] fn kalem_cetvelin_kenarini_izler() {
        let g = ruler().guide([150., 190.], 6., 1.).unwrap();
        near(g.project([300., 120.]), [300., 197.]);
        near(g.project([900., 190.]), [514., 197.]);
        assert!(ruler().guide([150., 150.], 6., 1.).is_none() && ruler().guide([150., 235.], 6., 1.).is_none(), "uzakta ve gövdenin ortasında izlemez");
        // Alt kenarda çizgi öbür tarafta kalır; dönmüş cetvelde de kenar dışarıdadır.
        near(ruler().guide([150., 280.], 6., 1.).unwrap().project([300., 300.]), [300., 279.]);
        let turned = Instrument { r: PI / 2., ..ruler() };
        near(turned.guide([108., 300.], 6., 1.).unwrap().project([150., 350.]), [103., 350.]);
    }
    #[test] fn iletkinin_yayi_boyunca_cizilir() {
        let it = Instrument { gear: Gear::Protractor, at: [500., 500.], r: 0., size: 200. };
        let g = it.guide([500., 295.], 4., 1.).unwrap();
        near(g.project([500., 100.]), [500., 298.]);
        near(g.project([900., 500.1]), [702., 500.]);
        near(g.project([100., 600.]), [298., 500.]);
        near(it.guide([600., 505.], 4., 1.).unwrap().project([600., 505.]), [600., 502.]);
    }
    #[test] fn degen_kenarlar_birlesir() {
        let other = [ruler()];
        let it = |x: f32, y: f32, deg: f32| Instrument { gear: Gear::Square45, at: [x, y], r: deg.to_radians(), size: 320. };
        // Cetvelin üstüne az aralıkla ve biraz eğri konan gönye tam oturur; kenar boyunca yeri değişmez.
        for (y, deg) in [(192., 0.), (207., 0.), (196., 4.), (196., -4.)] {
            let j = it(150., y, deg).joined(&other, 0.12, 1.).unwrap();
            assert!(j.r.abs() < 1e-4 && (j.at[1] - 200.).abs() < 0.1 && (j.at[0] - 150.).abs() < 3., "{y} {deg} {j:?}");
        }
        assert!(it(150., 180., 0.).joined(&other, 0.12, 1.).is_none() && it(150., 225., 0.).joined(&other, 0.12, 1.).is_none(), "uzak");
        assert!(it(150., 195., 20.).joined(&other, 0.12, 1.).is_none(), "çok eğri");
        assert!(it(510., 195., 0.).joined(&other, 0.12, 1.).is_none(), "uç uca");
        // Uzun kenar da, dönmüş cetvel de olur.
        let turned = [Instrument { r: -PI / 4., ..ruler() }];
        let (a, b, _) = it(0., 0., 180.).edges(1.)[1];
        let near = turned[0].to_world([200., -5.]);
        let j = it(near[0] - (a[0] + b[0]) / 2., near[1] - (a[1] + b[1]) / 2., 180.);
        assert!(j.joined(&turned, 0.12, 1.).is_none(), "gövde aynı yandaysa birleşmez");
        let flat = Instrument { gear: Gear::Protractor, at: turned[0].to_world([200., -5.]), r: -PI / 4. + 0.05, size: 200. };
        let j = flat.joined(&turned, 0.12, 1.).unwrap();
        assert!((j.r + PI / 4.).abs() < 1e-4 && turned[0].to_local(j.at)[1].abs() < 0.1);
        assert!(Instrument { gear: Gear::Compass, at: [150., 195.], r: 0., size: 100. }.joined(&other, 0.12, 1.).is_none());
    }
    /// Kalemi yol boyunca yürütür; çizilen parçaları döner.
    fn walk(gears: &[Instrument], pen: f32, path: &[P]) -> Vec<Vec<P>> {
        let t = Track { gears, pen, ui: 1. };
        let (mut parts, mut guide) = (vec![vec![path[0]]], None);
        for w in path.windows(2) {
            let n = (dist(w[0], w[1]) / 3.).ceil() as i32;
            for i in 1..=n {
                let k = i as f32 / n as f32;
                let s = t.step(guide, *parts.last().unwrap().last().unwrap(), [w[0][0] + (w[1][0] - w[0][0]) * k, w[0][1] + (w[1][1] - w[0][1]) * k]);
                guide = s.guide;
                if s.jump { parts.push(vec![s.at]); } else { parts.last_mut().unwrap().push(s.at); }
            }
        }
        // Çizginin hiçbir yeri gövdeye girmez.
        for p in &parts { for w in p.windows(2) { assert!(t.open(w[0], w[1]), "{:?} -> {:?}", w[0], w[1]); } }
        parts
    }
    #[test] fn aletler_katidir() {
        // Cetvelin içinden dik, eğik ve tek sıçrayışta geçiş: iki ayrı parça.
        for to in [[300., 400.], [480., 420.], [120., 380.]] {
            let parts = walk(&[ruler()], 6., &[[300., 100.], to]);
            assert!(parts.len() == 2 && parts[0].iter().all(|p| p[1] < 197.1) && parts[1].iter().all(|p| p[1] > 278.9), "{to:?} {parts:?}");
        }
        // Cetvele yapışık gönye: birleşim yerine her yandan bastırılan kalem öbür yana sızmaz.
        let square = Instrument { gear: Gear::Square45, at: [250., 200.], r: 0., size: 220. };
        for pen in [1., 6., 24.] {
            let parts = walk(&[ruler(), square], pen, &[[160., 150.], [240., 195.], [260., 200.], [400., 200.], [460., 200.]]);
            assert!(parts.len() == 1 && parts[0].iter().all(|p| p[0] < 250. && p[1] < 200.), "{pen} {parts:?}");
            let parts = walk(&[ruler(), square], pen, &[[560., 120.], [480., 199.], [460., 200.], [300., 200.]]);
            assert!(parts.len() == 1 && parts[0].iter().all(|p| p[1] < 200. && p[0] > 250.), "{pen} {parts:?}");
        }
        // Kalem ucundan dar aralıktan geçilmez, genişinden geçilir.
        let below = |gap: f32| Instrument { at: [100., 276. + gap], gear: Gear::Protractor, r: PI, size: 200. };
        let across = |gap: f32| walk(&[ruler(), below(gap)], 8., &[[30., 276. + gap / 2.], [200., 276. + gap / 2.]]);
        assert!(across(4.).last().unwrap().iter().all(|p| p[0] < 100.) && across(16.).last().unwrap().last().unwrap()[0] > 190.);
        // Köşeyi dönen kalem gövdeyi kesmez.
        walk(&[square], 4., &[[200., 100.], [246., 150.], [300., 190.], [300., 215.], [480., 215.], [480., 190.], [380., 100.], [260., 60.]]);
    }
    #[test] fn gonyenin_acilari_dogrudur() {
        for (gear, angle) in [(Gear::Square45, 45f32), (Gear::Square60, 30.)] {
            let p = Instrument { gear, at: [0.; 2], r: 0., size: 320. }.outline(1.);
            assert!(((p[0][1] - p[1][1]).atan2(p[2][0] - p[0][0]).to_degrees() - angle).abs() < 0.01);
        }
    }
    #[test] fn boyut_ve_yer_sinirlanir() {
        for (gear, ..) in Gear::ALL { for ui in [0.4, 1., 3., 12.] {
            let mut it = Instrument::new(gear, [400., 300.], ui, 800., 600.);
            for size in [-50., 333., 1e6] { it.resize(size, ui, 800., 600.); assert!(it.size >= 20. && it.size.is_finite() && it.hinge(ui).is_finite(), "{gear:?} {ui}"); }
            it.at = [1e5, -1e5];
            it.keep_inside(ui, 800., 600.);
            assert!(overlaps(it.area(ui), [-1., -1., 801., 601.]));
        } }
        let mut c = Instrument::new(Gear::Compass, [400., 300.], 1., 800., 600.);
        c.resize(101., 1., 800., 600.);
        assert_eq!((c.size, units(c.size)), (100., "2,5".into()));
        c.resize(107., 1., 800., 600.);
        assert_eq!(c.size, 107., "iki nokta arası tam alınabilir");
    }
    #[test] fn tutamaklar_govdededir_ve_boyut_isaretciyi_izler() {
        for (gear, ..) in Gear::ALL { for ui in [1., 2.] {
            let mut it = Instrument::new(gear, [900., 500.], ui, 1920., 1080.);
            it.r = 0.4;
            for (part, at) in it.handles(ui) {
                let p = it.to_world(at);
                assert_eq!(it.handle_at(p, ui), Some(part), "{gear:?}");
                assert!(contains(it.area(ui), p) && (gear == Gear::Compass || it.body_at(p, ui).is_some()), "{gear:?} {part:?}");
                if part == Part::Size && gear != Gear::Compass {
                    let mut big = it;
                    big.size += 80.;
                    let to = big.to_world(big.handles(ui).iter().find(|h| h.0 == Part::Size).unwrap().1);
                    assert!((it.stretched(p, to) - big.size).abs() < 2., "{gear:?} {}", it.stretched(p, to));
                }
            }
        } }
    }
}
