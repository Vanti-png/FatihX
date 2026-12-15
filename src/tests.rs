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
