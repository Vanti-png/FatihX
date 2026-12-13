// SPDX-License-Identifier: GPL-3.0-or-later
//! Klipy, Giphy ve Tenor adresleri ile sayfalardaki önizleme görselini bulma.
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Site { Klipy, Giphy, Tenor }
impl Site {
    pub const ALL: [(Site, &'static str, &'static str); 3] = [(Site::Klipy, "klipy", "Klipy"), (Site::Giphy, "giphy", "Giphy"), (Site::Tenor, "tenor", "Tenor")];
    pub fn label(self) -> &'static str { Site::ALL.iter().find(|s| s.0 == self).unwrap().2 }
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// Aramanın sonuç sayfası; arama boşsa o günün öne çıkanları.
pub fn search_url(site: Site, stickers: bool, query: &str) -> String {
    let q = encode(&query.split_whitespace().collect::<Vec<_>>().join("-").chars().take(100).collect::<String>());
    match (site, q.is_empty()) {
        (Site::Klipy, true) => format!("https://klipy.com/{}", if stickers { "stickers" } else { "gifs" }),
        (Site::Klipy, _) => format!("https://klipy.com/explore/{}{q}", if stickers { "stickers/" } else { "" }),
        (Site::Giphy, true) => format!("https://giphy.com/{}", if stickers { "stickers" } else { "trending-gifs" }),
        (Site::Giphy, _) => format!("https://giphy.com/search/{q}{}", if stickers { "-stickers" } else { "" }),
        (Site::Tenor, true) => if stickers { "https://tenor.com/search/sticker-stickers".into() } else { "https://tenor.com/".into() },
        (Site::Tenor, _) => format!("https://tenor.com/search/{q}{}", if stickers { "-stickers" } else { "-gifs" }),
    }
}

/// Arama sonucundaki bir GIF: panelde gösterilen küçük hâli ve ekrana eklenecek dosyası.
#[derive(Clone, PartialEq, Debug)]
pub struct Found { pub preview: String, pub full: String, pub w: f32, pub h: f32 }

/// Sonuç sayfasının içindeki JSON kayıtlarını toplar. Üç site de kendi biçimini kullanır.
pub fn results(html: &str) -> Vec<Found> {
    // Klipy ve Giphy veriyi betik parçalarına bölünmüş, kaçışlı metin olarak gönderir.
    let text = html.replace("\"])</script><script>self.__next_f.push([1,\"", "").replace("\\\"", "\"").replace("\\\\u", "\\u");
    let mut out: Vec<Found> = vec![];
    for mark in ["\"media_formats\":{", "\"images\":{", "\"file\":{"] {
        for (at, _) in text.match_indices(mark) {
            let body = &text.as_bytes()[at + mark.len() - 1..];
            let mut depth = 0;
            let end = body.iter().take(40_000).position(|b| { match b { b'{' => depth += 1, b'}' => depth -= 1, _ => {} } depth == 0 });
            let Some(found) = end.and_then(|e| serde_json::from_slice::<Value>(&body[..=e]).ok()).and_then(|v| record(&v)) else { continue };
            if !out.iter().any(|o| o.preview == found.preview) { out.push(found); }
            if out.len() == 60 { return out; }
        }
    }
    out
}
fn record(v: &Value) -> Option<Found> {
    let num = |v: &Value| v.as_f64().or_else(|| v.as_str()?.parse().ok()).map(|n| n as f32).filter(|n| (1. ..20_000.).contains(n));
    let file = |v: &Value, size: [&Value; 2], keys: &[&str]| -> Option<(String, f32, f32)> {
        let url = keys.iter().find_map(|k| v[*k].as_str()).filter(|u| is_gif_media(u))?;
        Some((url.into(), num(size[0])?, num(size[1])?))
    };
    let klipy = |name: &str| ["webp", "gif"].iter().find_map(|k| { let f = &v[name][*k]; file(f, [&f["width"], &f["height"]], &["url"]) });
    let giphy = |name: &str| { let f = &v[name]; file(f, [&f["width"], &f["height"]], &["webp", "url"]) };
    let tenor = |names: &[&str]| names.iter().find_map(|n| { let f = &v[*n]; file(f, [&f["dims"][0], &f["dims"][1]], &["url"]) });
    // Giphy kayıtlarının bazılarında da "hd" olduğu için önce "original" aranır.
    let (small, big) = if v["original"].is_object() { (giphy("fixed_width")?, giphy("original")?) }
        else if v["sm"].is_object() { (klipy("sm")?, klipy("hd").or_else(|| klipy("md"))?) }
        else { (tenor(&["tinywebp_transparent", "tinywebp", "tinygif"])?, tenor(&["webp_transparent", "webp", "gif"])?) };
    Some(Found { preview: small.0, full: big.0, w: small.1, h: small.2 })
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

/// Adres bu bilgisayarı veya yerel ağı mı gösteriyor. Web sayfalarının verdiği adresler buraya yönlendiremez.
fn is_local(url: &str) -> bool {
    use std::net::IpAddr;
    let Some(rest) = url.find("://").map(|i| &url[i + 3..]) else { return true };
    let host = rest.split(['/', '?', '#', '\\']).next().unwrap_or("").rsplit('@').next().unwrap_or("").to_ascii_lowercase();
    let host = match host.strip_prefix('[') { Some(h) => h.split(']').next().unwrap_or(""), None => host.split(':').next().unwrap_or("") };
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(a)) => a.is_loopback() || a.is_private() || a.is_link_local() || a.is_unspecified(),
        Ok(IpAddr::V6(a)) => a.to_ipv4_mapped().is_some() || a.is_loopback() || a.is_unspecified() || matches!(a.segments()[0] & 0xffc0, 0xfe80 | 0xfc00..=0xfdc0),
        // Nokta içermeyen ve tümü rakam olan adlar da (localhost, 2130706433) yerel sayılır.
        Err(_) => !host.contains('.') || host.ends_with(".local") || host.ends_with(".localhost") || host.split('.').all(|p| p.starts_with(|c: char| c.is_ascii_digit())),
    }
}

