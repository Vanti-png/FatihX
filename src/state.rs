// SPDX-License-Identifier: GPL-3.0-or-later
//! Araç çubuğu, paneller ve çizim katmanının paylaştığı durum ile kalıcı ayarlar.
use crate::geometry::{is_media_path, shape_name, Pen};
use crate::sites::Site;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool { Mouse, Pen, Eraser, Shape, Text, Select }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel { Closed, Pen, Color, Eraser, Shape, Text, Sticker, Board, Tools, Settings, AskQuit, AskOpen, AskUpdate }
#[derive(Clone, Debug)]
pub struct State {
    pub tool: Tool, pub last_tool: Tool,
    pub pen: Pen, pub color: [u8; 3], pub pen_size: f32, pub marker_size: f32,
    pub erase_objects: bool, pub eraser_size: f32,
    pub shape: &'static str, pub shape_size: f32, pub fill: bool, pub dash: bool,
    pub text_size: f32, pub text_bold: bool,
    pub spot: bool, pub curtain: bool, pub timer: bool,
    pub panel: Panel, pub panel_y: f32, pub collapsed: bool,
    /// `scale`: kullanıcının seçtiği büyüklük, 0.5-3. Çözünürlüğe göre bulunan boyutla çarpılır.
    pub light: bool, pub scale: f32, pub site: Site,
    /// Kullanıcının eklediği görseller, en yeni başta: "media/ad.uzantı".
    pub library: Vec<String>,
    pub bar_pos: Option<[i32; 2]>,
}
impl Default for State {
    fn default() -> State {
        State {
            tool: Tool::Mouse, last_tool: Tool::Pen, pen: Pen::Pen, color: [0xff, 0x3b, 0x4e], pen_size: 5., marker_size: 24.,
            erase_objects: false, eraser_size: 44., shape: "rect", shape_size: 5., fill: false, dash: false, text_size: 40., text_bold: true,
            spot: false, curtain: false, timer: false, panel: Panel::Closed, panel_y: 0., collapsed: false, light: false, scale: 1.,
            site: Site::Klipy, library: vec![], bar_pos: None,
        }
    }
}
impl State {
    /// Ayar dosyasını okur. Bozuk veya eksik alanlarda varsayılan kalır. Alan adları 1.x sürümüyle aynıdır.
    pub fn load(v: &Value) -> State {
        let mut s = State::default();
        let num = |k: &str, min: f32, max: f32, to: &mut f32| if let Some(n) = v[k].as_f64() { *to = (n as f32).clamp(min, max); };
        num("penSize", 1., 40., &mut s.pen_size);
        num("markerSize", 8., 80., &mut s.marker_size);
        num("eraserSize", 10., 200., &mut s.eraser_size);
        num("shapeSize", 1., 30., &mut s.shape_size);
        num("textSize", 14., 160., &mut s.text_size);
        num("scale", 0.5, 3., &mut s.scale);
        let yes = |k: &str, to: &mut bool| if let Some(b) = v[k].as_bool() { *to = b; };
        yes("fill", &mut s.fill);
        yes("dash", &mut s.dash);
        yes("textBold", &mut s.text_bold);
        if let Some(p) = v["pen"].as_str().and_then(Pen::parse) { s.pen = p; }
        if let Some(c) = v["color"].as_str().and_then(crate::geometry::parse_hex) { s.color = c; }
        if let Some(k) = v["shape"].as_str().and_then(shape_name) { s.shape = k; }
        s.erase_objects = v["eraser"] == "object";
        s.light = v["theme"] == "light";
        if let Some(x) = Site::ALL.iter().find(|x| v["gifSite"] == x.1) { s.site = x.0; }
        s.library = v["library"].as_array().into_iter().flatten().filter_map(|x| x.as_str())
            .filter(|x| x.starts_with("media/") && is_media_path(x)).map(String::from).collect();
        s.bar_pos = v["barPos"].as_array().and_then(|a| Some([a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32]));
        s
    }
    pub fn save(&self) -> Value {
        json!({
            "pen": self.pen.name(), "color": crate::geometry::hex(self.color), "penSize": self.pen_size, "markerSize": self.marker_size,
            "eraser": if self.erase_objects { "object" } else { "pixel" }, "eraserSize": self.eraser_size, "shape": self.shape, "shapeSize": self.shape_size,
            "fill": self.fill, "dash": self.dash, "textSize": self.text_size, "textBold": self.text_bold, "theme": if self.light { "light" } else { "dark" },
            "scale": self.scale, "gifSite": Site::ALL.iter().find(|x| x.0 == self.site).unwrap().1, "library": self.library, "barPos": self.bar_pos,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn ayarlar_korunur_bozuklari_atlanir() {
        let mut s = State { pen_size: 12., light: true, site: Site::Tenor, shape: "star", bar_pos: Some([-5, 7]), ..Default::default() };
        s.library = vec!["media/a.gif".into()];
        let back = State::load(&s.save());
        assert_eq!(format!("{s:?}"), format!("{back:?}"));
        let odd = State::load(&json!({"penSize": 9999, "pen": 5, "color": "kırmızı", "library": ["media/../a.png", "https://x"], "barPos": ["a"]}));
        assert!(odd.pen_size == 40. && odd.pen == Pen::Pen && odd.library.is_empty() && odd.bar_pos.is_none());
    }
}
