// SPDX-License-Identifier: GPL-3.0-or-later
//! Uygulamanın tamamını sahte bir ekranla çalıştıran testler.
//! FATIHX_GORUNTU bir klasörü gösteriyorsa ekran görüntüleri oraya yazılır.
use crate::{app::*, geometry::*, platform::*, state::*};
use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::Arc};
use tiny_skia::*;

const W: i32 = 1280;
const H: i32 = 760;
struct Layer { area: Area, shown: bool, pic: Pixmap }
#[derive(Default)]
struct Fake { layers: Vec<Layer>, pass: bool, task: bool }
struct FakeHost(Rc<RefCell<Fake>>);
impl Host for FakeHost {
    fn screens(&self) -> Vec<Screen> { vec![Screen { area: [0, 0, W, H], work: [0, 0, W, H - 40], scale: 1. }] }
    fn place(&mut self, win: Win, area: Area) {
        let l = &mut self.0.borrow_mut().layers[win as usize];
        if l.area[2..] != area[2..] { l.pic = Pixmap::new(area[2] as u32, area[3] as u32).unwrap(); }
        l.area = area;
    }
    fn show(&mut self, win: Win, on: bool) { self.0.borrow_mut().layers[win as usize].shown = on; }
    fn present(&mut self, win: Win, x: i32, y: i32, pic: &Pixmap) {
        let l = &mut self.0.borrow_mut().layers[win as usize];
        l.pic.draw_pixmap(x, y, pic.as_ref(), &PixmapPaint { blend_mode: BlendMode::Source, ..Default::default() }, Transform::identity(), None);
    }
    fn flush(&mut self, _: Win) {}
    #[cfg(not(windows))]
    fn expose(&mut self, _: Win, _: Area) {}
    fn pass_through(&mut self, on: bool) { self.0.borrow_mut().pass = on; }
    fn focus(&mut self, _: Win) {}
    fn taskbar(&mut self, on: bool) { self.0.borrow_mut().task = on; }
    fn cursor(&mut self, _: Win, _: Cursor) {}
    fn mouse(&self) -> [f32; 2] { [400., 300.] }
    fn capture(&mut self, a: Area) -> Result<Pixmap, String> {
        let mut p = Pixmap::new(a[2] as u32, a[3] as u32).unwrap();
        p.fill(Color::from_rgba8(90, 130, 170, 255));
        Ok(p)
    }
}

struct Rig { app: App, fake: Rc<RefCell<Fake>>, dir: PathBuf }
impl Drop for Rig { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }
impl Rig {
    fn new(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("fatihx-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let fake = Rc::new(RefCell::new(Fake::default()));
        fake.borrow_mut().layers = WINS.iter().map(|_| Layer { area: [0; 4], shown: false, pic: Pixmap::new(1, 1).unwrap() }).collect();
        let mut app = App::new(Box::new(FakeHost(fake.clone())), Arc::new(|| {}), dir.clone());
        app.tick();
        Rig { app, fake, dir }
    }
    fn pointer(&mut self, win: Win, phase: Phase, at: P) {
        let (area, k) = self.app.area_of(win).unwrap();
        // Çubuk ve panelde konumlar %100 boyuttaki birimlerle verilir.
        let at = if win == Win::Overlay { at } else { at.map(|v| v * k) };
        let screen = [at[0] + area[0] as f32, at[1] + area[1] as f32];
        self.app.event(Event::Pointer(Pointer { win, id: 0, phase, at, screen, touch: false, pressure: None, shift: false }));
    }
    fn drag(&mut self, pts: &[P]) {
        self.pointer(Win::Overlay, Phase::Down(Button::Left), pts[0]);
        for p in pts { self.pointer(Win::Overlay, Phase::Move, *p); }
        self.pointer(Win::Overlay, Phase::Up, *pts.last().unwrap());
        self.app.tick();
    }
    fn click(&mut self, win: Win, at: P) {
        self.pointer(win, Phase::Down(Button::Left), at);
        self.pointer(win, Phase::Up, at);
        self.app.tick();
    }
    fn key(&mut self, key: Key, ctrl: bool) { self.app.event(Event::Key { key, ctrl, shift: false, alt: false }); self.app.tick(); }
    fn count(&self) -> usize { self.app.board.page().objects.len() }
    fn alpha(&self, x: u32, y: u32) -> u8 { self.fake.borrow().layers[0].pic.pixel(x, y).unwrap().alpha() }
    fn shot(&mut self, name: &str) {
        self.app.tick();
        let Some(dir) = std::env::var_os("FATIHX_GORUNTU") else { return };
        let mut all = Pixmap::new(W as u32, H as u32).unwrap();
        all.fill(Color::from_rgba8(70, 110, 150, 255));
        for l in self.fake.borrow().layers.iter().filter(|l| l.shown) { all.draw_pixmap(l.area[0], l.area[1], l.pic.as_ref(), &PixmapPaint::default(), Transform::identity(), None); }
        std::fs::write(PathBuf::from(dir).join(format!("{name}.png")), all.encode_png().unwrap()).unwrap();
    }
    /// Parça parça güncellenen ekran, baştan çizilenle aynı olmalı.
    fn same_as_fresh(&mut self) {
        self.app.tick();
        let live = self.fake.borrow().layers[0].pic.clone();
        self.app.redraw_all();
        self.app.tick();
        let fresh = self.fake.borrow().layers[0].pic.clone();
        let worst = live.data().iter().zip(fresh.data()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 40, "fark {worst}");
    }
}

#[test] fn cizim_silme_geri_alma() {
    let mut r = Rig::new("cizim");
    assert!(r.fake.borrow().pass, "fare modunda tıklamalar geçer");
    r.click(Win::Bar, [30., 27. + 44. + 20.]);
    assert!(r.app.st.tool == Tool::Pen && !r.fake.borrow().pass);
    r.drag(&[[100., 100.], [300., 100.], [500., 100.]]);
    assert!(r.count() == 1 && r.alpha(300, 100) == 255);
    r.same_as_fresh();
    r.key(Key::Char('z'), true);
    assert!(r.count() == 0 && r.alpha(300, 100) == 0);
    r.key(Key::Char('y'), true);
    r.key(Key::Char('e'), false);
    r.drag(&[[300., 60.], [300., 140.]]);
    assert!(r.alpha(300, 85) == 0 || r.count() == 1);
    assert!(r.alpha(300, 100) == 0 && r.alpha(200, 100) == 255);
    r.app.st.erase_objects = true;
    r.drag(&[[200., 60.], [200., 140.]]);
    assert_eq!(r.count(), 0);
    r.key(Key::Char('z'), true);
    assert!(r.count() == 1 && r.alpha(200, 100) == 255);
    r.same_as_fresh();
}

