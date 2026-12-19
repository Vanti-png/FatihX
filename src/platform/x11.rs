// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux katmanı. X11 ile doğrudan konuşur; Wayland oturumunda XWayland üzerinden çalışır.
//! Dosya penceresi, indirme ve ses için sistemdeki zenity, curl ve paplay gibi programlar kullanılır.
use super::{beep_wav, Area, Button, Event, FileAsk, Host, Key, Phase, Pointer, Screen, Win, WINS};
use crate::{app::App, sites::{Reply, Target}};
use std::{
    collections::HashMap, net::IpAddr, path::PathBuf, io::{Read, Write}, os::{fd::AsRawFd, unix::net::{UnixListener, UnixStream}}, path::Path, process::{Child, Command, Stdio},
    rc::Rc, time::{Duration, Instant},
};
use x11rb::{
    connection::{Connection, RequestConnection}, protocol::{randr::ConnectionExt as _, xfixes::ConnectionExt as _, xinput::{self, ConnectionExt as _}, xproto::*, Event as X}, 
    rust_connection::RustConnection, wrapper::ConnectionExt as _, CURRENT_TIME, NONE,
};
use xkeysym::Keysym;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn wayland() -> bool { std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s == "wayland") }
fn atom(c: &RustConnection, name: &str) -> Res<Atom> { Ok(c.intern_atom(false, name.as_bytes())?.reply()?.atom) }
fn cardinals(c: &RustConnection, w: Window, name: &str) -> Option<Vec<u32>> {
    c.get_property(false, w, atom(c, name).ok()?, AtomEnum::ANY, 0, 1024).ok()?.reply().ok()?.value32().map(Iterator::collect)
}

struct Surface { id: Window, buffer: Pixmap, area: Area, shown: bool, dirty: Vec<[i32; 4]> }
type Pixmap = x11rb::protocol::xproto::Pixmap;
pub struct Desktop {
    c: Rc<RustConnection>,
    root: Window,
    gc: Gcontext,
    wins: Vec<Surface>,
    /// Wayland'da klavye yalnızca yönetilen pencerelere verilir; yazı için görünmez küçük bir pencere kullanılır.
    keyboard: Option<Window>,
    before: Window,
    /// Çubuk gizliyken görev çubuğunda simge durumunda duran pencere.
    task: Window,
    cursors: [x11rb::protocol::xproto::Cursor; 5],
    passing: bool,
}

impl Desktop {
    fn new(c: Rc<RustConnection>, screen: &x11rb::protocol::xproto::Screen) -> Res<Desktop> {
        let root = screen.root;
        let visual = screen.allowed_depths.iter().filter(|d| d.depth == 32).flat_map(|d| &d.visuals).find(|v| v.class == VisualClass::TRUE_COLOR).ok_or("32 bitlik görünüm yok")?.visual_id;
        let map = c.generate_id()?;
        c.create_colormap(ColormapAlloc::NONE, map, root, visual)?;
        c.xinput_xi_query_version(2, 2)?.reply()?;
        c.xfixes_query_version(5, 0)?.reply()?;
        let (kind, note, pid, name) = (atom(&c, "_NET_WM_WINDOW_TYPE")?, atom(&c, "_NET_WM_WINDOW_TYPE_NOTIFICATION")?, atom(&c, "_NET_WM_PID")?, atom(&c, "_NET_WM_NAME")?);
        let utf8 = atom(&c, "UTF8_STRING")?;
        let aux = CreateWindowAux::new().background_pixmap(NONE).border_pixel(0).colormap(map)
            .event_mask(EventMask::EXPOSURE | EventMask::KEY_PRESS | EventMask::LEAVE_WINDOW);
        let describe = |w: Window| -> Res<()> {
            c.change_property8(PropMode::REPLACE, w, AtomEnum::WM_CLASS, AtomEnum::STRING, b"fatihx\0FatihX\0")?;
            c.change_property8(PropMode::REPLACE, w, name, utf8, b"FatihX")?;
            c.change_property32(PropMode::REPLACE, w, pid, AtomEnum::CARDINAL, &[std::process::id()])?;
            Ok(())
        };
        let mut wins = vec![];
        for win in WINS {
            let id = c.generate_id()?;
            c.create_window(32, id, root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, visual, &aux.clone().override_redirect(1))?;
            describe(id)?;
            c.change_property32(PropMode::REPLACE, id, kind, AtomEnum::ATOM, &[note])?;
            use xinput::XIEventMask as M;
            let mask = M::BUTTON_PRESS | M::BUTTON_RELEASE | M::MOTION | M::TOUCH_BEGIN | M::TOUCH_UPDATE | M::TOUCH_END;
            c.xinput_xi_select_events(id, &[xinput::EventMask { deviceid: xinput::Device::ALL_MASTER.into(), mask: vec![mask] }])?;
            if win == Win::Tip { pass(&c, id, true)?; }
            wins.push(Surface { id, buffer: NONE, area: [0, 0, 1, 1], shown: false, dirty: vec![] });
        }
        let gc = c.generate_id()?;
        c.create_gc(gc, wins[0].id, &CreateGCAux::new().foreground(0).graphics_exposures(0))?;
        let keyboard = if wayland() {
            let id = c.generate_id()?;
            c.create_window(32, id, root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, visual, &aux.background_pixel(0))?;
            describe(id)?;
            c.change_property32(PropMode::REPLACE, id, kind, AtomEnum::ATOM, &[atom(&c, "_NET_WM_WINDOW_TYPE_UTILITY")?])?;
            c.change_property32(PropMode::REPLACE, id, atom(&c, "_MOTIF_WM_HINTS")?, atom(&c, "_MOTIF_WM_HINTS")?, &[2, 0, 0, 0, 0])?;
            c.change_property32(PropMode::REPLACE, id, atom(&c, "_NET_WM_STATE")?, AtomEnum::ATOM, &[atom(&c, "_NET_WM_STATE_SKIP_TASKBAR")?, atom(&c, "_NET_WM_STATE_SKIP_PAGER")?, atom(&c, "_NET_WM_STATE_ABOVE")?])?;
            Some(id)
        } else { None };

        let font = c.generate_id()?;
        c.open_font(font, b"cursor")?;
        let mut cursors = [NONE; 5];
        for (to, glyph) in cursors.iter_mut().zip([68u16, 34, 152, 0, 116]) {
            *to = c.generate_id()?;
            if glyph == 0 {
                let (empty, gc) = (c.generate_id()?, c.generate_id()?);
                c.create_pixmap(1, empty, root, 1, 1)?;
                c.create_gc(gc, empty, &CreateGCAux::new().foreground(0))?;
                c.poly_fill_rectangle(empty, gc, &[Rectangle { x: 0, y: 0, width: 1, height: 1 }])?;
                c.create_cursor(*to, empty, empty, 0, 0, 0, 0, 0, 0, 0, 0)?;
            } else {
                let white = if glyph == 68 { 0 } else { u16::MAX };
                c.create_glyph_cursor(*to, font, font, glyph, glyph + 1, !white, !white, !white, white, white, white)?;
            }
        }
        let task = c.generate_id()?;
        let events = EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE | EventMask::FOCUS_CHANGE;
        c.create_window(0, task, root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().event_mask(events))?;
        describe(task)?;
        c.change_property32(PropMode::REPLACE, task, atom(&c, "WM_PROTOCOLS")?, AtomEnum::ATOM, &[atom(&c, "WM_DELETE_WINDOW")?])?;
        // WM_HINTS: başlangıç durumu simge (3).
        c.change_property32(PropMode::REPLACE, task, AtomEnum::WM_HINTS, AtomEnum::WM_HINTS, &[2, 0, 3, 0, 0, 0, 0, 0, 0])?;
        if let Some(icon) = tiny_skia::Pixmap::decode_png(include_bytes!("../../assets/icon.png")).ok().and_then(|p| small_icon(&p, 64)) {
            c.change_property32(PropMode::REPLACE, task, atom(&c, "_NET_WM_ICON")?, AtomEnum::CARDINAL, &icon)?;
        }

        // Başka pencereler açılıp öne geçince FatihX yeniden üste alınır.
        c.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY))?;
        let _ = c.randr_select_input(root, x11rb::protocol::randr::NotifyMask::SCREEN_CHANGE);
        Ok(Desktop { c, root, gc, wins, keyboard, before: NONE, task, cursors, passing: false })
    }
    fn copy(&self, w: &Surface, [x, y, r, b]: [i32; 4]) {
        let _ = self.c.copy_area(w.buffer, w.id, self.gc, x as i16, y as i16, x as i16, y as i16, (r - x) as u16, (b - y) as u16);
    }
    fn raise(c: &RustConnection, ids: &[Window]) { for id in ids { let _ = c.configure_window(*id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE)); } }
}
/// Pencere yöneticilerinin istediği biçim: en, boy ve ARGB pikseller.
fn small_icon(p: &tiny_skia::Pixmap, side: u32) -> Option<Vec<u32>> {
    let mut out = tiny_skia::Pixmap::new(side, side)?;
    let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
    out.draw_pixmap(0, 0, p.as_ref(), &paint, tiny_skia::Transform::from_scale(side as f32 / p.width() as f32, side as f32 / p.height() as f32), None);
    let argb = out.pixels().iter().map(|p| { let c = p.demultiply(); u32::from_be_bytes([c.alpha(), c.red(), c.green(), c.blue()]) });
    Some([side, side].into_iter().chain(argb).collect())
}
/// Pencereyi tıklamalara kapatır veya açar.
fn pass(c: &RustConnection, w: Window, on: bool) -> Res<()> {
    let region = if on { let r = c.generate_id()?; c.xfixes_create_region(r, &[])?; r } else { NONE };
    c.xfixes_set_window_shape_region(w, x11rb::protocol::shape::SK::INPUT, 0, 0, region)?;
    if on { c.xfixes_destroy_region(region)?; }
    Ok(())
}

