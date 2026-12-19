// SPDX-License-Identifier: GPL-3.0-or-later
//! Çizim nesneleri ve saf geometrisi. Her nesne yerel koordinatlarda durur;
//! `t` dönüşümü kutu merkezine göre uygulanır.
use serde_json::{json, Map, Value};
use std::f32::consts::{PI, TAU};

pub type P = [f32; 2];
/// [x0, y0, x1, y1]
pub type Box4 = [f32; 4];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place { pub x: f32, pub y: f32, pub r: f32, pub s: f32 }
impl Default for Place {
    fn default() -> Self { Place { x: 0., y: 0., r: 0., s: 1. } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pen { Pen, Brush, Marker, Laser }
impl Pen {
    pub fn name(self) -> &'static str {
        match self { Pen::Pen => "pen", Pen::Brush => "brush", Pen::Marker => "marker", Pen::Laser => "laser" }
    }
    pub fn parse(s: &str) -> Option<Pen> { [Pen::Pen, Pen::Brush, Pen::Marker, Pen::Laser].into_iter().find(|p| p.name() == s) }
}

/// (dosyadaki ad, ekrandaki ad)
pub const SHAPES: [(&str, &str); 18] = [
    ("line", "Çizgi"), ("arrow", "Ok"), ("doubleArrow", "Çift yönlü ok"), ("rect", "Dikdörtgen"), ("ellipse", "Elips"),
    ("triangle", "Üçgen"), ("rightTriangle", "Dik üçgen"), ("diamond", "Eşkenar dörtgen"), ("parallelogram", "Paralelkenar"),
    ("trapezoid", "Yamuk"), ("pentagon", "Beşgen"), ("hexagon", "Altıgen"), ("star", "Yıldız"), ("cube", "Prizma"),
    ("cylinder", "Silindir"), ("cone", "Koni"), ("axes", "Koordinat düzlemi"), ("numberLine", "Sayı doğrusu"),
];
pub fn shape_name(s: &str) -> Option<&'static str> { SHAPES.iter().find(|x| x.0 == s).map(|x| x.0) }
pub fn is_line(kind: &str) -> bool { matches!(kind, "line" | "arrow" | "doubleArrow") }

#[derive(Clone, PartialEq, Debug)]
pub struct Erase { pub size: f32, pub pts: Vec<P> }

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    /// Noktaların üçüncü değeri 0-1 arası basınçtır; yalnızca fırça kullanır.
    Stroke { pen: Pen, pts: Vec<[f32; 3]> },
    Shape { kind: &'static str, a: P, b: P, fill: bool, dash: bool },
    Text { text: String, bold: bool, at: Box4 },
    Media { src: Src, at: Box4 },
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Src { Emoji(String), File(String) }

#[derive(Clone, PartialEq, Debug)]
pub struct Obj {
    pub id: u64,
    pub color: [u8; 3],
    pub size: f32,
    pub t: Place,
    pub er: Vec<Erase>,
    pub kind: Kind,
    /// Dönüşüm uygulanmamış kutu.
    pub bx: Box4,
}

/// Şekli oluşturan çoklu çizgi.
pub struct Line { pub p: Vec<P>, pub closed: bool, pub dash: bool }

fn arc(cx: f32, cy: f32, rx: f32, ry: f32, from: f32, to: f32) -> Vec<P> {
    (0..65).map(|i| { let a = from + (to - from) * i as f32 / 64.; [cx + rx * a.cos(), cy + ry * a.sin()] }).collect()
}

pub fn shape_lines(kind: &str, a: P, b: P, size: f32) -> Vec<Line> {
    let (x0, x1, y0, y1) = (a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1]));
    let (w, h, cx, cy) = (x1 - x0, y1 - y0, (x0 + x1) / 2., (y0 + y1) / 2.);
    let open = |p: Vec<P>| Line { p, closed: false, dash: false };
    let closed = |p: Vec<P>| Line { p, closed: true, dash: false };
    let dashed = |p: Vec<P>| Line { p, closed: false, dash: true };
    let poly = |pts: &[P]| vec![closed(pts.iter().map(|q| [x0 + q[0] * w, y0 + q[1] * h]).collect())];
    let regular = |n: usize, inner: Option<f32>| {
        let count = if inner.is_some() { n * 2 } else { n };
        vec![closed((0..count).map(|i| {
            let t = -PI / 2. + i as f32 * TAU / count as f32;
            let k = if i % 2 == 1 { inner.unwrap_or(1.) } else { 1. };
            [cx + w / 2. * k * t.cos(), cy + h / 2. * k * t.sin()]
        }).collect())]
    };
    let head = |from: P, to: P| {
        let t = (to[1] - from[1]).atan2(to[0] - from[0]);
        let len = (12. + size * 3.).min(dist(from, to) * 0.35);
        let wing = |d: f32| [to[0] - len * (t + d).cos(), to[1] - len * (t + d).sin()];
        open(vec![wing(0.5), to, wing(-0.5)])
    };
    match kind {
        "line" => vec![open(vec![a, b])],
        "arrow" => vec![open(vec![a, b]), head(a, b)],
        "doubleArrow" => vec![open(vec![a, b]), head(a, b), head(b, a)],
        "ellipse" => vec![closed(arc(cx, cy, w / 2., h / 2., 0., TAU))],
        "triangle" => poly(&[[0.5, 0.], [1., 1.], [0., 1.]]),
        "rightTriangle" => poly(&[[0., 0.], [1., 1.], [0., 1.]]),
        "diamond" => poly(&[[0.5, 0.], [1., 0.5], [0.5, 1.], [0., 0.5]]),
        "parallelogram" => poly(&[[0.25, 0.], [1., 0.], [0.75, 1.], [0., 1.]]),
        "trapezoid" => poly(&[[0.25, 0.], [0.75, 0.], [1., 1.], [0., 1.]]),
        "pentagon" => regular(5, None),
        "hexagon" => regular(6, None),
        "star" => regular(5, Some(0.42)),
        "cube" => {
            let d = w.min(h) * 0.28;
            let (fx, fy) = (x1 - d, y0 + d);
            vec![
                closed(vec![[x0, fy], [fx, fy], [fx, y1], [x0, y1]]),
                open(vec![[x0, fy], [x0 + d, y0], [x1, y0], [x1, y1 - d], [fx, y1]]),
                open(vec![[fx, fy], [x1, y0]]),
                dashed(vec![[x0, y1], [x0 + d, y1 - d], [x1, y1 - d]]),
                dashed(vec![[x0 + d, y0], [x0 + d, y1 - d]]),
            ]
        }
        "cylinder" => {
            let ry = (h * 0.14).min(w * 0.25);
            let mut side = vec![[x0, y0 + ry]];
            side.extend(arc(cx, y1 - ry, w / 2., ry, PI, 0.));
            side.push([x1, y0 + ry]);
            vec![closed(arc(cx, y0 + ry, w / 2., ry, 0., TAU)), open(side), dashed(arc(cx, y1 - ry, w / 2., ry, PI, TAU))]
        }
        "cone" => {
            let ry = (h * 0.14).min(w * 0.25);
            let mut side = vec![[cx, y0]];
            side.extend(arc(cx, y1 - ry, w / 2., ry, PI, 0.));
            vec![closed(side), dashed(arc(cx, y1 - ry, w / 2., ry, PI, TAU))]
        }
        "axes" => {
            let step = (w.min(h) / 10.).max(12.);
            let mut lines = vec![];
            for (from, to) in [([x0, cy], [x1, cy]), ([cx, y1], [cx, y0])] {
                lines.push(open(vec![from, to]));
                lines.push(head(from, to));
            }
            for (half, vertical) in [(w / 2., false), (h / 2., true)] {
                let mut k = step;
                while k < half - step / 2. {
                    for s in [-k, k] {
                        lines.push(open(if vertical { vec![[cx - 5., cy + s], [cx + 5., cy + s]] } else { vec![[cx + s, cy - 5.], [cx + s, cy + 5.]] }));
                    }
                    k += step;
                }
            }
            lines
        }
        "numberLine" => {
            let mut lines = vec![open(vec![[x0, cy], [x1, cy]]), head([x0, cy], [x1, cy]), head([x1, cy], [x0, cy])];
            let (n, tick) = (if w < 100. { 1 } else { 5 }, (w / 6.).min(10.));
            for i in -n..=n {
                let x = cx + i as f32 * w / (2 * n + 2) as f32;
                lines.push(open(vec![[x, cy - tick], [x, cy + tick]]));
            }
            lines
        }
        _ => poly(&[[0., 0.], [1., 0.], [1., 1.], [0., 1.]]),
    }
}