/// `name` etiketlerinin içi; büyük küçük harf ayrımı yapılmaz.
fn tags<'a>(html: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    html.match_indices('<').filter_map(move |(i, _)| {
        let rest = &html[i + 1..];
        if !rest.get(..name.len())?.eq_ignore_ascii_case(name) || !rest[name.len()..].starts_with(|c: char| c.is_whitespace() || c == '/') { return None; }
        Some(&rest[..rest.find('>').unwrap_or(rest.len())])
    })
}
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (low, want) = (tag.to_ascii_lowercase(), format!("{name}="));
    let at = low.match_indices(&want).map(|m| m.0).find(|i| low[..*i].ends_with(|c: char| c.is_whitespace() || c == '"' || c == '\''))? + want.len();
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
    for tag in tags(html, "meta") {
        let name = attr(tag, "property").or_else(|| attr(tag, "name")).unwrap_or("");
        if !["og:image", "og:image:url", "og:image:secure_url", "twitter:image"].contains(&name) { continue; }
        found.extend(attr(tag, "content").and_then(|u| absolute(u, base)).filter(|u| !is_local(u)));
    }
    let gif = found.iter().position(|u| u.split('?').next().unwrap().to_ascii_lowercase().ends_with(".gif"));
    (!found.is_empty()).then(|| found.swap_remove(gif.unwrap_or(0)))
}
/// Panodaki HTML'den ilk görselin adresi.
pub fn first_image(html: &str) -> Option<String> {
    tags(html, "img").filter_map(|t| attr(t, "src")).map(|u| u.replace("&amp;", "&")).find(|u| is_web(u) && !is_local(u))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn sayfa_ve_medya_adresleri_ayrilir() {
        assert!(is_gif_page("https://klipy.com/gifs/talking-tom-tiktok-sticker") && is_gif_page("https://www.tenor.com"));
        assert!(!is_gif_page("https://klipy.com.example.org/x") && !is_gif_page("https://klipy.com@example.org/") && !is_gif_page("https://media.tenor.com/a/b.gif"));
        assert!(is_gif_media("https://static2.klipy.com/ii/a.gif") && is_gif_media("https://media3.giphy.com/a.webp"));
        assert!(!is_gif_media("http://media.tenor.com/a.gif") && !is_gif_media("https://klipy.com/klipy-banner.png") && !is_gif_media("bozuk"));
        assert_eq!(search_url(Site::Klipy, false, " kedi & köpek "), "https://klipy.com/explore/kedi-%26-k%C3%B6pek");
        assert_eq!(search_url(Site::Tenor, true, "kedi"), "https://tenor.com/search/kedi-stickers");
    }
    #[test] fn arama_sonuclari_uc_sitede_de_okunur() {
        let klipy = r#"<script>self.__next_f.push([1,"x:{\"file\":{\"hd\":{\"webp\":{\"url\":\"https://static2.klipy.com/ii/a/b"])</script><script>self.__next_f.push([1,"ig.webp\",\"width\":458,\"height\":498,\"size\":1}},\"sm\":{\"webp\":{\"url\":\"https://static2.klipy.com/ii/a/small.webp\",\"width\":165,\"height\":180}}},\"tags\":[]"#;
        assert_eq!(results(klipy), [Found { preview: "https://static2.klipy.com/ii/a/small.webp".into(), full: "https://static2.klipy.com/ii/a/big.webp".into(), w: 165., h: 180. }]);
        let tenor = r#"{"media_formats":{"webp":{"url":"https:\u002F\u002Fmedia.tenor.com\u002Fx\u002Fa.webp","dims":[498,476]},"tinywebp":{"url":"https:\u002F\u002Fmedia.tenor.com\u002Fy\u002Fa.webp","dims":[200,192]}}}"#;
        assert_eq!(results(&tenor.repeat(2)), [Found { preview: "https://media.tenor.com/y/a.webp".into(), full: "https://media.tenor.com/x/a.webp".into(), w: 200., h: 192. }]);
        let giphy = r#"\"images\":{\"hd\":{\"mp4\":\"x\"},\"original\":{\"height\":\"438\",\"width\":\"480\",\"webp\":\"https://media1.giphy.com/o.webp\"},\"fixed_width\":{\"height\":\"182\",\"width\":\"200\",\"url\":\"https://media1.giphy.com/200w.gif\"}}"#;
        assert_eq!(results(giphy)[0].preview, "https://media1.giphy.com/200w.gif");
        assert!(results(&giphy.replace("giphy.com", "example.com")).is_empty() && results("\"file\":{{{").is_empty());
    }
    #[test] fn sayfa_yerel_aga_yonlendiremez() {
        for u in ["http://127.0.0.1/a", "http://localhost:80/a", "http://192.168.1.1/a.png", "http://169.254.169.254/", "http://[::1]/a", "http://[::ffff:10.0.0.1]/", "http://a@10.0.0.1/x", "http://2130706433/", "http://0x7f.1/"] { assert!(is_local(u), "{u}"); }
        assert!(!is_local("https://media.tenor.com/a.gif") && !is_local("https://93.184.216.34/a.png"));
        assert_eq!(first_image("<img src=\"http://10.0.0.5/a.png\"><IMG\n\tSRC='https://x.com/a.png'>").unwrap(), "https://x.com/a.png");
        assert_eq!(preview_image("<META\nproperty=\"og:image\"\n  CONTENT=\"https://x.com/a.png\">", "https://x.com/").unwrap(), "https://x.com/a.png");
    }
    #[test] fn onizlemede_gif_one_alinir() {
        let html = r#"<meta property="og:image" content="/a.webp"><meta property="og:image:width" content="400"><meta content="https://x.com/b.gif?a=1&amp;b=2" property="og:image">"#;
        assert_eq!(preview_image(html, "https://x.com/p").unwrap(), "https://x.com/b.gif?a=1&b=2");
        assert_eq!(preview_image(r#"<meta property="og:image" content="/a.webp">"#, "https://x.com/p").unwrap(), "https://x.com/a.webp");
        assert_eq!(preview_image(r#"<meta property="og:image" content="file:///c:/x.png">"#, "https://x.com"), None);
        assert_eq!(first_image(r#"<b>x</b><img alt="a" src="https://x.com/k.gif?a&amp;b">"#).unwrap(), "https://x.com/k.gif?a&b");
    }
}