impl Host for Desktop {
    fn screens(&self) -> Vec<Screen> {
        let text = self.c.get_property(false, self.root, AtomEnum::RESOURCE_MANAGER, AtomEnum::STRING, 0, 1 << 16).ok().and_then(|r| r.reply().ok()).map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default();
        let dpi = text.lines().find_map(|l| l.strip_prefix("Xft.dpi:")?.trim().parse::<f32>().ok()).unwrap_or(96.);
        let gdk = std::env::var("GDK_SCALE").ok().and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.);
        let scale = (dpi / 96.).max(gdk).clamp(1., 4.);
        let desk = cardinals(&self.c, self.root, "_NET_WORKAREA").filter(|v| v.len() >= 4).map(|v| [v[0] as i32, v[1] as i32, v[2] as i32, v[3] as i32]);
        let make = |[x, y, w, h]: Area| {
            let work = desk.map(|d| { let (l, t) = (x.max(d[0]), y.max(d[1])); [l, t, (x + w).min(d[0] + d[2]) - l, (y + h).min(d[1] + d[3]) - t] }).filter(|r| r[2] > 200 && r[3] > 200);
            // Ekranı tam kaplayan pencereyi bazı masaüstleri "tam ekran" sayıp panelleri gizler; bir piksel kısa tutulur.
            Screen { area: [x, y, w, h - 1], work: work.unwrap_or([x, y, w, h]), scale }
        };
        let list = self.c.randr_get_monitors(self.root, true).ok().and_then(|r| r.reply().ok()).map(|r| r.monitors).unwrap_or_default();
        let mut out = vec![];
        for m in list.iter().filter(|m| m.width > 0) {
            let s = make([m.x as i32, m.y as i32, m.width as i32, m.height as i32]);
            if m.primary { out.insert(0, s) } else { out.push(s) }
        }
        if out.is_empty() { if let Some(g) = self.c.get_geometry(self.root).ok().and_then(|r| r.reply().ok()) { out.push(make([0, 0, g.width as i32, g.height as i32])); } }
        out
    }
    fn place(&mut self, win: Win, area: Area) {
        let s = &mut self.wins[win as usize];
        let old = std::mem::replace(&mut s.area, area);
        let [x, y, w, h] = area;
        let _ = self.c.configure_window(s.id, &ConfigureWindowAux::new().x(x).y(y).width(w.max(1) as u32).height(h.max(1) as u32));
        if s.buffer != NONE && old[2..] == area[2..] { return; }
        if s.buffer != NONE { let _ = self.c.free_pixmap(s.buffer); }
        let Ok(id) = self.c.generate_id() else { return };
        s.buffer = id;
        s.dirty.clear();
        let _ = self.c.create_pixmap(32, id, s.id, w.max(1) as u16, h.max(1) as u16);
        let _ = self.c.poly_fill_rectangle(id, self.gc, &[Rectangle { x: 0, y: 0, width: w.max(1) as u16, height: h.max(1) as u16 }]);
    }
    fn show(&mut self, win: Win, on: bool) {
        let s = &mut self.wins[win as usize];
        s.shown = on;
        if !on { let _ = self.c.unmap_window(s.id); let _ = self.c.flush(); return; }
        let _ = self.c.map_window(s.id);
        // Çizim katmanı öne alınırken küçük pencereler onun üstünde kalır.
        let ids: Vec<Window> = self.wins[win as usize..].iter().filter(|s| s.shown).map(|s| s.id).collect();
        Self::raise(&self.c, &ids);
        let _ = self.c.flush();
    }
    fn present(&mut self, win: Win, x: i32, y: i32, pic: &tiny_skia::Pixmap) {
        let s = &mut self.wins[win as usize];
        let (w, h) = (pic.width() as usize, pic.height() as usize);
        let rows = ((self.c.maximum_request_bytes() - 64) / (w * 4)).clamp(1, h);
        let mut bytes = Vec::with_capacity(rows * w * 4);
        for (i, part) in pic.data().chunks(rows * w * 4).enumerate() {
            bytes.clear();
            bytes.extend(part.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
            let _ = self.c.put_image(ImageFormat::Z_PIXMAP, s.buffer, self.gc, w as u16, (part.len() / w / 4) as u16, x as i16, (y as usize + i * rows) as i16, 0, 32, &bytes);
        }
        s.dirty.push([x, y, x + w as i32, y + h as i32]);
    }
    fn flush(&mut self, win: Win) {
        let dirty = std::mem::take(&mut self.wins[win as usize].dirty);
        for r in dirty { self.copy(&self.wins[win as usize], r); }
        let _ = self.c.flush();
    }
    fn expose(&mut self, win: Win, area: Area) { self.copy(&self.wins[win as usize], area); }
    fn pass_through(&mut self, on: bool) {
        if on != self.passing { let _ = pass(&self.c, self.wins[0].id, on); }
        self.passing = on;
        // Panelin yazı kutusu fare modunda da klavyeyi almış olabilir; her seferinde geri verilir.
        if on {
            if let Some(k) = self.keyboard { let _ = self.c.unmap_window(k); }
            else if self.before != NONE && self.c.get_input_focus().ok().and_then(|r| r.reply().ok()).is_some_and(|f| self.wins.iter().any(|w| w.id == f.focus)) {
                let _ = self.c.set_input_focus(InputFocus::POINTER_ROOT, self.before, CURRENT_TIME);
            }
        }
        let _ = self.c.flush();
    }
    fn taskbar(&mut self, on: bool) {
        let _ = if on { self.c.map_window(self.task) } else { self.c.unmap_window(self.task) };
        if let (true, Ok(change)) = (on, atom(&self.c, "WM_CHANGE_STATE")) {
            // Başlangıç durumunu dikkate almayan masaüstleri için ayrıca simge durumuna alınması istenir.
            let e = ClientMessageEvent::new(32, self.task, change, [3, 0, 0, 0, 0]);
            let _ = self.c.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, e);
        }
        let _ = self.c.flush();
    }
    fn focus(&mut self, win: Win) {
        if let Some(k) = self.keyboard {
            let a = self.wins[Win::Bar as usize].area;
            let _ = self.c.map_window(k);
            let _ = self.c.configure_window(k, &ConfigureWindowAux::new().x(a[0] + 4).y(a[1] + 4));
            if let Ok(active) = atom(&self.c, "_NET_ACTIVE_WINDOW") {
                let e = ClientMessageEvent::new(32, k, active, [2, CURRENT_TIME, 0, 0, 0]);
                let _ = self.c.send_event(false, self.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, e);
            }
        } else {
            if let Some(f) = self.c.get_input_focus().ok().and_then(|r| r.reply().ok()) { if !self.wins.iter().any(|w| w.id == f.focus) { self.before = f.focus; } }
            let _ = self.c.set_input_focus(InputFocus::POINTER_ROOT, self.wins[win as usize].id, CURRENT_TIME);
        }
        let _ = self.c.flush();
    }
    fn cursor(&mut self, win: Win, cursor: super::Cursor) {
        let _ = self.c.change_window_attributes(self.wins[win as usize].id, &ChangeWindowAttributesAux::new().cursor(self.cursors[cursor as usize]));
    }
    fn mouse(&self) -> [f32; 2] {
        self.c.query_pointer(self.root).ok().and_then(|r| r.reply().ok()).map_or([-999.; 2], |p| [p.root_x as f32, p.root_y as f32])
    }
    fn capture(&mut self, [x, y, w, h]: Area) -> Result<tiny_skia::Pixmap, String> {
        let mut pic = tiny_skia::Pixmap::new(w as u32, h as u32).ok_or("Ekran boyutu okunamadı.")?;
        if !wayland() {
            let _ = self.c.flush();
            let image = self.c.get_image(ImageFormat::Z_PIXMAP, self.root, x as i16, y as i16, w as u16, h as u16, !0).map_err(|e| e.to_string())?.reply().map_err(|_| "Ekran görüntüsü alınamadı.")?;
            if image.data.len() != (w * h * 4) as usize { return Err("Ekranın renk biçimi desteklenmiyor.".into()); }
            for (t, f) in pic.data_mut().chunks_exact_mut(4).zip(image.data.chunks_exact(4)) { t.copy_from_slice(&[f[2], f[1], f[0], 255]); }
            return Ok(pic);
        }
        // Wayland, programların ekranı doğrudan okumasına izin vermez; masaüstünün kendi aracı kullanılır.
        let file = data_dir().join("ekran.png");
        let path = file.to_string_lossy().into_owned();
        let taken = [vec!["gnome-screenshot", "-f", &path], vec!["grim", &path], vec!["spectacle", "-b", "-n", "-f", "-o", &path]].iter()
            .any(|a| Command::new(a[0]).args(&a[1..]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) && file.exists());
        let image = image::open(&file).ok().filter(|_| taken);
        let _ = std::fs::remove_file(&file);
        let image = image.ok_or("Ekran görüntüsü alınamadı. gnome-screenshot kurulu olmalı.")?.into_rgba8();
        // Araçlar bütün ekranları tek resimde verir; resmin köşesi en soldaki ve en üstteki ekrandır.
        let all = self.screens();
        let (left, top) = (all.iter().map(|s| s.area[0]).min().unwrap_or(0), all.iter().map(|s| s.area[1]).min().unwrap_or(0));
        for (i, t) in pic.data_mut().chunks_exact_mut(4).enumerate() {
            let (px, py) = (x - left + i as i32 % w, y - top + i as i32 / w);
            let p = u32::try_from(px).ok().zip(u32::try_from(py).ok()).and_then(|(x, y)| image.get_pixel_checked(x, y));
            if let Some(p) = p { t.copy_from_slice(&[p[0], p[1], p[2], 255]); }
        }
        Ok(pic)
    }
}