/// "İçini doldur" seçiliyken boyanan alanlar. Üç boyutlu şekillerde tek yüz değil, dış hattın tümü.
pub fn shape_areas(kind: &str, a: P, b: P, size: f32) -> Vec<Vec<P>> {
    let (x0, x1, y0, y1) = (a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1]));
    let (w, h) = (x1 - x0, y1 - y0);
    match kind {
        "cube" => {
            let d = w.min(h) * 0.28;
            vec![vec![[x0, y0 + d], [x0 + d, y0], [x1, y0], [x1, y1 - d], [x1 - d, y1], [x0, y1]]]
        }
        "cylinder" => {
            let (cx, ry) = ((x0 + x1) / 2., (h * 0.14).min(w * 0.25));
            let mut p = arc(cx, y0 + ry, w / 2., ry, PI, TAU);
            p.extend(arc(cx, y1 - ry, w / 2., ry, 0., PI));
            vec![p]
        }
        _ => shape_lines(kind, a, b, size).into_iter().filter(|l| l.closed).map(|l| l.p).collect(),
    }
}

/// Shift basılıyken çizgiler 15 derecelik adımlara, diğer şekiller kareye kilitlenir.
pub fn constrain(kind: &str, a: P, b: P) -> P {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    if is_line(kind) {
        let (step, d) = (PI / 12., dx.hypot(dy));
        let t = (dy.atan2(dx) / step).round() * step;
        return [a[0] + d * t.cos(), a[1] + d * t.sin()];
    }
    let d = dx.abs().max(dy.abs());
    [a[0] + if dx < 0. { -d } else { d }, a[1] + if dy < 0. { -d } else { d }]
}

