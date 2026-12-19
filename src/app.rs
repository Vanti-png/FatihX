// SPDX-License-Identifier: GPL-3.0-or-later
//! Uygulamanın gövdesi: pencereler, olay yönlendirme, dosya ve pano işlemleri.
use crate::{board::*, edit::*, geometry::*, gfx::*, instruments::Gear, media::{self, sniff, Media, MAX_IMAGE}, panels::*, pdf, platform::*, search::{Search, Want}, sites, state::*, ui::*, update::{self, Launch, Release, Update}};
use base64::{prelude::BASE64_STANDARD, Engine};
use serde_json::{json, Value};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, rc::Rc, sync::mpsc::{channel, Receiver, Sender}, time::{Duration, Instant}};
use tiny_skia::Pixmap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd { Undo, Redo, Clear, Collapse, ImportFiles, Paste, Screenshot, Snip, ExportPdf, Save, Open, HideBar, Quit }

/// Panellerin sayfalar hakkında bilmesi gerekenler.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Info { pub bg: &'static str, pub page: usize, pub pages: usize, pub can_undo: bool, pub can_redo: bool, pub can_clear: bool, pub has_content: bool, pub gears: [bool; 5] }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask { Import, Pdf, Save, Open }
/// Arka plandaki işlerin sonucu.
pub enum Msg {
    Files(Ask, Option<Vec<PathBuf>>), Image(Result<Vec<u8>, String>), Gif(Result<Option<String>, String>),
    /// GIF sayfasından doğrudan alınan dosya; olmadıysa sayfa penceresi denenir.
    Page(String, Result<Vec<u8>, String>),
    Found(String, Result<Vec<sites::Found>, String>), Picture(Want, Result<Vec<u8>, String>),
    Version(Result<Option<Release>, String>), Updated(Result<Launch, String>),
}

/// Araç çubuğu, panel gibi küçük bir pencerenin durumu.
#[derive(Default)]
struct Small {
    area: Area,
    scale: f32,
    shown: bool,
    stale: bool,
    inp: Input,
    pointer: Option<u32>,
    spots: Vec<(Box4, &'static str)>,
    over: Option<usize>,
    /// Pencere sürüklenirken işaretçi ile pencere köşesi arasındaki fark.
    moving: Option<P>,
    scrolling: Option<(f32, f32)>,
}
const SMALL: [Win; 5] = [Win::Bar, Win::Panel, Win::Timer, Win::Knob, Win::Tip];
/// 32 bit programın kullanabildiği bellek sınırlıdır; büyük çalışma orada programı çökertirdi.
const MAX_PROJECT: u64 = if cfg!(target_pointer_width = "32") { 150 } else { 400 } * 1024 * 1024;

/// Bir çalışmadaki farklı görsel sayısı ve bir sayfadaki görsellerin bellekte kaplayabileceği yer.
/// Küçücük bir dosya açılınca gigabaytlarca yer tutan görseller taşıyabilir.
pub const MAX_MEDIA: usize = 2000;
const MAX_PAGE_MEDIA: u64 = if cfg!(target_pointer_width = "32") { 800 } else { 2048 } * 1024 * 1024;

/// Yeni bir dosya açar. Var olan dosyaya veya bağlantıya (symlink) dokunmaz; ad doluysa sıradaki denenir.
fn create_new(file: &Path, mut name: impl FnMut() -> String) -> std::io::Result<(std::fs::File, PathBuf)> {
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        // Yalnızca sahibinin okuyabildiği bir dosya, üzerine kaydedilince herkese açılmasın.
        if let Some(old) = std::fs::symlink_metadata(file).ok().filter(|m| m.is_file()) { open.mode(old.mode() & 0o666); }
    }
    let mut tries = 0;
    loop {
        let new = file.with_file_name(name());
        tries += 1;
        match open.open(&new) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && tries < 16 => {}
            f => return Ok((f?, new)),
        }
    }
}
/// Dosyayı önce yanına yazıp sonra yerine geçirir: elektrik kesilse de eskisi ya da yenisi sağlam kalır.
pub fn write_safely(file: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::{hash::{BuildHasher, RandomState}, io::Write};
    // Ad önceden bilinemez; ortak klasörde başkası aynı adla tuzak kuramaz.
    let (mut f, new) = create_new(file, || format!(".fatihx-{:016x}.yeni", RandomState::new().hash_one(std::process::id())))?;
    let done = f.write_all(data).and_then(|_| f.sync_all());
    drop(f);
    let done = done.and_then(|_| std::fs::rename(&new, file));
    if done.is_err() { let _ = std::fs::remove_file(&new); }
    done
}
/// %100 boyutta arayüz ölçeği: 1080 satırlık ekran esas alınır; Windows'un büyütme ayarı daha yüksekse o geçerlidir.
fn auto_scale(s: &Screen) -> f32 {
    let fit = (s.area[2].min(s.area[3]) as f32 / 1080.).clamp(0.8, 4.);
    if s.scale > 1. { fit.max(s.scale) } else { fit }
}

