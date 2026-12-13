// SPDX-License-Identifier: GPL-3.0-or-later
//! Nesneleri ve sayfa zeminini çizer. Ekran, önizleme ve PDF aynı kodu kullanır.
use crate::{geometry::*, gfx::*};
use tiny_skia::*;

/// Mantıksal (ölçeksiz) koordinatlardan `x, y` köşeli parçanın piksellerine.
pub fn view(k: f32, x: i32, y: i32) -> Transform { Transform::from_row(k, 0., 0., k, -x as f32, -y as f32) }
pub fn object_ts(o: &Obj, base: Transform) -> Transform {
    let [a, b, c, d, e, f] = o.matrix();
    base.pre_concat(Transform::from_row(a, b, c, d, e, f))
}

fn smooth_path(n: usize, at: impl Fn(usize) -> P) -> Option<Path> {
    if n == 0 { return None; }
    let mut p = PathBuilder::with_capacity(n + 2, n * 2 + 2);
    p.move_to(at(0)[0], at(0)[1]);
    if n == 1 { p.line_to(at(0)[0] + 0.01, at(0)[1]); }
    for i in 1..n.saturating_sub(1) {
        let (a, b) = (at(i), at(i + 1));
        p.quad_to(a[0], a[1], (a[0] + b[0]) / 2., (a[1] + b[1]) / 2.);
    }
    if n > 1 { p.line_to(at(n - 1)[0], at(n - 1)[1]); }
    p.finish()
}

fn straight_path(pts: &[P], closed: bool) -> Option<Path> {
    let first = pts.first()?;
    let mut p = PathBuilder::new();
    p.move_to(first[0], first[1]);
    if pts.len() == 1 { p.line_to(first[0] + 0.01, first[1]); }
    for q in &pts[1..] { p.line_to(q[0], q[1]); }
    if closed { p.close(); }
    p.finish()
}

/// Parçanın yerel koordinatlardaki karşılığı; dışında kalan çizgi bölümleri atlanır.
fn visible(pm: &PixmapMut, ts: Transform) -> Option<Box4> {
    let back = ts.invert()?;
    let (w, h) = (pm.width() as f32, pm.height() as f32);
    let mut pts = [Point::from_xy(0., 0.), Point::from_xy(w, 0.), Point::from_xy(w, h), Point::from_xy(0., h)];
    back.map_points(&mut pts);
    Some(bounds(pts.iter().map(|p| [p.x, p.y]), 0.))
}

pub fn draw_stroke(pm: &mut PixmapMut, ts: Transform, pen: Pen, color: Rgb, size: f32, pts: &[[f32; 3]]) {
    let Some(area) = visible(pm, ts) else { return };
    let m = size * 1.2 + 4.;
    let near = |a: &[f32; 3], b: &[f32; 3]| {
        a[0].max(b[0]) + m > area[0] && a[0].min(b[0]) - m < area[2] && a[1].max(b[1]) + m > area[1] && a[1].min(b[1]) - m < area[3]
    };
    let n = pts.len();
    match pen {
        Pen::Brush => for i in 0..n {
            let (a, b, c) = (pts[i.saturating_sub(1)], pts[i], pts[(i + 1).min(n - 1)]);
            if !near(&a, &b) && !near(&b, &c) { continue; }
            // Orta noktadan orta noktaya eğri: parçalar köşesiz birleşir.
            let mut p = PathBuilder::new();
            p.move_to((a[0] + b[0]) / 2., (a[1] + b[1]) / 2.);
            p.quad_to(b[0], b[1], (b[0] + c[0]) / 2. + 0.01, (b[1] + c[1]) / 2.);
            if let Some(p) = p.finish() { pm.stroke_path(&p, &paint(color, 1.), &round_stroke((size * b[2]).max(0.6)), ts, None); }
        },
        // Yarı saydam çizgi parçalanırsa üst üste binen yerler koyulaşır; tümü tek seferde çizilir.
        Pen::Marker => if let Some(p) = smooth_path(n, |i| [pts[i][0], pts[i][1]]) { pm.stroke_path(&p, &paint(color, 0.38), &round_stroke(size), ts, None); },
        _ => {
            let mut i = 0;
            while i < n {
                if n > 1 && i + 1 < n && !near(&pts[i], &pts[i + 1]) { i += 1; continue; }
                let mut j = i + 1;
                while j < n && near(&pts[j - 1], &pts[j]) { j += 1; }
                // Birer nokta payı, eğrinin parça sınırında da aynı çıkmasını sağlar.
                let (from, to) = (i.saturating_sub(2), (j + 2).min(n));
                if let Some(p) = smooth_path(to - from, |i| [pts[from + i][0], pts[from + i][1]]) { pm.stroke_path(&p, &paint(color, 1.), &round_stroke(size), ts, None); }
                i = j + 1;
            }
        }
    }
}

