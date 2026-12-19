// SPDX-License-Identifier: GPL-3.0-or-later
//! Yazı, simge ve temel şekil çizimi. Her şey işlemciyle çizilir; ekran kartı gerekmez.
use resvg::usvg::{self, fontdb, FontdbResolver, Node, Options, Resolvers, Tree};
use std::{collections::HashMap, rc::Rc};
use tiny_skia::*;

pub type Rgb = [u8; 3];
pub struct Run { tree: Tree, pub w: f32 }

#[derive(Default)]
pub struct Gfx {
    fonts: FontdbResolver,
    runs: HashMap<(String, u16, Rgb), Rc<Run>>,
    pics: HashMap<(String, u32, Rgb), Rc<Pixmap>>,
}

/// Yalnızca gereken yazı tipleri yüklenir; tüm sistemi taramak eski disklerde açılışı saniyelerce uzatır.
fn load_fonts() -> fontdb::Database {
    let mut db = fontdb::Database::new();
    #[cfg(windows)]
    {
        let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
        for f in ["segoeui.ttf", "seguisb.ttf", "segoeuib.ttf", "seguibl.ttf", "seguiemj.ttf", "seguisym.ttf"] { let _ = db.load_font_file(dir.join(f)); }
        if db.faces().all(|f| f.families.iter().all(|n| n.0 != "Segoe UI")) { db.load_system_fonts(); }
        db.set_sans_serif_family("Segoe UI");
    }
    #[cfg(not(windows))]
    {
        db.load_system_fonts();
        let has = |name: &&&str| db.faces().any(|f| f.families.iter().any(|n| n.0 == **name));
        let family = ["Noto Sans", "Open Sans", "Cantarell", "DejaVu Sans", "Liberation Sans"].iter().find(has).copied();
        let family = family.map(String::from).or_else(|| db.faces().next().map(|f| f.families[0].0.clone()));
        if let Some(family) = family { db.set_sans_serif_family(family); }
    }
    db
}
#[cfg(windows)]
pub const EMOJI_FONT: &str = "Segoe UI Emoji";
#[cfg(not(windows))]
pub const EMOJI_FONT: &str = "Noto Color Emoji";

const TURK_BAYRAGI: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="300"><rect y="50" width="300" height="200" rx="14" fill="#e30a17"/><circle cx="100" cy="150" r="50" fill="#fff"/><circle cx="112.5" cy="150" r="40" fill="#e30a17"/><polygon points="139.2,150.0 156.5,144.4 156.5,126.2 167.2,140.9 184.4,135.3 173.7,150.0 184.4,164.7 167.2,159.1 156.5,173.8 156.5,155.6" fill="#fff"/></svg>"##;

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        // U+FFFE ve U+FFFF XML'de geçersizdir; SVG'yi bozar.
        match c { '\u{fffe}' | '\u{ffff}' => {} '<' => out += "&lt;", '>' => out += "&gt;", '&' => out += "&amp;", '\t' => out += "    ", c if c.is_control() => {} c => out.push(c) }
    }
    out
}
fn width(node: &usvg::Group) -> f32 {
    node.children().iter().map(|n| match n { Node::Text(t) => t.bounding_box().right(), Node::Group(g) => width(g), _ => 0. }).fold(0., f32::max)
}
pub const REGULAR: u16 = 400;
pub const SEMI: u16 = 600;
pub const BOLD: u16 = 700;

impl Gfx {
    pub fn new() -> Gfx { Gfx { fonts: FontdbResolver::new(load_fonts), ..Default::default() } }

