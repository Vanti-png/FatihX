// SPDX-License-Identifier: GPL-3.0-or-later
//! Windows katmanı: saydam pencereler, fare/parmak/kalem, tepsi simgesi, dosya penceresi, indirme.
//! Windows 8 ve sonrasına özgü işlevler çalışırken aranır; bulunmazsa program Windows 7'de de açılır.
use super::*;
use crate::{app::App, sites::{is_local_ip, Reply, Target, LOCAL}};
use std::{cell::RefCell, ffi::{c_void, OsString}, mem::{size_of, zeroed}, os::windows::{ffi::OsStringExt, process::CommandExt}, net::IpAddr, ptr::{null, null_mut}, sync::{atomic::{AtomicBool, Ordering::Relaxed}, OnceLock}, time::{Duration, Instant}};
use windows_sys::{core::*, Win32::{
    Foundation::*, Graphics::Gdi::*, Media::Audio::*, Networking::WinHttp::*,
    System::{Com::*, LibraryLoader::*, SystemInformation::GetLocalTime, Threading::*},
    UI::{Controls::{Dialogs::*, WM_MOUSELEAVE}, Input::{KeyboardAndMouse::*, Pointer::*}, Shell::*, WindowsAndMessaging::*},
}};

const CLASS: PCWSTR = w!("FatihXPencere");
/// Çubuk gizliyken görev çubuğunda duran, hep simge durumundaki pencere.
const TASK_CLASS: PCWSTR = w!("FatihXGorev");
const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW: u32 = WM_APP + 2;
/// Windows 7'de parmakla uzun basmayı bekletmeyi ve dalga efektini kapatır.
const WM_TABLET_QUERYSYSTEMGESTURESTATUS: u32 = 0x02cc;

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn from_wide(s: &[u16]) -> String { String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())]) }