pub struct App {
    pub st: State,
    pub panel: PanelView,
    pub timer: Timer,
    pub search: Search,
    pub quit: bool,
    pub update: Update,
    /// Son başarılı sürüm denetimi.
    checked: Option<Instant>,
    /// Sürüme, denetim sürerken basıldı: yenisi bulununca hemen indirilir.
    eager: bool,
    /// Program kapanınca başlatılacak yeni sürüm.
    pub after: Option<Launch>,
    pub host: Box<dyn Host>,
    pub g: Gfx,
    pub media: Media,
    pub board: Board,
    pub dir: PathBuf,
    screen: Screen,
    small: HashMap<u8, Small>,
    info: Info,
    /// Dosya seçme veya GIF penceresi açık: FatihX pencereleri geçici olarak gizlidir.
    busy: bool,
    auto_gif: bool,
    /// Süren görsel indirmeleri.
    downloads: usize,
    /// Çubuk iki sütun.
    wide: bool,
    /// Çubuk gizli; görev çubuğunda FatihX düğmesi duruyor.
    parked: bool,
    /// Son basış parmakla yapıldı; yazı kutusunda ekran klavyesi açılır.
    touch: bool,
    /// Basıştan önce panelin yazı kutusu etkindi.
    refocus: bool,
    save_at: Option<Instant>,
    tip: Option<(Instant, &'static str, P)>,
    blink: bool,
    /// Paneldeki hareketli listenin bir sonraki yenilenmesi.
    list_at: Instant,
    clipboard: Option<arboard::Clipboard>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    waker: Waker,
}

impl App {
    pub fn new(host: Box<dyn Host>, waker: Waker, dir: PathBuf) -> App {
        let media_dir = dir.join("media");
        let _ = std::fs::create_dir_all(&media_dir);
        let file = dir.join("ayarlar.json");
        let saved: Option<Value> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(Value::is_object);
        let mut st = State::load(saved.as_ref().unwrap_or(&Value::Null));
        let files = || std::fs::read_dir(&media_dir).into_iter().flatten().flatten();
        if saved.is_some() {
            st.library.retain(|s| media_dir.join(&s[6..]).exists());
            // Listeden çıkarılmış görseller bir sonraki açılışta diskten de silinir.
            for f in files() { if !st.library.iter().any(|s| f.file_name() == s[6..]) { let _ = std::fs::remove_file(f.path()); } }
        } else {
            // Ayarlar okunamadıysa dosya yedeklenir, görseller silinmez ve liste klasörden yeniden kurulur.
            let _ = std::fs::copy(&file, dir.join("ayarlar.json.bak"));
            let mut all: Vec<_> = files().map(|f| (f.metadata().and_then(|m| m.modified()).ok(), format!("media/{}", f.file_name().to_string_lossy()))).filter(|f| is_media_path(&f.1)).collect();
            all.sort_by(|a, b| b.cmp(a));
            st.library = all.into_iter().map(|f| f.1).collect();
        }
        let screen = Self::screen_for(&*host, st.bar_pos);
        let (tx, rx) = channel();
        let mut app = App {
            st, panel: PanelView::default(), timer: Timer::default(), search: Search::default(), quit: false, update: Update::default(), checked: None, eager: false, after: None, host, g: Gfx::new(), media: Media::new(media_dir), board: Board::new(), dir, screen,
            small: SMALL.iter().map(|w| (*w as u8, Small::default())).collect(), info: Info::default(), busy: false, auto_gif: false, downloads: 0, wide: false, parked: false, touch: false, refocus: false, save_at: None, tip: None, blink: false, list_at: Instant::now(),
            clipboard: None, tx, rx, waker,
        };
        app.set_screen(screen);
        app.board.ui = app.ui_scale() / screen.scale;
        app.host.place(Win::Overlay, screen.area);
        app.host.cursor(Win::Knob, Cursor::UpDown);
        app.update_input();
        app.flush_board();
        app.host.show(Win::Overlay, true);
        app.layout_bar();
        app
    }
    fn screen_for(host: &dyn Host, at: Option<[i32; 2]>) -> Screen {
        let all = host.screens();
        let near = at.and_then(|[x, y]| all.iter().find(|s| x + 30 >= s.area[0] && x + 30 < s.area[0] + s.area[2] && y + 30 >= s.area[1] && y + 30 < s.area[1] + s.area[3]));
        near.or(all.first()).copied().unwrap_or(Screen { area: [0, 0, 1280, 720], work: [0, 0, 1280, 720], scale: 1. })
    }
    fn win(&mut self, w: Win) -> &mut Small { self.small.get_mut(&(w as u8)).expect("küçük pencere") }
    pub fn info(&self) -> Info {
        let p = self.board.page();
        Info {
            bg: p.bg, page: self.board.index, pages: self.board.pages.len(), can_undo: !p.undo.is_empty(), can_redo: !p.redo.is_empty(),
            can_clear: !p.objects.is_empty(), has_content: self.board.pages.iter().any(|p| !p.objects.is_empty()),
            gears: Gear::ALL.map(|g| self.board.gears.iter().any(|it| it.gear == g.0)),
        }
    }
    #[cfg(test)]
    pub fn area_of(&self, w: Win) -> Option<(Area, f32)> { if w == Win::Overlay { Some((self.screen.area, self.screen.scale)) } else { self.small.get(&(w as u8)).filter(|s| s.shown).map(|s| (s.area, s.scale)) } }

    // ---- Durum değişiklikleri ----

    pub fn settings_changed(&mut self) {
        self.save_at.get_or_insert(Instant::now() + Duration::from_millis(400));
        self.repaint_all();
        self.mark_compass();
        if self.board.note.is_some() { self.restyle(|_| {}); }
    }
    pub fn save_settings(&mut self) {
        self.save_at = None;
        let _ = write_safely(&self.dir.join("ayarlar.json"), self.st.save().to_string().as_bytes());
    }
    pub fn repaint_all(&mut self) { for s in self.small.values_mut() { s.stale = true; } }
    pub fn set_color(&mut self, c: Rgb) { self.restyle(|s| s.color = c); self.settings_changed(); }
    pub fn set_tool(&mut self, tool: Tool) {
        if tool != self.st.tool {
            self.end_drags();
            self.finish_note();
            self.end_wheel();
            self.mark_selection();
            if tool != Tool::Select { self.board.selected = None; }
            let was = std::mem::replace(&mut self.st.tool, tool);
            if tool != Tool::Mouse { self.st.last_tool = tool; }
            if was == Tool::Mouse || tool == Tool::Mouse || was == Tool::Eraser { self.board.mark_all(); }
        }
        self.update_input();
        self.settings_changed();
    }
    /// Fare modunda çizim katmanı tıklamaları geçirir; diğerlerinde klavyeyi de alır.
    pub fn update_input(&mut self) {
        let pass = self.st.tool == Tool::Mouse && self.board.snip.is_none();
        self.host.pass_through(pass);
        if !pass && !self.busy { self.host.focus(Win::Overlay); }
        self.board_cursor();
    }
    pub fn set_spot(&mut self, on: bool) { self.st.spot = on; self.board.mark_all(); self.repaint_all(); }
    pub fn set_curtain(&mut self, on: bool) { self.st.curtain = on; self.board.mark_all(); self.repaint_all(); self.layout_knob(); }
    pub fn set_timer(&mut self, on: bool) {
        if on && !self.st.timer {
            self.timer = Timer::default();
            let work = self.screen.work;
            self.place_timer([work[0] + 24, work[1] + 24]);
        }
        self.st.timer = on;
        self.repaint_all();
        if !on { self.hide(Win::Timer); }
    }
    pub fn toggle_panel(&mut self, p: Panel, y: f32) { let p = if self.st.panel == p { Panel::Closed } else { p }; self.open_panel(p, y); }
    pub fn open_panel(&mut self, p: Panel, y: f32) {
        let was = self.st.panel;
        if p != was { self.panel.scroll = 0.; self.panel.size = None; self.blur(); }
        self.st.panel = p;
        self.st.panel_y = y;
        if p == Panel::Settings && was != p { self.check_update(false); }
        self.tip = None;
        self.hide(Win::Tip);
        self.repaint_all();
        if p == Panel::Closed { self.hide(Win::Panel); self.forget_media(); }
    }
    pub fn show_tab(&mut self, tab: Tab) {
        self.panel.tab = tab;
        self.panel.scroll = 0.;
        self.blur();
        if tab != Tab::Emoji { self.run_search(); }
    }
    pub fn focus_field(&mut self, at: usize) {
        self.panel.focus = true;
        (self.panel.query.caret, self.panel.query.anchor) = (at, at);
        self.host.focus(Win::Panel);
        if self.touch { show_keyboard(); }
    }
    /// Yazı kutusundan çıkar ve klavyeyi çizim katmanına ya da alttaki programa geri verir.
    fn blur(&mut self) -> bool {
        let was = std::mem::take(&mut self.panel.focus);
        if was { self.update_input(); self.win(Win::Panel).stale = true; }
        was
    }

    // ---- Küçük pencereler ----