#[test] fn yazi_secim_ve_donusum() {
    let mut r = Rig::new("yazi");
    r.key(Key::Char('t'), false);
    r.click(Win::Overlay, [200., 200.]);
    r.app.event(Event::Text("Şişli 👍".into()));
    r.key(Key::Enter, false);
    r.app.event(Event::Text("ikinci".into()));
    r.shot("yazi-duzenleme");
    r.key(Key::Esc, false);
    assert!(matches!(&r.app.board.page().objects[0].kind, Kind::Text { text, .. } if text == "Şişli 👍\nikinci"));
    r.same_as_fresh();
    r.key(Key::Char('v'), false);
    r.click(Win::Overlay, [230., 200.]);
    assert!(r.app.board.selected.is_some());
    r.drag(&[[270., 200.], [470., 300.]]);
    let t = r.app.board.page().objects[0].t;
    assert_eq!((t.x, t.y), (200., 100.));
    r.same_as_fresh();
    r.app.event(Event::Wheel { win: Win::Overlay, at: [0.; 2], delta: 5. });
    r.app.tick();
    assert!(r.app.board.page().objects[0].t.s > 1.3);
    r.same_as_fresh();
    // Yazıya yeniden girip değiştirmek sol üst köşeyi oynatmaz.
    let corner = r.app.board.page().objects[0].corners()[0];
    r.key(Key::Char('t'), false);
    r.click(Win::Overlay, [corner[0] + 20., corner[1] + 20.]);
    r.key(Key::End, false);
    r.app.event(Event::Text(" uzun uzun eklendi".into()));
    r.key(Key::Esc, false);
    let moved = r.app.board.page().objects[0].corners()[0];
    assert!(dist(corner, moved) < 0.1, "{corner:?} {moved:?}");
    r.same_as_fresh();
}

#[test] fn kaydet_ac_ve_pdf() {
    let mut r = Rig::new("dosya");
    r.app.set_background("grid");
    r.app.add_bytes(&crate::media::tests::gif(), None);
    r.app.add_media(Src::Emoji("😀".into()), None);
    r.app.add_media(Src::File("stickers/kupa.svg".into()), None);
    r.app.add_page();
    r.key(Key::Char('s'), false);
    r.drag(&[[100., 100.], [300., 250.]]);
    assert_eq!((r.app.board.pages.len(), r.app.st.library.len()), (2, 1));
    let (file, pdf) = (r.dir.join("a.fatihx"), r.dir.join("a.pdf"));
    r.app.save_project(&file).unwrap();
    r.app.export_pdf(&pdf).unwrap();
    assert!(std::fs::read(pdf).unwrap().starts_with(b"%PDF"));
    let mut other = Rig::new("dosya2");
    other.app.open_project(&file).unwrap();
    assert_eq!((other.app.board.pages.len(), other.count(), other.app.board.page().bg), (2, 3, "grid"));
    let Kind::Media { src: Src::File(f), .. } = &other.app.board.page().objects[0].kind else { panic!() };
    assert!(other.app.media.path(f).exists());
    other.shot("acilan-calisma");
    std::fs::write(&file, b"{}").unwrap();
    assert!(other.app.open_project(&file).is_err());
}

#[test] fn paneller_ve_ayarlar() {
    let mut r = Rig::new("panel");
    r.app.set_background("grid");
    for (i, p) in [Panel::Pen, Panel::Color, Panel::Eraser, Panel::Shape, Panel::Text, Panel::Sticker, Panel::Board, Panel::Tools, Panel::Settings, Panel::AskQuit].into_iter().enumerate() {
        r.app.open_panel(p, 100.);
        r.app.tick();
        assert!(r.app.area_of(Win::Panel).is_some());
        r.shot(&format!("panel{i}-{p:?}"));
    }
    r.app.open_panel(Panel::Sticker, 250.);
    for t in [crate::panels::Tab::Emoji, crate::panels::Tab::Sticker] { r.app.show_tab(t); r.app.repaint_all(); r.shot(&format!("sekme-{t:?}")); }
    r.app.st.light = true;
    r.app.set_timer(true);
    r.app.set_curtain(true);
    r.app.set_spot(true);
    r.app.repaint_all();
    r.shot("acik-tema-perde-spot-sayac");
    // Kalınlık kaydırıcısı: panelde sürüklenince değer değişir.
    r.app.set_spot(false);
    r.app.set_curtain(false);
    r.app.st.pen_size = 5.;
    r.app.open_panel(Panel::Pen, 100.);
    r.app.tick();
    r.pointer(Win::Panel, Phase::Down(Button::Left), [60., 54. + 60. + 14. + 64. + 14. + 24. + 10.]);
    r.pointer(Win::Panel, Phase::Move, [200., 240.]);
    r.pointer(Win::Panel, Phase::Up, [200., 240.]);
    assert!(r.app.st.pen_size > 15., "{}", r.app.st.pen_size);
    r.app.save_settings();
    let saved = std::fs::read_to_string(r.dir.join("ayarlar.json")).unwrap();
    assert!(saved.contains("\"theme\":\"light\""));
}