pub fn dist(a: P, b: P) -> f32 { (a[0] - b[0]).hypot(a[1] - b[1]) }
pub fn segment_distance(p: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = dx * dx + dy * dy;
    let k = if len > 0. { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len).clamp(0., 1.) } else { 0. };
    (p[0] - a[0] - k * dx).hypot(p[1] - a[1] - k * dy)
}
fn near_line(p: P, n: usize, at: impl Fn(usize) -> P, closed: bool, r: f32) -> bool {
    if n == 0 { return false; }
    if n == 1 { return dist(p, at(0)) <= r; }
    (1..n).any(|i| segment_distance(p, at(i - 1), at(i)) <= r) || (closed && segment_distance(p, at(n - 1), at(0)) <= r)
}
pub fn inside(p: P, pts: &[P]) -> bool {
    let Some(mut j) = pts.len().checked_sub(1) else { return false };
    let mut hit = false;
    for i in 0..pts.len() {
        let ([xi, yi], [xj, yj]) = (pts[i], pts[j]);
        if (yi > p[1]) != (yj > p[1]) && p[0] < (xj - xi) * (p[1] - yi) / (yj - yi) + xi { hit = !hit; }
        j = i;
    }
    hit
}
pub fn bounds(pts: impl Iterator<Item = P>, margin: f32) -> Box4 {
    let b = pts.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
    [b[0] - margin, b[1] - margin, b[2] + margin, b[3] + margin]
}
pub fn union(a: Box4, b: Box4) -> Box4 { [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])] }
pub fn overlaps(a: Box4, b: Box4) -> bool { a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3] }
pub fn contains(b: Box4, p: P) -> bool { p[0] >= b[0] && p[0] < b[2] && p[1] >= b[1] && p[1] < b[3] }

pub fn local_box(kind: &Kind, size: f32) -> Box4 {
    match kind {
        Kind::Text { at, .. } | Kind::Media { at, .. } => *at,
        Kind::Stroke { pts, .. } => bounds(pts.iter().map(|p| [p[0], p[1]]), size / 2. + 1.),
        Kind::Shape { kind, a, b, .. } => bounds(shape_lines(kind, *a, *b, size).iter().flat_map(|l| l.p.iter().copied()), size / 2. + 1.),
    }
}

impl Obj {
    pub fn new(id: u64, color: [u8; 3], size: f32, kind: Kind) -> Obj {
        let bx = local_box(&kind, size);
        Obj { id, color, size, t: Place::default(), er: vec![], kind, bx }
    }
    pub fn local_box(&self) -> Box4 { self.bx }
    pub fn is_media(&self) -> bool { matches!(self.kind, Kind::Media { .. }) }
    pub fn center(&self) -> P { [(self.bx[0] + self.bx[2]) / 2., (self.bx[1] + self.bx[3]) / 2.] }