type InfoFn = unsafe extern "system" fn(u32, *mut POINTER_INFO) -> BOOL;
type PenFn = unsafe extern "system" fn(u32, *mut POINTER_PEN_INFO) -> BOOL;
type HistoryFn = unsafe extern "system" fn(u32, *mut u32, *mut POINTER_INFO) -> BOOL;
type DpiFn = unsafe extern "system" fn(HMONITOR, i32, *mut u32, *mut u32) -> HRESULT;
type AwareFn = unsafe extern "system" fn(isize) -> BOOL;
struct Late { info: Option<InfoFn>, pen: Option<PenFn>, history: Option<HistoryFn>, dpi: Option<DpiFn>, aware: Option<AwareFn> }
fn late() -> &'static Late {
    static L: OnceLock<Late> = OnceLock::new();
    L.get_or_init(|| unsafe {
        let user = GetModuleHandleW(w!("user32.dll"));
        let core = LoadLibraryExW(w!("shcore.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        let find = |m: HMODULE, n: PCSTR| if m.is_null() { None } else { GetProcAddress(m, n) };
        // SAFETY: imzalar Windows belgelerindeki bildirimlerle aynıdır.
        Late {
            info: std::mem::transmute(find(user, s!("GetPointerInfo"))), pen: std::mem::transmute(find(user, s!("GetPointerPenInfo"))),
            history: std::mem::transmute(find(user, s!("GetPointerInfoHistory"))), dpi: std::mem::transmute(find(core, s!("GetDpiForMonitor"))),
            aware: std::mem::transmute(find(user, s!("SetProcessDpiAwarenessContext"))),
        }
    })
}

// ---- Pencere iletileri ----------------------------------------------------

struct Shared { queue: Vec<Event>, hwnds: [HWND; 6], cursors: [Cursor; 6], inside: Option<Win>, held: Option<Button>, high: u16, taskbar: u32 }
thread_local! { static SHARED: RefCell<Shared> = const { RefCell::new(Shared { queue: vec![], hwnds: [null_mut(); 6], cursors: [Cursor::Arrow; 6], inside: None, held: None, high: 0, taskbar: 0 }) }; }
fn shared<T>(f: impl FnOnce(&mut Shared) -> T) -> T { SHARED.with(|s| f(&mut s.borrow_mut())) }
fn push(e: Event) { shared(|s| s.queue.push(e)); }
fn win_of(h: HWND) -> Option<Win> { shared(|s| s.hwnds.iter().position(|x| *x == h && !h.is_null()).map(|i| WINS[i])) }
fn down(vk: VIRTUAL_KEY) -> bool { unsafe { GetKeyState(vk as i32) < 0 } }

fn point(l: LPARAM) -> [i32; 2] { [l as i16 as i32, (l >> 16) as i16 as i32] }
fn mouse_event(h: HWND, win: Win, phase: Phase, l: LPARAM) {
    let [x, y] = point(l);
    let mut p = POINT { x, y };
    unsafe { ClientToScreen(h, &mut p); }
    push(Event::Pointer(Pointer { win, id: 0, phase, at: [x as f32, y as f32], screen: [p.x as f32, p.y as f32], touch: false, pressure: None, shift: down(VK_SHIFT) }));
}
/// Parmak ve kalem. Tanınmayan bir işaretçiyse false döner ve Windows onu fareye çevirir.
fn pointer_event(h: HWND, win: Win, msg: u32, w: WPARAM) -> bool {
    let id = w as u16 as u32;
    let mut info: POINTER_INFO = unsafe { zeroed() };
    let Some(get) = late().info else { return false };
    let known = unsafe { get(id, &mut info) } != 0;
    if msg == WM_POINTERCAPTURECHANGED || (!known && msg == WM_POINTERUP) {
        // İşaretçi elden alındı: hareket bitirilir ama ekran dışında bittiği için hiçbir şeye tıklanmış sayılmaz.
        push(Event::Pointer(Pointer { win, id, phase: Phase::Up, at: [-9999.; 2], screen: [-9999.; 2], touch: true, pressure: None, shift: false }));
        return true;
    }
    if !known { return false; }
    let is_pen = info.pointerType == PT_PEN;
    if !is_pen && info.pointerType != PT_TOUCH { return false; }
    let (mut pressure, mut button) = (None, Button::Left);
    if let Some(get) = late().pen.filter(|_| is_pen) {
        let mut pen: POINTER_PEN_INFO = unsafe { zeroed() };
        if unsafe { get(id, &mut pen) } != 0 {
            if pen.penMask & PEN_MASK_PRESSURE != 0 { pressure = Some(pen.pressure as f32 / 1024.); }
            if pen.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0 { button = Button::Eraser; } else if pen.penFlags & PEN_FLAG_BARREL != 0 { button = Button::Right; }
        }
    }
    let phase = match msg { WM_POINTERDOWN => Phase::Down(button), WM_POINTERUP => Phase::Up, _ => Phase::Move };
    let send = |p: POINT, phase| {
        let mut c = p;
        unsafe { ScreenToClient(h, &mut c); }
        push(Event::Pointer(Pointer { win, id, phase, at: [c.x as f32, c.y as f32], screen: [p.x as f32, p.y as f32], touch: !is_pen, pressure, shift: down(VK_SHIFT) }));
    };
    // Bilgisayar yetişemediğinde birleştirilen ara noktalar da alınır ki çizgi köşeli olmasın.
    if let (Phase::Move, Some(get)) = (phase, late().history.filter(|_| info.historyCount > 1)) {
        let mut all: [POINTER_INFO; 64] = unsafe { zeroed() };
        let mut n = info.historyCount.min(64);
        if unsafe { get(id, &mut n, all.as_mut_ptr()) } != 0 {
            for p in all[..n.min(64) as usize].iter().rev() { send(p.ptPixelLocation, phase); }
            return true;
        }
    }
    send(info.ptPixelLocation, phase);
    true
}
fn key_of(vk: u16) -> Option<Key> {
    Some(match vk {
        VK_ESCAPE => Key::Esc, VK_RETURN => Key::Enter, VK_BACK => Key::Backspace, VK_DELETE => Key::Delete, VK_LEFT => Key::Left, VK_RIGHT => Key::Right,
        VK_UP => Key::Up, VK_DOWN => Key::Down, VK_HOME => Key::Home, VK_END => Key::End, VK_PRIOR => Key::PageUp, VK_NEXT => Key::PageDown,
        0x41..=0x5a => Key::Char((vk as u8 + 32) as char),
        _ => return None,
    })
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(win) = win_of(h) else { return DefWindowProcW(h, msg, w, l) };
    match msg {
        WM_MOUSEMOVE => {
            if shared(|s| s.inside.replace(win)) != Some(win) {
                TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
            }
            mouse_event(h, win, Phase::Move, l);
        }
        WM_MOUSELEAVE => { shared(|s| if s.inside == Some(win) { s.inside = None; }); push(Event::Leave(win)); }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            SetCapture(h);
            // Sürüklerken basılan ikinci tuş, ilkinin hareketini etkilemez.
            let button = match msg { WM_LBUTTONDOWN => Button::Left, WM_RBUTTONDOWN => Button::Right, _ => Button::Middle };
            if shared(|s| s.held.is_none().then(|| s.held = Some(button))).is_some() { mouse_event(h, win, Phase::Down(button), l); }
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            let button = match msg { WM_LBUTTONUP => Button::Left, WM_RBUTTONUP => Button::Right, _ => Button::Middle };
            if shared(|s| s.held.take_if(|b| *b == button)).is_some() { mouse_event(h, win, Phase::Up, l); }
            if w & 0x13 == 0 { ReleaseCapture(); }
        }
        // Yakalama başkasına geçtiyse yarım kalan hareket bitirilir.
        WM_CAPTURECHANGED => if shared(|s| s.held.take()).is_some() {
            let mut p = zeroed();
            GetCursorPos(&mut p);
            ScreenToClient(h, &mut p);
            mouse_event(h, win, Phase::Up, (p.x as u16 as isize) | ((p.y as u16 as isize) << 16));
        }
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERCAPTURECHANGED => {
            if !pointer_event(h, win, msg, w) { return DefWindowProcW(h, msg, w, l); }
        }
        WM_TABLET_QUERYSYSTEMGESTURESTATUS => return 0x0009_0219,
        WM_MOUSEWHEEL => {
            let [x, y] = point(l);
            let target = win_of(WindowFromPoint(POINT { x, y })).unwrap_or(win);
            push(Event::Wheel { win: target, at: [x as f32, y as f32], delta: (w >> 16) as i16 as f32 / 120. });
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let alt = down(VK_MENU);
            if msg == WM_SYSKEYDOWN && w as u16 == VK_F4 { push(Event::Quit); return 0; }
            // AltGr, Ctrl+Alt olarak gelir; kısayol sayılmaz.
            if let Some(key) = key_of(w as u16) { push(Event::Key { key, ctrl: down(VK_CONTROL) && !alt, shift: down(VK_SHIFT), alt }); }
        }
        WM_CHAR => {
            let unit = w as u16;
            let high = shared(|s| std::mem::replace(&mut s.high, if (0xd800..0xdc00).contains(&unit) { unit } else { 0 }));
            if (0xd800..0xdc00).contains(&unit) { return 0; }
            let text = if high != 0 { String::from_utf16_lossy(&[high, unit]) } else { String::from_utf16_lossy(&[unit]) };
            if !text.chars().any(char::is_control) { push(Event::Text(text)); }
        }
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_SETCURSOR => {
            let id = match shared(|s| s.cursors[win as usize]) {
                Cursor::Arrow => IDC_ARROW, Cursor::Cross => IDC_CROSS, Cursor::Text => IDC_IBEAM, Cursor::UpDown => IDC_SIZENS,
                Cursor::Hidden => { SetCursor(null_mut()); return 1; }
            };
            SetCursor(LoadCursorW(null_mut(), id));
            return 1;
        }
        WM_DROPFILES => {
            let (drop, mut files) = (w as HDROP, vec![]);
            for i in 0..DragQueryFileW(drop, u32::MAX, null_mut(), 0) {
                let mut buf = vec![0u16; DragQueryFileW(drop, i, null_mut(), 0) as usize + 1];
                let n = DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32) as usize;
                files.push(OsString::from_wide(&buf[..n]).into());
            }
            DragFinish(drop);
            push(Event::Files(files));
        }
        WM_HOTKEY => push([Event::ToggleMouse, Event::Clear, Event::Screenshot][w.min(2)].clone()),
        WM_DISPLAYCHANGE | WM_DPICHANGED => if win == Win::Overlay { push(Event::Display); },
        WM_SETTINGCHANGE => if win == Win::Overlay && w as u32 == SPI_SETWORKAREA { push(Event::Display); },
        WM_SHOW => push(Event::ShowBar),
        WM_TRAY => match l as u32 { WM_LBUTTONUP => push(Event::ShowBar), WM_RBUTTONUP => tray_menu(h), _ => {} },
        WM_CLOSE => push(Event::Quit),
        WM_QUERYENDSESSION => return 1,
        WM_ENDSESSION => if w != 0 { PostQuitMessage(0); },
        _ if msg != 0 && msg == shared(|s| s.taskbar) => tray(h, NIM_ADD),
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}