#[test] fn surum_satiri_guncellemeyi_gosterir() {
    use crate::update::{Launch, Update};
    let mut r = Rig::new("surum");
    assert_eq!(r.app.update, Update::Unknown, "Ayarlar açılmadan denetlenmez");
    let show = |r: &mut Rig, name: &str| { r.app.open_panel(Panel::Settings, 500.); r.app.tick(); r.shot(name); };
    show(&mut r, "surum-denetleniyor");
    assert_eq!(r.app.update, Update::Checking);
    r.app.version_found(Ok(None));
    show(&mut r, "surum-guncel");
    // Saatte bir denetlenir; basınca hemen bakılır ve bulununca kendiliğinden iner.
    r.app.open_panel(Panel::Closed, 0.);
    show(&mut r, "surum-guncel");
    assert_eq!(r.app.update, Update::Current);
    let row = |r: &Rig| { let (a, k) = r.app.area_of(Win::Panel).unwrap(); [160., a[3] as f32 / k - 18. - 14. - 10. - 21.] };
    let at = row(&r);
    r.click(Win::Panel, at);
    assert_eq!(r.app.update, Update::Checking);
    let new = crate::update::tests::release("9.1.0");
    r.app.version_found(Ok(Some(new.clone())));
    assert_eq!(r.app.update, Update::Loading(new.clone()));
    show(&mut r, "surum-iniyor");
    r.app.update_ready(Err("İndirilemedi.".into()));
    assert!(matches!(r.app.update, Update::Failed(_)) && !r.app.quit);
    r.app.version_found(Ok(Some(new.clone())));
    show(&mut r, "surum-var");
    assert_eq!(r.app.update, Update::Ready(new.clone()), "basılmadan inmez");
    let at = row(&r);
    r.click(Win::Panel, at);
    assert_eq!(r.app.update, Update::Loading(new));
    // Çizim varken sormadan yeniden başlatmaz.
    r.app.set_tool(Tool::Pen);
    r.drag(&[[100., 100.], [300., 100.]]);
    let launch = Launch { program: "x".into(), args: vec![] };
    r.app.update_ready(Ok(launch.clone()));
    r.shot("surum-sor");
    assert!(!r.app.quit && r.app.st.panel == Panel::AskUpdate);
    r.click(Win::Panel, [60., 54. + 51. + 14. + 20.]);
    assert!(!r.app.quit && r.app.st.panel == Panel::Closed && r.app.after.is_none(), "Vazgeç");
    r.app.clear_page();
    r.app.version_clicked();
    assert!(r.app.quit && r.app.after == Some(launch));
}
#[test] fn lazer_kesme_ve_sekiller() {
    let mut r = Rig::new("lazer");
    r.app.set_tool(Tool::Shape);
    for (i, (kind, _)) in SHAPES.iter().enumerate() {
        r.app.st.shape = kind;
        let (x, y) = (60. + (i % 6) as f32 * 180., 60. + (i / 6) as f32 * 180.);
        r.drag(&[[x, y], [x + 130., y + 110.]]);
    }
    assert_eq!(r.count(), 18);
    r.same_as_fresh();
    r.key(Key::Char('l'), false);
    r.pointer(Win::Overlay, Phase::Down(Button::Left), [100., 600.]);
    for i in 0..20 { r.pointer(Win::Overlay, Phase::Move, [100. + i as f32 * 20., 600.]); }
    r.app.tick();
    assert!(r.alpha(300, 600) > 0);
    r.shot("sekiller-lazer");
    r.pointer(Win::Overlay, Phase::Up, [480., 600.]);
    std::thread::sleep(std::time::Duration::from_millis(950));
    r.app.tick();
    assert_eq!(r.alpha(300, 600), 0);
    r.app.run(Cmd::Snip);
    r.shot("kesme");
    r.drag(&[[200., 200.], [500., 400.]]);
    assert!(r.count() == 19 && r.app.board.snip.is_none());
    r.shot("kesilen");
}

#[test] fn cubuk_gizlenince_gorev_cubuguna_gelir() {
    let mut r = Rig::new("gizle");
    r.app.run(Cmd::HideBar);
    r.app.tick();
    assert!(r.fake.borrow().task && r.app.area_of(Win::Bar).is_none());
    // Ekran değişse de çubuk kendiliğinden dönmez.
    r.app.event(Event::Display);
    assert!(r.app.area_of(Win::Bar).is_none());
    r.app.event(Event::ShowBar);
    assert!(!r.fake.borrow().task && r.app.area_of(Win::Bar).is_some());
}