    /// Yerelden dünyaya [a, b, c, d, e, f] matrisi.
    pub fn matrix(&self) -> [f32; 6] {
        let ([cx, cy], t) = (self.center(), self.t);
        let (c, s) = (t.r.cos() * t.s, t.r.sin() * t.s);
        [c, s, -s, c, cx + t.x - cx * c + cy * s, cy + t.y - cx * s - cy * c]
    }
    pub fn to_world(&self, p: P) -> P {
        let m = self.matrix();
        [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]]
    }
    pub fn to_local(&self, p: P) -> P {
        let ([cx, cy], t) = (self.center(), self.t);
        let (c, s) = (t.r.cos() / t.s, t.r.sin() / t.s);
        let (dx, dy) = (p[0] - cx - t.x, p[1] - cy - t.y);
        [cx + dx * c + dy * s, cy - dx * s + dy * c]
    }
    pub fn corners(&self) -> [P; 4] {
        let [x0, y0, x1, y1] = self.bx;
        [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|p| self.to_world(p))
    }
    pub fn world_box(&self) -> Box4 { bounds(self.corners().into_iter(), 0.) }

    /// Dünya noktası nesneye değiyor mu. Silinmiş bölgeler isabet saymaz.
    pub fn hit(&self, point: P, tolerance: f32) -> bool {
        let (p, tol, b) = (self.to_local(point), tolerance / self.t.s, self.bx);
        if p[0] < b[0] - tol || p[0] > b[2] + tol || p[1] < b[1] - tol || p[1] > b[3] + tol { return false; }
        if self.er.iter().any(|e| near_line(p, e.pts.len(), |i| e.pts[i], false, e.size / 2. - tol)) { return false; }
        match &self.kind {
            Kind::Stroke { pts, .. } => near_line(p, pts.len(), |i| [pts[i][0], pts[i][1]], false, self.size / 2. + tol),
            Kind::Shape { kind, a, b, fill, .. } => shape_lines(kind, *a, *b, self.size).iter().any(|l| near_line(p, l.p.len(), |i| l.p[i], l.closed, self.size / 2. + tol))
                || (*fill && shape_areas(kind, *a, *b, self.size).iter().any(|s| inside(p, s))),
            _ => true,
        }
    }

    // ---- Dosya biçimi ----

    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        let mut set = |k: &str, v: Value| { o.insert(k.into(), v); };
        let rect = |at: &Box4| [("x", at[0]), ("y", at[1]), ("w", at[2] - at[0]), ("h", at[3] - at[1])];
        if !matches!(self.kind, Kind::Media { .. }) {
            set("color", json!(hex(self.color)));
            set("size", json!(self.size));
        }
        match &self.kind {
            Kind::Stroke { pen, pts } => {
                set("type", json!("stroke"));
                set("pen", json!(pen.name()));
                set("pts", if *pen == Pen::Brush { json!(pts) } else { json!(pts.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>()) });
            }
            Kind::Shape { kind, a, b, fill, dash } => {
                for (k, v) in [("type", json!("shape")), ("kind", json!(kind)), ("a", json!(a)), ("b", json!(b)), ("fill", json!(fill)), ("dash", json!(dash))] { set(k, v); }
            }
            Kind::Text { text, bold, at } => {
                for (k, v) in [("type", json!("text")), ("text", json!(text)), ("bold", json!(bold))] { set(k, v); }
                for (k, v) in rect(at) { set(k, json!(v)); }
            }
            Kind::Media { src, at } => {
                set("type", json!("media"));
                match src { Src::Emoji(e) => set("emoji", json!(e)), Src::File(f) => set("src", json!(f)) }
                for (k, v) in rect(at) { set(k, json!(v)); }
            }
        }
        if self.t != Place::default() { set("t", json!({ "x": self.t.x, "y": self.t.y, "r": self.t.r, "s": self.t.s })); }
        if !self.er.is_empty() { set("er", self.er.iter().map(|e| json!({ "size": e.size, "pts": e.pts })).collect()); }
        Value::Object(o)
    }

    /// Dosyadan gelen nesneyi doğrular; yalnızca bilinen alanları alır.
    pub fn from_json(id: u64, o: &Value) -> Option<Obj> {
        let num = |v: &Value, max: f64| v.as_f64().filter(|n| n.is_finite() && n.abs() <= max).map(|n| n as f32);
        // Sıfıra çok yakın boyutlar bölmelerde sonsuza gider; kabul edilir en küçük değere çekilir.
        let pos = |v: &Value, min: f32, max: f64| num(v, max).filter(|n| *n > 0.).map(|n| n.max(min));
        let pt = |v: &Value| -> Option<[f32; 3]> {
            let a = v.as_array().filter(|a| a.len() == 2 || a.len() == 3)?;
            Some([num(&a[0], 1e5)?, num(&a[1], 1e5)?, match a.get(2) { Some(p) => num(p, 4.)?.max(0.), None => 1. }])
        };
        let pts = |v: &Value| -> Option<Vec<[f32; 3]>> {
            v.as_array().filter(|a| !a.is_empty() && a.len() < 200_000)?.iter().map(pt).collect()
        };
        let flat = |p: [f32; 3]| [p[0], p[1]];
        let yes = |v: &Value| v.as_bool() == Some(true);
        let rect = || -> Option<Box4> {
            let (x, y) = (num(&o["x"], 1e5)?, num(&o["y"], 1e5)?);
            Some([x, y, x + pos(&o["w"], 0.5, 1e5)?, y + pos(&o["h"], 0.5, 1e5)?])
        };
        let media = o["type"] == "media";
        let color = if media { [0; 3] } else { parse_hex(o["color"].as_str()?)? };
        let size = if media { 1. } else { pos(&o["size"], 0.1, 1e4)? };
        let kind = match o["type"].as_str()? {
            "stroke" => Kind::Stroke { pen: Pen::parse(o["pen"].as_str()?).filter(|p| *p != Pen::Laser)?, pts: pts(&o["pts"])? },
            "shape" => Kind::Shape { kind: shape_name(o["kind"].as_str()?)?, a: flat(pt(&o["a"])?), b: flat(pt(&o["b"])?), fill: yes(&o["fill"]), dash: yes(&o["dash"]) },
            "text" => Kind::Text { text: o["text"].as_str().filter(|t| t.len() <= 60_000)?.into(), bold: yes(&o["bold"]), at: rect()? },
            "media" => {
                let src = match o["emoji"].as_str() {
                    Some(e) => Src::Emoji(Some(e).filter(|e| !e.is_empty() && e.len() <= 64)?.into()),
                    None => Src::File(o["src"].as_str().filter(|s| is_media_path(s))?.into()),
                };
                Kind::Media { src, at: rect()? }
            }
            _ => return None,
        };
        let mut out = Obj::new(id, color, size, kind);
        if let Some(t) = o.get("t").filter(|t| t.is_object()) {
            out.t = Place { x: num(&t["x"], 1e5)?, y: num(&t["y"], 1e5)?, r: num(&t["r"], 1e5)?, s: pos(&t["s"], 0.05, 1e3)?.min(40.) };
        }
        for e in o["er"].as_array().into_iter().flatten() {
            if let (Some(size), Some(p)) = (pos(&e["size"], 0.1, 1e5), pts(&e["pts"])) { out.er.push(Erase { size, pts: p.into_iter().map(flat).collect() }); }
        }
        Some(out)
    }
}