    /// Dışarıdan gelen SVG'ler bilgisayardaki başka dosyaları okuyamaz.
    pub fn svg(&self, data: &[u8]) -> Option<Tree> {
        let mut resolvers = Resolvers { font: &self.fonts, ..Default::default() };
        resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
        Tree::from_data(data, &Options { font_family: "sans-serif".into(), languages: vec!["tr".into()], max_depth: 200, ..Default::default() }, &resolvers).ok()
    }
    pub fn run(&mut self, text: &str, weight: u16, color: Rgb) -> Rc<Run> {
        let key = (text.to_string(), weight, color);
        if let Some(run) = self.runs.get(&key) { return run.clone(); }
        if self.runs.len() > 1500 { self.runs.clear(); }
        let [r, g, b] = color;
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text xml:space="preserve" font-family="sans-serif" font-size="100" font-weight="{weight}" fill="rgb({r},{g},{b})">{}</text></svg>"#, escape(text));
        let tree = self.svg(svg.as_bytes()).or_else(|| self.svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>"#)).expect("boş SVG");
        let run = Rc::new(Run { w: width(tree.root()), tree });
        self.runs.insert(key, run.clone());
        run
    }
    pub fn measure(&mut self, text: &str, size: f32, weight: u16) -> f32 {
        if text.is_empty() { 0. } else { self.run(text, weight, [0; 3]).w * size / 100. }
    }
    /// `y` satırın ortasıdır.
    pub fn text(&mut self, pm: &mut PixmapMut, ts: Transform, text: &str, x: f32, y: f32, size: f32, weight: u16, color: Rgb) {
        if text.is_empty() { return; }
        let run = self.run(text, weight, color);
        resvg::render(&run.tree, ts.pre_translate(x, y + size * 0.35).pre_scale(size / 100., size / 100.), pm);
    }
    pub fn icon(&mut self, name: &str, px: f32, color: Rgb) -> Rc<Pixmap> {
        let px = px.round().max(1.) as u32;
        let key = (name.to_string(), px, color);
        if let Some(pic) = self.pics.get(&key) { return pic.clone(); }
        let body = include_str!("../assets/icons.tsv").lines().find_map(|l| l.split_once('\t').filter(|x| x.0 == name)).map_or("", |x| x.1);
        let [r, g, b] = color;
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="rgb({r},{g},{b})" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#);
        let mut pic = Pixmap::new(px, px).unwrap();
        if let Some(tree) = self.svg(svg.as_bytes()) { resvg::render(&tree, Transform::from_scale(px as f32 / 24., px as f32 / 24.), &mut pic.as_mut()); }
        self.keep(key, pic)
    }
    /// Simgeyi, ortası `at` noktasına gelecek biçimde bire bir koyar.
    pub fn stamp_icon(&mut self, pm: &mut PixmapMut, ts: Transform, name: &str, at: [f32; 2], size: f32, color: Rgb) {
        let pic = self.icon(name, size * ts.sx, color);
        let half = pic.width() as f32 / 2.;
        pm.draw_pixmap((at[0] * ts.sx + ts.tx - half).round() as i32, (at[1] * ts.sy + ts.ty - half).round() as i32, pic.as_ref().as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    }
    /// Emoji, verilen kareyi dolduracak biçimde.
    pub fn emoji(&mut self, emoji: &str, px: u32) -> Rc<Pixmap> {
        let px = px.clamp(1, 1024);
        let key = (format!("e{emoji}"), px, [0; 3]);
        if let Some(pic) = self.pics.get(&key) { return pic.clone(); }
        if emoji == "🇹🇷" {
            // Windows'un emoji yazı tipinde bayrak yok; harf olarak "TR" çıkardı.
            let mut pic = Pixmap::new(px, px).unwrap();
            let tree = self.svg(TURK_BAYRAGI.as_bytes()).expect("sabit SVG");
            resvg::render(&tree, Transform::from_scale(px as f32 / 300., px as f32 / 300.), &mut pic.as_mut());
            return self.keep(key, pic);
        }
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><text font-family="{EMOJI_FONT}" font-size="100">{}</text></svg>"#, escape(emoji));
        let mut pic = Pixmap::new(px, px).unwrap();
        if let Some(tree) = self.svg(svg.as_bytes()) {
            let b = tree.root().children().iter().find_map(|n| if let Node::Text(t) = n { t.flattened().stroke_bounding_box() } else { None });
            if let Some(b) = b.filter(|b| b.width() > 0. && b.height() > 0.) {
                let s = px as f32 / b.width().max(b.height());
                let ts = Transform::from_translate((px as f32 - b.width() * s) / 2., (px as f32 - b.height() * s) / 2.).pre_scale(s, s).pre_translate(-b.x(), -b.y());
                resvg::render(&tree, ts, &mut pic.as_mut());
            }
        }
        self.keep(key, pic)
    }
    fn keep(&mut self, key: (String, u32, Rgb), pic: Pixmap) -> Rc<Pixmap> {
        if self.pics.len() > 600 { self.pics.clear(); }
        let pic = Rc::new(pic);
        self.pics.insert(key, pic.clone());
        pic
    }
}

// ---- Temel şekiller -------------------------------------------------------

pub fn paint(c: Rgb, alpha: f32) -> Paint<'static> {
    Paint { shader: Shader::SolidColor(Color::from_rgba(c[0] as f32 / 255., c[1] as f32 / 255., c[2] as f32 / 255., alpha.clamp(0., 1.)).unwrap()), anti_alias: true, ..Default::default() }
}
pub fn round_rect([x0, y0, x1, y1]: [f32; 4], r: f32) -> Option<Path> {
    let r = r.min((x1 - x0) / 2.).min((y1 - y0) / 2.).max(0.);
    let k = r * 0.4477;
    let mut p = PathBuilder::new();
    p.move_to(x0 + r, y0);
    p.line_to(x1 - r, y0);
    p.cubic_to(x1 - k, y0, x1, y0 + k, x1, y0 + r);
    p.line_to(x1, y1 - r);
    p.cubic_to(x1, y1 - k, x1 - k, y1, x1 - r, y1);
    p.line_to(x0 + r, y1);
    p.cubic_to(x0 + k, y1, x0, y1 - k, x0, y1 - r);
    p.line_to(x0, y0 + r);
    p.cubic_to(x0, y0 + k, x0 + k, y0, x0 + r, y0);
    p.close();
    p.finish()
}
pub fn round_stroke(width: f32) -> Stroke { Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() } }
pub fn fill(pm: &mut PixmapMut, ts: Transform, b: [f32; 4], r: f32, c: Rgb, alpha: f32) {
    if let Some(p) = round_rect(b, r) { pm.fill_path(&p, &paint(c, alpha), FillRule::Winding, ts, None); }
}
/// Kutunun içinde kalan kenarlık.
pub fn frame(pm: &mut PixmapMut, ts: Transform, b: [f32; 4], r: f32, w: f32, c: Rgb, alpha: f32) {
    let h = w / 2.;
    if let Some(p) = round_rect([b[0] + h, b[1] + h, b[2] - h, b[3] - h], r - h) { pm.stroke_path(&p, &paint(c, alpha), &Stroke { width: w, ..Default::default() }, ts, None); }
}
pub fn smooth() -> PixmapPaint { PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn yazi_olculur_ve_cizilir() {
        let mut g = Gfx::new();
        let (a, b) = (g.measure("Şeker", 20., REGULAR), g.measure("Şeker Ğ", 20., REGULAR));
        assert!(a > 20. && b > a + 10., "{a} {b}");
        // XML'de yasak karakterler yazının kalanını yok etmez.
        assert!((g.measure("Şe\u{fffe}ker\u{1}", 20., REGULAR) - a).abs() < 0.5);
        assert!(g.measure("a ", 20., REGULAR) > g.measure("a", 20., REGULAR) + 2.);
        let mut pm = Pixmap::new(200, 60).unwrap();
        g.text(&mut pm.as_mut(), Transform::identity(), "Şeker <&>", 5., 30., 30., BOLD, [255, 0, 0]);
        assert!(pm.pixels().iter().filter(|p| p.alpha() > 200 && p.red() > 200).count() > 200);
    }
    #[test] fn emoji_kareyi_doldurur_ve_renklidir() {
        let pic = Gfx::new().emoji("😀", 64);
        assert!(pic.pixels().iter().filter(|p| p.red() as i32 - p.blue() as i32 > 60).count() > 800);
    }
    #[test] fn svg_disaridaki_dosyayi_okuyamaz() {
        let file = std::env::temp_dir().join("fatihx-test.png");
        let mut red = Pixmap::new(4, 4).unwrap();
        red.fill(Color::from_rgba8(255, 0, 0, 255));
        red.save_png(&file).unwrap();
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><image href="{}" width="9" height="9"/></svg>"#, file.display());
        let mut pm = Pixmap::new(9, 9).unwrap();
        resvg::render(&Gfx::new().svg(svg.as_bytes()).unwrap(), Transform::identity(), &mut pm.as_mut());
        let _ = std::fs::remove_file(file);
        assert!(pm.pixels().iter().all(|p| p.alpha() == 0));
    }
}