// ---- Girdi ----------------------------------------------------------------

/// Ölü tuşla birleşen harfler: ilk karakter işaret, sonrakiler düz ve işaretli harf çiftleridir.
const ACCENTS: [(Keysym, &str); 5] = [
    (Keysym::dead_circumflex, "aâeêiîıîoôuûAÂEÊIÎİÎOÔUÛ ^"), (Keysym::dead_diaeresis, "aäeëiïoöuüAÄEËIÏOÖUÜ ¨"), (Keysym::dead_acute, "aáeéiíoóuúAÁEÉIÍOÓUÚ ´"),
    (Keysym::dead_grave, "aàeèiìoòuùAÀEÈIÌOÒUÙ `"), (Keysym::dead_tilde, "aãnñoõAÃNÑOÕ ~"),
];
#[derive(Default)]
struct Keyboard { first: u8, per: usize, syms: Vec<u32>, dead: Option<&'static str> }
impl Keyboard {
    fn load(c: &RustConnection) -> Keyboard {
        let s = c.setup();
        let map = c.get_keyboard_mapping(s.min_keycode, (s.max_keycode - s.min_keycode).saturating_add(1)).ok().and_then(|r| r.reply().ok());
        map.map_or_else(Keyboard::default, |m| Keyboard { first: s.min_keycode, per: m.keysyms_per_keycode as usize, syms: m.keysyms, dead: None })
    }
    fn sym(&self, code: u8, column: usize) -> Keysym {
        let i = code.saturating_sub(self.first) as usize * self.per + column;
        Keysym::new(if column < self.per { self.syms.get(i).copied().unwrap_or(0) } else { 0 })
    }
    fn code(&self, sym: Keysym) -> Option<u8> { self.syms.iter().position(|s| *s == sym.raw()).map(|i| self.first + (i / self.per) as u8) }
    /// Basılan tuşun kısayol karşılığı ve yazdığı metin.
    fn press(&mut self, code: u8, state: u16) -> (Option<Key>, Option<String>) {
        let has = |m: KeyButMask| state & u16::from(m) != 0;
        let (shift, caps, num, altgr) = (has(KeyButMask::SHIFT), has(KeyButMask::LOCK), has(KeyButMask::MOD2), has(KeyButMask::MOD5));
        // Sütun sırası: 1. düzen, 2. düzen, ardından bunların AltGr katmanları.
        let group = ((state >> 13) & 3).min(1) as usize * 2;
        let base = group + if altgr { 4 } else { 0 };
        let plain = self.sym(code, base);
        let letter = plain.key_char().is_some_and(char::is_alphabetic);
        let keypad = (0xff80..=0xffbd).contains(&self.sym(code, group + 1).raw());
        let up = if keypad { num != shift } else { shift != (caps && letter) };
        let sym = Some(self.sym(code, base + up as usize)).filter(|s| s.raw() != 0).unwrap_or(plain);
        let key = match sym {
            Keysym::Escape => Some(Key::Esc), Keysym::Return | Keysym::KP_Enter => Some(Key::Enter), Keysym::BackSpace => Some(Key::Backspace), Keysym::Delete | Keysym::KP_Delete => Some(Key::Delete),
            Keysym::Left | Keysym::KP_Left => Some(Key::Left), Keysym::Right | Keysym::KP_Right => Some(Key::Right), Keysym::Up | Keysym::KP_Up => Some(Key::Up), Keysym::Down | Keysym::KP_Down => Some(Key::Down),
            Keysym::Home | Keysym::KP_Home => Some(Key::Home), Keysym::End | Keysym::KP_End => Some(Key::End), Keysym::Prior | Keysym::KP_Prior => Some(Key::PageUp), Keysym::Next | Keysym::KP_Next => Some(Key::PageDown),
            _ => None,
        };
        if key.is_some() { self.dead = None; return (key, None); }
        let key = self.sym(code, group).key_char().filter(char::is_ascii_alphabetic).map(|c| Key::Char(c.to_ascii_lowercase()));
        if let Some(a) = ACCENTS.iter().find(|a| a.0 == sym) { self.dead = Some(a.1); return (None, None); }
        let Some(c) = sym.key_char().filter(|c| !c.is_control()) else { return (key, None) };
        let Some(pairs) = self.dead.take() else { return (key, Some(c.to_string())) };
        let v: Vec<char> = pairs.chars().collect();
        // Birleşmeyen harfte işaret yutulmaz, harften önce yazılır; listedeki son harf işaretin kendisidir.
        let joined = v.chunks(2).find(|p| p[0] == c).map(|p| p[1].to_string());
        (key, Some(joined.unwrap_or_else(|| format!("{}{c}", v[v.len() - 1]))))
    }
}

#[derive(Clone, Copy, Default)]
struct Device { pressure: Option<(usize, f32, f32)>, eraser: bool }
struct Input { c: Rc<RustConnection>, root: Window, ids: Vec<Window>, devices: HashMap<u16, Device>, keys: Keyboard, hot: [Option<u8>; 3], raise: bool, pressure_name: Atom, held: Option<Button>, task: Window, iconic: bool, state: Atom, close: Atom }
fn fixed(v: i32) -> f32 { v as f32 / 65536. }
impl Input {
    /// Ctrl+F9, F10 ve F11; klavye düzeni değişince tuş numaraları da değişebilir.
    fn grab(&mut self) -> Res<()> {
        let hot = [Keysym::F9, Keysym::F10, Keysym::F11].map(|k| self.keys.code(k));
        if hot == self.hot { return Ok(()); }
        for code in std::mem::replace(&mut self.hot, hot).into_iter().flatten() { self.c.ungrab_key(code, self.root, ModMask::ANY)?; }
        for code in hot.into_iter().flatten() {
            for extra in [0u16, 2, 16, 18] { self.c.grab_key(true, self.root, ModMask::from(4 | extra), code, GrabMode::ASYNC, GrabMode::ASYNC)?; }
        }
        Ok(())
    }
    fn win(&self, id: Window) -> Option<Win> { self.ids.iter().position(|x| *x == id).map(|i| WINS[i]) }
    fn device(&mut self, id: u16) -> Device {
        if let Some(d) = self.devices.get(&id) { return *d; }
        let info = self.c.xinput_xi_query_device(id).ok().and_then(|r| r.reply().ok());
        let d = info.and_then(|i| i.infos.into_iter().next()).map_or(Device::default(), |i| Device {
            eraser: String::from_utf8_lossy(&i.name).to_lowercase().contains("eraser"),
            pressure: i.classes.iter().find_map(|c| match &c.data {
                xinput::DeviceClassData::Valuator(v) if v.label == self.pressure_name && v.max.integral > v.min.integral => Some((v.number as usize, v.min.integral as f32, v.max.integral as f32)),
                _ => None,
            }),
        });
        self.devices.insert(id, d);
        d
    }
    fn read(&mut self, e: X, out: &mut Vec<Event>) {
        match e {
            X::XinputButtonPress(e) | X::XinputButtonRelease(e) | X::XinputMotion(e) => {
                let Some(win) = self.win(e.event) else { return };
                // Parmaktan üretilen sahte fare olayları: aynı dokunuş zaten ayrıca geliyor.
                if u32::from(e.flags) & (1 << 16) != 0 && !(4..=7).contains(&e.detail) { return; }
                let (press, release) = (e.event_type == xinput::BUTTON_PRESS_EVENT, e.event_type == xinput::BUTTON_RELEASE_EVENT);
                let (at, screen) = ([fixed(e.event_x), fixed(e.event_y)], [fixed(e.root_x), fixed(e.root_y)]);
                if (4..=7).contains(&e.detail) && (press || release) {
                    if press && e.detail < 6 { out.push(Event::Wheel { win, at, delta: if e.detail == 4 { 1. } else { -1. } }); }
                    return;
                }
                // İleri ve geri gibi yan tuşlar çizmez.
                if (press || release) && e.detail > 3 { return; }
                let device = self.device(e.sourceid);
                let pressure = device.pressure.and_then(|(n, min, max)| {
                    let set = |i: usize| e.valuator_mask.get(i / 32).is_some_and(|m| m & (1 << (i % 32)) != 0);
                    let v = e.axisvalues.get((0..n).filter(|i| set(*i)).count()).filter(|_| set(n))?;
                    Some((v.integral as f32 - min) / (max - min))
                });
                let button = match e.detail { _ if device.eraser => Button::Eraser, 2 => Button::Middle, 3 => Button::Right, _ => Button::Left };
                // Sürüklerken basılan ikinci tuş, ilkinin hareketini etkilemez.
                let phase = if press {
                    if self.held.is_some() { return; }
                    self.held = Some(button);
                    Phase::Down(button)
                } else if release {
                    if self.held.take_if(|b| *b == button).is_none() { return; }
                    Phase::Up
                } else { Phase::Move };
                out.push(Event::Pointer(Pointer { win, id: 0, phase, at, screen, touch: false, pressure, shift: e.mods.effective & 1 != 0 }));
            }
            X::XinputTouchBegin(e) | X::XinputTouchUpdate(e) | X::XinputTouchEnd(e) => {
                let Some(win) = self.win(e.event) else { return };
                let phase = match e.event_type { xinput::TOUCH_BEGIN_EVENT => Phase::Down(Button::Left), xinput::TOUCH_END_EVENT => Phase::Up, _ => Phase::Move };
                let (at, screen) = ([fixed(e.event_x), fixed(e.event_y)], [fixed(e.root_x), fixed(e.root_y)]);
                out.push(Event::Pointer(Pointer { win, id: e.detail | 0x1_0000, phase, at, screen, touch: true, pressure: None, shift: e.mods.effective & 1 != 0 }));
            }
            // Başka program fareyi ele geçirdi: bırakma haberi gelmeyecek, yarım hareket ekran dışında bitirilir.
            X::LeaveNotify(e) if e.mode == NotifyMode::GRAB => if let (Some(win), Some(_)) = (self.win(e.event), self.held.take()) {
                out.push(Event::Pointer(Pointer { win, id: 0, phase: Phase::Up, at: [-9999.; 2], screen: [-9999.; 2], touch: false, pressure: None, shift: false }));
            },
            X::LeaveNotify(e) if e.mode == NotifyMode::NORMAL => if let Some(w) = self.win(e.event) { out.push(Event::Leave(w)); },
            X::KeyPress(e) => {
                if e.event == self.root {
                    let i = self.hot.iter().position(|h| *h == Some(e.detail));
                    return out.extend(i.map(|i| [Event::ToggleMouse, Event::Clear, Event::Screenshot][i].clone()));
                }
                let state = u16::from(e.state);
                let has = |m: KeyButMask| state & u16::from(m) != 0;
                let (ctrl, alt) = (has(KeyButMask::CONTROL), has(KeyButMask::MOD1));
                let (key, text) = self.keys.press(e.detail, state);
                if let Some(key) = key { out.push(Event::Key { key, ctrl, shift: has(KeyButMask::SHIFT), alt }); }
                if let Some(t) = text.filter(|_| !ctrl && !alt) { out.push(Event::Text(t)); }
            }
            X::MappingNotify(_) => { self.keys = Keyboard::load(&self.c); let _ = self.grab(); }
            // Görev çubuğu penceresi simge durumundan çıkarıldıysa düğmesine tıklanmıştır.
            X::PropertyNotify(e) if e.window == self.task && e.atom == self.state => {
                let now = self.c.get_property(false, self.task, self.state, AtomEnum::ANY, 0, 2).ok().and_then(|r| r.reply().ok()).and_then(|r| r.value32()?.next());
                match now { Some(3) => self.iconic = true, Some(1) if std::mem::take(&mut self.iconic) => out.push(Event::ShowBar), _ => {} }
            }
            X::FocusIn(e) if e.event == self.task => if std::mem::take(&mut self.iconic) { out.push(Event::ShowBar); },
            X::UnmapNotify(e) if e.window == self.task => {}
            // Simge durumu isteğimizin kopyası da kök pencereden buraya düşer; yalnızca kapatma isteği dikkate alınır.
            X::ClientMessage(e) if e.window == self.task => if e.format == 32 && e.data.as_data32()[0] == self.close { out.push(Event::Quit); },
            X::MapNotify(e) if e.window == self.task => {}
            X::MapNotify(e) => self.raise |= !e.override_redirect && !self.ids.contains(&e.window),
            X::ConfigureNotify(e) => self.raise |= !e.override_redirect && !self.ids.contains(&e.window) && e.window != self.root,
            X::RandrScreenChangeNotify(_) => out.push(Event::Display),
            _ => {}
        }
    }
}

// ---- Ana döngü ------------------------------------------------------------

/// Nasıl çıkılırsa çıkılsın yardımcı programı kapatır ve bağlantı dosyasını siler.
struct Cleanup { socket: PathBuf, helper: Option<Child> }
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket);
        if let Some(h) = &mut self.helper { let _ = h.kill(); let _ = h.wait(); }
    }
}
static SIGNAL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
/// Oturum kapanırken gelen sinyal, ana döngüyü uyandıran bir bayta çevrilir.
extern "C" fn on_signal(_: libc::c_int) {
    // SAFETY: write, sinyal işleyicide kullanılmasına izin verilen bir çağrıdır.
    unsafe { libc::write(SIGNAL.load(std::sync::atomic::Ordering::Relaxed), b"q".as_ptr().cast(), 1); }
}