#[test] fn arayuz_boyutu_ekrana_sigar() {
    let mut r = Rig::new("boyut");
    let mut widths = vec![];
    for (i, s) in [0.1, 0.5, 1., 1.5, 2., 3., 9.].into_iter().enumerate() {
        r.app.set_scale(s);
        for p in [Panel::Settings, Panel::Sticker, Panel::Shape] {
            r.app.open_panel(p, 600.);
            r.app.tick();
            for w in [Win::Bar, Win::Panel] {
                let (a, _) = r.app.area_of(w).unwrap();
                assert!(a[0] >= 0 && a[1] >= 0 && a[0] + a[2] <= W && a[1] + a[3] <= H - 40, "{s} {w:?} {a:?}");
            }
        }
        widths.push(r.app.area_of(Win::Bar).unwrap().0[2]);
        r.shot(&format!("boyut{i}"));
    }
    assert!((r.app.st.scale - 3.).abs() < 0.01 && widths[0] == widths[1], "sınırlar 50 ve 300");
    assert!(widths.windows(2).all(|w| w[0] <= w[1]) && widths[1] < widths[2] && widths[2] < widths[4], "{widths:?}");
}

#[test] fn bozuk_ayar_dosyasi_gorselleri_silmez() {
    let mut r = Rig::new("bozuk");
    r.app.add_bytes(&crate::media::tests::gif(), None);
    r.app.save_settings();
    let file = r.dir.join("ayarlar.json");
    assert!(std::fs::read_to_string(&file).unwrap().contains("media/"));
    assert!(!std::fs::read_dir(&r.dir).unwrap().any(|f| f.unwrap().file_name().to_string_lossy().ends_with(".yeni")));
    std::fs::write(&file, b"{\"library\": [").unwrap();
    let fake = Rc::new(RefCell::new(Fake::default()));
    fake.borrow_mut().layers = WINS.iter().map(|_| Layer { area: [0; 4], shown: false, pic: Pixmap::new(1, 1).unwrap() }).collect();
    let app = App::new(Box::new(FakeHost(fake)), Arc::new(|| {}), r.dir.clone());
    assert_eq!(app.st.library, r.app.st.library);
    assert!(app.media.path(&app.st.library[0]).exists() && r.dir.join("ayarlar.json.bak").exists());
}

/// `pages`: her sayfadaki görsel adları.
fn project(r: &Rig, pages: &[Vec<String>], media: &[(String, Vec<u8>)]) -> PathBuf {
    use base64::{prelude::BASE64_STANDARD, Engine};
    let pages: Vec<_> = pages.iter().map(|p| serde_json::json!({ "bg": "white", "objects": p.iter().map(|s| serde_json::json!({ "type": "media", "src": s, "x": 0, "y": 0, "w": 5000, "h": 5000 })).collect::<Vec<_>>() })).collect();
    let media: serde_json::Map<_, _> = media.iter().map(|(n, d)| (n.clone(), BASE64_STANDARD.encode(d).into())).collect();
    let file = r.dir.join("deneme.fatihx");
    std::fs::write(&file, serde_json::json!({ "app": "FatihX", "version": 1, "pages": pages, "media": media }).to_string()).unwrap();
    file
}
#[test] fn calisma_acilirken_gorseller_bellekte_birikmez() {
    let mut r = Rig::new("birikme");
    let png = |c: u8| { let mut p = Pixmap::new(300, 300).unwrap(); p.fill(Color::from_rgba8(c, 0, 0, 255)); p.encode_png().unwrap() };
    let mut media: Vec<_> = (0..6).map(|i| (format!("media/{i}.png"), png(i))).collect();
    let mut bad = png(99);
    bad.truncate(60);
    media.push(("media/bozuk.png".into(), bad));
    let use_of = |i: &str| format!("media/{i}.png");
    let file = project(&r, &[vec![use_of("0"), use_of("bozuk")], vec![use_of("1")], vec![use_of("2")]], &media);
    r.app.open_project(&file).unwrap();
    assert_eq!(r.app.media.cached(), 0, "görseller ancak çizilince belleğe gelir");
    // Kullanılmayan üç görsel ve bozuk olan diskte de durmaz.
    assert_eq!(std::fs::read_dir(r.dir.join("media")).unwrap().count(), 3);
    r.app.tick();
    assert!(r.alpha(100, 100) == 255 && r.app.media.cached() == 2);
    r.app.export_pdf(&r.dir.join("a.pdf")).unwrap();
    assert!(r.app.media.cached() <= 2);
}
#[test] fn bellege_sigmayacak_calisma_acilmaz() {
    let mut r = Rig::new("dev");
    let svg = |i: usize| (format!("media/{i}.svg"), format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\"><!--{i}--></svg>").into_bytes());
    let media: Vec<_> = (0..=MAX_MEDIA).map(svg).collect();
    let names: Vec<_> = media.iter().map(|m| m.0.clone()).collect();
    // Her biri ekranda 16 MB tutar: sayfalara dağılınca açılır, tek sayfada açılmaz.
    let file = project(&r, &[names[..20].to_vec(), names[20..40].to_vec(), names[40..60].to_vec()], &media);
    r.app.open_project(&file).unwrap();
    assert_eq!(r.app.board.pages.len(), 3);
    let file = project(&r, &[names[..140].to_vec()], &media);
    assert!(r.app.open_project(&file).unwrap_err().contains("belleğe sığmayacak"));
    let file = project(&r, &names.chunks(50).map(<[_]>::to_vec).collect::<Vec<_>>(), &media);
    assert!(r.app.open_project(&file).unwrap_err().contains("çok fazla"));
    assert_eq!(r.app.board.pages.len(), 3, "açılamayan çalışma tahtadakini bozmaz");
}

