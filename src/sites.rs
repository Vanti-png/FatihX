// SPDX-License-Identifier: GPL-3.0-or-later
//! Klipy, Giphy ve Tenor adresleri ile sayfalardaki önizleme görselini bulma.
use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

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

/// Adresin parçaları. İndiren programlara ham metin değil bunlar verilir; herkes aynı sunucuyu anlar.
#[derive(Clone, PartialEq, Debug)]
pub struct Target { pub https: bool, pub host: String, pub port: u16, pub path: String }
impl Target {
    /// Kullanıcı adı, ters bölü veya ASCII dışı harf taşıyan sunucu adları geçersiz sayılır.
    pub fn parse(url: &str) -> Option<Target> {
        let (scheme, rest) = url.split_once("://")?;
        let https = match scheme { "https" => true, "http" => false, _ => return None };
        let (place, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        let (host, port) = match place.strip_prefix('[') {
            Some(v6) => { let (h, port) = v6.split_once(']')?; h.parse::<Ipv6Addr>().ok()?; (h, port) }
            None => place.split_at(place.find(':').unwrap_or(place.len())),
        };
        let named = host.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) && !host.is_empty() && !host.ends_with('.');
        if !named && !place.starts_with('[') { return None; }
        let port = match port { "" | ":" => if https { 443 } else { 80 }, p => p.strip_prefix(':')?.parse().ok()? };
        let path = path.split('#').next().unwrap_or("");
        Some(Target { https, host: host.to_ascii_lowercase(), port, path: format!("{}{path}", if path.starts_with('/') { "" } else { "/" }) })
    }
    /// Sunucu adı; IPv6 adresleri köşeli ayraçla.
    pub fn name(&self) -> String { if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() } }
}
/// İnternette değil bu bilgisayarda, yerel ağda veya özel amaçlı bir aralıkta olan IP'ler.
/// 198.18.0.0/15 bilerek yoktur: bazı VPN programları bütün siteleri bu aralıktan gösterir.
pub fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [x, y, z, _] = a.octets();
            a.is_loopback() || a.is_private() || a.is_link_local() || matches!((x, y, z), (0, ..) | (100, 64..=127, _) | (192, 0, 0) | (224.., ..))
        }
        IpAddr::V6(a) => {
            let s = a.segments();
            let v4 = |hi: u16, lo: u16| is_local_ip(Ipv4Addr::from((hi as u32) << 16 | lo as u32).into());
            match s {
                // ::, ::1 ve içinde IPv4 taşıyan eski yazımlar (::ffff:10.0.0.1).
                [0, 0, 0, 0, 0, 0 | 0xffff, ..] => true,
                // NAT64 ve 6to4 adreslerinin içindeki IPv4'e bakılır.
                [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] | [0x2002, hi, lo, ..] => v4(hi, lo),
                _ => s[..3] == [0x64, 0xff9b, 1] || matches!(s[0], 0xfc00..=0xfdff | 0xfe80..=0xfeff | 0xff00..),
            }
        }
    }
}
/// Adres bu bilgisayarı veya yerel ağı mı gösteriyor. Web sayfalarının verdiği adresler buraya yönlendiremez.
/// Yalnızca yazıya bakar; adın hangi IP'ye çözüldüğünü `follow` denetler.
fn is_local(url: &str) -> bool {
    let Some(Target { host, .. }) = Target::parse(url) else { return true };
    match host.parse() {
        Ok(ip) => is_local_ip(ip),
        // Nokta içermeyen ve tümü rakam olan adlar da (localhost, 2130706433) yerel sayılır.
        Err(_) => !host.contains('.') || host.ends_with(".local") || host.ends_with(".localhost") || host.split('.').all(|p| p.starts_with(|c: char| c.is_ascii_digit())),
    }
}

pub enum Reply { Body(Vec<u8>), Moved(String) }
pub const LOCAL: &str = "Bu bağlantı yerel ağdaki bir adrese gidiyor, eklenemez.";
/// Adresi indirir. Yönlendirmeler burada izlenir ki her adımda sunucu yeniden denetlensin.
/// `resolve` boş dönerse (adları yalnızca vekil sunucunun çözdüğü okul ağları) karar `get` işlevine kalır.
pub fn follow(url: &str, resolve: impl Fn(&Target) -> Vec<IpAddr>, get: impl Fn(&Target, &[IpAddr]) -> Result<Reply, String>) -> Result<Vec<u8>, String> {
    let mut url = url.to_string();
    for _ in 0..=8 {
        let to = Target::parse(&url).ok_or("Bağlantı geçersiz.")?;
        if is_local(&url) { return Err(LOCAL.into()); }
        let ips = resolve(&to);
        if ips.iter().any(|ip| is_local_ip(*ip)) { return Err(LOCAL.into()); }
        match get(&to, &ips)? {
            Reply::Body(data) => return Ok(data),
            // Şifreli bağlantıdan şifresize dönülmez.
            Reply::Moved(next) => url = absolute(&next, &url).filter(|n| !to.https || n.starts_with("https://")).ok_or("Site geçersiz bir adrese yönlendirdi.")?,
        }
    }
    Err("Site çok fazla yönlendirme yapıyor.".into())
}