pub fn draw_shape(pm: &mut PixmapMut, ts: Transform, color: Rgb, size: f32, (kind, a, b, filled, dash): (&str, P, P, bool, bool)) {
    if filled {
        for area in shape_areas(kind, a, b, size) {
            if let Some(p) = straight_path(&area, true) { pm.fill_path(&p, &paint(color, 0.28), FillRule::Winding, ts, None); }
        }
    }
    for line in shape_lines(kind, a, b, size) {
        let Some(p) = straight_path(&line.p, line.closed) else { continue };
        let mut stroke = round_stroke(size);
        if dash || line.dash { stroke.dash = StrokeDash::new(vec![size * 2.5; 2], 0.); }
        pm.stroke_path(&p, &paint(color, 1.), &stroke, ts, None);
    }
}
pub const LINE: f32 = 1.25;
pub fn weight(bold: bool) -> u16 { if bold { BOLD } else { REGULAR } }

fn draw_local(g: &mut Gfx, pm: &mut PixmapMut, ts: Transform, o: &Obj) {
    match &o.kind {
        Kind::Stroke { pen, pts } => draw_stroke(pm, ts, *pen, o.color, o.size, pts),
        Kind::Shape { kind, a, b, fill, dash } => draw_shape(pm, ts, o.color, o.size, (kind, *a, *b, *fill, *dash)),
        Kind::Text { text, bold, at } => for (i, line) in text.split('\n').enumerate() {
            g.text(pm, ts, line, at[0], at[1] + o.size * LINE * (i as f32 + 0.5), o.size, weight(*bold), o.color);
        },
        Kind::Media { .. } => {}
    }
}
pub fn erase_line(pm: &mut PixmapMut, ts: Transform, size: f32, pts: &[P]) {
    let paint = Paint { blend_mode: BlendMode::DestinationOut, ..paint([0; 3], 1.) };
    // Sürtme sırasında silinen yerle kayıttan çizilen aynı olsun diye noktalar düz birleşir.
    if let Some(p) = straight_path(pts, false) { pm.stroke_path(&p, &paint, &round_stroke(size), ts, None); }
}
/// Görseller dışındaki bir nesneyi çizer.
pub fn draw_object(g: &mut Gfx, pm: &mut PixmapMut, base: Transform, o: &Obj) {
    let ts = object_ts(o, base);
    if o.er.is_empty() { return draw_local(g, pm, ts, o); }
    let Some(mut layer) = Pixmap::new(pm.width(), pm.height()) else { return };
    draw_local(g, &mut layer.as_mut(), ts, o);
    for e in &o.er { erase_line(&mut layer.as_mut(), ts, e.size, &e.pts); }
    pm.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
}
/// Silgiden sonra nesnenin ekranda görünen hiçbir pikseli kalmadıysa true.
pub fn is_erased(g: &mut Gfx, o: &Obj, w: f32, h: f32) -> bool {
    let b = o.world_box();
    let b = [b[0].max(0.), b[1].max(0.), b[2].min(w), b[3].min(h)];
    if b[0] >= b[2] || b[1] >= b[3] { return false; }
    let (x, y) = (b[0].floor() as i32, b[1].floor() as i32);
    let Some(mut pm) = Pixmap::new((b[2].ceil() as i32 - x).max(1) as u32, (b[3].ceil() as i32 - y).max(1) as u32) else { return false };
    draw_object(g, &mut pm.as_mut(), view(1., x, y), o);
    pm.pixels().iter().all(|p| p.alpha() <= 24)
}