unsafe extern "system" fn task_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // Düğmeye tıklanınca pencere açılmaz, araç çubuğu geri gelir.
        WM_QUERYOPEN => { push(Event::ShowBar); 0 }
        WM_SYSCOMMAND if matches!(w as u32 & 0xfff0, SC_RESTORE | SC_MAXIMIZE) => { push(Event::ShowBar); 0 }
        WM_CLOSE => { push(Event::Quit); 0 }
        _ => DefWindowProcW(h, msg, w, l),
    }
}
/// 1 numaralı kaynak build.rs ile eklenen program simgesidir.
unsafe fn app_icon(size: i32) -> HICON {
    let icon = LoadImageW(GetModuleHandleW(null()), 1 as PCWSTR, IMAGE_ICON, size, size, LR_SHARED);
    if icon.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { icon }
}

fn tray(h: HWND, action: NOTIFY_ICON_MESSAGE) {
    unsafe {
        let mut d: NOTIFYICONDATAW = zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        (d.hWnd, d.uID, d.uFlags, d.uCallbackMessage) = (h, 1, NIF_ICON | NIF_MESSAGE | NIF_TIP, WM_TRAY);
        d.hIcon = app_icon(GetSystemMetrics(SM_CXSMICON));
        let mut tip = [0u16; 128];
        for (to, c) in tip.iter_mut().zip("FatihX".encode_utf16()) { *to = c; }
        d.szTip = tip;
        Shell_NotifyIconW(action, &d);
    }
}
unsafe fn tray_menu(h: HWND) {
    let menu = CreatePopupMenu();
    for (id, text) in [(1, w!("Araç çubuğunu göster")), (2, w!("Fare / kalem\tCtrl+F9")), (3, w!("Sayfayı temizle\tCtrl+F10")), (4, w!("Ekran resmi\tCtrl+F11")), (0, null()), (5, w!("FatihX’i kapat"))] {
        AppendMenuW(menu, if id == 0 { MF_SEPARATOR } else { MF_STRING }, id, text);
    }
    let mut p = zeroed();
    GetCursorPos(&mut p);
    // Öne alınmazsa menü dışarı tıklanınca kapanmaz.
    SetForegroundWindow(h);
    let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, h, null());
    DestroyMenu(menu);
    let all = [Event::ShowBar, Event::ToggleMouse, Event::Clear, Event::Screenshot, Event::Quit];
    if picked > 0 { push(all[picked as usize - 1].clone()); }
}

