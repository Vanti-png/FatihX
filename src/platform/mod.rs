// SPDX-License-Identifier: GPL-3.0-or-later
//! İşletim sistemine özgü her şey bu sınırın arkasındadır: pencere, girdi, ekran görüntüsü, dosya seçme, indirme.
use crate::sites::follow;
use std::{net::ToSocketAddrs, path::PathBuf, sync::Arc};
use tiny_skia::Pixmap;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
#[cfg(not(windows))]
mod x11;
#[cfg(not(windows))]
pub use x11::*;

/// [x, y, genişlik, yükseklik], piksel.
pub type Area = [i32; 4];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Win { Overlay, Bar, Panel, Timer, Knob, Tip }
pub const WINS: [Win; 6] = [Win::Overlay, Win::Bar, Win::Panel, Win::Timer, Win::Knob, Win::Tip];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button { Left, Right, Middle, Eraser }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase { Down(Button), Move, Up }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pointer {
    pub win: Win,
    /// Fare 0'dır; her parmak ve kalemin kendi numarası olur.
    pub id: u32,
    pub phase: Phase,
    /// Pencere ve ekran içindeki yer, piksel.
    pub at: [f32; 2],
    pub screen: [f32; 2],
    pub touch: bool,
    /// Yalnızca basınç ölçen kalemlerde, 0-1.
    pub pressure: Option<f32>,
    pub shift: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key { Esc, Enter, Backspace, Delete, Left, Right, Up, Down, Home, End, PageUp, PageDown, Char(char) }

#[derive(Clone, PartialEq, Debug)]
// Dosya bırakma ve tepsi menüsü yalnızca Windows'ta var.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Event {
    Pointer(Pointer),
    Leave(Win),
    Wheel { win: Win, at: [f32; 2], delta: f32 },
    Key { key: Key, ctrl: bool, shift: bool, alt: bool },
    Text(String),
    Files(Vec<PathBuf>),
    ToggleMouse, Clear, Screenshot, ShowBar, Quit,
    /// Ekran çözünürlüğü veya düzeni değişti.
    Display,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cursor { Arrow, Cross, Text, Hidden, UpDown }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Screen { pub area: Area, pub work: Area, pub scale: f32 }

pub struct FileAsk { pub title: &'static str, pub save_as: Option<String>, pub filter: (&'static str, &'static [&'static str]), pub many: bool }
pub type Waker = Arc<dyn Fn() + Send + Sync>;

pub trait Host {
    /// İlki ana ekrandır.
    fn screens(&self) -> Vec<Screen>;
    fn place(&mut self, win: Win, area: Area);
    fn show(&mut self, win: Win, on: bool);
    /// Çizilen parçayı pencerenin x, y köşesine koyar; ekranda `flush` ile görünür.
    fn present(&mut self, win: Win, x: i32, y: i32, pic: &Pixmap);
    fn flush(&mut self, win: Win);
    /// Üstü açılan bölgeye ([sol, üst, sağ, alt]) son görüntüyü geri koyar.
    #[cfg(not(windows))]
    fn expose(&mut self, win: Win, area: Area);
    /// Açıkken çizim katmanına yapılan tıklamalar alttaki programa gider.
    fn pass_through(&mut self, on: bool);
    fn focus(&mut self, win: Win);
    /// Araç çubuğu gizliyken görev çubuğunda FatihX düğmesi gösterir; tıklanınca `Event::ShowBar` gelir.
    fn taskbar(&mut self, on: bool);
    fn cursor(&mut self, win: Win, cursor: Cursor);
    fn mouse(&self) -> [f32; 2];
    fn capture(&mut self, area: Area) -> Result<Pixmap, String>;
}

/// Yalnızca internetteki adreslerden indirir: ne adresin kendisi ne de yönlendirdiği yer yerel ağı gösterebilir.
pub fn download(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let resolve = |to: &crate::sites::Target| (to.host.as_str(), to.port).to_socket_addrs().map(|all| all.map(|a| a.ip()).collect()).unwrap_or_default();
    follow(url, resolve, |to, ips| request(to, ips, max))
}

/// Sayaç bitince çalan altı bip, 22050 Hz 16 bit WAV.
pub fn beep_wav() -> Vec<u8> {
    const RATE: usize = 22050;
    let mut pcm = vec![0i16; RATE * 5 / 2];
    for start in [0., 0.35, 0.7, 1.4, 1.75, 2.1] {
        for i in 0..RATE * 3 / 10 {
            let t = i as f32 / RATE as f32;
            pcm[(start * RATE as f32) as usize + i] = ((t * 880. * std::f32::consts::TAU).sin() * 9000. * (-t * 16.).exp()) as i16;
        }
    }
    let size = pcm.len() as u32 * 2;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend((RATE as u32).to_le_bytes());
    out.extend((RATE as u32 * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend(size.to_le_bytes());
    out.extend(pcm.iter().flat_map(|s| s.to_le_bytes()));
    out
}
