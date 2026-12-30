//! Link previews: reads a web page's title, description and picture (the tags sites offer for this),
//! so a link pin can show them. Runs in the app and, for the web page, on recolo-server. The server
//! only asks public addresses (`public_only`): a link must not reach into the network it stands in.

use recolo_core::{ops::Change, picture_ext, Error, Kind, PinPatch, Result, Store};
use std::io::Read;
use std::net::{IpAddr, Ipv6Addr};
use std::time::Duration;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::Agent;

fn err<T>(m: impl Into<String>) -> Result<T> {
    Err(Error(m.into()))
}

/// Shops put megabytes of scripts before the product picture.
const PAGE_MAX: u64 = 4 << 20;
const PICTURE_MAX: u64 = 8 << 20;

#[derive(Debug, Default, PartialEq)]
pub struct Preview {
    pub title: String,
    pub text: String,
    /// Address of the picture.
    pub picture: Option<String>,
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            !(a.is_private()
                || a.is_loopback()
                || a.is_link_local()
                || a.is_broadcast()
                || a.is_documentation()
                || a.is_multicast()
                || o[0] == 0
                || o[0] >= 240
                || (o[0] == 100 && (64..128).contains(&o[1])) // carrier NAT, Tailscale
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19)))
        }
        IpAddr::V6(a) => match embedded_v4(a) {
            Some(v4) => is_public(IpAddr::V4(v4)),
            // Only 2000::/3 is public; without the documentation range.
            None => a.segments()[0] & 0xe000 == 0x2000 && !(a.segments()[0] == 0x2001 && a.segments()[1] == 0xdb8),
        },
    }
}

/// The IPv4 address inside an IPv6 one (mapped, NAT64, 6to4).
fn embedded_v4(a: Ipv6Addr) -> Option<std::net::Ipv4Addr> {
    let (s, o) = (a.segments(), a.octets());
    if s[..5] == [0; 5] && s[5] == 0xffff || s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return Some([o[12], o[13], o[14], o[15]].into());
    }
    (s[0] == 0x2002).then(|| [o[2], o[3], o[4], o[5]].into())
}

/// Looks names up as usual, but only lets public addresses through. The connection then goes to
/// exactly these addresses, also after a redirect.
#[derive(Debug, Default)]
struct PublicOnly(DefaultResolver);

impl Resolver for PublicOnly {
    fn resolve(&self, uri: &Uri, config: &Config, timeout: NextTimeout) -> std::result::Result<ResolvedSocketAddrs, ureq::Error> {
        let all = self.0.resolve(uri, config, timeout)?;
        let mut ok = self.empty();
        for a in all.iter().filter(|a| is_public(a.ip())) {
            ok.push(*a);
        }
        if ok.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(ok)
    }
}

fn agent(public_only: bool) -> Agent {
    let c = Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .timeout_connect(Some(Duration::from_secs(6)))
        .max_redirects(6)
        .proxy(None)
        .user_agent("Mozilla/5.0 (compatible; LinkPreview/1.0)");
    if public_only {
        Agent::with_parts(c.build(), DefaultConnector::default(), PublicOnly::default())
    } else {
        Agent::new_with_config(c.build())
    }
}

/// The first `max` bytes behind an address, their content type and where redirects ended.
fn get(agent: &Agent, url: &str, accept: &str, max: u64) -> Result<(Vec<u8>, String, String)> {
    use ureq::ResponseExt;
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return err("only web pages have a preview");
    }
    let mut r = agent
        .get(url)
        .header("Accept", accept)
        .header("Accept-Language", "en,*;q=0.5")
        .call()
        .map_err(|e| Error(match e {
            ureq::Error::StatusCode(c) => format!("the page doesn't allow it (error {c})"),
            ureq::Error::HostNotFound => "the page can't be reached".into(),
            e => format!("the page can't be loaded: {e}"),
        }))?;
    let kind = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    let at = r.get_uri().to_string();
    let mut bytes = Vec::new();
    r.body_mut().as_reader().take(max).read_to_end(&mut bytes).map_err(|e| Error(format!("the page can't be loaded: {e}")))?;
    Ok((bytes, kind, at))
}

/// Reads the preview of a page (without its picture's bytes).
fn page(agent: &Agent, url: &str) -> Result<Preview> {
    let (bytes, kind, at) = get(agent, url, "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5", PAGE_MAX)?;
    if kind.starts_with("image/") {
        return Ok(Preview { picture: Some(at), ..Default::default() });
    }
    if !kind.is_empty() && !kind.contains("html") {
        return err("this link isn't a web page");
    }
    let mut p = parse(&decode(&bytes, &kind));
    p.picture = p.picture.and_then(|u| join(&at, &u));
    Ok(p)
}