// ---- Pencereler -----------------------------------------------------------

/// Pencerenin ekrandaki görüntüsünü tutan bellek.
struct Surface { hwnd: HWND, dc: HDC, bmp: HBITMAP, bits: *mut u8, area: Area, dirty: Vec<RECT>, full: bool }
pub struct Desktop { wins: Vec<Surface>, before: HWND, task: HWND }

impl Surface {
    fn resize(&mut self, [_, _, w, h]: Area) {
        unsafe {
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w.max(1), biHeight: -h.max(1), biPlanes: 1, biBitCount: 32, ..zeroed() };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            // Eski, küçük bellek yeni boyutla kullanılmasın; sonraki yerleştirmede yeniden denenir.
            if bmp.is_null() { self.bits = null_mut(); return; }
            SelectObject(self.dc, bmp);
            if !self.bmp.is_null() { DeleteObject(self.bmp); }
            (self.bmp, self.bits, self.full) = (bmp, bits.cast(), true);
        }
    }
}
impl Desktop {
    fn new() -> Desktop {
        unsafe {
            let instance = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: CLASS, ..zeroed() });
            let mut wins: Vec<Surface> = vec![];
            for w in WINS {
                let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | if w == Win::Overlay || w == Win::Tip { WS_EX_TRANSPARENT } else { 0 };
                // Çizim katmanına ait oldukları için küçük pencereler hep onun üstünde kalır.
                let owner = wins.first().map_or(null_mut(), |s| s.hwnd);
                let hwnd = CreateWindowExW(ex, CLASS, w!("FatihX"), WS_POPUP, 0, 0, 1, 1, owner, null_mut(), instance, null());
                shared(|s| s.hwnds[w as usize] = hwnd);
                DragAcceptFiles(hwnd, 1);
                wins.push(Surface { hwnd, dc: CreateCompatibleDC(null_mut()), bmp: null_mut(), bits: null_mut(), area: [0; 4], dirty: vec![], full: true });
            }
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(task_proc), hInstance: instance, lpszClassName: TASK_CLASS, hIcon: app_icon(GetSystemMetrics(SM_CXICON)), ..zeroed() });
            let task = CreateWindowExW(WS_EX_APPWINDOW, TASK_CLASS, w!("FatihX"), WS_OVERLAPPED | WS_SYSMENU | WS_MINIMIZEBOX, 0, 0, 1, 1, null_mut(), null_mut(), instance, null());
            SendMessageW(task, WM_SETICON, ICON_SMALL as WPARAM, app_icon(GetSystemMetrics(SM_CXSMICON)) as LPARAM);
            Desktop { wins, before: null_mut(), task }
        }
    }
}
impl Host for Desktop {
    fn screens(&self) -> Vec<Screen> {
        unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
            let mut i: MONITORINFO = zeroed();
            i.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(m, &mut i) == 0 { return 1; }
            let area = |r: RECT| [r.left, r.top, r.right - r.left, r.bottom - r.top];
            let (mut x, mut y) = (96, 96);
            if !late().dpi.is_some_and(|f| f(m, 0, &mut x, &mut y) == 0) {
                let dc = GetDC(null_mut());
                x = if dc.is_null() { 96 } else { GetDeviceCaps(dc, LOGPIXELSX as i32) as u32 };
                if !dc.is_null() { ReleaseDC(null_mut(), dc); }
            }
            let out = &mut *(out as *mut Vec<Screen>);
            let s = Screen { area: area(i.rcMonitor), work: area(i.rcWork), scale: (x as f32 / 96.).clamp(1., 5.) };
            if i.dwFlags & 1 != 0 { out.insert(0, s) } else { out.push(s) }
            1
        }
        let mut out: Vec<Screen> = vec![];
        unsafe { EnumDisplayMonitors(null_mut(), null(), Some(add), &mut out as *mut _ as LPARAM); }
        out
    }
    fn place(&mut self, win: Win, area: Area) {
        let s = &mut self.wins[win as usize];
        let old = std::mem::replace(&mut s.area, area);
        // Boyut değiştiyse yer ve görüntü `flush` içinde birlikte güncellenir, titreme olmaz.
        if old[2..] != area[2..] || s.bits.is_null() { s.resize(area); } else if !s.full { unsafe { SetWindowPos(s.hwnd, null_mut(), area[0], area[1], 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); } }
    }
    fn show(&mut self, win: Win, on: bool) {
        unsafe { SetWindowPos(self.wins[win as usize].hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW }); }
    }
    fn present(&mut self, win: Win, x: i32, y: i32, pic: &Pixmap) {
        let s = &mut self.wins[win as usize];
        let (w, h) = (s.area[2], s.area[3]);
        let (cols, rows) = ((pic.width() as i32).min(w - x), (pic.height() as i32).min(h - y));
        if s.bits.is_null() || x < 0 || y < 0 || cols <= 0 || rows <= 0 { return; }
        // Tümüyle saydam yere dokunulunca alttaki program etkilenmesin diye çizim katmanı görünmez derecede doludur.
        let floor = if win == Win::Overlay { 0x0100_0000u32 } else { 0 };
        for r in 0..rows {
            let from = &pic.data()[(r as usize * pic.width() as usize) * 4..][..cols as usize * 4];
            // SAFETY: satır, yukarıda sınırlanan boyutla w*h piksellik DIB'in içindedir.
            let to = unsafe { std::slice::from_raw_parts_mut(s.bits.cast::<u32>().add(((y + r) * w + x) as usize), cols as usize) };
            for (t, f) in to.iter_mut().zip(from.chunks_exact(4)) {
                let v = u32::from_le_bytes([f[2], f[1], f[0], f[3]]);
                *t = if v == 0 { floor } else { v };
            }
        }
        match s.dirty.last_mut() {
            Some(d) if d.left == x && d.right == x + cols && d.bottom == y => d.bottom = y + rows,
            _ => s.dirty.push(RECT { left: x, top: y, right: x + cols, bottom: y + rows }),
        }
    }
    fn flush(&mut self, win: Win) {
        let s = &mut self.wins[win as usize];
        let dirty = std::mem::take(&mut s.dirty);
        if s.bits.is_null() { return; }
        let [x, y, w, h] = s.area;
        let (pos, size, from) = (POINT { x, y }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let send = |rect: *const RECT| unsafe {
            GdiFlush();
            UpdateLayeredWindowIndirect(s.hwnd, &UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32, hdcDst: null_mut(), pptDst: &pos, psize: &size, hdcSrc: s.dc, pptSrc: &from, crKey: 0, pblend: &blend,
                dwFlags: ULW_ALPHA, prcDirty: rect,
            })
        };
        if std::mem::take(&mut s.full) { send(null()); } else { for r in &dirty { send(r); } }
    }
    fn pass_through(&mut self, on: bool) {
        let h = self.wins[0].hwnd;
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            let new = if on { ex | WS_EX_TRANSPARENT } else { ex & !WS_EX_TRANSPARENT };
            if new != ex { SetWindowLongPtrW(h, GWL_EXSTYLE, new as _); }
            // Sunum programları kendini öne alabildiği için her geçişte en üste dönülür.
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            if on && win_of(GetForegroundWindow()).is_some() && IsWindow(self.before) != 0 { SetForegroundWindow(self.before); }
        }
    }
    fn taskbar(&mut self, on: bool) { unsafe { ShowWindow(self.task, if on { SW_SHOWMINNOACTIVE } else { SW_HIDE }); } }
    fn focus(&mut self, win: Win) {
        unsafe {
            let now = GetForegroundWindow();
            if win_of(now).is_none() { self.before = now; }
            let h = self.wins[win as usize].hwnd;
            if now != h { SetForegroundWindow(h); }
            SetFocus(h);
        }
    }
    fn cursor(&mut self, win: Win, cursor: Cursor) {
        shared(|s| s.cursors[win as usize] = cursor);
        unsafe {
            let mut p = zeroed();
            GetCursorPos(&mut p);
            let h = self.wins[win as usize].hwnd;
            if WindowFromPoint(p) == h { SendMessageW(h, WM_SETCURSOR, h as WPARAM, HTCLIENT as LPARAM); }
        }
    }
    fn mouse(&self) -> [f32; 2] { unsafe { let mut p = zeroed(); GetCursorPos(&mut p); [p.x as f32, p.y as f32] } }
    fn capture(&mut self, [x, y, w, h]: Area) -> Result<Pixmap, String> {
        unsafe {
            let screen = GetDC(null_mut());
            let mut s = Surface { hwnd: null_mut(), dc: CreateCompatibleDC(screen), bmp: null_mut(), bits: null_mut(), area: [0; 4], dirty: vec![], full: false };
            s.resize([0, 0, w, h]);
            let ok = !s.bits.is_null() && BitBlt(s.dc, 0, 0, w, h, screen, x, y, SRCCOPY | CAPTUREBLT) != 0;
            GdiFlush();
            let pic = Pixmap::new(w as u32, h as u32).filter(|_| ok).map(|mut pic| {
                let from = std::slice::from_raw_parts(s.bits, (w * h * 4) as usize);
                for (t, f) in pic.data_mut().chunks_exact_mut(4).zip(from.chunks_exact(4)) { t.copy_from_slice(&[f[2], f[1], f[0], 255]); }
                pic
            });
            DeleteDC(s.dc);
            if !s.bmp.is_null() { DeleteObject(s.bmp); }
            ReleaseDC(null_mut(), screen);
            pic.ok_or_else(|| "Ekran görüntüsü alınamadı.".into())
        }
    }
}