#[test] fn gorseli_silinmis_calisma_yine_kaydedilir() {
    let mut r = Rig::new("eksik");
    r.app.add_bytes(&crate::media::tests::gif(), None);
    let lost = r.app.media.path(&r.app.st.library[0]);
    std::fs::remove_file(lost).unwrap();
    assert_eq!(r.app.save_project(&r.dir.join("a.fatihx")).unwrap(), 1);
}

#[test] fn cetvel_kalemi_yonlendirir_ve_tutulur() {
    use crate::instruments::{Gear, Instrument};
    let mut r = Rig::new("cetvel");
    r.app.toggle_gear(Gear::Ruler);
    assert!(r.app.st.tool == Tool::Pen && r.app.info().gears[0], "fare modundan çıkılır ki alet tutulabilsin");
    let gear = |r: &Rig| r.app.board.gears[0];
    let edge = gear(&r).at;
    // Titrek çizim kenar boyunca dümdüz olur.
    r.drag(&(0..40).map(|i| [edge[0] + 40. + i as f32 * 8., edge[1] - 6. - (i % 5) as f32 * 6.]).collect::<Vec<_>>());
    let Kind::Stroke { pts, .. } = &r.app.board.page().objects[0].kind else { panic!() };
    assert!(pts.len() > 20 && pts.iter().all(|p| (p[1] - (edge[1] - 2.5)).abs() < 0.01), "{pts:?}");
    r.same_as_fresh();
    // Gövdeden tutunca çizmez, taşınır.
    r.drag(&[[edge[0] + 200., edge[1] + 40.], [edge[0] + 150., edge[1] + 90.]]);
    assert_eq!((r.count(), gear(&r).at), (1, [edge[0] - 50., edge[1] + 50.]));
    r.same_as_fresh();
    // Döndürme tutamağı cetveli sıfırın çevresinde çevirir, 15 dereceye yaklaşınca kilitlenir.
    let (it, k) = (gear(&r), r.app.board.ui);
    let turn = |t: f32| Instrument { r: t.to_radians(), ..it }.to_world([it.size - 34. * k, 52. * k]);
    let path = [turn(0.), turn(-10.), turn(-29.5)];
    r.drag(&path);
    assert!((gear(&r).r.to_degrees() + 30.).abs() < 0.01 && gear(&r).at == it.at);
    r.same_as_fresh();
    r.shot("cetvel");
    // Fare modunda tutulmaz; çarpıya basınca kapanır.
    r.app.set_tool(Tool::Mouse);
    r.drag(&[turn(-20.), [400., 400.]]);
    assert!((gear(&r).r.to_degrees() + 30.).abs() < 0.01);
    r.app.set_tool(Tool::Eraser);
    let it = gear(&r);
    r.click(Win::Overlay, it.to_world([6. * k, 52. * k]));
    assert!(r.app.board.gears.is_empty() && !r.app.info().gears[0] && r.count() == 1);
    r.same_as_fresh();
}
#[test] fn kalem_cizerken_de_kenara_yapisir() {
    use crate::instruments::Gear;
    let mut r = Rig::new("kenar");
    r.app.toggle_gear(Gear::Ruler);
    let (it, ui) = (r.app.board.gears[0], r.app.board.ui);
    let (x, y, line) = (it.at[0], it.at[1], it.at[1] - 2.5);
    let pts = |r: &Rig, i: usize| { let Kind::Stroke { pts, .. } = &r.app.board.page().objects[i].kind else { panic!() }; pts.clone() };
    // Uzaktan serbest başlar, cetvele gelince kenarı izler; parmak gövdenin üstüne taşsa da içeri girmez.
    let mut path: Vec<P> = (0..20).map(|i| [x + 60. + i as f32 * 4., y - 140. + i as f32 * 7.]).collect();
    path.extend((0..40).map(|i| [x + 140. + i as f32 * 6., y + (i % 7) as f32 * 8. - 8.]));
    // Sonra uzaklaşınca yeniden serbest kalır.
    path.extend((0..20).map(|i| [x + 380. + i as f32 * 3., y - i as f32 * 8.]));
    r.drag(&path);
    let p = pts(&r, 0);
    assert!(p.iter().all(|q| q[1] <= line + 0.01) && p[0][1] < y - 130. && p.last().unwrap()[1] < y - 140.);
    assert!(p.iter().filter(|q| (q[1] - line).abs() < 0.01).count() > 30);
    r.same_as_fresh();
    // Alttan gelen çizgi alt kenarda kalır; cetvelin ucunu geçince devam eder.
    let low = y + 76. * ui + 2.5;
    r.drag(&(0..90).map(|i| [x + 300. + i as f32 * 5., low + 60. - (i as f32 * 4.).min(62.)]).collect::<Vec<_>>());
    let p = pts(&r, 1);
    assert!(p.iter().filter(|q| (q[1] - low).abs() < 0.01).count() > 20 && p.last().unwrap()[0] > x + it.size + 14. * ui + 40. * ui, "{p:?}");
    r.same_as_fresh();
    r.shot("kenar");
    // İletkinin yayına yaklaşan çizgi yayı izler.
    r.app.toggle_gear(Gear::Ruler);
    r.app.toggle_gear(Gear::Protractor);
    let it = r.app.board.gears[0];
    r.drag(&(0..60).map(|i| { let (t, d) = (-2.4 + i as f32 * 0.03, it.size + 4. + (60. - i as f32 * 5.).max(0.)); [it.at[0] + d * t.cos(), it.at[1] + d * t.sin()] }).collect::<Vec<_>>());
    let p = pts(&r, 2);
    assert!(p[p.len() - 30..].iter().all(|q| (dist([q[0], q[1]], it.at) - it.size - 2.5).abs() < 0.1));
    r.same_as_fresh();
}
#[test] fn cetvelin_obur_yanina_gecen_cizgi_iz_birakmaz() {
    use crate::instruments::Gear;
    let mut r = Rig::new("gecis");
    r.app.toggle_gear(Gear::Ruler);
    let (it, ui) = (r.app.board.gears[0], r.app.board.ui);
    let (x, y) = (it.at[0] + 200., it.at[1]);
    r.pointer(Win::Overlay, Phase::Down(Button::Left), [x, y - 100.]);
    for q in [[x, y - 50.], [x + 20., y + 30.], [x + 40., y + 150.], [x + 200., y + 160.], [x + 260., y - 120.]] { r.pointer(Win::Overlay, Phase::Move, q); r.app.tick(); }
    r.same_as_fresh();
    r.shot("gecis");
    r.pointer(Win::Overlay, Phase::Up, [x + 260., y - 120.]);
    r.same_as_fresh();
    assert_eq!(r.count(), 3);
    for o in &r.app.board.page().objects { let b = o.world_box(); assert!(b[3] <= y + 1.1 || b[1] >= y + 76. * ui - 1.1, "{b:?}"); }
    // Tek hareket tek geri alma adımıdır.
    r.key(Key::Char('z'), true);
    assert_eq!(r.count(), 0);
    r.same_as_fresh();
}
/// Rastgele duran aletlerin arasında rastgele karalama: gövdelerin altında mürekkep kalmamalı.
#[test] fn aletlerin_altina_murekkep_sizmaz() {
    use crate::instruments::{Gear, Instrument};
    let mut r = Rig::new("sizma");
    r.app.set_tool(Tool::Pen);
    let mut seed = 7u32;
    let mut next = |n: f32| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 8) as f32 / 16777216. * n };
    for round in 0..60 {
        r.app.clear_page();
        let ui = r.app.board.ui;
        r.app.st.pen_size = [2., 5., 14.][round % 3];
        let mut gears: Vec<Instrument> = vec![];
        for g in &Gear::ALL[..4] {
            let it = Instrument { r: next(6.28), ..Instrument::new(g.0, [200. + next(800.), 150. + next(450.)], ui, W as f32, H as f32) };
            // Yarısı bir öncekine yapışık durur.
            gears.push(it.joined(&gears, 4., ui).unwrap_or(it));
        }
        r.app.board.gears = gears.clone();
        let mut at = [next(W as f32), next(H as f32)];
        while gears.iter().any(|g| g.clearance(at, ui) < 12.) { at = [next(W as f32), next(H as f32)]; }
        r.pointer(Win::Overlay, Phase::Down(Button::Left), at);
        for _ in 0..40 { at = [(at[0] + next(260.) - 130.).clamp(0., W as f32), (at[1] + next(260.) - 130.).clamp(0., H as f32)]; r.pointer(Win::Overlay, Phase::Move, at); }
        r.pointer(Win::Overlay, Phase::Up, at);
        if round < 4 { r.app.redraw_all(); r.shot(&format!("sizma{round}")); }
        r.app.board.gears.clear();
        r.app.redraw_all();
        r.app.tick();
        let mut bad = vec![];
        for y in 0..H as u32 { for x in 0..W as u32 {
            if r.alpha(x, y) > 128 && gears.iter().any(|g| g.clearance([x as f32 + 0.5, y as f32 + 0.5], ui) < -2.5) { bad.push((x, y)); }
        } }
        assert!(bad.is_empty(), "{round}: {} piksel, {:?}", bad.len(), &bad[..bad.len().min(5)]);
    }
}
#[test] fn aletler_birbirine_yapisir_kayar_ve_ayrilir() {
    use crate::instruments::Gear;
    let mut r = Rig::new("yapisma");
    r.app.toggle_gear(Gear::Ruler);
    r.app.toggle_gear(Gear::Square60);
    let ruler = r.app.board.gears[0];
    r.app.board.gears[1].at = [ruler.at[0] + 100., ruler.at[1] - 60.];
    r.app.board.gears[1].r = -0.06;
    r.app.redraw_all();
    let at = |r: &Rig| { let g = r.app.board.gears.iter().find(|g| g.gear == Gear::Square60).unwrap(); (g.at, g.r) };
    let from = r.app.board.gears[1].to_world([60., -20.]);
    let go = |r: &mut Rig, dx: f32, dy: f32| { r.pointer(Win::Overlay, Phase::Move, [from[0] + dx, from[1] + dy]); r.app.tick(); at(r) };
    r.pointer(Win::Overlay, Phase::Down(Button::Left), from);
    assert!((go(&mut r, 0., 20.).1 + 0.06).abs() < 1e-4, "uzakken açısı değişmez");
    let (a, t) = go(&mut r, 0., 56.);
    assert!(t.abs() < 1e-4 && (a[1] - ruler.at[1]).abs() < 0.1, "{a:?} {t}");
    r.same_as_fresh();
    r.shot("yapisma");
    // Kenar boyunca birer piksellik adımlarla bile kayar.
    for i in 1..=80 { go(&mut r, i as f32, 56.); }
    let (b, t) = at(&r);
    assert!(t.abs() < 1e-4 && (b[1] - ruler.at[1]).abs() < 0.1 && (b[0] - a[0] - 80.).abs() < 3., "{a:?} {b:?}");
    // Yavaşça çekilince de ayrılır ve eski açısına döner.
    for i in 1..=50 { go(&mut r, 80., 56. - i as f32); }
    let (c, t) = at(&r);
    assert!((t + 0.06).abs() < 1e-4 && c[1] < ruler.at[1] - 40., "{c:?} {t}");
    go(&mut r, 80., 56.);
    r.pointer(Win::Overlay, Phase::Up, [from[0] + 80., from[1] + 56.]);
    assert!(at(&r).1.abs() < 1e-4, "bırakınca yapışık kalır");
    r.same_as_fresh();
}
#[test] fn iki_parmak_aleti_dondurur() {
    let mut r = Rig::new("parmak");
    r.app.toggle_gear(crate::instruments::Gear::Ruler);
    let it = r.app.board.gears[0];
    let (a, b) = ([it.at[0] + 100., it.at[1] + 30.], [it.at[0] + 400., it.at[1] + 30.]);
    let mut touch = |id: u32, phase: Phase, at: P| r.app.event(Event::Pointer(Pointer { win: Win::Overlay, id, phase, at, screen: at, touch: true, pressure: None, shift: false }));
    touch(1, Phase::Down(Button::Left), a);
    touch(2, Phase::Down(Button::Left), b);
    touch(2, Phase::Move, [a[0], a[1] + 300.]);
    touch(1, Phase::Up, a);
    touch(2, Phase::Up, [a[0], a[1] + 300.]);
    let now = r.app.board.gears[0];
    assert!((now.r.to_degrees() - 90.).abs() < 0.1 && dist(now.to_world([100., 30.]), a) < 0.1, "basılı parmağın altı yerinde kalır");
    r.same_as_fresh();
}
#[test] fn pergel_yay_ve_cember_cizer() {
    use crate::instruments::Gear;
    let mut r = Rig::new("pergel");
    r.app.set_background("grid");
    r.app.toggle_gear(Gear::Compass);
    let it = r.app.board.gears[0];
    let round = |from: i32, to: i32| (0..=40).map(|i| { let t = (from as f32 + (to - from) as f32 * i as f32 / 40.).to_radians(); [it.at[0] + it.size * t.cos(), it.at[1] + it.size * t.sin()] }).collect::<Vec<P>>();
    r.drag(&round(0, 90));
    let arc = |r: &Rig, i: usize| { let Kind::Stroke { pts, .. } = &r.app.board.page().objects[i].kind else { panic!() }; pts.clone() };
    let pts = arc(&r, 0);
    assert!(pts.iter().all(|p| (dist([p[0], p[1]], it.at) - it.size).abs() < 0.05) && pts.iter().all(|p| p[0] >= it.at[0] - 0.1 && p[1] >= it.at[1] - 0.1));
    r.same_as_fresh();
    // Bir turdan fazlası tek çemberdir.
    r.drag(&round(90, 500));
    let pts = arc(&r, 1);
    assert!(dist([pts[0][0], pts[0][1]], [pts[pts.len() - 1][0], pts[pts.len() - 1][1]]) < 0.1 && pts.len() <= 182, "{}", pts.len());
    r.same_as_fresh();
    r.shot("pergel");
    // Açıklık tutamağı çizmeden açar; yalnızca dokunmak iz bırakmaz.
    let (it, k) = (r.app.board.gears[0], r.app.board.ui);
    let h = it.to_world([it.size + 34. * k, 0.]);
    r.drag(&[h, it.to_world([it.size + 34. * k + 60., 0.])]);
    assert!((r.app.board.gears[0].size - it.size - 60.).abs() < 0.1 && r.count() == 2);
    let it = r.app.board.gears[0];
    r.click(Win::Overlay, it.to_world([it.size, 0.]));
    assert_eq!(r.count(), 2);
    r.same_as_fresh();
}
#[test] fn aletler_panelden_acilir_ve_boyuta_uyar() {
    use crate::instruments::{Gear, Instrument};
    let mut r = Rig::new("aletler");
    r.app.open_panel(Panel::Tools, 100.);
    r.app.tick();
    for i in 0..5 { r.click(Win::Panel, [60. + (i % 3) as f32 * 100., 248. + (i / 3) as f32 * 66.]); }
    assert_eq!(r.app.info().gears, [true; 5]);
    r.same_as_fresh();
    r.shot("aletler-panel");
    r.click(Win::Panel, [260., 314.]);
    assert!(r.app.board.gears.is_empty());
    r.app.open_panel(Panel::Closed, 0.);
    for (i, bg) in ["white", "black", "none"].into_iter().enumerate() {
        r.app.set_background(bg);
        let (ui, w, h) = (r.app.board.ui, r.app.board.w, r.app.board.h);
        r.app.board.gears = Gear::ALL.iter().zip([[420., 660.], [180., 170.], [1000., 560.], [560., 400.], [960., 260.]]).map(|(g, at)| Instrument::new(g.0, at, ui, w, h)).collect();
        r.app.redraw_all();
        r.shot(&format!("aletler{i}"));
    }
    for s in [3., 0.5] {
        r.app.set_scale(s);
        r.same_as_fresh();
        r.shot(&format!("aletler-boyut{s}"));
    }
}