/// UTF-8, or the old western encodings pages may still use.
fn decode(bytes: &[u8], kind: &str) -> String {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_lowercase();
    let old = |s: &str| s.contains("iso-8859-1") || s.contains("windows-1252");
    if old(kind) || (!kind.contains("charset") && old(&head)) {
        return bytes.iter().map(|&b| b as char).collect();
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// The attributes of a tag, names in lower case. `s` starts after the tag's name; also returns
/// where the tag ends.
fn attributes(s: &str) -> (Vec<(String, String)>, usize) {
    let b = s.as_bytes();
    let (mut i, mut out) = (0, Vec::new());
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= b.len() || b[i] == b'>' {
            return (out, i.min(b.len()));
        }
        let start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'>' | b'/') {
            i += 1;
        }
        let name = s[start..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = "";
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            let quote = b.get(i).copied().filter(|q| matches!(q, b'"' | b'\''));
            let from = i + quote.is_some() as usize;
            i = from.min(b.len());
            while i < b.len() && quote.map_or(!b[i].is_ascii_whitespace() && b[i] != b'>', |q| b[i] != q) {
                i += 1;
            }
            value = &s[from.min(i)..i];
            i += quote.is_some() as usize;
        }
        if start == i {
            i += 1; // a stray character: never stand still
            while i < b.len() && !s.is_char_boundary(i) {
                i += 1;
            }
        }
        if !name.is_empty() {
            out.push((name, unescape(value)));
        }
    }
}

fn parse(html: &str) -> Preview {
    let mut found: Vec<(&str, String)> = Vec::new();
    let mut put = |k: &'static str, v: String| {
        let v = v.split_whitespace().collect::<Vec<_>>().join(" ");
        if !v.is_empty() && !found.iter().any(|(n, _)| *n == k) {
            found.push((k, v));
        }
    };
    let starts = |at: usize, word: &str| html.as_bytes().get(at..at + word.len()).is_some_and(|x| x.eq_ignore_ascii_case(word.as_bytes()));
    let mut i = 0;
    while let Some(n) = html[i..].find('<') {
        let at = i + n + 1;
        i = at;
        if starts(at, "!--") {
            i = html[at..].find("-->").map_or(html.len(), |e| at + e + 3);
        } else if starts(at, "title") && !matches!(html.as_bytes().get(at + 5), Some(c) if c.is_ascii_alphanumeric()) {
            let Some(open) = html[at..].find('>') else { break };
            let from = at + open + 1;
            let to = html[from..].find('<').map_or(html.len(), |e| from + e);
            put("title", unescape(&html[from..to]));
            i = to;
        } else if starts(at, "meta") || starts(at, "link") || starts(at, "img") {
            let len = if starts(at, "img") { 3 } else { 4 };
            let (a, used) = attributes(&html[at + len..]);
            i = at + len + used;
            let get = |n: &str| a.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str()).unwrap_or("");
            if len == 3 {
                // Amazon offers no preview tags; this is its product picture.
                if matches!(get("id"), "landingImage" | "imgBlkFront" | "ebooksImgBlkFront") {
                    let big = get("data-old-hires");
                    put("product", if big.is_empty() { get("src") } else { big }.to_string());
                }
            } else if starts(at, "link") {
                if get("rel").eq_ignore_ascii_case("image_src") {
                    put("image_src", get("href").into());
                }
            } else {
                let name = if get("property").is_empty() { get("name") } else { get("property") }.to_ascii_lowercase();
                let key = match name.as_str() {
                    "og:title" => "og:title",
                    "twitter:title" => "twitter:title",
                    "og:description" => "og:description",
                    "twitter:description" => "twitter:description",
                    "description" => "description",
                    "og:image" | "og:image:url" | "og:image:secure_url" => "og:image",
                    "twitter:image" | "twitter:image:src" => "twitter:image",
                    _ => continue,
                };
                put(key, get("content").into());
            }
        }
    }
    let first = |keys: &[&str]| keys.iter().find_map(|k| found.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()));
    let short = |s: String, max: usize| if s.chars().count() > max { s.chars().take(max - 1).collect::<String>().trim_end().to_string() + "…" } else { s };
    let title = first(&["og:title", "twitter:title", "title"]).unwrap_or_default();
    Preview {
        // Some pages only repeat the title there.
        text: short(first(&["og:description", "twitter:description", "description"]).filter(|t| *t != title).unwrap_or_default(), 400),
        title: short(title, 200),
        picture: first(&["og:image", "twitter:image", "image_src", "product"]).filter(|u| !u.starts_with("data:")),
    }
}

