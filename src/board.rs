// SPDX-License-Identifier: GPL-3.0-or-later
//! Ekranı kaplayan çizim katmanı: sayfalar, araçlar, seçim, yazı, perde ve spot.
use crate::{app::App, edit::*, geometry::*, gfx::*, instruments::{self, arc_points, snap_angle, Gear, Guide, Instrument, Part, Track}, media::{self, Media}, panels::tool_cursor, platform::*, render::*, state::*, ui::{rect, DARK, LIGHT}};
use std::{collections::HashSet, f32::consts::{PI, TAU}, rc::Rc, time::{Duration, Instant}};
use tiny_skia::*;

pub type List = Vec<Rc<Obj>>;
pub struct Page { pub bg: &'static str, pub objects: List, pub undo: Vec<List>, pub redo: Vec<List> }
impl Page { pub fn new(bg: &'static str) -> Page { Page { bg, objects: vec![], undo: vec![], redo: vec![] } } }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grab { Move, Scale, Rotate }
/// Şeklin başlandığı andaki ayarları; çizerken panelden değişse de yarım şekil bozulmaz.
#[derive(Clone, Copy)]
pub struct ShapeLook { kind: &'static str, color: Rgb, size: f32, fill: bool, dash: bool }
pub enum Drag {
    /// `guide`: çizginin izlediği cetvel, gönye veya iletki kenarı. `raw`: işaretçinin kendi yeri.
    /// `parts`: aletin öbür yanına geçilirken biten önceki parçalar.
    Stroke { pen: Pen, color: Rgb, size: f32, pts: Vec<[f32; 3]>, parts: Vec<Vec<[f32; 3]>>, guide: Option<Guide>, raw: P },
    /// Aletin tutulan parçası. `last` işaretçinin son yeri, `start` basıldığı yer, `was` aletin o andaki hâli.
    Gear { part: Part, start: P, last: P, was: Instrument },
    /// Pergelin çizdiği yay: `now` başlangıca göre şimdiki açı, `lo` ve `hi` çizilmiş aralık.
    Arc { c: P, r: f32, from: f32, now: f32, lo: f32, hi: f32, color: Rgb, size: f32, last: P },
    Laser(u64),
    Erase { objects: bool, size: f32, pts: Vec<P>, before: List },
    Shape { a: P, b: P, look: ShapeLook },
    Transform { id: u64, grab: Grab, start: P, t: Place, center: P, before: List, changed: bool },
    Select,
    Action(usize),
}
pub struct Laser { id: u64, color: Rgb, pts: Vec<(P, Instant)>, held: bool }
const LASER_LIFE: f32 = 0.9;

/// Düzenlenmekte olan yazı. `existing` yoksa biçim, o an seçili ayarları izler.
pub struct Note { pub edit: Edit, existing: Option<Rc<Obj>>, at: P, selecting: bool }
pub struct Snip { pub pic: Pixmap, from: Option<P>, to: P }

pub struct Board {
    pub pages: Vec<Page>,
    pub index: usize,
    pub selected: Option<u64>,
    pub note: Option<Note>,
    active: Vec<(u32, Drag)>,
    lasers: Vec<Laser>,
    mouse: P,
    spot_r: f32,
    pub curtain_h: f32,
    wheel: Option<(Instant, List)>,
    pub snip: Option<Snip>,
    /// Açık cetvel, gönye, iletki ve pergel; sonuncusu en üsttedir.
    pub gears: Vec<Instrument>,
    toast: Option<(String, Instant)>,
    /// Görseller dışındaki nesnelerin ekran boyutundaki hazır resmi.
    ink: Pixmap,
    dirty: Vec<[i32; 4]>,
    next_id: u64,
    placed: u32,
    last_click: Option<(Instant, P)>,
    /// Ekran ölçeği ve mantıksal boyut.
    pub k: f32,
    pub w: f32,
    pub h: f32,
    /// Tutamak ve bildirim gibi parçaların, mantıksal boyuta göre büyüklüğü.
    pub ui: f32,
}
impl Board {
    pub fn new() -> Board {
        Board {
            pages: vec![Page::new("none")], index: 0, selected: None, note: None, active: vec![], lasers: vec![], mouse: [-999.; 2], spot_r: 170., curtain_h: 0.,
            wheel: None, snip: None, gears: vec![], toast: None, ink: Pixmap::new(1, 1).unwrap(), dirty: vec![], next_id: 1, placed: 0, last_click: None, k: 1., w: 1., h: 1., ui: 1.,
        }
    }
    pub fn page(&self) -> &Page { &self.pages[self.index] }
    fn page_mut(&mut self) -> &mut Page { &mut self.pages[self.index] }
    pub fn find(&self, id: u64) -> Option<&Rc<Obj>> { self.page().objects.iter().find(|o| o.id == id) }
    fn selected_obj(&self) -> Option<Rc<Obj>> { self.find(self.selected?).cloned() }
    pub fn id(&mut self) -> u64 { self.next_id += 1; self.next_id }

    pub fn mark_all(&mut self) { self.dirty = vec![[0, 0, self.ink.width() as i32, self.ink.height() as i32]]; }
    /// Mantıksal kutuyu yeniden çizilecekler listesine ekler.
    pub fn mark(&mut self, b: Box4) {
        let Some(mut r) = self.pixels(b) else { return };
        // Örtüşen parçalar birleşir ki aynı yer iki kez çizilmesin.
        while let Some(i) = self.dirty.iter().position(|d| r[0] < d[2] && d[0] < r[2] && r[1] < d[3] && d[1] < r[3]) {
            let d = self.dirty.swap_remove(i);
            r = [r[0].min(d[0]), r[1].min(d[1]), r[2].max(d[2]), r[3].max(d[3])];
        }
        self.dirty.push(r);
    }
    fn pixels(&self, b: Box4) -> Option<[i32; 4]> {
        let k = self.k;
        let r = [((b[0] * k).floor() as i32).saturating_sub(1).max(0), ((b[1] * k).floor() as i32).saturating_sub(1).max(0),
            ((b[2] * k).ceil() as i32).saturating_add(1).min(self.ink.width() as i32), ((b[3] * k).ceil() as i32).saturating_add(1).min(self.ink.height() as i32)];
        (r[0] < r[2] && r[1] < r[3]).then_some(r)
    }
}

fn pixmap_box(b: [i32; 4]) -> Pixmap { Pixmap::new((b[2] - b[0]) as u32, (b[3] - b[1]) as u32).expect("boş olmayan kutu") }
fn editor_style(st: &State, note: &Note) -> (Rgb, f32, bool) {
    match note.existing.as_deref() { Some(Obj { color, size, kind: Kind::Text { bold, .. }, .. }) => (*color, *size, *bold), _ => (st.color, st.text_size, st.text_bold) }
}
fn text_box(g: &mut Gfx, text: &str, size: f32, bold: bool, at: P) -> Box4 {
    let w = text.split('\n').map(|l| g.measure(l, size, weight(bold))).fold(size / 2., f32::max);
    [at[0], at[1], at[0] + w, at[1] + text.split('\n').count() as f32 * size * LINE]
}
/// Yazının düzenlenen hâli; büyüyünce merkezi kaysa da sol üst köşesi yerinde kalır.
fn note_object(g: &mut Gfx, st: &State, note: &Note, id: u64) -> Obj {
    let (color, size, bold) = editor_style(st, note);
    let mut o = Obj::new(id, color, size, Kind::Text { text: note.edit.text.clone(), bold, at: text_box(g, &note.edit.text, size, bold, note.at) });
    if let Some(old) = &note.existing {
        o.t = old.t;
        let (want, got) = (old.to_world(note.at), o.to_world(note.at));
        o.t.x += want[0] - got[0];
        o.t.y += want[1] - got[1];
    }
    o
}

/// Bildirimin ölçeği ve yeri; büyük boyutlarda da ekrana sığar.
fn toast_box(g: &mut Gfx, text: &str, ui: f32, w: f32, h: f32) -> (f32, Box4) {
    let full = g.measure(text, 15., REGULAR) + 40.;
    let s = ui.min((w - 24.) / full).max(0.3);
    (s, rect((w - full * s) / 2., h - 72. - 46. * s, full * s, 46. * s))
}

const ACTIONS: [(&str, &str); 4] = [("copy", "Çoğalt"), ("front", "Öne getir"), ("back", "Arkaya gönder"), ("trash", "Sil")];
/// Seçim tutamakları: dört köşe ve döndürme noktası.
fn handles(o: &Obj, ui: f32) -> [P; 5] {
    let [a, b, c, d] = o.corners();
    let (mid, up) = ([(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.], [a[0] - d[0], a[1] - d[1]]);
    let len = up[0].hypot(up[1]).max(0.01);
    [a, b, c, d, [mid[0] + up[0] / len * 32. * ui, mid[1] + up[1] / len * 32. * ui]]
}
fn actions_box(o: &Obj, ui: f32, w: f32, h: f32) -> Box4 {
    let (b, bw, bh) = (o.world_box(), 180. * ui, 52. * ui);
    let x = ((b[0] + b[2]) / 2. - bw / 2.).min(w - bw - 8.).max(8.);
    let below = b[3] + 18. + bh < h;
    rect(x, if below { b[3] + 18. } else { (b[1] - 58. * ui - bh).max(8.) }, bw, bh)
}

impl App {
    // ---- Sayfa içeriği ----

    pub fn set_screen(&mut self, s: Screen) {
        let b = &mut self.board;
        let old = b.h;
        (b.k, b.w, b.h) = (s.scale, s.area[2] as f32 / s.scale, s.area[3] as f32 / s.scale);
        b.ink = Pixmap::new(s.area[2].max(1) as u32, s.area[3].max(1) as u32).expect("ekran boyutu");
        b.curtain_h = if old <= 1. { b.h * 0.6 } else { b.curtain_h.min(b.h - 30.) };
        b.active.clear();
        self.redraw_all();
    }
    pub fn redraw_all(&mut self) {
        let all = [0., 0., self.board.w, self.board.h];
        self.redraw_ink(all);
        self.board.mark_all();
    }
    fn redraw_ink(&mut self, area: Box4) {
        self.board.mark(area);
        let Some(r) = self.board.pixels(area) else { return };
        let b = &mut self.board;
        // Bantlar hâlinde: tam ekran yenilemede bile geçici bellek küçük kalır.
        let mut y = r[1];
        while y < r[3] {
            let band = [r[0], y, r[2], (y + 256).min(r[3])];
            let mut tile = pixmap_box(band);
            let seen = [band[0] as f32 / b.k, band[1] as f32 / b.k, band[2] as f32 / b.k, band[3] as f32 / b.k];
            let editing = b.note.as_ref().and_then(|n| n.existing.as_ref()).map(|o| o.id);
            for o in b.pages[b.index].objects.iter().filter(|o| !o.is_media() && Some(o.id) != editing && overlaps(o.world_box(), seen)) {
                draw_object(&mut self.g, &mut tile.as_mut(), view(b.k, band[0], band[1]), o);
            }
            b.ink.draw_pixmap(band[0], band[1], tile.as_ref(), &PixmapPaint { blend_mode: BlendMode::Source, ..Default::default() }, Transform::identity(), None);
            y = band[3];
        }
    }
    /// Listeyi değiştirir ve yalnızca değişen nesnelerin yerini yeniden çizer.
    fn swap(&mut self, objects: List) -> List {
        self.mark_selection();
        let old = std::mem::replace(&mut self.board.page_mut().objects, objects);
        let (a, b): (HashSet<_>, HashSet<_>) = (old.iter().map(Rc::as_ptr).collect(), self.board.page().objects.iter().map(Rc::as_ptr).collect());
        let mut boxes: Vec<Box4> = old.iter().filter(|o| !b.contains(&Rc::as_ptr(o))).map(|o| o.world_box()).collect();
        boxes.extend(self.board.page().objects.iter().filter(|o| !a.contains(&Rc::as_ptr(o))).map(|o| o.world_box()));
        // Yalnızca sıra değiştiyse yeri kayan nesneler yenilenir.
        if boxes.is_empty() {
            boxes.extend(old.iter().zip(&self.board.page().objects).filter(|(x, y)| !Rc::ptr_eq(x, y)).map(|(x, _)| x.world_box()));
        }
        if let Some(all) = boxes.into_iter().reduce(union) { self.redraw_ink(all); }
        if self.board.selected_obj().is_none() { self.board.selected = None; }
        self.mark_selection();
        old
    }
    fn remember(&mut self, before: List) {
        let p = self.board.page_mut();
        p.undo.push(before);
        if p.undo.len() > 100 { p.undo.remove(0); }
        p.redo.clear();
    }
    /// Geri alma eski listeleri tuttuğu için nesneler yerinde değiştirilmez, yenisiyle değiştirilir.
    pub fn commit(&mut self, objects: List) {
        let old = self.swap(objects);
        self.remember(old);
    }
    /// En üste eklenen çizim, altındakiler yeniden çizilmeden hazır resme işlenir.
    fn add(&mut self, o: Obj) {
        let before = self.board.page().objects.clone();
        self.place(o);
        self.remember(before);
    }
    fn place(&mut self, o: Obj) {
        let b = &mut self.board;
        if !o.is_media() { draw_object(&mut self.g, &mut b.ink.as_mut(), view(b.k, 0, 0), &o); }
        b.mark(o.world_box());
        b.page_mut().objects.push(Rc::new(o));
    }
    pub fn travel(&mut self, back: bool) {
        self.finish_note();
        self.end_wheel();
        let p = self.board.page_mut();
        let Some(next) = (if back { &mut p.undo } else { &mut p.redo }).pop() else { return };
        let old = self.swap(next);
        let p = self.board.page_mut();
        if back { p.redo.push(old) } else { p.undo.push(old) }
    }
    pub fn clear_page(&mut self) {
        self.finish_note();
        self.end_wheel();
        if !self.board.page().objects.is_empty() { self.commit(vec![]); }
    }
    fn show_page(&mut self, index: usize) {
        self.board.selected = None;
        self.board.index = index;
        self.forget_media();
        self.redraw_all();
    }
    pub fn goto_page(&mut self, d: isize) {
        let i = self.board.index as isize + d;
        if i < 0 || i as usize >= self.board.pages.len() { return; }
        self.finish_note();
        self.end_wheel();
        self.show_page(i as usize);
    }
    pub fn add_page(&mut self) {
        self.finish_note();
        self.end_wheel();
        let bg = if self.board.page().bg == "none" { "white" } else { self.board.page().bg };
        let i = self.board.index + 1;
        self.board.pages.insert(i, Page::new(bg));
        self.show_page(i);
        if self.st.tool == Tool::Mouse { self.set_tool(self.st.last_tool); }
    }
    pub fn remove_page(&mut self) {
        if self.board.pages.len() == 1 { return; }
        self.finish_note();
        self.end_wheel();
        let i = self.board.index;
        self.board.pages.remove(i);
        self.show_page(i.min(self.board.pages.len() - 1));
    }
    pub fn set_background(&mut self, bg: &'static str) {
        self.board.page_mut().bg = bg;
        self.board.mark_all();
        // Tahta zemini seçildiyse çizim moduna geçilir; fare modunda tahta gizlenir.
        if bg != "none" && self.st.tool == Tool::Mouse { self.set_tool(self.st.last_tool); }
    }
    pub fn load_pages(&mut self, pages: Vec<Page>) {
        self.finish_note();
        self.board.wheel = None;
        self.board.pages = pages;
        self.show_page(0);
        if self.st.tool == Tool::Mouse { self.set_tool(self.st.last_tool); }
    }
    pub fn add_media(&mut self, src: Src, at: Option<Box4>) {
        self.finish_note();
        self.end_wheel();
        let (w, h) = (self.board.w, self.board.h);
        let at = match at {
            Some(at) => at,
            None => {
                let (mut mw, mut mh) = (180., 180.);
                if let Src::File(f) = &src {
                    let Some((nw, nh)) = self.media.size(&self.g, f) else { return self.toast("Görsel açılamadı") };
                    let fit = (w * 0.4 / nw).min(h * 0.5 / nh).min(1.);
                    // Küçük emoji GIF'leri tahtada seçilebilir boyuta büyütülür.
                    let s = if fit < 1. { fit } else { (120. / nw).clamp(1., 4.) };
                    (mw, mh) = (nw * s, nh * s);
                }
                // Arka arkaya eklenenler tam üst üste binmesin.
                let shift = ((self.board.placed % 6) as f32 - 2.5) * 34.;
                self.board.placed += 1;
                rect((w - mw) / 2. + shift, (h - mh) / 2. + shift, mw, mh)
            }
        };
        let id = self.board.id();
        self.mark_selection();
        self.add(Obj::new(id, [0; 3], 1., Kind::Media { src, at }));
        self.set_tool(Tool::Select);
        self.board.selected = Some(id);
        self.mark_selection();
    }
    pub fn toast(&mut self, text: &str) {
        self.mark_toast();
        self.board.toast = Some((text.into(), Instant::now() + Duration::from_millis(3200)));
        self.mark_toast();
    }
    fn mark_toast(&mut self) {
        let b = &self.board;
        if let Some((text, _)) = &b.toast { let area = toast_box(&mut self.g, text, b.ui, b.w, b.h).1; self.board.mark(area); }
    }

    // ---- Seçim ----

    pub fn mark_selection(&mut self) {
        if self.st.tool != Tool::Select { return; }
        let Some(o) = self.board.selected_obj() else { return };
        let (ui, b) = (self.board.ui, o.world_box());
        let m = 46. * ui;
        let actions = actions_box(&o, ui, self.board.w, self.board.h);
        self.board.mark([b[0] - m, b[1] - m, b[2] + m, b[3] + m]);
        self.board.mark([actions[0] - 2., actions[1] - 2., actions[2] + 2., actions[3] + 2.]);
    }
    pub fn select(&mut self, id: Option<u64>) {
        self.mark_selection();
        self.board.selected = id;
        self.mark_selection();
    }
    fn begin_transform(&mut self, pointer: u32, o: &Obj, grab: Grab, p: P) {
        let c = o.center();
        let before = self.board.page().objects.clone();
        self.board.active.push((pointer, Drag::Transform { id: o.id, grab, start: p, t: o.t, center: [c[0] + o.t.x, c[1] + o.t.y], before, changed: false }));
    }
    fn replace_object(&mut self, o: Obj) {
        let id = o.id;
        let mut next = Some(Rc::new(o));
        let list = self.board.page().objects.iter().map(|x| if x.id == id { next.take().unwrap_or_else(|| x.clone()) } else { x.clone() }).collect();
        self.swap(list);
    }
    pub fn selection_action(&mut self, i: usize) {
        self.end_wheel();
        let Some(o) = self.board.selected_obj() else { return };
        let others: List = self.board.page().objects.iter().filter(|x| x.id != o.id).cloned().collect();
        match i {
            0 => {
                let mut copy = Obj { id: self.board.id(), ..(*o).clone() };
                copy.t.x += 28.;
                copy.t.y += 28.;
                self.mark_selection();
                let id = copy.id;
                self.add(copy);
                self.select(Some(id));
            }
            1 => self.commit(others.into_iter().chain([o]).collect()),
            2 => self.commit([o].into_iter().chain(others).collect()),
            _ => self.commit(others),
        }
    }
    fn action_at(&self, p: P) -> Option<usize> {
        let o = self.board.selected_obj()?;
        let b = actions_box(&o, self.board.ui, self.board.w, self.board.h);
        contains(b, p).then(|| (((p[0] - b[0]) / (b[2] - b[0]) * 4.) as usize).min(3))
    }

    // ---- Yazı ----

    fn mark_note(&mut self) {
        let Some(note) = &self.board.note else { return };
        let o = note_object(&mut self.g, &self.st, note, 0);
        let (b, m) = (o.world_box(), 14. + o.size * 0.4 * o.t.s);
        self.board.mark([b[0] - m, b[1] - m, b[2] + m, b[3] + m]);
    }
    fn begin_note(&mut self, p: P, existing: Option<Rc<Obj>>, touch: bool) {
        self.finish_note();
        let (text, at) = match existing.as_deref() {
            Some(Obj { kind: Kind::Text { text, at, .. }, .. }) => (text.clone(), [at[0], at[1]]),
            _ => (String::new(), [p[0], p[1] - self.st.text_size * 0.6]),
        };
        let area = existing.as_ref().map(|o| o.world_box());
        self.board.note = Some(Note { edit: Edit::new(&text, true), existing, at, selecting: false });
        if let Some(b) = area { self.redraw_ink(b); }
        self.mark_note();
        if touch { show_keyboard(); }
    }
    pub fn finish_note(&mut self) {
        self.mark_note();
        let Some(mut note) = self.board.note.take() else { return };
        note.edit.text.truncate(note.edit.text.trim_end().len());
        let empty = note.edit.text.is_empty();
        let Some(old) = note.existing.clone() else {
            if !empty { let id = self.board.id(); let o = note_object(&mut self.g, &self.st, &note, id); self.add(o); }
            return;
        };
        let same = matches!(&old.kind, Kind::Text { text, .. } if *text == note.edit.text);
        if self.board.find(old.id).is_none() || same { return self.redraw_ink(old.world_box()); }
        let next = (!empty).then(|| Rc::new(note_object(&mut self.g, &self.st, &note, old.id)));
        let list = self.board.page().objects.iter().filter_map(|o| if o.id == old.id { next.clone() } else { Some(o.clone()) }).collect();
        self.commit(list);
    }
    /// Noktanın yazıdaki karşılığı; yazının dışındaysa None.
    fn caret_at(&mut self, p: P) -> Option<usize> {
        let note = self.board.note.as_ref()?;
        let o = note_object(&mut self.g, &self.st, note, 0);
        let (q, b, bold) = (o.to_local(p), o.local_box(), editor_style(&self.st, note).2);
        if q[0] < b[0] - 12. || q[0] > b[2] + o.size || q[1] < b[1] - 8. || q[1] > b[3] + 8. { return None; }
        let row = ((q[1] - b[1]) / (o.size * LINE)).max(0.) as usize;
        let text = &note.edit.text;
        let start = text.split('\n').take(row).map(|l| l.len() + 1).sum::<usize>().min(text.len());
        let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let g = &mut self.g;
        note.edit.stops(start, end).into_iter().min_by_key(|i| ((g.measure(&text[start..*i], o.size, weight(bold)) - (q[0] - b[0])).abs() * 8.) as i64)
    }
    pub fn edit_note(&mut self, f: impl FnOnce(&mut Edit) -> Outcome) -> Outcome {
        self.mark_note();
        let out = self.board.note.as_mut().map_or(Outcome::None, |n| f(&mut n.edit));
        self.mark_note();
        out
    }
    /// Renk veya boyut değişince yazılmakta olan yazı da değişir.
    pub fn restyle(&mut self, f: impl FnOnce(&mut State)) {
        self.mark_note();
        f(&mut self.st);
        self.mark_note();
    }

    // ---- Cetvel, gönye, iletki, pergel ----

    fn mark_gear(&mut self, gear: Gear) {
        if let Some(it) = self.board.gears.iter().find(|x| x.gear == gear) { let b = it.area(self.board.ui); self.board.mark(b); }
    }
    /// Pergelin ucu seçili rengi ve kalınlığı gösterir.
    pub fn mark_compass(&mut self) { self.mark_gear(Gear::Compass); }
    pub fn toggle_gear(&mut self, gear: Gear) {
        self.mark_gear(gear);
        let b = &mut self.board;
        if let Some(i) = b.gears.iter().position(|x| x.gear == gear) { b.gears.remove(i); return; }
        // Birlikte açılanlar tam üst üste binmesin.
        let shift = b.gears.len() as f32 * 36.;
        let mut it = Instrument::new(gear, [b.w / 2. - shift, b.h / 2. + shift], b.ui, b.w, b.h);
        it.keep_inside(b.ui, b.w, b.h);
        b.gears.push(it);
        self.mark_gear(gear);
        // Fare modunda tıklamalar alttaki programa gider; alet tutulamazdı.
        if self.st.tool == Tool::Mouse { self.set_tool(self.st.last_tool); }
    }
    pub fn close_gears(&mut self) { while let Some(it) = self.board.gears.last() { let gear = it.gear; self.toggle_gear(gear); } }
    /// Ekran veya arayüz boyutu değişince aletler yeni sınırlara uydurulur.
    pub fn fit_gears(&mut self) {
        let Board { gears, ui, w, h, .. } = &mut self.board;
        for it in gears { it.resize(it.size, *ui, *w, *h); it.keep_inside(*ui, *w, *h); }
        self.board.mark_all();
    }
    fn change_gear(&mut self, gear: Gear, f: impl FnOnce(&mut Instrument, f32, f32, f32)) {
        self.mark_gear(gear);
        let Board { gears, ui, w, h, .. } = &mut self.board;
        if let Some(it) = gears.iter_mut().find(|x| x.gear == gear) { f(it, *ui, *w, *h); }
        self.mark_gear(gear);
    }
    /// Basılan yerdeki aleti tutar; kalem kenarın yanındaysa izlenecek yolu döner.
    fn touch_gear(&mut self, pointer: u32, p: P) -> Result<Option<Guide>, ()> {
        let (ui, pen) = (self.board.ui, self.st.tool == Tool::Pen && self.st.pen != Pen::Laser);
        let size = self.pen_width();
        for i in (0..self.board.gears.len()).rev() {
            let it = self.board.gears[i];
            let part = match it.handle_at(p, ui) {
                Some(part) => part,
                None => {
                    if let Some(g) = it.guide(p, size, ui).filter(|g| pen && Track { gears: &self.board.gears, pen: size, ui }.fits(g.project(p))) { return Ok(Some(g)); }
                    let Some(part) = it.body_at(p, ui) else { continue };
                    part
                }
            };
            self.board.gears.remove(i);
            self.board.gears.push(it);
            self.mark_gear(it.gear);
            let drag = if part == Part::Draw { Drag::Arc { c: it.at, r: it.size, from: it.r, now: 0., lo: 0., hi: 0., color: self.st.color, size: self.st.pen_size, last: p } }
                else { Drag::Gear { part, start: p, last: p, was: it } };
            self.board.active.push((pointer, drag));
            return Err(());
        }
        Ok(None)
    }
    /// Aleti tutan diğer parmaklar da yeni yerden devam eder.
    fn sync_gear(&mut self, free: &Instrument) {
        for (_, d) in &mut self.board.active {
            if let Drag::Gear { part, was, .. } = d { if was.gear == free.gear { was.at = free.at; if *part == Part::Move { was.r = free.r; } } }
        }
    }
    /// `was` taşırken aletin mıknatıssız yerini tutar: kenara yapışan alet kenar boyunca kayar, çekilince ayrılır.
    fn drag_gear(&mut self, part: Part, start: P, last: P, p: P, was: &mut Instrument, lock: bool) {
        let turn = |c: P, a: P, b: P| if dist(a, c) < 4. || dist(b, c) < 4. { 0. } else { (b[1] - c[1]).atan2(b[0] - c[0]) - (a[1] - c[1]).atan2(a[0] - c[0]) };
        let others = self.board.gears.clone();
        match part {
            Part::Move => {
                // Aynı aleti ikinci parmak da tutuyorsa alet o parmağın çevresinde döner.
                let pin = self.board.active.iter().find_map(|(_, d)| match d { Drag::Gear { part: Part::Move, last, was: w, .. } if w.gear == was.gear => Some(*last), _ => None });
                match pin {
                    Some(c) => was.turn(c, turn(c, last, p)),
                    None => { was.at[0] += p[0] - last[0]; was.at[1] += p[1] - last[1]; }
                }
                was.keep_inside(self.board.ui, self.board.w, self.board.h);
                self.sync_gear(was);
                self.change_gear(was.gear, |it, ui, _, _| {
                    (it.at, it.r) = (was.at, was.r);
                    if let Some(j) = it.joined(&others, 0.12, ui) { *it = j; }
                });
            }
            Part::Rotate => {
                let free = Instrument { r: snap_angle(was.r + turn(was.at, start, p), lock), ..*was };
                self.sync_gear(&free);
                self.change_gear(was.gear, |it, ui, _, _| {
                    (it.at, it.r) = (free.at, free.r);
                    if let Some(j) = it.joined(&others, 0.03, ui).filter(|_| !lock) { *it = j; }
                });
            }
            Part::Size if was.gear == Gear::Compass => self.change_gear(was.gear, |it, ui, w, h| {
                // Kalem ucu işaretçiyle aynı miktarda kayar: hem açıklık hem yön değişir.
                let tip = was.to_world([was.size, 0.]);
                let d = [tip[0] + p[0] - start[0] - it.at[0], tip[1] + p[1] - start[1] - it.at[1]];
                it.resize(d[0].hypot(d[1]), ui, w, h);
                if d[0].hypot(d[1]) > 4. { it.r = d[1].atan2(d[0]); }
            }),
            Part::Size => self.change_gear(was.gear, |it, ui, w, h| it.resize(was.stretched(start, p), ui, w, h)),
            Part::Close | Part::Draw => {}
        }
    }

    // ---- Silgi ----

    fn erase_objects(&mut self, p: P, size: f32) {
        let keep: List = self.board.page().objects.iter().filter(|o| !o.hit(p, size / 2.)).cloned().collect();
        if keep.len() != self.board.page().objects.len() { self.swap(keep); }
    }
    fn erase_live(&mut self, from: P, to: P, size: f32) {
        let b = &mut self.board;
        let ts = view(b.k, 0, 0);
        erase_line(&mut b.ink.as_mut(), ts, size, &[from, [to[0] + 0.01, to[1]]]);
        b.mark(bounds([from, to].into_iter(), size / 2. + 1.));
    }
    fn commit_erase(&mut self, size: f32, pts: &[P], start: &List) {
        let area = bounds(pts.iter().copied(), size / 2.);
        let (mut changed, mut list) = (false, vec![]);
        let before = self.board.page().objects.clone();
        // Silgi yolu sık aralıklarla yoklanır; kutusu kesişse de değilmeyen nesneye kayıt eklenmez.
        let mut path = vec![pts[0]];
        for w in pts.windows(2) {
            let n = (dist(w[0], w[1]) / (size / 4.)).ceil().clamp(1., 256.);
            path.extend((1..=n as i32).map(|i| { let f = i as f32 / n; [w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f] }));
        }
        for o in &before {
            if o.is_media() || !overlaps(o.world_box(), area) || !path.iter().any(|p| o.hit(*p, size * 0.55 + 2.)) { list.push(o.clone()); continue; }
            changed = true;
            let mut next = (**o).clone();
            next.er.push(Erase { size: size / o.t.s, pts: pts.iter().map(|p| o.to_local(*p)).collect() });
            if !is_erased(&mut self.g, &next, self.board.w, self.board.h) { list.push(Rc::new(next)); }
        }
        // Mürekkep sürtme sırasında zaten silindi. Yalnızca silerken başka parmakla sayfa değiştiyse yeniden çizilir.
        let same = start.len() == before.len() && start.iter().zip(&before).all(|(a, b)| Rc::ptr_eq(a, b));
        if changed {
            self.mark_selection();
            self.board.page_mut().objects = list;
            if self.board.selected_obj().is_none() { self.board.selected = None; }
            self.remember(before);
        }
        if !same { self.redraw_ink(area); }
    }

    // ---- İşaretçi ----

    fn brush_point(&self, e: &Pointer, p: P, last: Option<[f32; 3]>) -> [f32; 3] {
        if self.st.pen != Pen::Brush { return [p[0], p[1], 1.]; }
        // Gerçek kalemde basınç, fare ve parmakta hız kalınlığı belirler.
        let target = match (e.pressure, last) {
            (Some(v), _) if v > 0. => 0.15 + v,
            (_, Some(l)) => (1.1 - dist(p, [l[0], l[1]]) / 45.).max(0.25),
            _ => 0.5,
        };
        [p[0], p[1], last.map_or(target, |l| l[2] + (target - l[2]) * 0.3)]
    }
    fn pen_width(&self) -> f32 { match self.st.pen { Pen::Marker => self.st.marker_size, Pen::Brush => self.st.pen_size * 1.8, _ => self.st.pen_size } }
    pub fn board_pointer(&mut self, e: Pointer) {
        let k = self.board.k;
        let p = [e.at[0] / k, e.at[1] / k];
        self.move_mouse(p);
        if self.board.snip.is_some() { return self.snip_pointer(e.phase, p); }
        match e.phase {
            Phase::Down(button) => self.board_down(&e, button, p),
            Phase::Move => self.board_move(&e, p),
            Phase::Up => self.board_up(e.id, p),
        }
    }
    fn board_down(&mut self, e: &Pointer, button: Button, p: P) {
        if button == Button::Middle || self.board.active.iter().any(|a| a.0 == e.id) { return; }
        self.end_wheel();
        self.panel.focus = false;
        if self.st.tool != Tool::Mouse { self.host.focus(Win::Overlay); }
        let guide = if button == Button::Left && self.st.tool != Tool::Mouse { match self.touch_gear(e.id, p) { Ok(g) => g, Err(()) => return } } else { None };
        if self.st.tool == Tool::Text && button == Button::Left {
            if let Some(at) = self.caret_at(p) {
                self.edit_note(|x| { x.caret = at; if !e.shift { x.anchor = at; } Outcome::None });
                if let Some(n) = &mut self.board.note { n.selecting = true; }
                self.board.active.push((e.id, Drag::Select));
                return;
            }
        }
        let had_note = self.board.note.is_some();
        self.finish_note();
        // Sağ tuş ve kalemin silgi ucu, araç değiştirmeden siler.
        let tool = if matches!(button, Button::Right | Button::Eraser) { Tool::Eraser } else { self.st.tool };
        let double = self.board.last_click.is_some_and(|(t, q)| t.elapsed() < Duration::from_millis(450) && dist(p, q) < 12.);
        self.board.last_click = (!double).then(|| (Instant::now(), p));
        let drag = match tool {
            Tool::Mouse => return,
            Tool::Pen if self.st.pen == Pen::Laser => {
                let id = self.board.id();
                self.board.lasers.push(Laser { id, color: self.st.color, pts: vec![(p, Instant::now())], held: true });
                Drag::Laser(id)
            }
            Tool::Pen => {
                let (size, raw, p) = (self.pen_width(), p, guide.map_or(p, |g| g.project(p)));
                let pts = vec![self.brush_point(e, p, None)];
                self.board.mark(bounds([p].into_iter(), size + 2.));
                Drag::Stroke { pen: self.st.pen, color: self.st.color, size, pts, parts: vec![], guide, raw }
            }
            Tool::Eraser => {
                let (objects, size, before) = (self.st.erase_objects, self.st.eraser_size, self.board.page().objects.clone());
                if objects { self.erase_objects(p, size) } else { self.erase_live(p, p, size) }
                Drag::Erase { objects, size, pts: vec![p], before }
            }
            Tool::Shape => Drag::Shape { a: p, b: p, look: ShapeLook { kind: self.st.shape, color: self.st.color, size: self.st.shape_size, fill: self.st.fill, dash: self.st.dash } },
            Tool::Text => {
                let hit = self.board.page().objects.iter().rfind(|o| matches!(o.kind, Kind::Text { .. }) && o.hit(p, 6.)).cloned();
                if hit.is_some() || !had_note { self.begin_note(p, hit, e.touch); }
                return;
            }
            Tool::Select => return self.select_down(e.id, p, double, e.touch),
        };
        self.board.active.push((e.id, drag));
    }
    fn select_down(&mut self, pointer: u32, p: P, double: bool, touch: bool) {
        if let Some(i) = self.action_at(p) { self.board.active.push((pointer, Drag::Action(i))); return; }
        let objects = &self.board.page().objects;
        // Çizimler görsellerin üstünde durduğu için önce onlara bakılır.
        let hit = objects.iter().rfind(|o| !o.is_media() && o.hit(p, 6.)).or_else(|| objects.iter().rfind(|o| o.is_media() && o.hit(p, 6.))).cloned();
        if let Some(o) = self.board.selected_obj() {
            let ui = self.board.ui;
            let h = handles(&o, ui);
            let near = |q: &P| dist(*q, p) < 22. * ui;
            if near(&h[4]) { return self.begin_transform(pointer, &o, Grab::Rotate, p); }
            if h[..4].iter().any(near) { return self.begin_transform(pointer, &o, Grab::Scale, p); }
            if double && matches!(o.kind, Kind::Text { .. }) && contains(o.local_box(), o.to_local(p)) {
                self.set_tool(Tool::Text);
                return self.begin_note(p, Some(o), touch);
            }
            // Kutunun içindeki boşluktan da tutulur; başka nesneye basıldıysa o seçilir.
            if contains(o.local_box(), o.to_local(p)) && hit.as_ref().is_none_or(|x| x.id == o.id) { return self.begin_transform(pointer, &o, Grab::Move, p); }
        }
        self.select(hit.as_ref().map(|o| o.id));
        if let Some(o) = hit { self.begin_transform(pointer, &o, Grab::Move, p); }
    }
    fn board_move(&mut self, e: &Pointer, p: P) {
        let Some(i) = self.board.active.iter().position(|a| a.0 == e.id) else { return };
        // Sürükleme geçici olarak listeden çıkarılır ki işlenirken uygulamanın kalanı kullanılabilsin.
        let (id, mut drag) = self.board.active.swap_remove(i);
        match &mut drag {
            Drag::Stroke { size, pts, parts, guide, raw, .. } => if dist(p, *raw) >= 1.5 {
                let last = *pts.last().unwrap();
                let z = self.brush_point(e, p, Some([raw[0], raw[1], last[2]]))[2];
                let (m, mut from) = (*size * 0.6 + 2., pts.len().saturating_sub(3));
                let gears = self.board.gears.clone();
                if gears.is_empty() { *guide = None; pts.push([p[0], p[1], z]); } else {
                    let (track, mut at) = (Track { gears: &gears, pen: *size, ui: self.board.ui }, [last[0], last[1]]);
                    let n = (dist(p, *raw) / 3.).ceil().min(1000.);
                    // Bu harekette eklenen son nokta düz gidişte yenisiyle değiştirilir; gereksiz nokta birikmez.
                    let mut fresh = false;
                    for i in 1..=n as i32 {
                        let k = i as f32 / n;
                        let s = track.step(*guide, at, [raw[0] + (p[0] - raw[0]) * k, raw[1] + (p[1] - raw[1]) * k]);
                        let same = s.guide == *guide;
                        if s.jump {
                            track.sharpen(pts, from);
                            self.board.mark(bounds(pts[from..].iter().map(|q| [q[0], q[1]]), m));
                            parts.push(std::mem::replace(pts, vec![[s.at[0], s.at[1], z]]));
                            (from, fresh) = (0, false);
                        } else if dist(s.at, at) > 0.01 {
                            let around = track.detour(at, s.at);
                            if fresh && same && around.is_empty() && !matches!(s.guide, Some(Guide::Arc { .. })) { pts.pop(); }
                            pts.extend(around.into_iter().chain([s.at]).map(|q| [q[0], q[1], z]));
                            fresh = true;
                        }
                        (*guide, at) = (s.guide, s.at);
                    }
                    track.sharpen(pts, from);
                }
                *raw = p;
                self.board.mark(bounds(pts[from..].iter().map(|q| [q[0], q[1]]), m));
            },
            Drag::Gear { part, start, last, was } => { self.drag_gear(*part, *start, *last, p, was, e.shift); *last = p; }
            Drag::Arc { c, r, from, now, lo, hi, size, last, .. } => if dist(p, *c) > 4. {
                let turn = (p[1] - c[1]).atan2(p[0] - c[0]) - (last[1] - c[1]).atan2(last[0] - c[0]);
                let next = *now + (turn + PI).rem_euclid(TAU) - PI;
                self.board.mark(bounds(arc_points(*c, *r, *from + *now, *from + next).into_iter(), *size + 2.));
                (*now, *last) = (next, p);
                // Tam turdan sonrası aynı çemberin üstünden geçer.
                *hi = hi.max(next).min(*lo + TAU);
                *lo = lo.min(next).max(*hi - TAU);
                let angle = *from + next;
                self.change_gear(Gear::Compass, |it, _, _, _| it.r = angle);
            },
            Drag::Laser(id) => if let Some(l) = self.board.lasers.iter_mut().find(|l| l.id == *id) { l.pts.push((p, Instant::now())); },
            Drag::Erase { objects, size, pts, .. } => {
                let last = *pts.last().unwrap();
                if *objects {
                    let steps = (dist(p, last) / 8.).ceil().clamp(1., 512.) as i32;
                    for i in 1..=steps { let f = i as f32 / steps as f32; self.erase_objects([last[0] + (p[0] - last[0]) * f, last[1] + (p[1] - last[1]) * f], *size); }
                } else if dist(p, last) < 1. { self.board.active.push((id, drag)); return; } else { self.erase_live(last, p, *size); }
                pts.push(p);
            }
            Drag::Shape { a, b, look } => {
                self.mark_shape(*a, *b, look);
                *b = if e.shift { constrain(look.kind, *a, p) } else { p };
                self.mark_shape(*a, *b, look);
            }
            Drag::Transform { id, grab, start, t, center, changed, .. } => if let Some(o) = self.board.find(*id).cloned() {
                let mut n = *t;
                match grab {
                    Grab::Move => { n.x += p[0] - start[0]; n.y += p[1] - start[1]; }
                    Grab::Rotate => {
                        let r = (p[1] - center[1]).atan2(p[0] - center[0]) + std::f32::consts::FRAC_PI_2;
                        let step = std::f32::consts::PI / 12.;
                        let snap = (r / step).round() * step;
                        n.r = if e.shift || (r - snap).abs() < 0.04 { snap } else { r };
                    }
                    Grab::Scale => n.s = (t.s * dist(p, *center) / dist(*start, *center).max(1.)).clamp(0.05, 40.),
                }
                if n != o.t { self.replace_object(Obj { t: n, ..(*o).clone() }); *changed = true; }
            },
            Drag::Select => if let Some(at) = self.caret_at(p) { self.edit_note(|x| { x.caret = at; Outcome::None }); },
            Drag::Action(_) => {}
        }
        self.board.active.push((id, drag));
    }
    fn board_up(&mut self, pointer: u32, p: P) {
        let Some(i) = self.board.active.iter().position(|a| a.0 == pointer) else { return };
        match self.board.active.swap_remove(i).1 {
            Drag::Stroke { pen, color, size, pts, mut parts, .. } => {
                parts.push(pts);
                // Alete takılıp kalmış tek noktalık kırıntılar çizilmez.
                if parts.len() > 1 { parts.retain(|p| p.len() > 1); }
                let before = self.board.page().objects.clone();
                for pts in parts { let id = self.board.id(); self.place(Obj::new(id, color, size, Kind::Stroke { pen, pts })); }
                self.remember(before);
            }
            Drag::Gear { part: Part::Close, was, .. } => {
                if self.board.gears.iter().any(|it| it.gear == was.gear && it.handle_at(p, self.board.ui) == Some(Part::Close)) { self.toggle_gear(was.gear); }
            }
            Drag::Gear { .. } => {}
            Drag::Arc { c, r, from, lo, hi, color, size, .. } => if (hi - lo) * r > 3. {
                let id = self.board.id();
                let pts = arc_points(c, r, from + lo, from + hi).into_iter().map(|q| [q[0], q[1], 1.]).collect();
                self.add(Obj::new(id, color, size, Kind::Stroke { pen: Pen::Pen, pts }));
            },
            Drag::Laser(id) => if let Some(l) = self.board.lasers.iter_mut().find(|l| l.id == id) { l.held = false; },
            Drag::Erase { objects: true, before, .. } => if before.len() != self.board.page().objects.len() { self.remember(before); },
            Drag::Erase { size, pts, before, .. } => self.commit_erase(size, &pts, &before),
            Drag::Shape { a, b, look } => {
                self.mark_shape(a, b, &look);
                if dist(a, b) > 4. {
                    let id = self.board.id();
                    self.add(Obj::new(id, look.color, look.size, Kind::Shape { kind: look.kind, a, b, fill: look.fill, dash: look.dash }));
                }
            }
            Drag::Transform { before, changed, .. } => if changed { self.remember(before); },
            Drag::Select => if let Some(n) = &mut self.board.note { n.selecting = false; },
            Drag::Action(i) => if self.action_at(p) == Some(i) { self.selection_action(i); },
        }
    }
    fn mark_shape(&mut self, a: P, b: P, look: &ShapeLook) {
        let size = look.size;
        self.board.mark(bounds(shape_lines(look.kind, a, b, size).iter().flat_map(|l| l.p.iter().copied()), size / 2. + 2.));
    }
    /// Araç değişirken veya pencere gizlenirken yarım kalan hareketler bitirilir.
    pub fn end_drags(&mut self) {
        while let Some((id, _)) = self.board.active.first() { let id = *id; self.board_up(id, [-1e6; 2]); }
    }
    pub fn move_mouse(&mut self, p: P) {
        let old = self.board.mouse;
        if old == p { return; }
        self.board.mouse = p;
        let ring = if self.st.tool == Tool::Eraser { self.st.eraser_size / 2. + 3. } else { 0. };
        let r = if self.st.spot { self.board.spot_r + 2. } else { ring };
        if r > 0. { for q in [old, p] { self.board.mark([q[0] - r, q[1] - r, q[0] + r, q[1] + r]); } }
    }
    pub fn board_wheel(&mut self, delta: f32) {
        let f = 1.08f32.powf(delta);
        if self.st.spot {
            let (m, r) = (self.board.mouse, self.board.spot_r);
            self.board.spot_r = (r * f).clamp(50., 600.);
            let r = r.max(self.board.spot_r) + 2.;
            return self.board.mark([m[0] - r, m[1] - r, m[0] + r, m[1] + r]);
        }
        if self.st.tool != Tool::Select || !self.board.active.is_empty() { return; }
        let Some(o) = self.board.selected_obj() else { return };
        // Art arda tekerlek adımları tek geri alma adımı sayılır.
        let before = self.board.wheel.take().map_or_else(|| self.board.page().objects.clone(), |w| w.1);
        self.board.wheel = Some((Instant::now() + Duration::from_millis(350), before));
        let t = Place { s: (o.t.s * f).clamp(0.05, 40.), ..o.t };
        self.replace_object(Obj { t, ..(*o).clone() });
    }
    pub fn end_wheel(&mut self) { if let Some((_, before)) = self.board.wheel.take() { self.remember(before); } }

    // ---- Ekrandan kesme ----

    fn snip_pointer(&mut self, phase: Phase, p: P) {
        let Some(s) = &mut self.board.snip else { return };
        match phase {
            Phase::Down(_) => { s.from = Some(p); s.to = p; }
            Phase::Move => if s.from.is_some() { s.to = p; } else { return },
            Phase::Up => if let Some(from) = s.from {
                let (r, k) = (bounds([from, p].into_iter(), 0.), self.board.k);
                let r = [r[0].max(0.), r[1].max(0.), r[2].min(self.board.w), r[3].min(self.board.h)];
                let s = self.board.snip.take().unwrap();
                if r[2] - r[0] > 8. && r[3] - r[1] > 8. {
                    let cut = IntRect::from_ltrb((r[0] * k) as i32, (r[1] * k) as i32, ((r[2] * k) as i32).min(s.pic.width() as i32), ((r[3] * k) as i32).min(s.pic.height() as i32));
                    if let Some(png) = cut.and_then(|c| s.pic.clone_rect(c)).and_then(|c| c.encode_png().ok()) { self.add_bytes(&png, Some(r)); }
                }
                self.update_input();
            },
        }
        self.board.mark_all();
    }
    pub fn cancel_snip(&mut self) -> bool {
        let was = self.board.snip.take().is_some();
        if was { self.board.mark_all(); self.update_input(); }
        was
    }
    pub fn start_snip(&mut self, pic: Pixmap) {
        self.finish_note();
        self.board.snip = Some(Snip { pic, from: None, to: [0.; 2] });
        self.board.mark_all();
        self.update_input();
    }

    // ---- Zaman ----

    /// Hareketli her şeyi ilerletir; bir sonraki uyanma zamanını döner.
    pub fn board_tick(&mut self, now: Instant) -> Option<Duration> {
        let mut wait: Option<Duration> = None;
        let mut soon = |d: Duration| wait = Some(wait.map_or(d, |w: Duration| w.min(d)));
        if !self.board.lasers.is_empty() {
            // Süresi dolan noktalar atılmadan önce işaretlenir; yoksa hızlı çizilen kuyruk ekranda kalır.
            let boxes: Vec<Box4> = self.board.lasers.iter().filter(|l| !l.pts.is_empty()).map(|l| bounds(l.pts.iter().map(|p| p.0), 60.)).collect();
            for b in boxes { self.board.mark(b); }
            for l in &mut self.board.lasers { l.pts.retain(|p| now.saturating_duration_since(p.1).as_secs_f32() < LASER_LIFE); }
            self.board.lasers.retain(|l| l.held || !l.pts.is_empty());
            if self.board.lasers.iter().any(|l| !l.pts.is_empty()) { soon(Duration::from_millis(16)); } else { self.board.mark_all(); }
        }
        if let Some((_, until)) = &self.board.toast {
            if *until <= now { self.mark_toast(); self.board.toast = None; } else { soon(*until - now); }
        }
        if let Some((until, _)) = &self.board.wheel { if *until <= now { self.end_wheel(); } else { soon(*until - now); } }
        if !self.away() {
            let page = self.board.page().objects.clone();
            let files = page.iter().filter_map(|o| match &o.kind { Kind::Media { src: Src::File(f), .. } => Some(f.as_str()), _ => None });
            let (changed, next) = self.media.advance(&self.g, media::Place::Board, files);
            for o in &page {
                if let Kind::Media { src: Src::File(f), .. } = &o.kind { if changed.contains(&f.as_str()) { let b = o.world_box(); self.board.mark(b); } }
            }
            if let Some(n) = next { soon(n); }
        }
        wait
    }
    /// Fare modunda tahta kenara çekilir ki masaüstü kullanılabilsin; masaüstü üstündeki çizimler kalır.
    pub fn away(&self) -> bool { self.st.tool == Tool::Mouse && self.board.page().bg != "none" }

    // ---- Görüntüyü birleştirme ----

    pub fn flush_board(&mut self) {
        if self.board.dirty.is_empty() { return; }
        for r in std::mem::take(&mut self.board.dirty) {
            let mut y = r[1];
            while y < r[3] {
                let band = [r[0], y, r[2], (y + 256).min(r[3])];
                let pic = self.compose(band);
                self.host.present(Win::Overlay, band[0], band[1], &pic);
                y = band[3];
            }
        }
        self.host.flush(Win::Overlay);
    }
    pub fn compose(&mut self, r: [i32; 4]) -> Pixmap {
        let away = self.away();
        let App { board: b, g, media, st, .. } = self;
        let (mut tile, ts, plain) = (pixmap_box(r), view(b.k, r[0], r[1]), PixmapPaint::default());
        let pm = &mut tile.as_mut();
        if let Some(s) = &b.snip { draw_snip(g, pm, ts, r, s, b.w, b.h); return tile; }
        if !away {
            draw_background(pm, ts, b.page().bg, b.w, b.h);
            let seen = [r[0] as f32 / b.k, r[1] as f32 / b.k, r[2] as f32 / b.k, r[3] as f32 / b.k];
            for o in b.page().objects.iter().filter(|o| overlaps(o.world_box(), seen)) {
                if let Kind::Media { src, at } = &o.kind { media.draw(g, pm, object_ts(o, ts), src, *at); }
            }
            pm.draw_pixmap(-r[0], -r[1], b.ink.as_ref(), &plain, Transform::identity(), None);
            for (_, d) in &b.active {
                match d {
                    Drag::Stroke { pen, color, size, pts, parts, .. } => for p in parts.iter().chain([pts]) { draw_stroke(pm, ts, *pen, *color, *size, p); },
                    Drag::Arc { c, r, from, lo, hi, color, size, .. } => {
                        let pts: Vec<_> = arc_points(*c, *r, from + lo, from + hi).into_iter().map(|q| [q[0], q[1], 1.]).collect();
                        draw_stroke(pm, ts, Pen::Pen, *color, *size, &pts);
                    }
                    Drag::Shape { a, b, look } => draw_shape(pm, ts, look.color, look.size, (look.kind, *a, *b, look.fill, look.dash)),
                    _ => {}
                }
            }
            for l in &b.lasers { draw_laser(pm, ts, l); }
            if let Some(note) = &b.note { draw_note(g, pm, ts, st, note); }
        }
        if st.tool == Tool::Select { if let Some(o) = b.selected_obj() { draw_selection(g, pm, ts, st, &o, b.ui, b.w, b.h); } }
        if !away {
            let seen = [r[0] as f32 / b.k, r[1] as f32 / b.k, r[2] as f32 / b.k, r[3] as f32 / b.k];
            for it in b.gears.iter().filter(|it| overlaps(it.area(b.ui), seen)) { instruments::draw(g, pm, ts, it, b.ui, st.color, st.pen_size); }
        }
        if st.curtain {
            fill(pm, ts, [0., 0., b.w, b.curtain_h], 0., [0x16, 0x20, 0x1f], 1.);
            fill(pm, ts, [0., b.curtain_h, b.w, b.curtain_h + 6.], 0., DARK.accent, 1.);
        }
        if st.spot {
            let mut p = PathBuilder::new();
            if let Some(r) = Rect::from_xywh(0., 0., b.w, b.h) { p.push_rect(r); }
            p.push_circle(b.mouse[0], b.mouse[1], b.spot_r);
            if let Some(p) = p.finish() { pm.fill_path(&p, &paint([5, 9, 9], 0.8), FillRule::EvenOdd, ts, None); }
        }
        if let Some((text, _)) = &b.toast {
            let th = if st.light { LIGHT } else { DARK };
            let (s, t) = toast_box(g, text, b.ui, b.w, b.h);
            fill(pm, ts, t, 14. * s, th.surface, 1.);
            frame(pm, ts, t, 14. * s, 1., th.line, 1.);
            g.text(pm, ts, text, t[0] + 20. * s, (t[1] + t[3]) / 2., 15. * s, REGULAR, th.text);
        }
        if st.tool == Tool::Eraser {
            let (m, e) = (b.mouse, st.eraser_size / 2.);
            for (grow, w, c) in [(1.5, 1.5, [0; 3]), (0., 1.5, [255; 3])] { frame(pm, ts, [m[0] - e - grow, m[1] - e - grow, m[0] + e + grow, m[1] + e + grow], e + grow, w, c, 0.9); }
        }
        tile
    }
    /// Sayfanın tamamını PDF için çizer; masaüstü üstündeki çizimler beyaz zemine konur.
    pub fn page_image(&mut self, i: usize) -> Pixmap {
        let App { board: b, g, media, .. } = self;
        let mut pic = Pixmap::new(b.w.max(1.) as u32, b.h.max(1.) as u32).expect("ekran boyutu");
        let (pm, ts, page) = (&mut pic.as_mut(), Transform::identity(), &b.pages[i]);
        draw_background(pm, ts, if page.bg == "none" { "white" } else { page.bg }, b.w, b.h);
        for o in &page.objects { if let Kind::Media { src, at } = &o.kind { media.draw(g, pm, object_ts(o, ts), src, *at); } }
        for o in &page.objects { draw_object(g, pm, ts, o); }
        pic
    }
    pub fn board_cursor(&mut self) {
        let c = if self.board.snip.is_some() { Cursor::Cross } else { tool_cursor(self.st.tool) };
        self.host.cursor(Win::Overlay, c);
    }
    pub fn forget_media(&mut self) {
        let App { board, media, st, .. } = self;
        forget_unused(board, media, st);
    }
}
fn forget_unused(board: &Board, media: &mut Media, st: &State) {
    let used: HashSet<&str> = board.page().objects.iter().filter_map(|o| match &o.kind { Kind::Media { src: Src::File(f), .. } => Some(f.as_str()), _ => None }).collect();
    let showing = st.panel == Panel::Sticker;
    media.forget(|src| used.contains(src) || showing);
}

fn draw_laser(pm: &mut PixmapMut, ts: Transform, l: &Laser) {
    let now = Instant::now();
    for (width, color, opacity) in [(16., l.color, 0.25), (7., l.color, 0.85), (2.5, [255; 3], 1.)] {
        // Her katman ayrı çizilip tek seferde saydamlaştırılır; yoksa parçaların ek yerleri belli olur.
        let Some(mut layer) = Pixmap::new(pm.width(), pm.height()) else { return };
        for w in l.pts.windows(2) {
            let fade = 1. - now.saturating_duration_since(w[1].1).as_secs_f32() / LASER_LIFE;
            let mut p = PathBuilder::new();
            p.move_to(w[0].0[0], w[0].0[1]);
            p.line_to(w[1].0[0] + 0.01, w[1].0[1]);
            if let Some(p) = p.finish().filter(|_| fade > 0.) { layer.stroke_path(&p, &paint(color, 1.), &round_stroke(width * fade.sqrt()), ts, None); }
        }
        pm.draw_pixmap(0, 0, layer.as_ref(), &PixmapPaint { opacity, ..Default::default() }, Transform::identity(), None);
    }
}
fn draw_note(g: &mut Gfx, pm: &mut PixmapMut, ts: Transform, st: &State, note: &Note) {
    let o = note_object(g, st, note, 0);
    let (b, local, e) = (o.local_box(), object_ts(&o, ts), &note.edit);
    let (bold, row) = (weight(editor_style(st, note).2), o.size * LINE);
    let mut at = 0;
    let (from, to) = e.selection();
    for (i, line) in e.text.split('\n').enumerate() {
        let y = b[1] + i as f32 * row;
        let mut x_of = |p: usize| b[0] + g.measure(&line[..p.clamp(at, at + line.len()) - at], o.size, bold);
        if from < to && to >= at && from <= at + line.len() { let (a, z) = (x_of(from), x_of(to)); fill(pm, local, [a, y, z.max(a + 3.), y + row], 0., DARK.accent, 0.35); }
        if e.caret >= at && e.caret <= at + line.len() { let x = x_of(e.caret); fill(pm, local, [x, y + row * 0.12, x + 2. / o.t.s.max(0.3), y + row * 0.9], 0., DARK.accent, 1.); }
        at += line.len() + 1;
    }
    draw_object(g, pm, ts, &o);
    if let Some(p) = round_rect([b[0] - 6., b[1] - 6., b[2] + 10., b[3] + 6.], 4.) {
        pm.stroke_path(&p, &paint(DARK.accent, 1.), &Stroke { width: 2. / o.t.s, dash: StrokeDash::new(vec![7. / o.t.s, 5. / o.t.s], 0.), ..Default::default() }, local, None);
    }
}
fn draw_selection(g: &mut Gfx, pm: &mut PixmapMut, ts: Transform, st: &State, o: &Obj, s: f32, w: f32, h: f32) {
    let th = if st.light { LIGHT } else { DARK };
    let hs = handles(o, s);
    let mut p = PathBuilder::new();
    p.move_to(hs[0][0], hs[0][1]);
    for q in &hs[1..4] { p.line_to(q[0], q[1]); }
    p.close();
    p.move_to((hs[0][0] + hs[1][0]) / 2., (hs[0][1] + hs[1][1]) / 2.);
    p.line_to(hs[4][0], hs[4][1]);
    if let Some(p) = p.finish() {
        for (width, c, a) in [(4., [0; 3], 0.35), (2., DARK.accent, 1.)] { pm.stroke_path(&p, &paint(c, a), &round_stroke(width), ts, None); }
    }
    for (i, q) in hs.iter().enumerate() {
        let (out, inside) = if i == 4 { ([255; 3], DARK.accent) } else { ([0x14, 0xa7, 0x7c], [255; 3]) };
        for (r, c) in [(9. * s, out), (6. * s, inside)] { fill(pm, ts, rect(q[0] - r, q[1] - r, 2. * r, 2. * r), r, c, 1.); }
    }
    let b = actions_box(o, s, w, h);
    fill(pm, ts, b, 14. * s, th.surface, 1.);
    frame(pm, ts, b, 14. * s, 1., th.line, 1.);
    for (i, (icon, _)) in ACTIONS.iter().enumerate() {
        let at = [b[0] + (b[2] - b[0]) * (i as f32 + 0.5) / 4., (b[1] + b[3]) / 2.];
        g.stamp_icon(pm, ts, icon, at, 20. * s, if i == 3 { th.danger } else { th.text });
    }
}
fn draw_snip(g: &mut Gfx, pm: &mut PixmapMut, ts: Transform, r: [i32; 4], s: &Snip, w: f32, h: f32) {
    pm.draw_pixmap(-r[0], -r[1], s.pic.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let b = s.from.map_or([-9.; 4], |f| bounds([f, s.to].into_iter(), 0.));
    let mut p = PathBuilder::new();
    if let Some(r) = Rect::from_xywh(0., 0., w, h) { p.push_rect(r); }
    if let Some(hole) = Rect::from_ltrb(b[0], b[1], b[2], b[3]) { p.push_rect(hole); }
    if let Some(p) = p.finish() { pm.fill_path(&p, &paint([5, 9, 9], 0.5), FillRule::EvenOdd, ts, None); }
    if s.from.is_some() { frame(pm, ts, b, 0., 2., DARK.accent, 1.); }
    let text = "Kesmek istediğin alanı seç. Vazgeçmek için Esc.";
    let tw = g.measure(text, 15., REGULAR) + 36.;
    let t = rect((w - tw) / 2., 24., tw, 42.);
    fill(pm, ts, t, 12., DARK.surface, 1.);
    g.text(pm, ts, text, t[0] + 18., 45., 15., REGULAR, DARK.text);
}