    fn ui_scale(&self) -> f32 { auto_scale(&self.screen) * self.st.scale }
    /// Arayüz ölçeği; pencere ekrana sığmıyorsa küçültülür.
    fn small_scale(&self, [w, h]: [f32; 2]) -> f32 {
        let work = self.screen.work;
        self.ui_scale().min((work[3] - 16) as f32 / h).min((work[2] - 16) as f32 / w).max(0.25)
    }
    pub fn set_scale(&mut self, scale: f32) {
        self.st.scale = scale.clamp(0.5, 3.);
        self.mark_selection();
        self.board.ui = self.ui_scale() / self.screen.scale;
        self.fit_gears();
        self.settings_changed();
        self.layout_bar();
        if self.win(Win::Timer).shown { let a = self.win(Win::Timer).area; self.place_timer([a[0], a[1]]); }
    }
    /// Konumu çalışma alanının içine çeker.
    fn inside(&self, [x, y]: [i32; 2], [w, h]: [i32; 2]) -> Area {
        let work = self.screen.work;
        [x.min(work[0] + work[2] - w).max(work[0]), y.min(work[1] + work[3] - h).max(work[1]), w, h]
    }
    fn place_timer(&mut self, at: [i32; 2]) {
        let k = self.small_scale([TIMER_W, TIMER_H]);
        let area = self.inside(at, [(TIMER_W * k).ceil() as i32, (TIMER_H * k).ceil() as i32]);
        self.put(Win::Timer, area, k);
    }
    fn put(&mut self, w: Win, area: Area, scale: f32) {
        let busy = self.busy;
        let s = self.win(w);
        s.stale |= s.area[2..] != area[2..] || s.scale != scale || !s.shown;
        let (moved, show) = (s.area != area || !s.shown, !s.shown);
        s.area = area;
        s.scale = scale;
        s.shown = true;
        if moved { self.host.place(w, area); }
        if show {
            // Pencere boş görünmesin diye önce çizilir.
            if w != Win::Panel { self.paint(w); }
            if !busy { self.host.show(w, true); }
        }
    }
    fn hide(&mut self, w: Win) {
        let s = self.win(w);
        if std::mem::take(&mut s.shown) { s.inp = Input::default(); s.pointer = None; s.moving = None; self.host.show(w, false); }
    }
    pub fn layout_bar(&mut self) {
        if self.parked { return; }
        let work = self.screen.work;
        // Tek sütun ekrana sığmıyorsa çubuk küçültülmek yerine iki sütuna bölünür.
        self.wide = bar_size(&self.st, false)[1] * self.ui_scale() > (work[3] - 16) as f32 && work[3] > 400;
        let size = bar_size(&self.st, self.wide);
        let k = self.small_scale(size);
        let [w, h] = size.map(|v| (v * k).ceil() as i32);
        let old = self.win(Win::Bar).area;
        // Boyut değişince sağ yarıdaki çubuk sağ kenarından tutulur.
        if let Some(p) = &mut self.st.bar_pos { if old[2] > 0 && old[2] != w && old[0] + old[2] / 2 > work[0] + work[2] / 2 { p[0] += old[2] - w; } }
        let at = self.st.bar_pos.unwrap_or([work[0] + work[2] - w - 16, work[1] + (work[3] - h) / 2]);
        let area = self.inside(at, [w, h]);
        self.put(Win::Bar, area, k);
        self.repaint_all();
    }
    fn layout_knob(&mut self) {
        if !self.st.curtain { return self.hide(Win::Knob); }
        let (k, a) = (self.small_scale([KNOB_W, KNOB_H * 4.]), self.screen.area);
        let (w, h) = ((KNOB_W * k) as i32, (KNOB_H * k) as i32);
        self.put(Win::Knob, [a[0] + (a[2] - w) / 2, a[1] + ((self.board.curtain_h + 3.) * self.screen.scale) as i32 - h / 2, w, h], k);
    }
    /// Pencereyi bir kez çalıştırır: görüntüsü, yapılacaklar ve istenen yükseklik.
    fn view(&mut self, w: Win, inp: Input) -> (Pixmap, Vec<Act>, Vec<(Box4, &'static str)>, f32) {
        let (info, tip_text) = (self.info(), self.tip.map_or("", |t| t.1));
        let App { st, panel, timer, g, media, small, blink, search, wide, update, .. } = self;
        let s = &small[&(w as u8)];
        let (lw, lh) = (s.area[2] as f32 / s.scale, s.area[3] as f32 / s.scale);
        let mut ui = Ui::new(g, if st.light { LIGHT } else { DARK }, inp, s.scale, lw - 0.01, lh - 0.01);
        let mut height = lh;
        match w {
            Win::Bar => bar(&mut ui, st, &info, *wide),
            Win::Panel => height = crate::panels::panel(&mut ui, st, &info, panel, search, media, update, lh),
            Win::Timer => crate::panels::timer(&mut ui, timer, *blink),
            Win::Knob => knob(&mut ui),
            Win::Tip => crate::panels::tip(&mut ui, tip_text, lw),
            Win::Overlay => {}
        }
        let Ui { pm, acts, spots, .. } = ui;
        (pm, acts, spots, height)
    }
    fn paint(&mut self, w: Win) {
        let inp = Input { click: false, ..self.win(w).inp };
        let (mut pic, _, mut spots, height) = self.view(w, inp);
        if w == Win::Panel {
            // Panelin boyu içeriğine göre belirlenir.
            let k = self.small_scale([PANEL_W, height]);
            let size = [(PANEL_W * k).ceil() as i32, (height * k).ceil() as i32];
            let area = self.panel_area(size);
            let s = self.win(w);
            if s.area != area || s.scale != k {
                (s.area, s.scale) = (area, k);
                self.host.place(w, area);
                (pic, _, spots, _) = self.view(w, inp);
            }
        }
        self.host.present(w, 0, 0, &pic);
        self.host.flush(w);
        let s = self.win(w);
        s.stale = false;
        s.over = s.inp.pos.and_then(|p| spots.iter().rposition(|x| contains(x.0, p)));
        s.spots = spots;
    }
    fn panel_area(&mut self, [w, h]: [i32; 2]) -> Area {
        let (bar, k, work) = (self.win(Win::Bar).area, self.win(Win::Bar).scale, self.screen.work);
        let left = bar[0] - w - 8;
        let x = if left >= work[0] { left } else { bar[0] + bar[2] + 8 };
        let y = bar[1] + ((self.st.panel_y - 30.) * k) as i32;
        self.inside([x, y], [w, h])
    }
    fn interact(&mut self, w: Win, click: bool) {
        let inp = Input { click, ..self.win(w).inp };
        let (_, acts, _, _) = self.view(w, inp);
        for a in acts { a(self); }
        self.win(w).stale = true;
    }
    fn small_pointer(&mut self, e: Pointer) {
        let (area, scale) = (self.win(e.win).area, self.win(e.win).scale.max(0.1));
        let p = [e.at[0] / scale, e.at[1] / scale];
        if self.win(e.win).pointer.is_some_and(|id| id != e.id) { return; }
        match e.phase {
            Phase::Down(button) => {
                self.tip = None;
                self.touch = e.touch;
                self.hide(Win::Tip);
                let grip = match e.win { Win::Bar => p[1] < GRIP, Win::Timer => p[1] < 44. && p[0] < 280., Win::Knob => true, _ => false };
                let s = self.win(e.win);
                s.pointer = Some(e.id);
                if grip { s.moving = Some([e.screen[0] - area[0] as f32, e.screen[1] - area[1] as f32]); return; }
                s.inp = Input { pos: Some(p), press: Some(p), click: false };
                if button != Button::Left { s.inp.press = None; }
                // Kutunun dışına basınca yazma biter; kutuya basıldıysa bırakınca yeniden başlar.
                if e.win == Win::Panel { self.refocus = std::mem::take(&mut self.panel.focus); }
                self.interact(e.win, false);
            }
            Phase::Move => {
                if let Some(from) = self.win(e.win).moving { return self.move_window(e.win, [(e.screen[0] - from[0]) as i32, (e.screen[1] - from[1]) as i32]); }
                let list = if e.win == Win::Panel { self.panel.scroll_area } else { None };
                let s = self.win(e.win);
                s.inp.pos = Some(p);
                if let Some((y, start)) = s.scrolling { s.stale = true; self.panel.scroll = start + y - p[1]; return; }
                if let Some(from) = s.inp.press {
                    // Listede parmakla kaydırma, basışı tıklama olmaktan çıkarır.
                    if list.is_some_and(|l| contains(l, from)) && (p[1] - from[1]).abs() > 8. {
                        s.inp.press = None;
                        let start = self.panel.scroll;
                        self.win(e.win).scrolling = Some((from[1], start));
                        return;
                    }
                    return self.interact(e.win, false);
                }
                let over = s.spots.iter().rposition(|x| contains(x.0, p));
                if over != s.over {
                    s.over = over;
                    s.stale = true;
                    let text = over.map_or("", |i| s.spots[i].1);
                    self.hide(Win::Tip);
                    self.tip = (!e.touch && !text.is_empty() && e.win == Win::Bar).then(|| (Instant::now() + Duration::from_millis(550), text, p));
                }
            }
            Phase::Up => {
                let s = self.win(e.win);
                s.pointer = None;
                if s.moving.take().is_some() { return self.window_moved(e.win); }
                s.scrolling = None;
                let click = s.inp.press.is_some();
                if click { s.inp.pos = Some(p); self.interact(e.win, true); }
                if std::mem::take(&mut self.refocus) && !self.panel.focus { self.update_input(); }
                let s = self.win(e.win);
                s.inp = Input { pos: (!e.touch).then_some(p), ..Default::default() };
                s.stale = true;
            }
        }
    }
    fn move_window(&mut self, w: Win, [x, y]: [i32; 2]) {
        if w == Win::Knob {
            let a = self.screen.area;
            let h = self.win(w).area[3];
            let before = self.board.curtain_h;
            self.board.curtain_h = ((y - a[1] + h / 2) as f32 / self.screen.scale - 3.).clamp(0., self.board.h - 30.);
            let (lo, hi) = (before.min(self.board.curtain_h), before.max(self.board.curtain_h));
            self.board.mark([0., lo - 1., self.board.w, hi + 7.]);
            return self.layout_knob();
        }
        let s = self.win(w);
        (s.area[0], s.area[1]) = (x, y);
        let area = s.area;
        self.host.place(w, area);
        if w == Win::Bar && self.st.panel != Panel::Closed { self.open_panel(Panel::Closed, 0.); }
    }
    fn window_moved(&mut self, w: Win) {
        if w != Win::Bar { return; }
        let a = self.win(w).area;
        self.st.bar_pos = Some([a[0], a[1]]);
        self.settings_changed();
        let s = Self::screen_for(&*self.host, self.st.bar_pos);
        if s != self.screen { self.use_screen(s); }
        self.layout_bar();
    }
    fn use_screen(&mut self, s: Screen) {
        self.screen = s;
        self.finish_note();
        self.host.place(Win::Overlay, s.area);
        self.set_screen(s);
        self.board.ui = self.ui_scale() / s.scale;
        self.fit_gears();
        self.layout_knob();
        if self.win(Win::Timer).shown { let a = self.win(Win::Timer).area; self.place_timer([a[0], a[1]]); }
    }

    // ---- Olaylar ----

    pub fn event(&mut self, e: Event) {
        match e {
            Event::Pointer(p) if p.win == Win::Overlay => self.board_pointer(p),
            Event::Pointer(p) => self.small_pointer(p),
            Event::Leave(Win::Overlay) => if self.st.tool == Tool::Eraser { self.move_mouse([-999.; 2]); },
            Event::Leave(w) => {
                let s = self.win(w);
                if s.pointer.is_none() && s.inp.pos.take().is_some() { s.over = None; s.stale = true; }
                self.tip = None;
                self.hide(Win::Tip);
            }
            Event::Wheel { win: Win::Panel, delta, .. } => { self.panel.scroll -= delta * 60.; self.win(Win::Panel).stale = true; }
            Event::Wheel { win: Win::Overlay, delta, .. } => self.board_wheel(delta),
            Event::Wheel { .. } => {}
            Event::Key { key, ctrl, shift, alt } => self.key(key, ctrl, shift, alt),
            Event::Text(t) => {
                if let Some(e) = self.panel.edit() { e.insert(&t); self.query_changed(); }
                else if self.board.note.is_some() { self.edit_note(|e| { e.insert(&t); Outcome::Changed }); }
            }
            Event::Files(files) => { let r = self.store_files(&files); self.place_all(r); }
            Event::ToggleMouse => { let t = if self.st.tool == Tool::Mouse { self.st.last_tool } else { Tool::Mouse }; self.set_tool(t); }
            Event::Clear => self.clear_page(),
            Event::Screenshot => self.run(Cmd::Screenshot),
            Event::ShowBar => self.unpark(),
            Event::Quit => self.run(Cmd::Quit),
            Event::Display => { let s = Self::screen_for(&*self.host, self.st.bar_pos); self.use_screen(s); self.layout_bar(); }
        }
    }
    fn query_changed(&mut self) {
        self.search.typed = Some(Instant::now() + Duration::from_millis(700));
        self.win(Win::Panel).stale = true;
    }
    fn unpark(&mut self) {
        if std::mem::take(&mut self.parked) { self.host.taskbar(false); }
        self.layout_bar();
    }
    fn outcome(&mut self, o: Outcome) {
        match o {
            Outcome::Copy(s) => { let _ = self.clip().map(|c| c.set_text(s)); }
            Outcome::Paste => if let Some(t) = self.clip().and_then(|c| c.get_text().ok()) { self.event(Event::Text(t)); },
            Outcome::Submit => self.submit_search(),
            Outcome::Changed if self.panel.focus => self.query_changed(),
            _ => {}
        }
    }
    fn key(&mut self, key: Key, ctrl: bool, shift: bool, alt: bool) {
        if key == Key::Esc {
            if self.cancel_snip() {}
            else if self.blur() {}
            else if self.board.note.is_some() { self.finish_note(); }
            else if self.st.spot || self.st.curtain { self.set_spot(false); self.set_curtain(false); }
            else if self.st.panel != Panel::Closed { self.open_panel(Panel::Closed, 0.); }
            else if self.board.selected.is_some() { self.select(None); }
            else { self.set_tool(Tool::Mouse); }
            return;
        }
        if let Some(e) = self.panel.edit() {
            let o = e.key(key, ctrl, shift);
            self.win(Win::Panel).stale = true;
            return self.outcome(o);
        }
        if self.board.note.is_some() { let o = self.edit_note(|e| e.key(key, ctrl, shift)); return self.outcome(o); }
        if ctrl && !alt {
            match key {
                Key::Char('z') => self.travel(!shift),
                Key::Char('y') => self.travel(false),
                Key::Char('d') => self.selection_action(0),
                Key::Char('v') => self.run(Cmd::Paste),
                Key::Char('s') => self.run(Cmd::Save),
                Key::Char('o') => self.run(Cmd::Open),
                _ => {}
            }
            return;
        }
        if alt { return; }
        let mut pen = |p: Pen| { self.st.pen = p; Tool::Pen };
        let tool = match key {
            Key::Delete | Key::Backspace => return self.selection_action(3),
            Key::PageDown => return self.goto_page(1),
            Key::PageUp => return self.goto_page(-1),
            Key::Char('p') => pen(Pen::Pen), Key::Char('b') => pen(Pen::Brush), Key::Char('f') => pen(Pen::Marker), Key::Char('l') => pen(Pen::Laser),
            Key::Char('e') => Tool::Eraser, Key::Char('s') => Tool::Shape, Key::Char('t') => Tool::Text, Key::Char('v') => Tool::Select, Key::Char('m') => Tool::Mouse,
            _ => return,
        };
        self.set_tool(tool);
    }
    pub fn run(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Undo => self.travel(true),
            Cmd::Redo => self.travel(false),
            Cmd::Clear => self.clear_page(),
            Cmd::Collapse => { self.st.collapsed = true; self.open_panel(Panel::Closed, 0.); self.layout_bar(); }
            Cmd::ImportFiles => self.ask(Ask::Import),
            Cmd::Paste => { let r = self.paste(); self.place_all(r); }
            Cmd::Screenshot => { let r = self.screenshot(); self.toast(&r.unwrap_or_else(|e| e)); }
            Cmd::Snip => { self.open_panel(Panel::Closed, 0.); match self.capture() { Ok(p) => self.start_snip(p), Err(e) => self.toast(&e) } }
            Cmd::ExportPdf => self.ask(Ask::Pdf),
            Cmd::Save => self.ask(Ask::Save),
            Cmd::Open => if self.info().has_content { self.open_panel(Panel::AskOpen, 200.); self.show_panel(); } else { self.ask_open_file(); },
            Cmd::HideBar => {
                self.open_panel(Panel::Closed, 0.);
                self.set_tool(Tool::Mouse);
                self.hide(Win::Bar);
                self.parked = true;
                self.host.taskbar(true);
                self.toast("Geri getirmek için görev çubuğundaki FatihX’e tıkla");
            }
            Cmd::Quit => {
                self.finish_note();
                if !self.info().has_content { self.quit = true; return; }
                self.unpark();
                self.open_panel(Panel::AskQuit, 200.);
                self.show_panel();
            }
        }
    }
    // ---- Güncelleme ----