/// `stickers/ad.svg` veya `media/ad.uzantı`; başka klasöre çıkılamaz.
pub fn is_media_path(s: &str) -> bool {
    let Some((dir, file)) = s.split_once('/') else { return false };
    let Some((name, ext)) = file.split_once('.') else { return false };
    matches!(dir, "stickers" | "media") && matches!(ext, "svg" | "gif" | "png" | "jpg" | "webp")
        && !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
pub fn hex(c: [u8; 3]) -> String { format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) }
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|c| c.is_ascii_hexdigit()))?;
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: P, b: P) { assert!(dist(a, b) < 1e-2, "{a:?} != {b:?}"); }
    fn stroke() -> Obj { Obj::new(1, [255, 0, 0], 10., Kind::Stroke { pen: Pen::Pen, pts: vec![[0., 0., 1.], [100., 0., 1.]] }) }

    #[test] fn donusum_tersiyle_ayni_noktaya_doner() {
        let mut o = stroke();
        o.t = Place { x: 30., y: -12., r: 0.7, s: 2.5 };
        near(o.to_local(o.to_world([17., 4.])), [17., 4.]);
    }
    #[test] fn her_sekil_sonlu_nokta_uretir() {
        for (kind, _) in SHAPES { for b in [[0., 0.], [200., 120.], [-50., 80.]] {
            let lines = shape_lines(kind, [0., 0.], b, 4.);
            assert!(!lines.is_empty() && lines.iter().flat_map(|l| l.p.iter().flatten()).all(|v| v.is_finite()), "{kind}");
        } }
    }
    #[test] fn isabet_donusumu_dolguyu_ve_silineni_dikkate_alir() {
        let o = stroke();
        assert!(o.hit([50., 3.], 6.) && !o.hit([50., 40.], 6.));
        assert!(Obj { t: Place { y: 40., ..Default::default() }, ..o.clone() }.hit([50., 40.], 6.));
        assert!(!Obj { er: vec![Erase { size: 40., pts: vec![[50., 0.]] }], ..o }.hit([50., 0.], 6.));
        let rect = |fill| Obj::new(1, [0; 3], 2., Kind::Shape { kind: "rect", a: [0., 0.], b: [100., 100.], fill, dash: false });
        assert!(!rect(false).hit([50., 50.], 6.) && rect(true).hit([50., 50.], 6.));
    }
    #[test] fn dolgu_uc_boyutlu_seklin_tumunu_kaplar() {
        for kind in ["cube", "cylinder", "cone"] {
            let o = Obj::new(1, [0; 3], 2., Kind::Shape { kind, a: [0., 0.], b: [200., 200.], fill: true, dash: false });
            assert!(o.hit([100., 100.], 0.) && o.hit([60., 170.], 0.) && !o.hit([3., 3.], 0.), "{kind}");
        }
        let cube = Obj::new(1, [0; 3], 2., Kind::Shape { kind: "cube", a: [0., 0.], b: [200., 200.], fill: true, dash: false });
        assert!(cube.hit([120., 25.], 0.) && cube.hit([180., 80.], 0.), "üst ve yan yüz");
    }
    #[test] fn dosyadaki_cok_kucuk_boyutlar_sonsuza_gitmez() {
        let o = json!({"type":"media","x":100,"y":100,"w":1e-40,"h":1e-40,"emoji":"a","t":{"x":0,"y":0,"r":0,"s":1e-38},"er":[{"size":1e-30,"pts":[[0,0]]}]});
        let o = Obj::from_json(1, &o).unwrap();
        assert!(o.bx[2] > o.bx[0] && o.t.s == 0.05 && o.er[0].size == 0.1);
        assert!(o.to_local([5., 5.]).iter().all(|v| v.is_finite()) && !near_line([0.; 2], 0, |_| [0.; 2], false, 9.) && !inside([0.; 2], &[]));
    }
    #[test] fn shift_kare_ve_aci_kilitler() {
        near(constrain("rect", [0., 0.], [-30., 50.]), [-50., 50.]);
        near(constrain("line", [0., 0.], [100., 4.]), [100f32.hypot(4.), 0.]);
    }
    #[test] fn dosyadan_gelen_bozuk_nesneler_reddedilir() {
        let ok = json!({"type":"stroke","pen":"pen","color":"#ff0000","size":10,"pts":[[0,0],[100,0]]});
        let with = |k: &str, v: Value| { let mut o = ok.clone(); o[k] = v; Obj::from_json(1, &o) };
        assert_eq!(Obj::from_json(1, &ok), Some(stroke()));
        assert!(with("pts", json!([[null, 0]])).is_none() && with("color", json!("url(x)")).is_none() && with("size", json!(1e9)).is_none());
        let media = |src: &str| Obj::from_json(1, &json!({"type":"media","x":0,"y":0,"w":10,"h":10,"src":src})).is_some();
        assert!(media("media/abc.gif") && !media("https://example.com/a.gif") && !media("media/../../x.png") && !media("media/a/b.png"));
        assert!(Obj::from_json(1, &Value::Null).is_none());
    }
    #[test] fn kaydedilen_nesne_aynen_geri_okunur() {
        let mut o = stroke();
        o.t = Place { x: 1., y: 2., r: 0.5, s: 2. };
        o.er = vec![Erase { size: 4., pts: vec![[1., 1.]] }];
        assert_eq!(Obj::from_json(1, &o.to_json()), Some(o));
        let shape = Obj::new(1, [1, 2, 3], 3., Kind::Shape { kind: "cube", a: [0., 0.], b: [9., 9.], fill: true, dash: true });
        assert_eq!(Obj::from_json(1, &shape.to_json()), Some(shape));
    }
}
