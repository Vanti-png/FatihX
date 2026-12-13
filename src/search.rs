// SPDX-License-Identifier: GPL-3.0-or-later
//! Panel içindeki GIF araması: sonuç listesi, önizlemelerin sırayla indirilmesi ve konu kapakları.
use crate::{app::{App, Msg}, panels::Tab, platform::download, sites::*, state::Panel};
use std::{collections::{HashMap, HashSet}, path::PathBuf, time::{Duration, Instant, SystemTime}};

/// Panelde hazır duran konular; ad aynı zamanda aranan sözdür.
pub const TOPICS: [&str; 18] = [
    "merhaba", "günaydın", "aferin", "alkış", "tebrikler", "harika", "komik", "düşünme", "şaşkın", "mutlu", "üzgün", "evet", "hayır", "teşekkürler", "dans", "kedi", "doğum günü", "güle güle",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View { Home, Mine, Results }
#[derive(Clone, PartialEq, Debug)]
pub enum Load { Waiting, Done, Failed(String) }

/// Ekranda görünen ama henüz elde olmayan resimler.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Want { Preview(String), Cover(usize) }

pub struct Search {
    pub view: View,
    pub load: Load,
    pub list: Vec<Found>,
    /// Gösterilen sonuçların sayfası; geç gelen eski yanıtlar bununla ayıklanır.
    pub url: String,
    /// Yazma durunca arama kendiliğinden başlar.
    pub typed: Option<Instant>,
    old: HashMap<String, Vec<Found>>,
    asked: HashSet<Want>,
    active: usize,
}
impl Default for Search {
    fn default() -> Search { Search { view: View::Home, load: Load::Done, list: vec![], url: String::new(), typed: None, old: HashMap::new(), asked: HashSet::new(), active: 0 } }
}

/// Önizlemenin bellekteki adı.
pub fn preview_src(url: &str) -> String { format!("web:{url}") }
pub fn cover_src(topic: usize) -> String { format!("web:kapak/{topic}") }
const MAX_PAGE: usize = 8 * 1024 * 1024;
const MAX_PREVIEW: usize = 6 * 1024 * 1024;
/// Yavaş okul ağını tıkamamak için aynı anda inen resim sayısı.
const WORKERS: usize = 4;

fn fetch_results(url: &str) -> Result<Vec<Found>, String> {
    let page = download(url, MAX_PAGE)?;
    Ok(results(&String::from_utf8_lossy(&page)))
}
/// Konunun ilk GIF'i kapak olur; bir ay boyunca diskteki kopyası kullanılır.
fn fetch_cover(topic: usize, site: Site, file: PathBuf) -> Result<Vec<u8>, String> {
    let saved = std::fs::read(&file).ok();
    let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d < Duration::from_secs(30 * 86400)));
    if let Some(data) = saved.clone().filter(|_| fresh) { return Ok(data); }
    let new = fetch_results(&search_url(site, false, TOPICS[topic])).and_then(|l| download(&l.first().ok_or("boş")?.preview, MAX_PREVIEW));
    match new {
        Ok(data) => {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(&file, &data);
            Ok(data)
        }
        // İnternet yoksa eskisi gösterilir.
        Err(e) => saved.ok_or(e),
    }
}

impl App {
    fn stickers(&self) -> bool { self.panel.tab == Tab::Sticker }
    /// Arama kutusundaki yazıya göre listeyi yeniler.
    pub fn run_search(&mut self) {
        self.search.typed = None;
        self.panel.scroll = 0.;
        let text = self.panel.query.text.trim().to_string();
        if is_web(&text) { return; }
        if text.is_empty() { self.search.view = View::Home; return; }
        self.find(search_url(self.st.site, self.stickers(), &text));
    }
    pub fn submit_search(&mut self) {
        let text = self.panel.query.text.trim().to_string();
        if !is_web(&text) { return self.run_search(); }
        self.panel.query = Default::default();
        if let Err(e) = self.import_url(&text) { self.toast(&e); }
    }
    pub fn show_topic(&mut self, topic: &str) {
        self.panel.query = crate::edit::Edit::new(topic, false);
        self.run_search();
    }
    pub fn show_trending(&mut self) { self.panel.scroll = 0.; self.find(search_url(self.st.site, false, "")); }
    pub fn search_home(&mut self) {
        self.panel.query = Default::default();
        self.run_search();
    }
    fn find(&mut self, url: String) {
        self.search.view = View::Results;
        if self.search.url == url && !matches!(self.search.load, Load::Failed(_)) { return; }
        self.search.url = url.clone();
        self.search.list.clear();
        self.search.load = Load::Waiting;
        if let Some(list) = self.search.old.get(&url).cloned() { return self.found(url, Ok(list)); }
        self.background(move || { let r = fetch_results(&url); Msg::Found(url, r) });
    }
    pub fn found(&mut self, url: String, list: Result<Vec<Found>, String>) {
        if let Ok(list) = list.as_ref().map_err(|_| ()) {
            if self.search.old.len() > 20 { self.search.old.clear(); }
            if !list.is_empty() { self.search.old.insert(url.clone(), list.clone()); }
        }
        if url != self.search.url { return; }
        match list {
            Ok(l) => {
                self.search.load = if l.is_empty() { Load::Failed("Sonuç bulunamadı.".into()) } else { Load::Done };
                self.search.list = l;
            }
            Err(e) => self.search.load = Load::Failed(e),
        }
        let keep: HashSet<String> = self.search.list.iter().map(|f| preview_src(&f.preview)).collect();
        self.media.drop_web(|s| s.starts_with("web:kapak/") || keep.contains(s));
        self.search.asked.retain(|w| match w { Want::Preview(u) => keep.contains(&preview_src(u)), Want::Cover(_) => true });
        self.repaint_all();
    }
    pub fn picture(&mut self, want: Want, data: Result<Vec<u8>, String>) {
        self.search.active -= 1;
        let Ok(data) = data else { return };
        match want {
            Want::Cover(i) => self.media.keep_web(cover_src(i), data),
            Want::Preview(url) => if self.search.list.iter().any(|f| f.preview == url) { self.media.keep_web(preview_src(&url), data); },
        }
        self.repaint_all();
    }
    /// Panelde görünüp eksik olan resimleri indirmeye başlar.
    pub fn load_pictures(&mut self) {
        if self.st.panel != Panel::Sticker { self.panel.wanted.clear(); return; }
        for want in std::mem::take(&mut self.panel.wanted) {
            if self.search.active >= WORKERS { return; }
            if !self.search.asked.insert(want.clone()) { continue; }
            self.search.active += 1;
            match want {
                Want::Preview(url) => self.background(move || { let r = download(&url, MAX_PREVIEW); Msg::Picture(Want::Preview(url), r) }),
                Want::Cover(i) => {
                    let (site, file) = (self.st.site, self.dir.join("gif-kapak").join(format!("{}.img", TOPICS[i])));
                    self.background(move || Msg::Picture(Want::Cover(i), fetch_cover(i, site, file)));
                }
            }
        }
    }
    /// Yazma durduysa aramayı başlatır; durmadıysa kalan süreyi döner.
    pub fn search_tick(&mut self, now: Instant) -> Option<Duration> {
        let at = self.search.typed?;
        if at > now { return Some(at - now); }
        self.run_search();
        self.repaint_all();
        None
    }
}