    /// Ayarlar açılınca en çok saatte bir bakılır; `now` ise hemen.
    fn check_update(&mut self, now: bool) {
        let busy = matches!(self.update, Update::Checking | Update::Ready(_) | Update::Loading(_) | Update::Done(_));
        if busy || (!now && self.checked.is_some_and(|t| t.elapsed() < Duration::from_secs(3600))) { return; }
        self.update = Update::Checking;
        // Testler sahte ekranda çalışır, internete çıkmaz.
        if !cfg!(test) { self.background(|| Msg::Version(update::check())); }
    }
    /// Ayarlardaki sürüme basıldı: yeni sürüm varsa kurar, yoksa yeniden bakar.
    pub fn version_clicked(&mut self) {
        match self.update.clone() {
            Update::Ready(r) => {
                self.update = Update::Loading(r.clone());
                if update::asks_password(&r) { self.open_panel(Panel::Closed, 0.); self.finish_note(); self.set_busy(true); }
                let dir = self.dir.clone();
                if !cfg!(test) { self.background(move || Msg::Updated(update::prepare(&r, &dir))); }
            }
            Update::Done(_) => self.ask_restart(),
            Update::Loading(_) => {}
            _ => { self.eager = true; self.check_update(true); }
        }
        self.repaint_all();
    }
    /// Yeniden başlatınca çizimler gideceği için önce sorulur.
    fn ask_restart(&mut self) {
        self.finish_note();
        if !self.info().has_content { return self.restart(); }
        self.unpark();
        self.open_panel(Panel::AskUpdate, 200.);
        self.show_panel();
    }
    pub fn restart(&mut self) {
        if let Update::Done(l) = &self.update { self.after = Some(l.clone()); self.quit = true; }
    }
    pub fn version_found(&mut self, found: Result<Option<Release>, String>) {
        let eager = std::mem::take(&mut self.eager);
        if found.is_ok() { self.checked = Some(Instant::now()); }
        self.update = match found { Ok(Some(r)) => Update::Ready(r), Ok(None) => Update::Current, Err(e) => Update::Failed(e) };
        match &self.update {
            Update::Ready(_) if eager => self.version_clicked(),
            Update::Failed(e) if eager => { let e = e.clone(); self.toast(&e); }
            Update::Current if eager => self.toast("En yeni sürümü kullanıyorsun"),
            _ => {}
        }
        self.repaint_all();
    }
    pub fn update_ready(&mut self, done: Result<Launch, String>) {
        if matches!(&self.update, Update::Loading(r) if update::asks_password(r)) { self.set_busy(false); }
        match done {
            Ok(l) => { self.update = Update::Done(l); self.ask_restart(); }
            Err(e) => { self.toast(&e); self.update = Update::Failed(e); }
        }
        self.repaint_all();
    }