pub fn run() {
    unsafe {
        let mutex = CreateMutexW(null(), 0, w!("FatihX-tek-kopya"));
        if GetLastError() == ERROR_ALREADY_EXISTS && std::env::var_os("FATIHX_DATA").is_none() {
            PostMessageW(FindWindowW(CLASS, null()), WM_SHOW, 0, 0);
            CloseHandle(mutex);
            return;
        }
        if !late().aware.is_some_and(|f| f(-4) != 0 || f(-3) != 0) { SetProcessDPIAware(); }
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        crate::update::clean(&data_dir());
        let host = Desktop::new();
        let main = host.wins[0].hwnd;
        shared(|s| s.taskbar = RegisterWindowMessageW(w!("TaskbarCreated")));
        tray(main, NIM_ADD);
        for (i, key) in [VK_F9, VK_F10, VK_F11].into_iter().enumerate() { RegisterHotKey(main, i as i32, MOD_CONTROL | MOD_NOREPEAT, key as u32); }
        let target = main as usize;
        let mut app = App::new(Box::new(host), std::sync::Arc::new(move || { PostMessageW(target as HWND, WM_NULL, 0, 0); }), data_dir());
        let mut msg = zeroed();
        'main: loop {
            let wait = app.tick();
            if app.quit { break; }
            let ms = wait.map_or(INFINITE, |d| d.as_millis().min(60_000) as u32 + 1);
            MsgWaitForMultipleObjectsEx(0, null(), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            // Yoğun girdide de ekran düzenli yenilensin diye tek seferde en çok 10 ms iş alınır.
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(10) && PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT { break 'main; }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                for e in shared(|s| std::mem::take(&mut s.queue)) { app.event(e); }
            }
        }
        app.save_settings();
        tray(main, NIM_DELETE);
        // Yeni sürüm ve kurulumu, program hâlâ açık sanmasın.
        CloseHandle(mutex);
        if let Some(l) = app.after.take() { l.start(); }
    }
}