/// İnternet ister. Üç sitede de arar, önizlemeleri indirir ve bir GIF'i tahtaya koyar.
#[test] #[ignore] fn gif_arama_gercek_sitelerde() {
    use crate::{panels::Tab, sites::Site};
    let wait = |r: &mut Rig, ms: u64| for _ in 0..ms / 20 { r.app.tick(); std::thread::sleep(std::time::Duration::from_millis(20)); };
    let mut r = Rig::new("gif");
    r.app.set_background("grid");
    r.app.open_panel(Panel::Sticker, 100.);
    wait(&mut r, 15000);
    r.shot("gif-konular");
    for (_, name, _) in Site::ALL {
        let site = Site::ALL.iter().find(|s| s.1 == name).unwrap().0;
        r.app.st.site = site;
        for (tab, topic) in [(Tab::Gif, "kedi"), (Tab::Sticker, "alkış"), (Tab::Gif, "")] {
            r.app.show_tab(tab);
            if topic.is_empty() { r.app.show_trending(); } else { r.app.show_topic(topic); }
            wait(&mut r, 6000);
            println!("{name} {tab:?} {topic:?}: {} {:?}", r.app.search.list.len(), r.app.search.load);
            r.shot(&format!("gif-{name}-{tab:?}-{}", topic.len()));
        }
    }
    r.app.show_topic("kedi");
    wait(&mut r, 3000);
    r.click(Win::Panel, [60., 150.]);
    r.app.import_url("https://giphy.com/gifs/f5T1Wp8NZiz3tkM6mb").unwrap();
    wait(&mut r, 8000);
    r.shot("gif-eklendi");
    assert_eq!(r.count(), 2);
}