    fn show_panel(&mut self) {
        if self.st.panel == Panel::Closed || self.win(Win::Panel).shown { return; }
        let k = self.small_scale([PANEL_W, 700.]);
        let area = self.panel_area([(PANEL_W * k).ceil() as i32, (700. * k) as i32]);
        let busy = self.busy;
        let s = self.win(Win::Panel);
        (s.area, s.scale, s.shown) = (area, k, true);
        self.paint(Win::Panel);
        if !busy { self.host.show(Win::Panel, true); }
    }

    /// Arka plan sonuçlarını, hareketleri ve bekleyen çizimleri işler; sonraki uyanmaya kalan süreyi döner.
    pub fn tick(&mut self) -> Option<Duration> {
        while let Ok(m) = self.rx.try_recv() { self.message(m); }
        let now = Instant::now();
        let mut wait = self.board_tick(now);
        let mut soon = |d: Duration| wait = Some(wait.map_or(d, |w: Duration| w.min(d)));
        if let Some(at) = self.save_at { if at <= now { self.save_settings(); } else { soon(at - now); } }
        if let Some(d) = self.search_tick(now) { soon(d); }
        if self.st.spot && self.st.tool == Tool::Mouse {
            // Tıklamalar alttaki programa gittiği için farenin yeri sorularak izlenir.
            let (m, a) = (self.host.mouse(), self.screen);
            self.move_mouse([(m[0] - a.area[0] as f32) / a.scale, (m[1] - a.area[1] as f32) / a.scale]);
            soon(Duration::from_millis(16));
        }
        if self.st.timer {
            let before = self.timer.clock();
            if self.timer.tick(now) { beep(); }
            let blink = self.timer.left <= 0. && std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).is_ok_and(|d| d.subsec_millis() < 500);
            if before != self.timer.clock() || blink != self.blink { self.win(Win::Timer).stale = true; }
            self.blink = blink;
            if self.timer.end.is_some() || self.timer.left <= 0. { soon(Duration::from_millis(200)); }
        }
        if let Some((at, text, p)) = self.tip {
            if at > now { soon(at - now); } else if !self.win(Win::Tip).shown && self.st.panel == Panel::Closed {
                let (bar, work) = (self.win(Win::Bar).area, self.screen.work);
                let k = self.win(Win::Bar).scale;
                let (w, h) = (((self.g.measure(text, 12.5, REGULAR) + 24.) * k).ceil() as i32, (30. * k).ceil() as i32);
                let x = if bar[0] - w - 8 >= work[0] { bar[0] - w - 8 } else { bar[0] + bar[2] + 8 };
                let area = self.inside([x, bar[1] + (p[1] * k) as i32 - h / 2], [w, h]);
                self.put(Win::Tip, area, k);
            }
        }
        if self.st.panel == Panel::Sticker && self.win(Win::Panel).shown && !self.panel.playing.is_empty() {
            // Liste, eski bilgisayarı yormamak için tahtadan daha seyrek yenilenir.
            if now >= self.list_at {
                self.list_at = now + Duration::from_millis(66);
                let files = std::mem::take(&mut self.panel.playing);
                let (changed, next) = self.media.advance(&self.g, media::Place::Panel, files.iter().map(String::as_str));
                if !changed.is_empty() { self.win(Win::Panel).stale = true; }
                if let Some(n) = next { self.list_at = now + n.max(Duration::from_millis(66)); }
                self.panel.playing = files;
            }
            soon(self.list_at.saturating_duration_since(now));
        }
        let info = self.info();
        if info != self.info { self.info = info; self.repaint_all(); }
        self.show_panel();
        for w in SMALL { if self.win(w).shown && self.win(w).stale { self.paint(w); } }
        self.load_pictures();
        self.flush_board();
        wait
    }