fn composited(c: &RustConnection, screen: usize) -> bool {
    atom(c, &format!("_NET_WM_CM_S{screen}")).ok().and_then(|a| c.get_selection_owner(a).ok()?.reply().ok()).is_some_and(|r| r.owner != NONE)
}
fn complain(text: &str) {
    eprintln!("FatihX: {text}");
    let _ = Command::new("zenity").args(["--error", "--title=FatihX", "--text", text]).stderr(Stdio::null()).status();
}
pub fn run() { if let Err(e) = start() { complain(&format!("Program açılamadı. X11 oturumu gerekli. ({e})")); std::process::exit(1); } }

fn start() -> Res<()> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let socket = std::env::var_os("XDG_RUNTIME_DIR").filter(|_| std::env::var_os("FATIHX_DATA").is_none()).map_or(dir.clone(), PathBuf::from).join("fatihx.sock");
    // Zaten açıksa yalnızca araç çubuğu geri getirilir.
    if UnixStream::connect(&socket).is_ok() { return Ok(()); }
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    crate::update::clean(&dir);
    let mut cleanup = Cleanup { socket, helper: None };

    let (c, number) = RustConnection::connect(None)?;
    let c = Rc::new(c);
    // Saydam pencereler için bir birleştirici gerekir; yoksa hafif olan xcompmgr başlatılır.
    if !composited(&c, number) && !wayland() {
        cleanup.helper = Command::new("xcompmgr").stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
        for _ in 0..40 { if composited(&c, number) { break; } std::thread::sleep(Duration::from_millis(50)); }
        if !composited(&c, number) { complain("Saydamlık kapalı olduğu için ekranın üstüne çizilemiyor. Masaüstü ayarlarından pencere birleştirmeyi (compositing) aç veya xcompmgr kur."); return Ok(()); }
    }
    let screen = c.setup().roots[number].clone();
    let host = Desktop::new(c.clone(), &screen)?;
    let task = host.task;
    let mut input = Input { c: c.clone(), root: screen.root, ids: host.wins.iter().map(|w| w.id).collect(), devices: HashMap::new(), keys: Keyboard::load(&c), hot: [None; 3], raise: false, pressure_name: atom(&c, "Abs Pressure")?, held: None, task, iconic: false, state: atom(&c, "WM_STATE")?, close: atom(&c, "WM_DELETE_WINDOW")? };
    input.grab()?;
    let (wake, mut ring) = UnixStream::pair()?;
    wake.set_nonblocking(true)?;
    ring.set_nonblocking(true)?;
    let quit = wake.try_clone()?;
    SIGNAL.store(quit.as_raw_fd(), std::sync::atomic::Ordering::Relaxed);
    // SAFETY: on_signal yalnızca açık kalan `quit` tanımlayıcısına yazar.
    unsafe { for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] { libc::signal(s, on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t); } }
    let ids = input.ids.clone();
    let mut app = App::new(Box::new(host), std::sync::Arc::new(move || { let _ = (&wake).write(&[1]); }), dir);
    let (mut events, mut last_raise) = (vec![], Instant::now());
    loop {
        let mut wait = app.tick();
        if app.quit { break; }
        if input.raise {
            let rest = Duration::from_millis(200).saturating_sub(last_raise.elapsed());
            if rest.is_zero() { Desktop::raise(&c, &ids); (input.raise, last_raise) = (false, Instant::now()); } else { wait = Some(wait.map_or(rest, |w| w.min(rest))); }
        }
        c.flush()?;
        let mut next = c.poll_for_event()?;
        if next.is_none() {
            let mut fds = [c.stream().as_raw_fd(), ring.as_raw_fd(), listener.as_raw_fd()].map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
            let ms = wait.map_or(-1, |d| d.as_millis().min(60_000) as i32 + 1);
            // SAFETY: fds üç geçerli tanımlayıcı içerir ve çağrı boyunca yaşar.
            unsafe { libc::poll(fds.as_mut_ptr(), 3, ms); }
            let mut bytes = [0; 64];
            while let Ok(n @ 1..) = ring.read(&mut bytes) { if bytes[..n].contains(&b'q') { app.quit = true; } }
            if app.quit { break; }
            while listener.accept().is_ok() { app.event(Event::ShowBar); }
            next = c.poll_for_event()?;
        }
        // Yoğun girdide de ekran düzenli yenilensin diye tek seferde en çok 10 ms iş alınır.
        let start = Instant::now();
        while let Some(e) = next.take() {
            if let X::Expose(e) = &e {
                // İçerik sunucudaki kopyadan geri konur, yeniden çizilmez.
                if let Some(w) = input.win(e.window) { app.host.expose(w, [e.x as i32, e.y as i32, (e.x + e.width) as i32, (e.y + e.height) as i32]); }
            }
            input.read(e, &mut events);
            for e in events.drain(..) { app.event(e); }
            if start.elapsed() > Duration::from_millis(10) { break; }
            next = c.poll_for_event()?;
        }
    }

    app.save_settings();
    let after = app.after.take();
    drop(cleanup);
    if let Some(l) = after { l.start(); }
    Ok(())
}