// ---- Sistem işlevleri -----------------------------------------------------

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("FATIHX_DATA") { return d.into(); }
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_else(|| ".".into())).join("FatihX")
}
pub fn pictures_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    let found = unsafe { SHGetFolderPathW(null_mut(), CSIDL_MYPICTURES as i32, null_mut(), 0, buf.as_mut_ptr()) } == 0 && buf[0] != 0;
    if found { from_wide(&buf).into() } else { PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_else(|| ".".into())).join("Pictures") }
}
/// Dosya adlarında kullanılan yerel tarih ve saat.
pub fn stamp() -> String {
    let t = unsafe { let mut t = zeroed(); GetLocalTime(&mut t); t };
    format!("{}-{:02}-{:02}_{:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}
pub fn open_url(url: &'static str) { unsafe { ShellExecuteW(null_mut(), w!("open"), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL); } }
pub fn beep() {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    unsafe { PlaySoundW(WAV.get_or_init(beep_wav).as_ptr().cast(), null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT); }
}

/// Dokunmatik klavyeyi, zaten açık değilse gösterir.
pub fn show_keyboard() {
    std::thread::spawn(|| unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        // COM nesnesinin sanal tablosundaki n. işlev.
        unsafe fn method(object: *mut c_void, n: usize) -> *const c_void { *(*object.cast::<*const *const c_void>()).add(n) }
        type Release = unsafe extern "system" fn(*mut c_void) -> u32;
        type Call = unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT;
        let create = |clsid: GUID, iid: GUID, context| { let mut o = null_mut(); if CoCreateInstance(&clsid, null_mut(), context, &iid, &mut o) < 0 { null_mut() } else { o } };
        // IFrameworkInputPane::Location
        let pane = create(GUID::from_u128(0xD5120AA3_46BA_44C5_822D_CA8092C1FC72), GUID::from_u128(0x5752238B_24F0_495A_82F1_2FD593056796), CLSCTX_INPROC_SERVER);
        if !pane.is_null() {
            let mut r: RECT = zeroed();
            std::mem::transmute::<*const c_void, Call>(method(pane, 6))(pane, (&mut r as *mut RECT).cast());
            std::mem::transmute::<*const c_void, Release>(method(pane, 2))(pane);
            if r.bottom > r.top { return; }
        }
        // ITipInvocation::Toggle
        let tip = create(GUID::from_u128(0x4CE576FA_83DC_4F88_951C_9D0782B4E376), GUID::from_u128(0x37C994E7_432B_4834_A2F7_DCE1F13B834B), CLSCTX_INPROC_HANDLER | CLSCTX_LOCAL_SERVER);
        if !tip.is_null() {
            std::mem::transmute::<*const c_void, Call>(method(tip, 3))(tip, GetDesktopWindow());
            std::mem::transmute::<*const c_void, Release>(method(tip, 2))(tip);
            return;
        }
        let root = std::env::var("CommonProgramW6432").or_else(|_| std::env::var("CommonProgramFiles")).unwrap_or_default();
        ShellExecuteW(null_mut(), w!("open"), wide(&format!("{root}\\microsoft shared\\ink\\TabTip.exe")).as_ptr(), null(), null(), SW_SHOWNORMAL);
    });
}

/// Dosya penceresini açar ve kapanana kadar bekler; ayrı iş parçacığında çağrılır.
pub fn file_dialog(ask: FileAsk) -> Option<Vec<PathBuf>> {
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let owner = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("STATIC"), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null());
        let mask: Vec<String> = ask.filter.1.iter().map(|e| format!("*.{e}")).collect();
        let filter = wide(&format!("{}\0{}\0", ask.filter.0, mask.join(";")));
        let mut buf = vec![0u16; 32768];
        for (to, c) in buf.iter_mut().zip(ask.save_as.as_deref().unwrap_or("").encode_utf16()) { *to = c; }
        let (title, ext) = (wide(ask.title), wide(ask.filter.1[0]));
        let mut d: OPENFILENAMEW = zeroed();
        d.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        (d.hwndOwner, d.lpstrFilter, d.lpstrFile, d.nMaxFile, d.lpstrTitle, d.lpstrDefExt) = (owner, filter.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, title.as_ptr(), ext.as_ptr());
        d.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST | if ask.many { OFN_ALLOWMULTISELECT } else { 0 };
        let ok = if ask.save_as.is_some() { d.Flags |= OFN_OVERWRITEPROMPT; GetSaveFileNameW(&mut d) } else { d.Flags |= OFN_FILEMUSTEXIST; GetOpenFileNameW(&mut d) };
        DestroyWindow(owner);
        if ok == 0 { return None; }
        // Çoklu seçimde önce klasör, ardından dosya adları gelir.
        let mut parts: Vec<PathBuf> = buf.split(|c| *c == 0).take_while(|p| !p.is_empty()).map(|p| OsString::from_wide(p).into()).collect();
        if parts.len() > 1 { let dir = parts.remove(0); parts = parts.iter().map(|f| dir.join(f)).collect(); }
        Some(parts)
    }
}

