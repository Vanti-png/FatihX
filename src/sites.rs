// SPDX-License-Identifier: GPL-3.0-or-later
//! Klipy, Giphy ve Tenor adresleri ile sayfalardaki önizleme görselini bulma.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Site { Klipy, Giphy, Tenor }
impl Site {
    pub const ALL: [(Site, &'static str, &'static str); 3] = [(Site::Klipy, "klipy", "Klipy"), (Site::Giphy, "giphy", "Giphy"), (Site::Tenor, "tenor", "Tenor")];
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
pub fn search_url(site: Site, query: &str) -> String {
    let q = encode(&query.trim().chars().take(100).collect::<String>());
    match (site, q.is_empty()) {
        (Site::Klipy, true) => "https://klipy.com/gifs".into(),
        (Site::Klipy, _) => format!("https://klipy.com/search/{q}"),
        (Site::Giphy, true) => "https://giphy.com/trending-gifs".into(),
        (Site::Giphy, _) => format!("https://giphy.com/search/{q}"),
        (Site::Tenor, true) => "https://tenor.com/".into(),
        (Site::Tenor, _) => format!("https://tenor.com/search/{q}-gifs"),
    }
}
pub fn host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let host = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    // Kullanıcı adı ve kapı numarası taşıyan adresler tanınmış sayılmaz.
    host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-').then_some(host)
}
/// Sitenin kendi sayfaları; medya sunucuları hariç.
pub fn is_gif_page(url: &str) -> bool {
    host(url).is_some_and(|h| ["klipy.com", "giphy.com", "tenor.com"].contains(&h.strip_prefix("www.").unwrap_or(h)))
}
/// Yalnızca GIF'lerin durduğu sunucular; logo ve reklam görselleri elenir.
pub fn is_gif_media(url: &str) -> bool {
    let Some((sub, site)) = host(url).and_then(|h| h.split_once('.')) else { return false };
    ["klipy.com", "giphy.com", "tenor.com"].contains(&site) && ["media", "static", "i", "c"].contains(&sub.trim_end_matches(|c: char| c.is_ascii_digit()))
}
pub fn is_web(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"')
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.to_ascii_lowercase().find(&format!(" {name}="))? + name.len() + 2;
    let quote = tag[at..].chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &tag[at + 1..];
    Some(&rest[..rest.find(quote)?])
}
fn absolute(url: &str, base: &str) -> Option<String> {
    let url = url.replace("&amp;", "&");
    let scheme = base.find("://")?;
    let full = if is_web(&url) { url } else if url.starts_with("//") { format!("{}:{url}", &base[..scheme]) } else if url.starts_with('/') {
        let root = base[scheme + 3..].find('/').map_or(base.len(), |i| scheme + 3 + i);
        format!("{}{url}", &base[..root])
    } else { return None };
    is_web(&full).then_some(full)
}
/// HTML'deki og:image adresini bulur; hareketli GIF varsa onu seçer.
pub fn preview_image(html: &str, base: &str) -> Option<String> {
    let mut found: Vec<String> = vec![];
    for part in html.split("<meta").skip(1) {
        let tag = &part[..part.find('>').unwrap_or(part.len())];
        let name = attr(tag, "property").or_else(|| attr(tag, "name")).unwrap_or("");
        if !["og:image", "og:image:url", "og:image:secure_url", "twitter:image"].contains(&name) { continue; }
        found.extend(attr(tag, "content").and_then(|u| absolute(u, base)));
    }
    let gif = found.iter().position(|u| u.split('?').next().unwrap().to_ascii_lowercase().ends_with(".gif"));
    (!found.is_empty()).then(|| found.swap_remove(gif.unwrap_or(0)))
}
/// Panodaki HTML'den ilk görselin adresi.
pub fn first_image(html: &str) -> Option<String> {
    html.split("<img").skip(1).filter_map(|t| attr(&t[..t.find('>').unwrap_or(t.len())], "src")).map(|u| u.replace("&amp;", "&")).find(|u| is_web(u))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn sayfa_ve_medya_adresleri_ayrilir() {
        assert!(is_gif_page("https://klipy.com/gifs/talking-tom-tiktok-sticker") && is_gif_page("https://www.tenor.com"));
        assert!(!is_gif_page("https://klipy.com.example.org/x") && !is_gif_page("https://klipy.com@example.org/") && !is_gif_page("https://media.tenor.com/a/b.gif"));
        assert!(is_gif_media("https://static2.klipy.com/ii/a.gif") && is_gif_media("https://media3.giphy.com/a.webp"));
        assert!(!is_gif_media("http://media.tenor.com/a.gif") && !is_gif_media("https://klipy.com/klipy-banner.png") && !is_gif_media("bozuk"));
        assert_eq!(search_url(Site::Klipy, " kedi & köpek "), "https://klipy.com/search/kedi%20%26%20k%C3%B6pek");
    }
    #[test] fn onizlemede_gif_one_alinir() {
        let html = r#"<meta property="og:image" content="/a.webp"><meta property="og:image:width" content="400"><meta content="https://x.com/b.gif?a=1&amp;b=2" property="og:image">"#;
        assert_eq!(preview_image(html, "https://x.com/p").unwrap(), "https://x.com/b.gif?a=1&b=2");
        assert_eq!(preview_image(r#"<meta property="og:image" content="/a.webp">"#, "https://x.com/p").unwrap(), "https://x.com/a.webp");
        assert_eq!(preview_image(r#"<meta property="og:image" content="file:///c:/x.png">"#, "https://x.com"), None);
        assert_eq!(first_image(r#"<b>x</b><img alt="a" src="https://x.com/k.gif?a&amp;b">"#).unwrap(), "https://x.com/k.gif?a&b");
    }
}
