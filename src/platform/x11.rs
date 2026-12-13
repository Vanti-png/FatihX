// SPDX-License-Identifier: GPL-3.0-or-later
//! Linux katmanı. X11 ile doğrudan konuşur; Wayland oturumunda XWayland üzerinden çalışır.
//! Dosya penceresi, indirme ve ses için sistemdeki zenity, curl ve paplay gibi programlar kullanılır.
use super::{beep_wav, Area, Button, Event, FileAsk, Host, Key, Phase, Pointer, Screen, Win, WINS};
use crate::app::App;
use std::{
    collections::HashMap, path::PathBuf, io::{Read, Write}, os::{fd::AsRawFd, unix::net::{UnixListener, UnixStream}}, path::Path, process::{Child, Command, Stdio},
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
        // Başka pencereler açılıp öne geçince FatihX yeniden üste alınır.
        c.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY))?;
        let _ = c.randr_select_input(root, x11rb::protocol::randr::NotifyMask::SCREEN_CHANGE);
        Ok(Desktop { c, root, gc, wins, keyboard, before: NONE, cursors, passing: false })
    }
    fn copy(&self, w: &Surface, [x, y, r, b]: [i32; 4]) {
        let _ = self.c.copy_area(w.buffer, w.id, self.gc, x as i16, y as i16, x as i16, y as i16, (r - x) as u16, (b - y) as u16);
    }
    fn raise(c: &RustConnection, ids: &[Window]) { for id in ids { let _ = c.configure_window(*id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE)); } }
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
        if on == self.passing { return; }
        self.passing = on;
        let _ = pass(&self.c, self.wins[0].id, on);
        if on {
            if let Some(k) = self.keyboard { let _ = self.c.unmap_window(k); }
            else if self.before != NONE && self.c.get_input_focus().ok().and_then(|r| r.reply().ok()).is_some_and(|f| self.wins.iter().any(|w| w.id == f.focus)) {
                let _ = self.c.set_input_focus(InputFocus::POINTER_ROOT, self.before, CURRENT_TIME);
            }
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
        for (i, t) in pic.data_mut().chunks_exact_mut(4).enumerate() {
            let (px, py) = (x as u32 + i as u32 % w as u32, y as u32 + i as u32 / w as u32);
            if let Some(p) = image.get_pixel_checked(px, py) { t.copy_from_slice(&[p[0], p[1], p[2], 255]); }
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
        let map = c.get_keyboard_mapping(s.min_keycode, s.max_keycode - s.min_keycode + 1).ok().and_then(|r| r.reply().ok());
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
        let joined = self.dead.take().and_then(|pairs| { let v: Vec<char> = pairs.chars().collect(); v.chunks(2).find(|p| p[0] == c).map(|p| p[1]) });
        (key, Some(joined.unwrap_or(c).to_string()))
    }
}

#[derive(Clone, Copy, Default)]
struct Device { pressure: Option<(usize, f32, f32)>, eraser: bool }
struct Input { c: Rc<RustConnection>, root: Window, ids: Vec<Window>, devices: HashMap<u16, Device>, keys: Keyboard, hot: [Option<u8>; 3], raise: bool, pressure_name: Atom }
fn fixed(v: i32) -> f32 { v as f32 / 65536. }
impl Input {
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
                let device = self.device(e.sourceid);
                let pressure = device.pressure.and_then(|(n, min, max)| {
                    let set = |i: usize| e.valuator_mask.get(i / 32).is_some_and(|m| m & (1 << (i % 32)) != 0);
                    let v = e.axisvalues.get((0..n).filter(|i| set(*i)).count()).filter(|_| set(n))?;
                    Some((v.integral as f32 - min) / (max - min))
                });
                let button = match e.detail { _ if device.eraser => Button::Eraser, 2 => Button::Middle, 3 => Button::Right, _ => Button::Left };
                let phase = if press { Phase::Down(button) } else if release { Phase::Up } else { Phase::Move };
                out.push(Event::Pointer(Pointer { win, id: 0, phase, at, screen, touch: false, pressure, shift: e.mods.effective & 1 != 0 }));
            }
            X::XinputTouchBegin(e) | X::XinputTouchUpdate(e) | X::XinputTouchEnd(e) => {
                let Some(win) = self.win(e.event) else { return };
                let phase = match e.event_type { xinput::TOUCH_BEGIN_EVENT => Phase::Down(Button::Left), xinput::TOUCH_END_EVENT => Phase::Up, _ => Phase::Move };
                let (at, screen) = ([fixed(e.event_x), fixed(e.event_y)], [fixed(e.root_x), fixed(e.root_y)]);
                out.push(Event::Pointer(Pointer { win, id: e.detail | 0x1_0000, phase, at, screen, touch: true, pressure: None, shift: e.mods.effective & 1 != 0 }));
            }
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
            X::MappingNotify(_) => self.keys = Keyboard::load(&self.c),
            X::MapNotify(e) => self.raise |= !e.override_redirect && !self.ids.contains(&e.window),
            X::ConfigureNotify(e) => self.raise |= !e.override_redirect && !self.ids.contains(&e.window) && e.window != self.root,
            X::RandrScreenChangeNotify(_) => out.push(Event::Display),
            _ => {}
        }
    }
}