struct Web(*mut c_void);
impl Drop for Web { fn drop(&mut self) { unsafe { WinHttpCloseHandle(self.0); } } }
/// Ad denetlendikten sonra yerel bir IP'ye çevrilirse (DNS rebinding) bağlantıyı istek gitmeden keser.
/// Vekil sunucu kullanılırken çözülen ad vekilin adıdır; o yerel ağda olabilir.
///
/// Windows, kesilen bir bağlantıyı havuzda tutup aynı adrese giden sonraki isteğe verebilir. O istekte bağlanma
/// bildirimi gelmez, IP denetlenemez; `checked` olmadan gönderilmek istenen istek bu yüzden kesilir (`stale`).
#[derive(Default)]
struct Guard { host: String, direct: AtomicBool, checked: AtomicBool, blocked: AtomicBool, stale: AtomicBool }
unsafe extern "system" fn guard(request: *mut c_void, context: usize, status: u32, info: *mut c_void, _: u32) {
    if context == 0 { return; }
    let g = &*(context as *const Guard);
    let stop = |why: &AtomicBool| if !g.blocked.load(Relaxed) && !g.stale.load(Relaxed) { why.store(true, Relaxed); WinHttpCloseHandle(request); };
    if status == WINHTTP_CALLBACK_STATUS_SENDING_REQUEST { if !g.checked.load(Relaxed) { stop(&g.stale); } return; }
    if info.is_null() { return; }
    let info = info as *const u16;
    let text = from_wide(std::slice::from_raw_parts(info, (0..).take_while(|i| *info.add(*i) != 0).count()));
    let text = text.trim_matches(['[', ']']);
    if status == WINHTTP_CALLBACK_STATUS_RESOLVING_NAME { g.direct.store(text.eq_ignore_ascii_case(&g.host), Relaxed); }
    if status == WINHTTP_CALLBACK_STATUS_CONNECTING_TO_SERVER {
        g.checked.store(true, Relaxed);
        let local = text.split('%').next().and_then(|ip| ip.parse().ok()).is_some_and(is_local_ip);
        if local && g.direct.load(Relaxed) { stop(&g.blocked); }
    }
}
/// Sistem vekil sunucusu ve sertifikalarıyla tek istek yapar; okul ağlarında da çalışır.
pub fn request(to: &Target, _: &[IpAddr], max: usize) -> Result<Reply, String> {
    // Havuzdan gelen bağlantı kesilince havuzdan da düşer; sonraki deneme yeni bağlantı kurar.
    (0..8).find_map(|_| attempt(to, max).transpose()).unwrap_or_else(|| Err(FAILED.into()))
}
const FAILED: &str = "İndirilemedi. İnternet bağlantısını kontrol et.";
/// Denetlenmemiş bir bağlantı geldiği için istek gönderilmediyse None.
fn attempt(to: &Target, max: usize) -> Result<Option<Reply>, String> {
    let fail = || FAILED.to_string();
    let open = |h: *mut c_void| if h.is_null() { Err(fail()) } else { Ok(Web(h)) };
    unsafe {
        let (host, path) = (wide(&to.name()), wide(&to.path));
        // Otomatik vekil ayarı Windows 8.1 ile geldi; eskisinde sistem varsayılanına düşülür.
        let session = [WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY].into_iter().map(|kind| WinHttpOpen(w!("FatihX/2.0"), kind, null(), null(), 0)).find(|h| !h.is_null());
        let session = open(session.unwrap_or(null_mut()))?;
        let tls = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2;
        if WinHttpSetOption(session.0, WINHTTP_OPTION_SECURE_PROTOCOLS, (&(tls | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3) as *const u32).cast(), 4) == 0 {
            WinHttpSetOption(session.0, WINHTTP_OPTION_SECURE_PROTOCOLS, (&tls as *const u32).cast(), 4);
        }
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 20_000);
        let connection = open(WinHttpConnect(session.0, host.as_ptr(), to.port, 0))?;
        // İstekten önce tanımlanır ki ondan sonra silinsin.
        let seen = Box::new(Guard { host: to.host.clone(), ..Default::default() });
        let request = open(WinHttpOpenRequest(connection.0, w!("GET"), path.as_ptr(), null(), null(), null(), if to.https { WINHTTP_FLAG_SECURE } else { 0 }))?;
        // Yönlendirmeyi `follow` izler; otomatik izleme kapatılamazsa istek yapılmaz.
        if WinHttpSetOption(request.0, WINHTTP_OPTION_REDIRECT_POLICY, (&WINHTTP_OPTION_REDIRECT_POLICY_NEVER as *const u32).cast(), 4) == 0 { return Err(fail()); }
        // Bağlantılar havuza bırakılmaz; yoksa aynı siteye giden sonraki istek boşuna yeniden denenirdi.
        WinHttpSetOption(request.0, WINHTTP_OPTION_DISABLE_FEATURE, (&WINHTTP_DISABLE_KEEP_ALIVE as *const u32).cast(), 4);
        // Denetim kurulamazsa istek yapılmaz.
        let events = WINHTTP_CALLBACK_STATUS_RESOLVING_NAME | WINHTTP_CALLBACK_STATUS_CONNECTING_TO_SERVER | WINHTTP_CALLBACK_STATUS_SENDING_REQUEST;
        if WinHttpSetStatusCallback(request.0, Some(guard), events, 0).is_some_and(|old| old as usize == usize::MAX) { return Err(fail()); }
        let accept = w!("Accept: image/*,text/html;q=0.9,*/*;q=0.5");
        let done = WinHttpSendRequest(request.0, accept, u32::MAX, null(), 0, 0, &*seen as *const Guard as usize) != 0 && WinHttpReceiveResponse(request.0, null_mut()) != 0;
        let (blocked, stale) = (seen.blocked.load(Relaxed), seen.stale.load(Relaxed));
        if blocked || stale {
            // İstek geri çağrıda kapandı; geç kalmış bir bildirim gelebileceği için `seen` bellekte bırakılır.
            std::mem::forget((request, seen));
            return if blocked { Err(LOCAL.into()) } else { Ok(None) };
        }
        if !done { return Err(fail()); }
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&mut status as *mut u32).cast(), &mut size, null_mut());
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let mut next = vec![0u16; 8192];
            let mut size = next.len() as u32 * 2;
            if WinHttpQueryHeaders(request.0, WINHTTP_QUERY_LOCATION, null(), next.as_mut_ptr().cast(), &mut size, null_mut()) != 0 { return Ok(Some(Reply::Moved(from_wide(&next)))); }
        }
        if status != 200 { return Err(format!("Site bu bağlantıyı vermedi (hata {status}).")); }
        let (mut out, mut buf) = (vec![], vec![0u8; 65536]);
        loop {
            let mut n = 0;
            if WinHttpReadData(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 { return Err(fail()); }
            if n == 0 { return Ok(Some(Reply::Body(out))); }
            out.extend(&buf[..n as usize]);
            if out.len() > max { return Err("Görsel 40 MB sınırını aşıyor.".into()); }
        }
    }
}