/// İnternet ister: cargo test -- --ignored
#[test] #[ignore] fn gorsel_internetten_iner() {
    let data = download("https://raw.githubusercontent.com/Vanti-png/FatihX/main/LICENSE", 1 << 20).unwrap();
    assert!(String::from_utf8(data).unwrap().contains("GNU GENERAL PUBLIC LICENSE"));
    assert!(download("https://github.com/Vanti-png/boyle-bir-sey-yok", 1 << 20).unwrap_err().contains("404"));
    // http'den https'e, oradan başka bir sunucuya yönlendirilir.
    let data = download("http://github.com/Vanti-png/FatihX/raw/main/LICENSE", 1 << 20).unwrap();
    assert!(String::from_utf8(data).unwrap().contains("GNU GENERAL PUBLIC LICENSE"));
    // Herkese açık bu ad 127.0.0.1'e çözülür.
    assert_eq!(download("http://localtest.me/", 1 << 20).unwrap_err(), crate::sites::LOCAL);
}

/// docs/ekran.png buradan üretilir.
#[test] fn tanitim_goruntusu() {
    let mut r = Rig::new("tanitim");
    r.app.set_background("grid");
    let write = |r: &mut Rig, color: [u8; 3], size: f32, at: P, text: &str| {
        (r.app.st.color, r.app.st.text_size) = (color, size);
        r.app.set_tool(Tool::Text);
        r.click(Win::Overlay, at);
        r.app.event(Event::Text(text.into()));
        r.key(Key::Esc, false);
    };
    write(&mut r, [0x1d, 0x3f, 0xbb], 48., [100., 90.], "Pisagor teoremi");
    write(&mut r, [0xb3, 0x12, 0x2a], 44., [100., 270.], "a² + b² = c²");
    write(&mut r, [0x0b, 0x7a, 0x4b], 32., [500., 270.], "b");
    write(&mut r, [0x0b, 0x7a, 0x4b], 32., [620., 385.], "a");
    write(&mut r, [0xff, 0x7a, 0x1f], 32., [790., 215.], "c");
    r.key(Key::Char('f'), false);
    r.app.st.color = [0xff, 0xe1, 0x4a];
    r.drag(&[[100., 128.], [280., 126.], [470., 128.]]);
    r.key(Key::Char('p'), false);
    r.app.st.color = [0xb3, 0x12, 0x2a];
    r.drag(&(0..60).map(|i| [100. + i as f32 * 4.6, 315. + (i as f32 / 4.).sin() * 4.]).collect::<Vec<_>>());
    (r.app.st.color, r.app.st.shape, r.app.st.fill) = ([0x0b, 0x7a, 0x4b], "rightTriangle", true);
    r.app.set_tool(Tool::Shape);
    r.drag(&[[530., 160.], [740., 360.]]);
    (r.app.st.color, r.app.st.shape, r.app.st.fill) = ([0xff, 0x7a, 0x1f], "arrow", false);
    r.drag(&[[775., 222.], [660., 240.]]);
    r.same_as_fresh();
    for (src, x, y, s) in [("ampul", 690., 60., 110.), ("dogru", 400., 230., 80.), ("yildiz", 120., 450., 130.), ("aferin", 300., 450., 150.), ("kupa", 500., 450., 120.)] {
        r.app.add_media(Src::File(format!("stickers/{src}.svg")), Some([x, y, x + s, y + s]));
    }
    r.app.add_media(Src::Emoji("🚀".into()), Some([690., 440., 820., 570.]));
    r.app.set_tool(Tool::Pen);
    r.app.show_tab(crate::panels::Tab::Sticker);
    r.app.open_panel(Panel::Sticker, 291.);
    r.shot("ekran");
}