/// (dosyadaki ad, ekrandaki ad, zemin rengi)
pub const BACKGROUNDS: [(&str, &str, Rgb); 9] = [
    ("none", "Masaüstü", [0; 3]), ("white", "Beyaz", [255; 3]), ("cream", "Krem", [0xfa, 0xf3, 0xe0]), ("black", "Siyah", [0x15, 0x18, 0x1a]),
    ("green", "Yeşil tahta", [0x1d, 0x4a, 0x3a]), ("grid", "Kareli", [255; 3]), ("lined", "Çizgili", [255; 3]), ("dots", "Noktalı", [255; 3]), ("music", "Nota", [255; 3]),
];
pub fn background(name: &str) -> Option<&'static str> { BACKGROUNDS.iter().find(|b| b.0 == name).map(|b| b.0) }

/// Zemini yalnızca parçanın gördüğü kadar çizer. w, h sayfanın mantıksal boyutudur.
pub fn draw_background(pm: &mut PixmapMut, ts: Transform, bg: &str, w: f32, h: f32) {
    let Some((_, _, c)) = BACKGROUNDS.iter().find(|b| b.0 == bg && bg != "none") else { return };
    let Some(v) = visible(pm, ts) else { return };
    let mut rect = |x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb| {
        if x1 < v[0] || x0 > v[2] || y1 < v[1] || y0 > v[3] { return; }
        if let Some(r) = Rect::from_ltrb(x0, y0, x1, y1) { pm.fill_rect(r, &Paint { anti_alias: false, ..paint(c, 1.) }, ts, None); }
    };
    rect(0., 0., w, h, *c);
    let steps = |from: f32, step: f32, end: f32| (0..).map(move |i| from + step * i as f32).take_while(move |v| *v < end);
    // Küçültülmüş önizlemede de çizgiler en az bir piksel kalır.
    let t = (1. / ts.sx).max(1.);
    match bg {
        "grid" => {
            for x in steps(40., 40., w) { rect(x, 0., x + t, h, [0xbc, 0xd5, 0xea]); }
            for y in steps(40., 40., h) { rect(0., y, w, y + t, [0xbc, 0xd5, 0xea]); }
        }
        "lined" => {
            for y in steps(90., 54., h) { rect(0., y, w, y + t, [0xa9, 0xc8, 0xe3]); }
            rect(110., 0., 110. + t, h, [0xee, 0x8f, 0x8f]);
        }
        "dots" => for x in steps(36., 36., w) { for y in steps(36., 36., h) { rect(x - 1., y - 1., x + 1.5 * t, y + 1.5 * t, [0x9d, 0xb0, 0xb8]); } },
        "music" => for y in steps(90., 170., h - 72.) { for i in 0..5 { let y = y + i as f32 * 18.; rect(40., y, w - 40., y + t, [0x4d, 0x5a, 0x60]); } },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wave(pen: Pen) -> Obj {
        Obj::new(1, [255, 0, 0], 8., Kind::Stroke { pen, pts: (0..400).map(|i| [20. + i as f32, 100. + (i as f32 / 15.).sin() * 60., 0.6]).collect() })
    }
    #[test] fn parca_parca_cizim_tek_seferde_cizimle_aynidir() {
        let mut g = Gfx::new();
        for pen in [Pen::Pen, Pen::Brush, Pen::Marker] {
            let (o, mut whole, mut tiled) = (wave(pen), Pixmap::new(440, 200).unwrap(), Pixmap::new(440, 200).unwrap());
            draw_object(&mut g, &mut whole.as_mut(), view(1., 0, 0), &o);
            for y in 0..4 { for x in 0..8 {
                let mut tile = Pixmap::new(55, 50).unwrap();
                draw_object(&mut g, &mut tile.as_mut(), view(1., x * 55, y * 50), &o);
                tiled.draw_pixmap(x * 55, y * 50, tile.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            } }
            let worst = whole.data().iter().zip(tiled.data()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(worst <= 40, "{pen:?}: fark {worst}");
        }
    }
    #[test] fn tumuyle_silinen_nesne_anlasilir() {
        let (mut g, mut o) = (Gfx::new(), wave(Pen::Pen));
        o.er = vec![Erase { size: 60., pts: vec![[20., 100.], [100., 100.]] }];
        assert!(!is_erased(&mut g, &o, 1000., 1000.));
        o.er = vec![Erase { size: 260., pts: vec![[0., 100.], [440., 100.]] }];
        assert!(is_erased(&mut g, &o, 1000., 1000.));
        o.t.x = -200.;
        assert!(is_erased(&mut g, &o, 1000., 1000.), "kenardan taşan çizim");
        o.er.clear();
        assert!(!is_erased(&mut g, &o, 1000., 1000.));
    }
}