/// `name` etiketlerinin içi; büyük küçük harf ayrımı yapılmaz.
/// Metin bir kez baştan sona okunur: her aramaya bir önceki etiketin bittiği yerden devam edilir.
fn tags<'a>(html: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    let mut rest = html;
    std::iter::from_fn(move || loop {
        rest = &rest[rest.find('<')? + 1..];
        if !rest.get(..name.len()).is_some_and(|n| n.eq_ignore_ascii_case(name)) || !rest[name.len()..].starts_with(|c: char| c.is_whitespace() || c == '/') { continue; }
        // Kapanmayan etiketten sonra başka kapanan etiket de olamaz.
        let (tag, after) = rest.split_once('>')?;
        rest = after;
        return Some(tag);
    })
}
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let named = |end: usize| {
        let Some(start) = end.checked_sub(name.len()) else { return false };
        tag.get(start..end).is_some_and(|n| n.eq_ignore_ascii_case(name)) && tag[..start].ends_with(|c: char| c.is_whitespace() || c == '"' || c == '\'')
    };
    let value = &tag[tag.match_indices('=').map(|m| m.0).find(|i| named(*i))? + 1..];
    let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    value[1..].split_once(quote).map(|v| v.0)
}
/// `base` sayfasındaki `url` bağlantısının tam adresi.
fn absolute(url: &str, base: &str) -> Option<String> {
    let url = url.trim().replace(' ', "%20");
    let (scheme, rest) = base.split_once("://")?;
    let page = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
    let full = match url.find([':', '/', '?', '#']) {
        Some(i) if url[i..].starts_with(':') => format!("{}{}", url[..i].to_ascii_lowercase(), &url[i..]),
        _ if url.is_empty() => return None,
        _ if url.starts_with("//") => format!("{scheme}:{url}"),
        Some(0) if url.starts_with('/') => format!("{scheme}://{}{url}", page.split('/').next()?),
        Some(0) => format!("{scheme}://{page}{url}"),
        _ => format!("{scheme}://{}/{url}", page.rsplit_once('/').map_or(page, |p| p.0)),
    };
    is_web(&full).then_some(full)
}
/// HTML'deki og:image adresini bulur; hareketli GIF varsa onu seçer.
pub fn preview_image(html: &str, base: &str) -> Option<String> {
    let mut found: Vec<String> = vec![];
    for tag in tags(html, "meta") {
        let name = attr(tag, "property").or_else(|| attr(tag, "name")).unwrap_or("");
        if !["og:image", "og:image:url", "og:image:secure_url", "twitter:image"].contains(&name) { continue; }
        found.extend(attr(tag, "content").and_then(|u| absolute(&u.replace("&amp;", "&"), base)).filter(|u| !is_local(u)));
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
    #[test] fn yerel_ve_ozel_ipler_taninir() {
        for ip in [
            "0.0.0.0", "0.1.2.3", "127.0.0.1", "127.9.9.9", "10.1.2.3", "172.16.0.1", "172.31.255.255", "192.168.0.1", "169.254.169.254", "100.64.0.1", "100.127.255.255", "192.0.0.8", "224.0.0.1", "239.1.1.1", "255.255.255.255",
            "::", "::1", "::ffff:127.0.0.1", "::ffff:93.184.216.34", "::127.0.0.1", "fc00::1", "fdff::1", "fe80::1", "febf::1", "fec0::1", "ff02::1", "64:ff9b::a00:1", "64:ff9b:1::1", "2002:7f00:1::1",
        ] { assert!(is_local_ip(ip.parse().unwrap()), "{ip}"); }
        for ip in ["93.184.216.34", "100.63.255.255", "100.128.0.1", "172.15.0.1", "172.32.0.1", "192.0.1.1", "223.255.255.255", "2606:4700::1", "64:ff9b::5db8:d822", "2002:5db8:d822::1"] { assert!(!is_local_ip(ip.parse().unwrap()), "{ip}"); }
    }
    #[test] fn adres_tek_bicimde_cozulur() {
        let t = Target::parse("https://X.com:8443?a=1#b").unwrap();
        assert_eq!((t.https, t.name().as_str(), t.port, t.path.as_str()), (true, "x.com", 8443, "/?a=1"));
        let t = Target::parse("http://[2606:4700::1]/a/b.gif").unwrap();
        assert_eq!((t.name().as_str(), t.port, t.path.as_str()), ("[2606:4700::1]", 80, "/a/b.gif"));
        for u in ["http://x.com\\@127.0.0.1/", "http://a@x.com/", "http://x.com:99999/", "http://x.com:8a/", "http://x.com./", "http:///a", "http://[::1", "http://[x.com]/", "http://{x.com,127.0.0.1}/", "ftp://x.com/", "x.com"] { assert!(Target::parse(u).is_none() && is_local(u), "{u}"); }
        let to = |u| absolute(u, "https://x.com/a/b?c=/d").unwrap_or_default();
        assert_eq!([to("HTTPS://y.com/k"), to("//y.com/k"), to("/k l"), to("k"), to("?k")], ["https://y.com/k", "https://y.com/k", "https://x.com/k%20l", "https://x.com/a/k", "https://x.com/a/b?k"]);
        assert_eq!((absolute("k", "https://x.com").unwrap().as_str(), absolute("", "https://x.com"), absolute("javascript:alert(1)", "https://x.com")), ("https://x.com/k", None, None));
    }
    #[test] fn her_yonlendirme_yeniden_denetlenir() {
        use std::cell::RefCell;
        // Adlar sahte DNS'ten çözülür; istek atılan sunucular sırayla yazılır.
        let run = |url: &str, moves: &[(&str, &str)]| {
            let asked = RefCell::new(vec![]);
            let dns = |t: &Target| match t.host.as_str() { "evil.example" => vec!["93.184.216.34".parse().unwrap(), "127.0.0.1".parse().unwrap()], "vekil.example" => vec![], _ => vec!["93.184.216.34".parse().unwrap()] };
            let got = follow(url, dns, |t, _| {
                asked.borrow_mut().push(t.host.clone());
                Ok(moves.iter().find(|m| m.0 == t.host).map_or(Reply::Body(b"ok".to_vec()), |m| Reply::Moved(m.1.into())))
            });
            (got, asked.into_inner().join(" "))
        };
        assert_eq!(run("http://a.com/x", &[("a.com", "https://b.com/y")]), (Ok(b"ok".to_vec()), "a.com b.com".into()));
        assert_eq!(run("http://vekil.example/", &[]).0, Ok(b"ok".to_vec()));
        for bad in ["http://evil.example/", "http://127.0.0.1:631/", "http://192.168.1.1/", "//[::1]/"] {
            assert_eq!(run("http://a.com/", &[("a.com", bad)]), (Err(LOCAL.into()), "a.com".into()), "{bad}");
        }
        assert_eq!(run("http://evil.example/", &[]), (Err(LOCAL.into()), "".into()));
        for bad in ["file:///etc/passwd", "ftp://b.com/", "http://b.com/"] { assert!(run("https://a.com/", &[("a.com", bad)]).0.unwrap_err().contains("geçersiz"), "{bad}"); }
        let (got, asked) = run("http://a.com/", &[("a.com", "/y")]);
        assert!(got.unwrap_err().contains("çok fazla") && asked.split(' ').count() == 9);
    }
    #[test] fn bozuk_html_programi_dondurmaz() {
        let start = std::time::Instant::now();
        for part in ["<img ", "<", "<img src=", "<img src=\"", "<img <img src='x' >", "<img =========="] {
            let html = part.repeat(50_000);
            assert!(first_image(&html).is_none() && preview_image(&html.replace("img", "meta"), "https://x.com/").is_none());
        }
        let html = format!("<img {}>", "src=x ".repeat(200_000));
        assert!(first_image(&html).is_none());
        assert!(start.elapsed().as_millis() < 2000, "{:?}", start.elapsed());
        assert_eq!(first_image("<img <img src=\"https://x.com/a.png\"><img src=\"https://x.com/b.png\" ").unwrap(), "https://x.com/a.png");
        assert_eq!(first_image("<imgé><img ğ=\"1\" data-src=\"https://x.com/a.png\" src=\"https://x.com/b.png\">").unwrap(), "https://x.com/b.png");
    }
    #[test] fn onizlemede_gif_one_alinir() {
        let html = r#"<meta property="og:image" content="/a.webp"><meta property="og:image:width" content="400"><meta content="https://x.com/b.gif?a=1&amp;b=2" property="og:image">"#;
        assert_eq!(preview_image(html, "https://x.com/p").unwrap(), "https://x.com/b.gif?a=1&b=2");
        assert_eq!(preview_image(r#"<meta property="og:image" content="/a.webp">"#, "https://x.com/p").unwrap(), "https://x.com/a.webp");
        assert_eq!(preview_image(r#"<meta property="og:image" content="file:///c:/x.png">"#, "https://x.com"), None);
        assert_eq!(first_image(r#"<b>x</b><img alt="a" src="https://x.com/k.gif?a&amp;b">"#).unwrap(), "https://x.com/k.gif?a&b");
    }
}