// ---- Ana döngü ------------------------------------------------------------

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

    let (c, number) = RustConnection::connect(None)?;
    let c = Rc::new(c);
    // Saydam pencereler için bir birleştirici gerekir; yoksa hafif olan xcompmgr başlatılır.
    let mut helper: Option<Child> = None;
    if !composited(&c, number) && !wayland() {
        helper = Command::new("xcompmgr").stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
        for _ in 0..40 { if composited(&c, number) { break; } std::thread::sleep(Duration::from_millis(50)); }
        if !composited(&c, number) { complain("Saydamlık kapalı olduğu için ekranın üstüne çizilemiyor. Masaüstü ayarlarından pencere birleştirmeyi (compositing) aç veya xcompmgr kur."); return Ok(()); }
    }
    let screen = c.setup().roots[number].clone();
    let host = Desktop::new(c.clone(), &screen)?;
    let mut input = Input { c: c.clone(), root: screen.root, ids: host.wins.iter().map(|w| w.id).collect(), devices: HashMap::new(), keys: Keyboard::load(&c), hot: [None; 3], raise: false, pressure_name: atom(&c, "Abs Pressure")? };
    input.hot = [Keysym::F9, Keysym::F10, Keysym::F11].map(|k| input.keys.code(k));
    for code in input.hot.into_iter().flatten() {
        for extra in [0u16, 2, 16, 18] { c.grab_key(true, screen.root, ModMask::from(4 | extra), code, GrabMode::ASYNC, GrabMode::ASYNC)?; }
    }
    let (wake, mut ring) = UnixStream::pair()?;
    wake.set_nonblocking(true)?;
    ring.set_nonblocking(true)?;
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
            while ring.read(&mut [0; 64]).is_ok_and(|n| n > 0) {}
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
    let _ = std::fs::remove_file(socket);
    if let Some(mut h) = helper { let _ = h.kill(); let _ = h.wait(); }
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
    let files = String::from_utf8_lossy(&out.stdout).lines().filter(|l| l.starts_with('/')).map(|l| {
        let mut p = PathBuf::from(l);
        if ask.save_as.is_some() && p.extension().is_none() { p.set_extension(ask.filter.1[0]); }
        p
    }).collect::<Vec<_>>();
    (!files.is_empty()).then_some(files)
}

/// Sistemin vekil sunucusu ve sertifikalarıyla indirir.
pub fn download(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let curl = ["-fsSL", "--connect-timeout", "10", "--max-time", "60", "--max-redirs", "8", "--proto", "=http,https", "-A", "FatihX/2.0", "-H", "Accept: image/*,text/html;q=0.9,*/*;q=0.5", "--", url];
    let spawn = |program: &str, args: &[&str]| Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
    let mut child = spawn("curl", &curl).or_else(|_| spawn("wget", &["-nv", "-O", "-", "--tries=1", "--timeout=20", "-U", "FatihX/2.0", "--", url])).map_err(|_| "İndirmek için curl kurulu olmalı.")?;
    let mut data = vec![];
    let read = child.stdout.take().map(|o| o.take(max as u64 + 1).read_to_end(&mut data));
    if data.len() > max { let _ = child.kill(); let _ = child.wait(); return Err("Görsel 40 MB sınırını aşıyor.".into()); }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() && matches!(read, Some(Ok(_))) { return Ok(data); }
    let text = String::from_utf8_lossy(&out.stderr).to_lowercase();
    let code = text.split("error").filter_map(|p| p.trim_start_matches([':', ' ']).get(..3)?.parse::<u16>().ok()).find(|c| *c >= 400);
    Err(code.map_or("İndirilemedi. İnternet bağlantısını kontrol et.".into(), |c| format!("Site bu bağlantıyı vermedi (hata {c}).")))
}

/// GIF penceresini ayrı bir programda açar; seçilen GIF'in adresini döner.
pub fn gif_window(url: &str, auto: bool, dir: &Path) -> Result<Option<String>, String> {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("fatihx-gif")));
    let program = beside.into_iter().chain([PathBuf::from("/usr/lib/fatihx/fatihx-gif")]).find(|p| p.exists()).ok_or("Bu kurulumda GIF penceresi yok. GIF’i tarayıcıdan indirip Dosyadan ekle.")?;
    let out = Command::new(program).args([url, if auto { "auto" } else { "pick" }]).arg(dir).output().map_err(|e| e.to_string())?;
    if !out.status.success() { return Err("GIF penceresi açılamadı. libwebkit2gtk-4.1-0 paketi kurulu olmalı.".into()); }
    Ok(Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty()))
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
    assert_eq!((text(&mut keys, 11, 16), keys.press(11, 0).0), ("1".into(), Some(Key::End)));
    assert_eq!(keys.press(9, 4).0, Some(Key::Char('q')));
}