/// `&amp;`, `&#39;`, `&#x27;` and the other usual ones.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(e, _)| e);
        let c = end.and_then(|e| {
            let name = &rest[1..e];
            if let Some(n) = name.strip_prefix('#') {
                let n = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                return n.and_then(char::from_u32).filter(|c| !c.is_control());
            }
            Some(match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                "ndash" => '–',
                "mdash" => '—',
                "hellip" => '…',
                "auml" => 'ä',
                "ouml" => 'ö',
                "uuml" => 'ü',
                "Auml" => 'Ä',
                "Ouml" => 'Ö',
                "Uuml" => 'Ü',
                "szlig" => 'ß',
                "eacute" => 'é',
                "euro" => '€',
                "copy" => '©',
                "reg" => '®',
                "trade" => '™',
                _ => return None,
            })
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// An address on a page at `base`, made whole.
fn join(base: &str, link: &str) -> Option<String> {
    let link = link.trim();
    let (scheme, after) = base.split_once("://")?;
    if link.starts_with("http://") || link.starts_with("https://") {
        return Some(link.into());
    }
    if let Some(l) = link.strip_prefix("//") {
        return Some(format!("{scheme}://{l}"));
    }
    if link.is_empty() || link.split(['/', '?', '#']).next()?.contains(':') {
        return None; // data:, javascript: …
    }
    let path = &after[..after.find(['?', '#']).unwrap_or(after.len())];
    let host = path.split('/').next()?;
    if link.starts_with('/') {
        return Some(format!("{scheme}://{host}{link}"));
    }
    let dir = path.rfind('/').map_or(path, |i| &path[..i]);
    Some(format!("{scheme}://{dir}/{link}"))
}

/// Loads the preview of a link pin and puts it on the pin: the picture is copied into the board (so
/// it syncs and works offline); title and description only fill what's empty, unless `again`.
pub fn link_preview(store: &Store, board: &str, id: &str, again: bool, public_only: bool) -> Result<Change> {
    let b = store.load(board)?;
    let Some(pin) = b.pin(id).filter(|p| p.kind == Kind::Link) else { return err("only links have a preview") };
    let url = pin.url.clone().unwrap_or_default();
    let agent = agent(public_only);
    let p = page(&agent, &url)?;
    let picture = p.picture.as_deref().and_then(|u| {
        let (bytes, ..) = get(&agent, u, "image/webp,image/png,image/jpeg,image/gif;q=0.9,image/*;q=0.5", PICTURE_MAX + 1).ok()?;
        let ext = picture_ext(&bytes).filter(|x| *x != "svg" && bytes.len() as u64 <= PICTURE_MAX)?;
        store.import_asset(board, &format!("link.{ext}"), &bytes).ok()
    });
    if p.title.is_empty() && p.text.is_empty() && picture.is_none() {
        return err("the page has no preview");
    }
    let (board, _) = store.update(board, |b| {
        // It may have been edited or removed while the page was loading.
        let now = b.pin(id).filter(|n| n.url.as_deref() == Some(&url)).ok_or_else(|| Error("the link was changed meanwhile".into()))?;
        let patch = PinPatch {
            title: Some(p.title.clone()).filter(|t| !t.is_empty() && (again || now.title.is_empty())),
            text: Some(p.text.clone()).filter(|t| !t.is_empty() && (again || now.text.is_empty())),
            asset: picture.clone(),
            ..Default::default()
        };
        b.update_pin(id, patch)
    })?;
    let pin = board.pin(id).cloned();
    Ok(Change { board, pin })
}

#[cfg(test)]
mod tests {
    use super::*;
    use recolo_core::ops;

    #[test]
    fn reads_the_preview_tags() {
        let p = parse(r#"<!doctype html><html><head><!-- <meta property="og:title" content="no"> --><title>Plain &amp; simple</title>
            <META content='Tom&#39;s "big"  thing &#x2014; new' property=og:title><meta name="description" content="A &lt;b&gt; thing">
            <meta property="og:image" content="/pic.png?a=1&amp;b=2"/></head><body><img id="landingImage" src="no.jpg"></body>"#);
        assert_eq!(p, Preview { title: "Tom's \"big\" thing — new".into(), text: "A <b> thing".into(), picture: Some("/pic.png?a=1&b=2".into()) });
        let shop = parse(r#"<title> Shop:
            Thing </title><img alt="x" src="s.jpg" data-old-hires="https://m.example/big.jpg" id="landingImage">"#);
        assert_eq!((shop.title.as_str(), shop.picture.as_deref()), ("Shop: Thing", Some("https://m.example/big.jpg")));
    }

    #[test]
    fn broken_pages_do_no_harm() {
        for s in ["", "<", "<meta", "<meta content=", "<meta content=\"", "<title", "<title>", "<!--", "<meta ==== =ü ü>", "<meta =\"ü", "&#xffffffff;", "<img id='landingImage", "<titleü>x", "<meta property=og:title content=&#0;&;&ü>"] {
            parse(s);
            unescape(s);
        }
        assert!(parse(&format!("<title>{}</title>", "ü".repeat(900))).title.chars().count() == 200);
    }

    #[test]
    fn addresses_are_made_whole() {
        let j = |l| join("https://a.example/x/y.html?q=/z", l);
        assert_eq!(j("p.png").as_deref(), Some("https://a.example/x/p.png"));
        assert_eq!(j("/p.png").as_deref(), Some("https://a.example/p.png"));
        assert_eq!(j("//b.example/p").as_deref(), Some("https://b.example/p"));
        assert_eq!(j("http://c.example/p").as_deref(), Some("http://c.example/p"));
        assert_eq!(join("https://a.example", "p.png").as_deref(), Some("https://a.example/p.png"));
        assert!(j("javascript:x()").is_none() && j("").is_none());
    }

    #[test]
    fn only_public_addresses() {
        for a in ["127.0.0.1", "10.1.2.3", "192.168.178.1", "172.16.0.1", "169.254.169.254", "100.100.1.1", "0.0.0.0", "255.255.255.255", "::1", "::", "fe80::1", "fd00::1", "::ffff:192.168.0.1", "64:ff9b::a00:1", "2002:c0a8:1::1", "::127.0.0.1"] {
            assert!(!is_public(a.parse().unwrap()), "{a}");
        }
        for a in ["1.1.1.1", "93.184.216.34", "2606:4700::1111", "::ffff:1.1.1.1"] {
            assert!(is_public(a.parse().unwrap()), "{a}");
        }
    }

    /// A little web server: a page that links its picture, and a redirect to it.
    fn site() -> String {
        use std::io::Write;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut buf = [0; 2048];
                let n = s.read(&mut buf).unwrap_or(0);
                let path = String::from_utf8_lossy(&buf[..n]).split(' ').nth(1).unwrap_or("").to_string();
                let png = b"\x89PNG\r\n\x1a\n0000";
                let (head, body): (&str, &[u8]) = match path.as_str() {
                    "/go" => ("302 Found\r\nLocation: /shop/page", b""),
                    "/shop/page" => ("200 OK\r\nContent-Type: text/html", b"<title>A page</title><meta name=description content='About it'><meta property='og:image' content='pic.png'>"),
                    "/shop/pic.png" => ("200 OK\r\nContent-Type: image/png", png),
                    _ => ("404 Not Found", b""),
                };
                let _ = s.write_all(format!("HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = s.write_all(body);
            }
        });
        at
    }

    #[test]
    fn a_link_gets_its_preview() {
        let d = tempfile::tempdir().unwrap();
        let st = Store::open(d.path()).unwrap();
        let b = ops::open_board(&st, None).unwrap().id;
        let link = |url: String, title: &str| {
            let new = recolo_core::NewPin { kind: Some(Kind::Link), url: Some(url), title: title.into(), ..Default::default() };
            ops::add_pin(&st, &b, new, "app").unwrap().pin.unwrap().id
        };
        let site = site();
        let a = link(format!("{site}/go"), "");
        let p = link_preview(&st, &b, &a, false, false).unwrap().pin.unwrap();
        assert_eq!((p.title.as_str(), p.text.as_str()), ("A page", "About it"));
        assert!(st.asset_path(&b, p.asset.as_deref().unwrap()).is_some());
        // A title someone typed stays, unless the preview is asked for again.
        let c = link(format!("{site}/shop/page"), "Mine");
        assert_eq!(link_preview(&st, &b, &c, false, false).unwrap().pin.unwrap().title, "Mine");
        assert_eq!(link_preview(&st, &b, &c, true, false).unwrap().pin.unwrap().title, "A page");
        // A server doesn't fetch from its own network; a missing page changes nothing.
        let e = link(format!("{site}/shop/page"), "");
        assert!(link_preview(&st, &b, &e, false, true).unwrap_err().to_string().contains("reached"));
        let g = link(format!("{site}/none"), "");
        assert!(link_preview(&st, &b, &g, false, false).unwrap_err().to_string().contains("404"));
        assert_eq!(st.load(&b).unwrap().pin(&g).unwrap().title, "");
    }
}