    // ---- Dosyalar ----

    /// Dosya penceresi üstte kalsın diye FatihX pencereleri bu sırada gizlenir.
    fn set_busy(&mut self, on: bool) {
        self.busy = on;
        if !on { self.host.show(Win::Overlay, true); }
        for w in SMALL { if self.win(w).shown { self.host.show(w, !on); } }
        if on { self.host.show(Win::Overlay, false); } else { self.update_input(); }
    }
    fn ask(&mut self, what: Ask) {
        if self.busy { return; }
        self.end_drags();
        self.finish_note();
        self.open_panel(Panel::Closed, 0.);
        let project = ("FatihX çalışması", &["fatihx"] as &[&str]);
        let ask = match what {
            Ask::Import => FileAsk { title: "GIF veya görsel ekle", save_as: None, filter: ("Görseller", &["gif", "png", "jpg", "jpeg", "webp", "svg"]), many: true },
            Ask::Pdf => FileAsk { title: "PDF olarak kaydet", save_as: Some(format!("FatihX_{}.pdf", stamp())), filter: ("PDF", &["pdf"]), many: false },
            Ask::Save => FileAsk { title: "Çalışmayı kaydet", save_as: Some(format!("Ders_{}.fatihx", stamp())), filter: project, many: false },
            Ask::Open => FileAsk { title: "Çalışma aç", save_as: None, filter: project, many: false },
        };
        self.set_busy(true);
        self.background(move || Msg::Files(what, file_dialog(ask)));
    }
    pub fn ask_open_file(&mut self) { self.ask(Ask::Open); }
    pub fn background(&self, job: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, waker) = (self.tx.clone(), self.waker.clone());
        std::thread::spawn(move || { let _ = tx.send(job()); waker(); });
    }
    fn message(&mut self, m: Msg) {
        match m {
            Msg::Files(what, files) => {
                self.set_busy(false);
                let Some(files) = files.filter(|f| !f.is_empty()) else { return };
                let done = match what {
                    Ask::Import => { let r = self.store_files(&files); return self.place_all(r); }
                    Ask::Pdf => self.export_pdf(&files[0]).map(|_| "PDF kaydedildi"),
                    Ask::Save => self.save_project(&files[0]).map(|n| if n == 0 { "Çalışma kaydedildi" } else { "Çalışma kaydedildi, ama bazı görsellerin dosyası bulunamadı" }),
                    Ask::Open => self.open_project(&files[0]).map(|_| ""),
                };
                match done { Ok("") => {} Ok(s) => self.toast(s), Err(e) => self.toast(&e) }
            }
            Msg::Version(found) => self.version_found(found),
            Msg::Updated(done) => self.update_ready(done),
            Msg::Found(url, list) => self.found(url, list),
            Msg::Picture(want, data) => self.picture(want, data),
            Msg::Page(url, Err(_)) => { self.downloads -= 1; self.open_gifs(url, true); }
            Msg::Image(data) | Msg::Page(_, data) => { self.downloads -= 1; let r = data.and_then(|d| self.store(&d)).map(|s| vec![s]); self.place_all(r); }
            Msg::Gif(picked) => {
                self.set_busy(false);
                let auto = std::mem::take(&mut self.auto_gif);
                match picked {
                    Ok(Some(url)) if sites::is_gif_media(&url) => self.fetch(url, "GIF ekleniyor…"),
                    Ok(Some(_)) => self.toast("Bu GIF eklenemedi. Başka birini dene."),
                    Ok(None) => if auto { self.toast("Bu sayfada GIF bulunamadı."); },
                    Err(e) => self.toast(&e),
                }
            }
        }
    }
    fn place_all(&mut self, list: Result<Vec<String>, String>) {
        match list { Ok(l) => for s in l { self.add_media(Src::File(s), None); }, Err(e) => self.toast(&e) }
    }
    pub fn add_bytes(&mut self, data: &[u8], at: Option<Box4>) {
        match self.store(data) { Ok(s) => self.add_media(Src::File(s), at), Err(e) => self.toast(&e) }
    }
    /// Görseli içeriğinin özetiyle adlandırıp diske yazar; `opens` açılamadığını söylerse dosya geri silinir.
    fn write_image<T>(&mut self, data: &[u8], opens: impl FnOnce(&mut Media, &Gfx, &str) -> Option<T>) -> Result<(String, T), String> {
        let ext = sniff(data).filter(|_| data.len() <= MAX_IMAGE).ok_or("Bu dosya desteklenen bir görsel değil (GIF, PNG, JPG, WebP, SVG; en çok 40 MB).")?;
        let src = format!("media/{}.{ext}", &sha1_smol::Sha1::from(data).digest().to_string()[..20]);
        let file = self.media.path(&src);
        if !file.exists() { std::fs::write(file, data).map_err(|e| format!("Görsel saklanamadı: {e}"))?; }
        match opens(&mut self.media, &self.g, &src) {
            Some(t) => Ok((src, t)),
            None => { let _ = std::fs::remove_file(self.media.path(&src)); self.media.forget(|s| s != src); Err("Görsel açılamadı, dosya bozuk olabilir.".into()) }
        }
    }
    /// Görseli saklayıp panelin görsel listesine ekler.
    fn store(&mut self, data: &[u8]) -> Result<String, String> {
        let (src, _) = self.write_image(data, |m, g, src| m.size(g, src))?;
        if !self.st.library.contains(&src) { self.st.library.insert(0, src.clone()); self.settings_changed(); }
        Ok(src)
    }
    /// Açılanları döner; bazıları açılamadıysa bunu bildirir, hiçbiri açılmadıysa hata verir.
    fn store_files(&mut self, files: &[PathBuf]) -> Result<Vec<String>, String> {
        let (mut good, mut bad) = (vec![], vec![]);
        for f in files {
            let one = if std::fs::metadata(f).is_ok_and(|m| m.len() > MAX_IMAGE as u64) { Err("Görsel 40 MB sınırını aşıyor.".into()) }
                else { std::fs::read(f).map_err(|e| format!("Dosya okunamadı: {e}")).and_then(|d| self.store(&d)) };
            match one { Ok(s) => good.push(s), Err(e) => bad.push(e) }
        }
        match bad.len() {
            0 => {}
            n if good.is_empty() => return Err(if n == 1 { bad.remove(0) } else { format!("{n} dosyanın hiçbiri eklenemedi.") }),
            n => self.toast(&format!("{} görsel eklendi, {n} dosya açılamadı.", good.len())),
        }
        Ok(good)
    }
    /// Yeni indirmeye yer var mı; art arda basmalar belleği doldurmasın.
    fn may_download(&mut self, note: &str) -> bool {
        let ok = self.downloads < 3;
        self.toast(if ok { note } else { "Önce süren indirmelerin bitmesini bekle." });
        self.downloads += ok as usize;
        ok
    }
    pub fn fetch(&mut self, url: String, note: &str) {
        if !self.may_download(note) { return; }
        self.background(move || Msg::Image((|| {
            let data = download(&url, MAX_IMAGE)?;
            if sniff(&data).is_some() { return Ok(data); }
            let image = sites::preview_image(&String::from_utf8_lossy(&data), &url).ok_or("Bu bağlantıda eklenebilecek bir görsel bulunamadı.")?;
            download(&image, MAX_IMAGE)
        })()));
    }
    /// Görsel ya da görselin durduğu sayfa adresini ekler.
    pub fn import_url(&mut self, url: &str) -> Result<(), String> {
        if !sites::is_web(url) { return Err("Yalnızca http ve https bağlantıları eklenebilir.".into()); }
        if !sites::is_gif_page(url) { self.fetch(url.into(), "Görsel indiriliyor…"); return Ok(()); }
        if self.may_download("GIF ekleniyor…") {
            let url = url.to_string();
            self.background(move || {
                let image = download(&url, MAX_IMAGE).map(|page| sites::preview_image(&String::from_utf8_lossy(&page), &url).filter(|i| sites::is_gif_media(i)));
                let data = image.and_then(|i| download(&i.ok_or("Bu sayfada GIF bulunamadı.")?, MAX_IMAGE));
                Msg::Page(url, data)
            });
        }
        Ok(())
    }
    /// Son aramayı sitenin kendi sayfasında açar.
    pub fn open_site(&mut self) { let url = self.search.url.clone(); self.open_gifs(url, false); }
    fn open_gifs(&mut self, url: String, auto: bool) {
        if self.busy { return; }
        self.open_panel(Panel::Closed, 0.);
        self.set_busy(true);
        self.auto_gif = auto;
        let dir = self.dir.join("gif-tarayici");
        self.background(move || Msg::Gif(gif_window(&url, auto, &dir)));
    }
    fn clip(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clipboard.is_none() { self.clipboard = arboard::Clipboard::new().ok(); }
        self.clipboard.as_mut()
    }
    fn paste(&mut self) -> Result<Vec<String>, String> {
        // Kopyalanan GIF'ler bitmap olarak tek kareye düşer; önce özgün dosyaya veya adrese bakılır.
        let c = self.clip().ok_or("Panoya ulaşılamadı.")?;
        let files: Vec<PathBuf> = c.get().file_list().unwrap_or_default().into_iter()
            .filter(|f| f.extension().and_then(|e| e.to_str()).is_some_and(|e| ["gif", "png", "jpg", "jpeg", "webp", "svg"].contains(&e.to_ascii_lowercase().as_str()))).collect();
        if !files.is_empty() { return self.store_files(&files); }
        let c = self.clip().unwrap();
        let url = c.get().html().ok().and_then(|h| sites::first_image(&h)).or_else(|| c.get_text().ok().map(|t| t.trim().to_string()).filter(|t| sites::is_web(t)));
        if let Some(url) = url { return self.import_url(&url).map(|_| vec![]); }
        let img = c.get_image().map_err(|_| "Panoda görsel yok.")?;
        let pic = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned()).ok_or("Panodaki görsel okunamadı.")?;
        let mut png = vec![];
        pic.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
        self.store(&png).map(|s| vec![s])
    }
    fn capture(&mut self) -> Result<Pixmap, String> {
        self.finish_note();
        self.open_panel(Panel::Closed, 0.);
        self.flush_board();
        self.tip = None;
        self.hide(Win::Tip);
        let shown: Vec<Win> = [Win::Bar, Win::Knob].into_iter().filter(|w| self.win(*w).shown).collect();
        for w in &shown { self.host.show(*w, false); }
        std::thread::sleep(Duration::from_millis(180));
        let pic = self.host.capture(self.screen.area);
        for w in shown { self.host.show(w, true); }
        pic
    }
    fn screenshot(&mut self) -> Result<String, String> {
        let pic = self.capture()?;
        let dir = pictures_dir().join("FatihX");
        std::fs::create_dir_all(&dir).map_err(|e| format!("Klasör açılamadı: {e}"))?;
        let png = pic.encode_png().map_err(|e| e.to_string())?;
        std::fs::write(dir.join(format!("FatihX_{}.png", stamp())), png).map_err(|e| format!("Ekran resmi kaydedilemedi: {e}"))?;
        let img = arboard::ImageData { width: pic.width() as usize, height: pic.height() as usize, bytes: pic.data().into() };
        let copied = self.clip().is_some_and(|c| c.set_image(img).is_ok());
        Ok(format!("Ekran resmi Resimler/FatihX klasörüne kaydedildi{}", if copied { " ve panoya kopyalandı" } else { "" }))
    }
    pub fn export_pdf(&mut self, file: &Path) -> Result<(), String> {
        let mut sheets = vec![];
        for i in 0..self.board.pages.len() {
            let pic = self.page_image(i);
            // Bütün sayfaların görselleri aynı anda bellekte durmasın.
            self.forget_media();
            let rgb: Vec<u8> = pic.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
            let (mut jpeg, width, height) = (vec![], pic.width(), pic.height());
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92).encode(&rgb, width, height, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
            sheets.push(pdf::Sheet { jpeg, width, height });
        }
        write_safely(file, &pdf::build(&sheets)).map_err(|e| format!("PDF kaydedilemedi: {e}"))
    }
    /// Diskten silinmiş görseller atlanır; kaç tane olduğunu döner.
    pub fn save_project(&mut self, file: &Path) -> Result<usize, String> {
        let (mut media, mut missing) = (serde_json::Map::new(), HashSet::new());
        for o in self.board.pages.iter().flat_map(|p| &p.objects) {
            if let Kind::Media { src: Src::File(f), .. } = &o.kind {
                if f.starts_with("media/") && !media.contains_key(f) {
                    match std::fs::read(self.media.path(f)) {
                        Ok(data) => { media.insert(f.clone(), BASE64_STANDARD.encode(data).into()); }
                        Err(_) => { missing.insert(f.clone()); }
                    }
                }
            }
        }
        if media.len() > MAX_MEDIA { return Err(format!("Bir çalışmada en çok {MAX_MEDIA} farklı görsel olabilir.")); }
        let pages: Vec<Value> = self.board.pages.iter().map(|p| json!({ "bg": p.bg, "objects": p.objects.iter().map(|o| o.to_json()).collect::<Vec<_>>() })).collect();
        let text = json!({ "app": "FatihX", "version": 1, "pages": pages, "media": media }).to_string();
        if text.len() as u64 > MAX_PROJECT { return Err("Çalışma çok büyük. Birkaç GIF veya sayfa silip yeniden dene.".into()); }
        write_safely(file, text.as_bytes()).map_err(|e| format!("Çalışma kaydedilemedi: {e}"))?;
        Ok(missing.len())
    }
    pub fn open_project(&mut self, file: &Path) -> Result<(), String> {
        if std::fs::metadata(file).is_ok_and(|m| m.len() > MAX_PROJECT) { return Err("Dosya çok büyük.".into()); }
        let open = std::fs::File::open(file).map_err(|e| format!("Dosya okunamadı: {e}"))?;
        let mut project: Value = serde_json::from_reader(std::io::BufReader::with_capacity(1 << 20, open)).unwrap_or(Value::Null);
        let images = project["media"].take();
        let list = project["pages"].as_array().filter(|p| project["app"] == "FatihX" && !p.is_empty()).ok_or("Bu dosya geçerli bir FatihX çalışması değil.")?;
        // Sayfalarda kullanılmayan görseller hiç açılmaz.
        let used: HashSet<&str> = list.iter().flat_map(|p| p["objects"].as_array().into_iter().flatten()).filter_map(|o| o["src"].as_str()).collect();
        // Görsel adları dosyadaki ada değil içeriğe göre yeniden üretilir.
        let (mut renamed, mut sizes, mut broken) = (HashMap::new(), HashMap::new(), 0);
        if let Value::Object(images) = images {
            if images.keys().filter(|n| used.contains(n.as_str())).count() > MAX_MEDIA { return Err("Çalışmada çok fazla görsel var.".into()); }
            // Her görselin metni işlendikçe, açılmış hâli de denendikten hemen sonra bellekten düşer.
            for (name, data) in images.into_iter().filter(|i| used.contains(i.0.as_str())) {
                let data = data.as_str().and_then(|s| BASE64_STANDARD.decode(s).ok());
                match data.and_then(|d| self.write_image(&d, |m, g, src| m.probe(g, src)).ok()) {
                    Some((src, size)) => { sizes.insert(src.clone(), size); renamed.insert(name, src); }
                    None => broken += 1,
                }
            }
        }
        let mut pages = vec![];
        for p in list {
            let mut page = Page::new(p["bg"].as_str().and_then(crate::render::background).unwrap_or("white"));
            for o in p["objects"].as_array().into_iter().flatten() {
                let id = self.board.id();
                let Some(mut o) = Obj::from_json(id, o) else { continue };
                if let Kind::Media { src: Src::File(f), at } = &o.kind { if let Some(n) = renamed.get(f) { let (t, at) = (o.t, *at); o = Obj::new(id, [0; 3], 1., Kind::Media { src: Src::File(n.clone()), at }); o.t = t; } }
                page.objects.push(Rc::new(o));
            }
            // Sayfa açılınca içindeki bütün görseller birlikte belleğe gelir.
            let mut need: HashMap<&str, u64> = HashMap::new();
            for o in &page.objects {
                let Kind::Media { src: Src::File(f), at } = &o.kind else { continue };
                let Some(size) = sizes.get(f) else { continue };
                let size = size.unwrap_or_else(|| media::svg_side((at[2] - at[0]).max(at[3] - at[1]) * o.t.s * self.screen.scale).pow(2) as u64 * 4);
                let n = need.entry(f).or_default();
                *n = size.max(*n);
            }
            if need.values().sum::<u64>() > MAX_PAGE_MEDIA { return Err("Bu çalışmanın bir sayfasındaki görseller belleğe sığmayacak kadar büyük.".into()); }
            pages.push(page);
        }
        self.load_pages(pages);
        if broken > 0 { self.toast(&format!("Dosyadaki {broken} görsel açılamadı.")); }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fatihx-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }
    #[test] fn kaydetme_yarim_dosya_birakmaz() {
        let dir = folder("kayit");
        let file = dir.join("a.pdf");
        std::fs::write(dir.join("a.pdf.yeni"), "başkasının").unwrap();
        for text in ["bir", "iki"] { write_safely(&file, text.as_bytes()).unwrap(); assert_eq!(std::fs::read_to_string(&file).unwrap(), text); }
        // Yerine geçirme başarısız olunca yalnızca kendi geçici dosyası silinir.
        std::fs::create_dir_all(dir.join("klasor/dolu")).unwrap();
        assert!(write_safely(&dir.join("klasor"), b"x").is_err());
        assert_eq!(names(&dir), ["a.pdf", "a.pdf.yeni", "klasor"]);
        assert_eq!(std::fs::read_to_string(dir.join("a.pdf.yeni")).unwrap(), "başkasının");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn dolu_ad_atlanir() {
        let dir = folder("dolu");
        std::fs::write(dir.join("0"), "eski").unwrap();
        let mut n = -1;
        let (_, new) = create_new(&dir.join("a"), || { n += 1; n.to_string() }).unwrap();
        assert_eq!(new, dir.join("1"));
        assert_eq!(create_new(&dir.join("a"), || "0".into()).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(dir.join("0")).unwrap(), "eski");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[cfg(unix)]
    #[test] fn symlink_izlenmez() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let dir = folder("symlink");
        let (file, victim) = (dir.join("a.pdf"), dir.join("kurban"));
        std::fs::write(&victim, "önemli").unwrap();
        symlink(&victim, dir.join("a.pdf.yeni")).unwrap();
        symlink(dir.join("yok"), dir.join("bos")).unwrap();
        write_safely(&file, b"pdf").unwrap();
        for trap in ["a.pdf.yeni", "bos"] { assert!(create_new(&file, || trap.into()).is_err()); }
        assert!(!dir.join("yok").exists());
        // Hedefin kendisi bağlantıysa gösterdiği dosya değil bağlantı değişir.
        symlink(&victim, dir.join("b.pdf")).unwrap();
        write_safely(&dir.join("b.pdf"), b"pdf").unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "önemli");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        write_safely(&file, b"yeni").unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