// ---- Sistem işlevleri -----------------------------------------------------

fn home() -> PathBuf { std::env::var_os("HOME").map_or(".".into(), PathBuf::from) }
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("FATIHX_DATA") { return d.into(); }
    std::env::var_os("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from).join("fatihx")
}
pub fn pictures_dir() -> PathBuf {
    let out = Command::new("xdg-user-dir").arg("PICTURES").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    out.filter(|s| s.starts_with('/')).map_or_else(|| home().join("Resimler"), PathBuf::from)
}
/// Dosya adlarında kullanılan yerel tarih ve saat.
pub fn stamp() -> String {
    // SAFETY: localtime_r yalnızca verilen iki yerel değişkeni kullanır.
    let t = unsafe { let (now, mut t) = (libc::time(std::ptr::null_mut()), std::mem::zeroed()); libc::localtime_r(&now, &mut t); t };
    format!("{}-{:02}-{:02}_{:02}-{:02}-{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec)
}
/// Komutlardan ilk çalışanı arka planda yürütür.
fn first(commands: Vec<Vec<String>>) {
    std::thread::spawn(move || commands.iter().any(|c| Command::new(&c[0]).args(&c[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())));
}
fn words(s: &str) -> Vec<String> { s.split(' ').map(String::from).collect() }
pub fn open_url(url: &'static str) { first(vec![words(&format!("xdg-open {url}"))]); }
pub fn beep() {
    let file = data_dir().join("bip.wav");
    if std::fs::write(&file, beep_wav()).is_err() { return; }
    first(["paplay", "pw-play", "aplay"].map(|p| vec![p.into(), file.to_string_lossy().into_owned()]).to_vec());
}
/// Ekran klavyesini gösterir; açık olan Onboard'a haber verilir, değilse başlatılır.
pub fn show_keyboard() {
    first(vec![words("dbus-send --print-reply --dest=org.onboard.Onboard /org/onboard/Onboard/Keyboard org.onboard.Onboard.Keyboard.Show"), words("onboard"), words("florence")]);
}

fn may_replace(file: &Path) -> bool {
    let text = format!("“{}” zaten var. Üzerine yazılsın mı?", file.file_name().unwrap_or_default().to_string_lossy());
    let zenity = Command::new("zenity").args(["--question", "--no-markup", "--title=FatihX", "--text", &text]).stderr(Stdio::null()).status();
    zenity.or_else(|_| Command::new("kdialog").args(["--title", "FatihX", "--warningyesno", &text]).status()).is_ok_and(|s| s.success())
}

/// Dosya penceresini açar ve kapanana kadar bekler; ayrı iş parçacığında çağrılır.
pub fn file_dialog(ask: FileAsk) -> Option<Vec<PathBuf>> {
    let mask: Vec<String> = ask.filter.1.iter().flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_uppercase())]).collect();
    let mask = mask.join(" ");
    let mut z = Command::new("zenity");
    z.args(["--file-selection", "--title", ask.title, "--separator", "\n", "--file-filter", &format!("{} | {mask}", ask.filter.0)]);
    if ask.many { z.arg("--multiple"); }
    if let Some(name) = &ask.save_as { z.args(["--save", "--confirm-overwrite", "--filename", name]); }
    z.current_dir(home()).stderr(Stdio::null());
    let out = z.output().or_else(|_| {
        let mut k = Command::new("kdialog");
        k.current_dir(home()).args(["--title", ask.title]);
        if ask.many { k.args(["--multiple", "--separate-output"]); }
        k.args([if ask.save_as.is_some() { "--getsavefilename" } else { "--getopenfilename" }, ask.save_as.as_deref().unwrap_or("."), &format!("{} ({mask})", ask.filter.0)]);
        k.output()
    }).ok()?;
    if !out.status.success() { return None; }
    let files = String::from_utf8_lossy(&out.stdout).lines().filter(|l| l.starts_with('/')).map(|l| {
        let mut p = PathBuf::from(l);
        // Uzantı eklenince ad değişir; dosya penceresinin üzerine yazma sorusu bu yeni adı kapsamaz.
        if ask.save_as.is_some() && p.extension().is_none_or(|e| !e.eq_ignore_ascii_case(ask.filter.1[0])) {
            let mut name = p.into_os_string();
            name.push(format!(".{}", ask.filter.1[0]));
            p = name.into();
            if p.exists() && !may_replace(&p) { return None; }
        }
        Some(p)
    }).collect::<Option<Vec<_>>>()?;
    (!files.is_empty()).then_some(files)
}