/// GIF penceresini ayrı bir süreçte açar; seçilen GIF'in adresini döner.
pub fn gif_window(url: &str, auto: bool, dir: &std::path::Path) -> Result<Option<String>, String> {
    if !cfg!(feature = "gif") { return Err("Bu sürümde GIF penceresi yok. GIF’i tarayıcıdan indirip Dosyadan ekle.".into()); }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // Seçim penceresi öne geçebilsin diye bu hak çocuğa devredilir.
    unsafe { AllowSetForegroundWindow(ASFW_ANY); }
    let out = std::process::Command::new(exe).args(["--gif", url, if auto { "auto" } else { "pick" }]).arg(dir).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
    if !out.status.success() { return Err("GIF penceresi açılamadı. Microsoft Edge WebView2 kurulu olmalı.".into()); }
    Ok(Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty()))
}

#[cfg(test)]
#[test] fn yerele_cozulen_ada_istek_gitmez() {
    // "localhost" burada, ilk denetimden geçtikten sonra yerel IP'ye çevrilen bir alan adının yerini tutar.
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let got = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let log = got.clone();
    std::thread::spawn(move || for c in server.incoming() {
        let (mut c, log) = (c.unwrap(), log.clone());
        // Bağlantı kurulmaya başlamış olabilir, ama istek gitmeden kapanır.
        std::thread::spawn(move || { let mut b = [0; 200]; if let Ok(n @ 1..) = std::io::Read::read(&mut c, &mut b) { log.lock().unwrap().push(String::from_utf8_lossy(&b[..n]).into_owned()); } });
    });
    // Kesilen bağlantı ancak arada bir havuza düşer; bu yüzden aynı adrese çok kez gidilir.
    for host in ["localhost", "[::1]"].into_iter().chain(["127.0.0.1"; 300]) {
        let to = Target::parse(&format!("http://{host}:{port}/")).unwrap();
        assert_eq!(request(&to, &[], 100).err().as_deref(), Some(LOCAL), "{host}");
    }
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(*got.lock().unwrap(), Vec::<String>::new(), "sunucuya istek ulaştı");
}
