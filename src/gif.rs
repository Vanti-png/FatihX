// SPDX-License-Identifier: GPL-3.0-or-later
//! Klipy, Giphy ve Tenor penceresi. Ayrı süreçte çalışır: web motoru yalnızca arama sürerken bellekte kalır.
//! Seçilen GIF'in adresi standart çıktıya yazılır.
use crate::sites::{is_gif_media, is_gif_page, preview_image};
use std::io::Write;
use tao::{dpi::LogicalSize, event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder}, window::WindowBuilder};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

// MEDIA, sites.rs içindeki is_gif_media ile aynı kalmalı; son denetim orada yapılır.
const SCRIPT: &str = r#"
(() => {
  if (!/(^|\.)(klipy|giphy|tenor)\.com$/.test(location.hostname)) return;
  const MEDIA = /^https:\/\/(media|static|i|c)\d*\.(klipy|giphy|tenor)\.com\//;
  const send = window.ipc.postMessage.bind(window.ipc);
  addEventListener('click', (e) => {
    if (!e.isTrusted || e.button) return;
    // Yalnızca tıklanan öğenin kendi görselleri: çerez kutusuna basınca altındaki GIF seçilmesin.
    const link = e.target.closest('a');
    const images = link ? link.querySelectorAll('img') : e.target.parentElement?.querySelectorAll(':scope > img') ?? [];
    const image = [...images].find((el) => {
      const r = el.getBoundingClientRect();
      return r.width >= 80 && MEDIA.test(el.currentSrc) && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
    });
    if (!image) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    send('pick ' + image.currentSrc);
  }, true);
  // Sayfanın tümü reklamlarla birlikte geç yüklenir; GIF adresi başlıkta hemen hazırdır.
  addEventListener('DOMContentLoaded', () => send('head ' + document.head.innerHTML));
})();
"#;

enum Do { Pick(String), Go(String) }

/// Sırasıyla: açılacak adres, "auto" (sayfadaki GIF'i kendiliğinden al) veya "pick", tarayıcı verisinin klasörü.
pub fn main(mut args: impl Iterator<Item = String>) {
    let (Some(url), Some(mode), Some(dir)) = (args.next(), args.next(), args.next()) else { std::process::exit(2) };
    if !is_gif_page(&url) { std::process::exit(2); }
    let events = EventLoopBuilder::<Do>::with_user_event().build();
    let window = WindowBuilder::new().with_title("Eklemek istediğin GIF’e tıkla").with_inner_size(LogicalSize::new(1000., 720.)).with_always_on_top(true);
    #[cfg(windows)]
    let window = {
        use tao::platform::windows::IconExtWindows;
        window.with_window_icon(tao::window::Icon::from_resource(1, None).ok())
    };
    let fail = |e: &dyn std::fmt::Display| -> ! { eprintln!("{e}"); std::process::exit(1) };
    let window = window.build(&events).unwrap_or_else(|e| fail(&e));
    let (picked, opened, auto) = (events.create_proxy(), events.create_proxy(), mode == "auto");
    let mut context = WebContext::new(Some(dir.into()));
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(&url)
        .with_initialization_script(SCRIPT)
        .with_ipc_handler(move |message| {
            let found = match message.body().split_once(' ') {
                Some(("pick", src)) => Some(src.to_string()),
                Some(("head", html)) if auto => preview_image(html, &message.uri().to_string()),
                _ => None,
            };
            if let Some(src) = found.filter(|s| is_gif_media(s)) { let _ = picked.send_event(Do::Pick(src)); }
        })
        // WebKitGTK sayfa içi çerçeveleri de aynı yerden sorar; hepsi engellenirse çerez kutuları açılmaz.
        // Pencerenin kendisi başka siteye giderse aşağıdaki denetim onu geri getirir.
        .with_navigation_handler(|to| is_gif_page(&to) || (cfg!(not(windows)) && to.starts_with("https://")) || to.starts_with("about:"))
        .with_new_window_req_handler(move |to, _| { if is_gif_page(&to) { let _ = opened.send_event(Do::Go(to)); } NewWindowResponse::Deny });
    #[cfg(not(windows))]
    let builder = {
        let (home, back) = (url.clone(), events.create_proxy());
        builder.with_on_page_load_handler(move |_, at| if !is_gif_page(&at) && !at.starts_with("about:") { let _ = back.send_event(Do::Go(home.clone())); })
    };
    #[cfg(windows)]
    let view = builder.build(&window);
    #[cfg(not(windows))]
    let view = {
        use {tao::platform::unix::WindowExtUnix, wry::WebViewBuilderExtUnix};
        builder.build_gtk(window.default_vbox().expect("pencere kutusu"))
    };
    let view = view.unwrap_or_else(|e| fail(&e));
    window.set_focus();
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Do::Pick(src)) => { let mut out = std::io::stdout(); let _ = writeln!(out, "{src}"); let _ = out.flush(); *flow = ControlFlow::Exit; }
            Event::UserEvent(Do::Go(to)) => { let _ = view.load_url(&to); }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    })
}