/// Sistemin vekil sunucusu ve sertifikalarıyla tek istek yapar.
pub fn request(to: &Target, ips: &[IpAddr], max: usize) -> Result<Reply, String> {
    // Adı bu bilgisayar çözemediyse bağlantıyı ancak vekil sunucu kurabilir. Vekil de yoksa denetlenmemiş bir IP'ye gidilmesin.
    let proxy: &[&str] = if to.https { &["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] } else { &["http_proxy", "all_proxy", "ALL_PROXY"] };
    if ips.is_empty() && !proxy.iter().any(|v| std::env::var_os(v).is_some_and(|p| !p.is_empty())) { return Err(OFFLINE.into()); }
    fetch("curl", to, ips, max).or_else(|| fetch("wget", to, ips, max)).ok_or("İndirmek için curl kurulu olmalı.")?
}
const OFFLINE: &str = "İndirilemedi. İnternet bağlantısını kontrol et.";
/// Program kurulu değilse None. curl denetlenen IP'lere bağlanır; wget'te bunun karşılığı olmadığı için adı kendisi yeniden çözer.
fn fetch(program: &str, to: &Target, ips: &[IpAddr], max: usize) -> Option<Result<Reply, String>> {
    let url = format!("{}://{}:{}{}", if to.https { "https" } else { "http" }, to.name(), to.port, to.path);
    let curl = program == "curl";
    let mut run = Command::new(program);
    if curl {
        // Durum kodu ve yönlendirilen adres, çıktının sonuna ayrı bir satır olarak eklenir.
        run.args(["-fsSg", "--no-location", "--connect-timeout", "10", "--max-time", "60", "--proto", "=http,https", "-A", "FatihX/2.0", "-H", "Accept: image/*,text/html;q=0.9,*/*;q=0.5", "-w", "\\n%{http_code} %{redirect_url}"]);
        if !ips.is_empty() && to.host.parse::<IpAddr>().is_err() {
            let ips: Vec<String> = ips.iter().map(|ip| if ip.is_ipv6() { format!("[{ip}]") } else { ip.to_string() }).collect();
            run.args(["--resolve", &format!("{}:{}:{}", to.host, to.port, ips.join(","))]);
        }
    } else { run.args(["-nv", "-S", "-O", "-", "--tries=1", "--timeout=20", "--max-redirect=0", "-U", "FatihX/2.0"]); }
    let mut child = run.args(["--", &url]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    Some(read_reply(&mut child, curl, max))
}
fn read_reply(child: &mut Child, curl: bool, max: usize) -> Result<Reply, String> {
    let big = || Err("Görsel 40 MB sınırını aşıyor.".into());
    // curl'ün son satırı için pay.
    let limit = max + 16 * 1024;
    // Hata çıktısı ayrı okunur; dolarsa indirme takılırdı.
    let errors = child.stderr.take().map(|e| std::thread::spawn(move || { let mut text = vec![]; let _ = e.take(1 << 16).read_to_end(&mut text); text }));
    let mut data = vec![];
    let read = child.stdout.take().map(|o| o.take(limit as u64 + 1).read_to_end(&mut data));
    if data.len() > limit { let _ = child.kill(); let _ = child.wait(); return big(); }
    let status = child.wait().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&errors.and_then(|t| t.join().ok()).unwrap_or_default()).into_owned();
    let last = if curl { data.iter().rposition(|b| *b == b'\n').map(|i| data.split_off(i)).unwrap_or_default() } else { vec![] };
    let (code, next) = if curl { curl_status(&String::from_utf8_lossy(&last)) } else { wget_status(&text) };
    if let (301 | 302 | 303 | 307 | 308, Some(next)) = (code, next) { return Ok(Reply::Moved(next)); }
    if status.success() && matches!(read, Some(Ok(_))) && code < 300 { return if data.len() > max { big() } else { Ok(Reply::Body(data)) }; }
    Err(if code >= 300 { format!("Site bu bağlantıyı vermedi (hata {code}).") } else { OFFLINE.into() })
}
/// curl'ün son satırı: durum kodu ve varsa yönlendirilen adres.
fn curl_status(line: &str) -> (u16, Option<String>) {
    let (code, next) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
    (code.parse().unwrap_or(0), Some(next.to_string()).filter(|n| !n.is_empty()))
}
/// wget'in hata çıktısına yazdığı yanıt başlıklarından sonuncusu.
fn wget_status(text: &str) -> (u16, Option<String>) {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let Some(at) = lines.iter().rposition(|l| l.starts_with("HTTP/")) else { return (0, None) };
    let next = lines[at..].iter().find_map(|l| l.split_once(':').filter(|h| h.0.eq_ignore_ascii_case("location")));
    (lines[at].split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0), next.map(|h| h.1.trim().to_string()))
}

/// GIF penceresini ayrı bir programda açar; seçilen GIF'in adresini döner.
pub fn gif_window(url: &str, auto: bool, dir: &Path) -> Result<Option<String>, String> {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("fatihx-gif")));
    let program = beside.into_iter().chain([PathBuf::from("/usr/lib/fatihx/fatihx-gif")]).find(|p| p.exists()).ok_or("Bu kurulumda GIF penceresi yok. GIF’i tarayıcıdan indirip Dosyadan ekle.")?;
    let out = Command::new(program).args([url, if auto { "auto" } else { "pick" }]).arg(dir).output().map_err(|e| e.to_string())?;
    if !out.status.success() { return Err("GIF penceresi açılamadı. libwebkit2gtk-4.1-0 paketi kurulu olmalı.".into()); }
    Ok(Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty()))
}

/// Kurulu olan curl ve wget, bu bilgisayardaki küçük bir sunucuyla denenir.
#[cfg(test)]
#[test] fn curl_ve_wget_yonlendirmeyi_izlemez() {
    use std::{io::{BufRead, BufReader}, net::TcpListener, sync::{Arc, Mutex}};
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let (port, asked) = (server.local_addr().unwrap().port(), Arc::new(Mutex::new(vec![])));
    let log = asked.clone();
    std::thread::spawn(move || for c in server.incoming() {
        let mut c = c.unwrap();
        let head: Vec<String> = BufReader::new(&c).lines().map_while(Result::ok).take_while(|l| !l.is_empty()).collect();
        let Some(path) = head.first().and_then(|l| l.split(' ').nth(1)) else { continue };
        log.lock().unwrap().push(path.to_string());
        let (status, extra, body) = match path { "/git" => ("302 Found", "Location: http://127.0.0.1/gizli\r\n", "x\n1"), "/yok" => ("404 Not Found", "", ""), "/buyuk" => ("200 OK", "", "12345678901"), _ => ("200 OK", "", "bir\niki\n") };
        let _ = write!(c, "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    });
    let ip = ["127.0.0.1".parse().unwrap()];
    for program in ["curl", "wget"] {
        // curl var olmayan bu ada verilen IP ile bağlanır; wget'e IP'nin kendisi verilir.
        let host = if program == "curl" { "sabit.example" } else { "127.0.0.1" };
        let get = |path: &str| fetch(program, &Target::parse(&format!("http://{host}:{port}{path}")).unwrap(), &ip, 10);
        let Some(first) = get("/a") else { println!("{program} kurulu değil"); continue };
        assert!(matches!(first, Ok(Reply::Body(b)) if b == b"bir\niki\n"), "{program}");
        assert!(matches!(get("/git"), Some(Ok(Reply::Moved(to))) if to == "http://127.0.0.1/gizli"), "{program}");
        assert!(get("/yok").unwrap().err().unwrap().contains("404"), "{program}");
        assert!(get("/buyuk").unwrap().err().unwrap().contains("sınır"), "{program}");
        assert_eq!(std::mem::take(&mut *asked.lock().unwrap()), ["/a", "/git", "/yok", "/buyuk"], "{program}");
    }
    // Adı çözülemeyen sunucuya vekilsiz istek yapılmaz.
    if ["http_proxy", "all_proxy", "ALL_PROXY"].iter().all(|v| std::env::var_os(v).is_none()) {
        assert!(request(&Target::parse(&format!("http://127.0.0.1:{port}/")).unwrap(), &[], 10).is_err());
    }
}

#[cfg(test)]
#[test] fn wget_basliklari_okunur() {
    let text = "  HTTP/1.1 200 OK\n  Location: yok\n  HTTP/1.1 302 Found\n  Server: x\n  location: https://b.com/a:b\n0 redirections exceeded.";
    assert_eq!(wget_status(text), (302, Some("https://b.com/a:b".into())));
    assert_eq!(wget_status("wget: unable to resolve host address"), (0, None));
}

#[cfg(test)]
#[test] fn turkce_klavye_cozulur() {
    let s = |k: &str| k.chars().map(|c| Keysym::from_char(c).raw()).collect::<Vec<_>>();
    let mut keys = Keyboard { first: 8, per: 6, syms: vec![], dead: None };
    keys.syms.extend([s("iİiİ@İ"), s("qQqQ@Ω")].concat());
    keys.syms.extend([Keysym::dead_circumflex.raw(); 6]);
    keys.syms.extend([Keysym::KP_End.raw(), Keysym::KP_1.raw(), 0, 0, 0, 0]);
    let text = |k: &mut Keyboard, code, state| k.press(code, state).1.unwrap_or_default();
    assert_eq!((text(&mut keys, 8, 0), text(&mut keys, 8, 1), text(&mut keys, 8, 2), text(&mut keys, 9, 128)), ("i".into(), "İ".into(), "İ".into(), "@".into()));
    assert_eq!(text(&mut keys, 10, 0), "");
    assert_eq!(text(&mut keys, 8, 0), "î");
    assert_eq!((text(&mut keys, 10, 0), text(&mut keys, 9, 0)), ("".into(), "^q".into()));
    assert_eq!((text(&mut keys, 11, 16), keys.press(11, 0).0), ("1".into(), Some(Key::End)));
    assert_eq!(keys.press(9, 4).0, Some(Key::Char('q')));
}
