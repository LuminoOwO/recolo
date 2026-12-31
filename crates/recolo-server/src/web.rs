//! The HTTP side: the sync API for the apps, the commands for the web page, live change events,
//! and the web page itself (the same frontend as the desktop app).
//!
//! Every /api route except /api/ping and /api/login needs a device token: `Authorization: Bearer
//! <token>` (apps) or the `pb_session` cookie set by /api/login (browsers).

use crate::auth::Tokens;
use crate::oauth::{self, OAuth, Pending};
use recolo_core::ops::{self, Caller};
use recolo_core::{Board, Store};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, StatusCode};

/// Largest request body (pictures come base64-encoded): 64 MB.
const MAX_BODY: u64 = 64 << 20;
/// Files carried by a board (pictures, uploads, things shared from phones) may be bigger:
/// $RECOLO_MAX_FILE_MB, or this. 0 means no limit.
const MAX_FILE_MB: u64 = 4096;
/// Big files come in parts (x-offset / x-total): proxies cap a single request (Cloudflare: 100 MB),
/// and a dropped connection only costs one part.
const MAX_PART: u64 = 64 << 20;

pub struct Server {
    pub store: Store,
    pub tokens: Tokens,
    pub web: Option<PathBuf>,
    /// AI apps connected over OAuth (the claude.ai connector).
    pub oauth: OAuth,
    /// The apps to download (a mirror of a GitHub release), if switched on.
    pub downloads: Option<Arc<crate::downloads::Downloads>>,
    /// Largest file a board may carry, in MB (0: no limit).
    max_file_mb: AtomicU64,
    /// Ends the server so that systemd starts it again from the newest image. Only set when the
    /// service is made for that (RECOLO_UPDATE_ON_RESTART); otherwise nothing would bring it back.
    pub restart: Option<fn()>,
    /// When this server was started (ms): how the app sees that it's back.
    pub started: u64,
    hub: Hub,
    /// Boards deleted on some device: id -> when (ms), so other devices drop them too.
    deleted: Mutex<BTreeMap<String, u64>>,
    deleted_file: PathBuf,
}

type Reply = Response<Box<dyn Read + Send>>;

fn reply(code: u16, body: Vec<u8>, ctype: &str) -> Reply {
    let len = body.len();
    Response::new(StatusCode(code), vec![header("Content-Type", ctype)], Box::new(std::io::Cursor::new(body)) as Box<dyn Read + Send>, Some(len), None)
}

fn json_reply(code: u16, v: &Value) -> Reply {
    reply(code, serde_json::to_vec(v).unwrap_or_default(), "application/json; charset=utf-8")
}

fn error(code: u16, msg: &str) -> Reply {
    json_reply(code, &json!({"error": msg}))
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("valid header")
}

/// Live changes for open pages and apps: numbered events kept for a while, and a long poll
/// (GET /api/changes?since=N answers as soon as there is something newer, or after 25 s).
/// Long polling instead of a stream: plain requests pass every proxy and tunnel unchanged.
#[derive(Default)]
struct Hub {
    log: Mutex<(u64, VecDeque<(u64, Value)>)>,
    wake: Condvar,
}

const KEEP_EVENTS: usize = 500;

impl Hub {
    fn send(&self, kind: &str, data: Value) {
        let mut g = self.log.lock().unwrap();
        g.0 += 1;
        let seq = g.0;
        let mut ev = data;
        ev["type"] = json!(kind);
        ev["seq"] = json!(seq);
        g.1.push_back((seq, ev));
        while g.1.len() > KEEP_EVENTS {
            g.1.pop_front();
        }
        self.wake.notify_all();
    }

    /// Events after `since`; waits up to `wait` for one. `reset`: the client missed some (or the
    /// server restarted), so it should reload everything.
    fn since(&self, since: u64, wait: Duration) -> Value {
        let mut g = self.log.lock().unwrap();
        let deadline = std::time::Instant::now() + wait;
        while g.0 == since {
            let now = std::time::Instant::now();
            if now >= deadline {
                break;
            }
            g = self.wake.wait_timeout(g, deadline - now).unwrap().0;
        }
        let (seq, log) = (&g.0, &g.1);
        let oldest = log.front().map(|(s, _)| *s).unwrap_or(seq + 1);
        let reset = since != u64::MAX && (since > *seq || since + 1 < oldest);
        let events: Vec<&Value> = if since == u64::MAX { vec![] } else { log.iter().filter(|(s, _)| *s > since).map(|(_, v)| v).collect() };
        json!({"seq": seq, "events": if reset { vec![] } else { events }, "reset": reset})
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn redirect(to: &str) -> Reply {
    reply(302, Vec::new(), "text/plain").with_header(header("Location", to)).with_header(header("Cache-Control", "no-store"))
}

const PAGE_CSS: &str = "body{margin:0;min-height:100vh;display:grid;place-items:center;background:#b98a55;font:15px/1.5 'Segoe UI','Noto Sans',system-ui,sans-serif;color:#1e1e1e}\
.w{width:min(440px,calc(100vw - 32px));background:#f0f0f0;border:1px solid #2f4f6f;border-radius:8px;box-shadow:0 8px 30px rgba(0,0,0,.45);overflow:hidden}\
.t{padding:7px 12px;color:#fff;font-weight:600;background:linear-gradient(#5f8fc4,#3a6ea8);text-shadow:0 1px 2px #000}\
.b{padding:16px 18px}h1{font-size:18px;margin:0 0 8px}p{margin:0 0 12px}.s{color:#555;font-size:13px}code{font-size:13px}\
label{display:block;font-size:13px;margin-bottom:4px}input{width:100%;box-sizing:border-box;font:inherit;padding:6px 8px;border:1px solid #8e8f8f;border-radius:3px;background:#fff;color:#111}\
.row{display:flex;flex-direction:row-reverse;gap:8px;margin-top:14px}ul.dl{padding-left:18px}ul.dl li{margin:0 0 10px}ul.dl a{font-weight:600}button{font:inherit;min-width:86px;padding:5px 14px;border:1px solid #707070;border-radius:3px;background:linear-gradient(#f2f2f2,#cfcfcf);color:#111}\
button.go{border-color:#3c7fb1;background:linear-gradient(#eaf6fd,#a7d9f5)}.e{color:#b3261e;font-size:13px;margin:8px 0 0}\
@media(prefers-color-scheme:dark){body{background:#4a3421}.w{background:#262b31;color:#e6edf5;border-color:#000}.s{color:#aab4bf}input{background:#1d2228;color:#e6edf5;border-color:#444}button{background:linear-gradient(#3a424c,#2a3038);color:#e6edf5;border-color:#111}button.go{background:linear-gradient(#2d5a80,#1f4060)}.e{color:#ff9a8f}}";

fn page(code: u16, title: &str, body: &str) -> Reply {
    let html = format!("<!doctype html><html lang=en><head><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{PAGE_CSS}</style></head><body><div class=w><div class=t>Recolo</div><div class=b>{body}</div></div></body></html>", esc(title));
    reply(code, html.into_bytes(), "text/html; charset=utf-8")
        .with_header(header("X-Frame-Options", "DENY"))
        .with_header(header("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'"))
        .with_header(header("Referrer-Policy", "no-referrer"))
        .with_header(header("Cache-Control", "no-store"))
}

fn message_page(code: u16, title: &str, text: &str) -> Reply {
    page(code, title, &format!("<h1>{}</h1><p>{}</p>", esc(title), esc(text)))
}

/// "<app> wants to use your Recolo": approve with a device token (or this browser's login).
fn approve_page(id: &str, p: &Pending, err: Option<&str>) -> Reply {
    let host = p.redirect_uri.split("://").nth(1).and_then(|r| r.split(['/', '?']).next()).unwrap_or("");
    let body = format!(
        "<h1>Connect {name} to your Recolo?</h1>\
         <p>It will see and change the boards you share with AI (Boards panel → AI), and nothing else. Pins marked read-only or hidden stay that way.</p>\
         <p class=s>Afterwards you go back to <b>{host}</b>.</p>\
         <form method=post action=/oauth/authorize>\
         <input type=hidden name=request value=\"{id}\">\
         <label for=token>One of your device tokens</label>\
         <input id=token name=token type=password autocomplete=off placeholder=\"pb_…\" autofocus>\
         <p class=s>Not needed if this browser is logged in to the Recolo web page. Make one on the server: <code>recolo-server token add \"claude\"</code></p>\
         {err}\
         <div class=row><button class=go name=answer value=allow>Allow</button><button name=answer value=deny>Cancel</button></div></form>",
        name = esc(&p.client_name),
        host = esc(host),
        id = esc(id),
        err = err.map(|e| format!("<p class=e>{}</p>", esc(e))).unwrap_or_default(),
    );
    page(200, "Connect to Recolo", &body)
}

/// How a board's file is served: pictures and media shown in the page, anything else only
/// downloaded (never as a page of this site).
fn asset_type(name: &str) -> (&'static str, bool) {
    if let Some(t) = picture_type(name) {
        return (t, true);
    }
    let t = match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "weba" => "audio/webm",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "pdf" => "application/pdf",
        _ => return ("application/octet-stream", false),
    };
    (t, true)
}

/// A file from the disk, streamed; with a Range header only that piece (seeking in videos, and
/// devices fetching big files bit by bit).
fn file_reply(path: &Path, ctype: &str, range: Option<&str>) -> Result<Reply, Reply> {
    use std::io::{Seek, SeekFrom};
    let gone = |_| error(404, "no such file");
    let mut f = fs::File::open(path).map_err(gone)?;
    let len = f.metadata().map_err(gone)?.len();
    // "bytes=a-b", "bytes=a-" or "bytes=-n"; several ranges at once: the whole file.
    let piece = range.and_then(|r| r.trim().strip_prefix("bytes=")).filter(|r| !r.contains(',')).and_then(|r| r.split_once('-')).and_then(|(a, b)| match (a.trim(), b.trim()) {
        ("", n) => n.parse::<u64>().ok().map(|n| (len.saturating_sub(n), len.saturating_sub(1))),
        (a, "") => a.parse().ok().map(|a| (a, len.saturating_sub(1))),
        (a, b) => Some((a.parse().ok()?, b.parse::<u64>().ok()?.min(len.saturating_sub(1)))),
    });
    let (code, start, size) = match piece {
        None => (200, 0, len),
        Some((a, b)) if a < len && a <= b => (206, a, b - a + 1),
        Some(_) => return Err(error(416, "nothing there").with_header(header("Content-Range", &format!("bytes */{len}")))),
    };
    f.seek(SeekFrom::Start(start)).map_err(gone)?;
    let body = Box::new(f.take(size)) as Box<dyn Read + Send>;
    // Always with a length (not "chunked"), so players and downloads know how much comes.
    let mut r = Response::new(StatusCode(code), vec![header("Content-Type", ctype), header("Accept-Ranges", "bytes")], body, Some(size as usize), None).with_chunked_threshold(usize::MAX);
    if code == 206 {
        r = r.with_header(header("Content-Range", &format!("bytes {start}-{}/{len}", start + size - 1)));
    }
    Ok(r)
}

/// Unfinished uploads nobody continued for two days.
fn drop_old_parts(dir: &Path) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > Duration::from_secs(2 * 86400));
        if old && e.file_name().to_string_lossy().starts_with(".part-") {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn safe_asset(file: &str) -> bool {
    !file.is_empty() && !file.starts_with('.') && !file.contains(['/', '\\'])
}

fn picture_type(name: &str) -> Option<&'static str> {
    Some(match name.rsplit('.').next()?.to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        _ => return None,
    })
}

fn static_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "json" => "application/json",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

pub(crate) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Server {
    pub fn new(store: Store, web: Option<PathBuf>) -> Server {
        let tokens = Tokens::open(store.root());
        let deleted_file = store.root().join(".server").join("deleted-boards.json");
        let deleted = fs::read(&deleted_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let oauth = OAuth::open(store.root());
        // The environment decides, else what was set in the settings.
        let set = || serde_json::from_slice::<Value>(&fs::read(store.root().join(".server").join("settings.json")).ok()?).ok()?["max_file_mb"].as_u64();
        let mb = recolo_core::env("MAX_FILE_MB").and_then(|v| v.trim().parse().ok()).or_else(set).unwrap_or(MAX_FILE_MB);
        Server { store, tokens, web, oauth, downloads: None, max_file_mb: AtomicU64::new(mb), restart: None, started: recolo_core::now_ms(), hub: Hub::default(), deleted: Mutex::new(deleted), deleted_file }
    }

    pub fn max_file_mb(&self) -> u64 {
        self.max_file_mb.load(Ordering::Relaxed)
    }

    /// The largest file taken, in bytes.
    fn max_file(&self) -> u64 {
        match self.max_file_mb() {
            0 => u64::MAX,
            mb => mb.saturating_mul(1 << 20),
        }
    }

    pub fn set_max_file_mb(&self, mb: u64) -> Result<(), String> {
        if recolo_core::env("MAX_FILE_MB").is_some() {
            return Err("RECOLO_MAX_FILE_MB on the server decides this".into());
        }
        let bytes = serde_json::to_vec_pretty(&json!({"max_file_mb": mb})).map_err(|e| e.to_string())?;
        recolo_core::write_atomic(&self.store.root().join(".server").join("settings.json"), &bytes).map_err(|e| e.to_string())?;
        self.max_file_mb.store(mb, Ordering::Relaxed);
        Ok(())
    }

    fn header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
        req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str())
    }

    /// The device name behind the request's token (header or cookie), if any.
    /// `POST /api/note`: a note from a voice assistant or an automation, into a board's tray.
    /// JSON `{"text": "…", "title": "…", "board": "…"}`, a form with the same fields, or just the text.
    fn note(&self, req: &mut Request) -> Result<Reply, Reply> {
        let token = Self::header(req, "Authorization").and_then(|v| v.strip_prefix("Bearer ")).map(|t| t.trim().to_string()).unwrap_or_default();
        if self.tokens.check_note(&token).is_none() {
            // Slow down guessing.
            std::thread::sleep(Duration::from_millis(600));
            return Err(error(401, "Send a token as \"Authorization: Bearer …\" (recolo-server token add <name> --notes-only)"));
        }
        let kind = Self::header(req, "Content-Type").unwrap_or_default().to_ascii_lowercase();
        let body = Self::body_max(req, 1 << 20)?;
        let args: BTreeMap<String, String> = if kind.starts_with("application/json") {
            let v: BTreeMap<String, Value> = serde_json::from_slice(&body).map_err(|e| error(400, &format!("bad JSON: {e}")))?;
            v.into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_string()))).collect()
        } else {
            let text = String::from_utf8(body).map_err(|_| error(400, "the text isn't UTF-8"))?;
            if kind.starts_with("application/x-www-form-urlencoded") {
                text.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (percent_decode(&k.replace('+', " ")), percent_decode(&v.replace('+', " ")))).collect()
            } else {
                BTreeMap::from([("text".to_string(), text)])
            }
        };
        let get = |k: &str| args.get(k).map(|v| v.trim()).unwrap_or("");
        if get("text").is_empty() && get("title").is_empty() {
            return Err(error(400, "What should the note say? (text)"));
        }
        if get("text").chars().count() + get("title").chars().count() > 20_000 {
            return Err(error(413, "That's too long for a note"));
        }
        let core = |e: recolo_core::Error| error(400, &e.to_string());
        let list = self.store.list().map_err(core)?;
        let want = get("board");
        let board = if want.is_empty() {
            self.store.resolve(None).map_err(core)?
        } else {
            list.iter().find(|b| b.id == want).or_else(|| list.iter().find(|b| b.name.to_lowercase() == want.to_lowercase())).map(|b| b.id.clone()).ok_or_else(|| error(404, "There is no such board"))?
        };
        let pin = recolo_core::NewPin { kind: Some(recolo_core::Kind::Note), title: get("title").into(), text: get("text").into(), ..Default::default() };
        let id = ops::add_pin(&self.store, &board, pin, "voice").map_err(core)?.pin.map(|p| p.id).unwrap_or_default();
        ops::update_pin(&self.store, &board, &id, recolo_core::PinPatch { inbox: Some(true), ..Default::default() }).map_err(core)?;
        self.changed(&board);
        Ok(json_reply(200, &json!({"ok": true, "said": "Noted."})))
    }

    fn device(&self, req: &Request) -> Option<String> {
        let bearer = Self::header(req, "Authorization").and_then(|v| v.strip_prefix("Bearer ")).map(str::trim);
        let cookie = Self::header(req, "Cookie")
            .and_then(|c| c.split(';').map(str::trim).find_map(|kv| kv.strip_prefix("pb_session=")))
            .map(percent_decode);
        let token = bearer.map(String::from).or(cookie)?;
        self.tokens.check(&token).or_else(|| {
            // A token made with the CLI while the server runs.
            self.tokens.reload();
            self.tokens.check(&token)
        })
    }

    fn secure(req: &Request) -> bool {
        Self::header(req, "X-Forwarded-Proto").is_some_and(|p| p.eq_ignore_ascii_case("https"))
    }

    /// Writes a request's body to `part`, straight to the disk. With an `x-offset` header it is one
    /// part of a bigger file (`x-total` bytes); true once the file is complete.
    fn receive(&self, req: &mut Request, part: &Path) -> Result<bool, Reply> {
        let num = |k: &str| Self::header(req, k).and_then(|v| v.trim().parse::<u64>().ok());
        let (offset, total) = (num("x-offset"), num("x-total"));
        let too_large = || error(413, &format!("too large: this server takes files up to {} MB (Settings → Server, or RECOLO_MAX_FILE_MB)", self.max_file_mb()));
        if total.is_some_and(|t| t > self.max_file()) {
            return Err(too_large());
        }
        if offset.is_some() != total.is_some() {
            return Err(error(400, "x-offset and x-total belong together"));
        }
        let io = |e: std::io::Error| error(500, &e.to_string());
        let dir = part.parent().ok_or_else(|| error(500, "no folder"))?;
        fs::create_dir_all(dir).map_err(io)?;
        let start = offset.unwrap_or(0);
        if start == 0 {
            drop_old_parts(dir);
        }
        let have = if start == 0 { 0 } else { fs::metadata(part).map(|m| m.len()).unwrap_or(0) };
        if have != start {
            return Err(json_reply(409, &json!({"error": "a part of the file went missing; send it again", "have": have})));
        }
        let max = match total {
            Some(t) => MAX_PART.min(t.saturating_sub(start)),
            None => self.max_file(),
        };
        let mut f = fs::OpenOptions::new().create(true).write(true).append(start != 0).truncate(start == 0).open(part).map_err(io)?;
        let got = std::io::copy(&mut req.as_reader().take(max.saturating_add(1)), &mut f);
        match got {
            Ok(n) if n <= max => Ok(total.is_none_or(|t| start + n == t)),
            Ok(_) => {
                drop(f);
                let _ = fs::remove_file(part);
                Err(if total.is_some() { error(413, "this part is too large") } else { too_large() })
            }
            Err(e) => {
                // Cut off: keep whole parts only, so the sender can go on from there.
                let _ = f.set_len(start);
                Err(error(400, &e.to_string()))
            }
        }
    }

    /// Where a device's unfinished upload waits (names starting with a dot aren't board files).
    fn part_file(&self, board: &str, device: &str, file: &str) -> PathBuf {
        self.store.assets_dir(board).join(format!(".part-{}", recolo_core::fingerprint(format!("{device}/{file}").as_bytes())))
    }

    fn body(req: &mut Request) -> Result<Vec<u8>, Reply> {
        Self::body_max(req, MAX_BODY)
    }

    fn body_max(req: &mut Request, max: u64) -> Result<Vec<u8>, Reply> {
        let mut buf = Vec::new();
        req.as_reader().take(max + 1).read_to_end(&mut buf).map_err(|e| error(400, &e.to_string()))?;
        if buf.len() as u64 > max {
            return Err(error(413, &format!("too large (at most {} MB)", max >> 20)));
        }
        Ok(buf)
    }

    fn body_json(req: &mut Request) -> Result<Value, Reply> {
        let b = Self::body(req)?;
        if b.is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_slice(&b).map_err(|e| error(400, &format!("bad JSON: {e}")))
    }

    fn mark_deleted(&self, id: &str) {
        let mut d = self.deleted.lock().unwrap();
        d.insert(id.to_string(), recolo_core::now_ms());
        if let Ok(bytes) = serde_json::to_vec_pretty(&*d) {
            let _ = recolo_core::write_atomic(&self.deleted_file, &bytes);
        }
    }

    fn unmark_deleted(&self, id: &str) {
        let mut d = self.deleted.lock().unwrap();
        if d.remove(id).is_some() {
            if let Ok(bytes) = serde_json::to_vec_pretty(&*d) {
                let _ = recolo_core::write_atomic(&self.deleted_file, &bytes);
            }
        }
    }

    pub fn changed(&self, board: &str) {
        let rev = self.store.load(board).map(|b| b.rev).unwrap_or(0);
        self.hub.send("board", json!({"id": board, "rev": rev}));
    }

    pub fn boards_changed(&self) {
        self.hub.send("boards", json!({}));
    }

    /// This server's public address, as clients see it (for the OAuth documents):
    /// $RECOLO_PUBLIC_URL, else from the proxy's headers.
    fn base(req: &Request) -> String {
        if let Some(u) = recolo_core::env("PUBLIC_URL") {
            if !u.trim().is_empty() {
                return u.trim().trim_end_matches('/').to_string();
            }
        }
        let proto = Self::header(req, "X-Forwarded-Proto").map(|p| p.split(',').next().unwrap_or("").trim().to_lowercase()).filter(|p| p == "https" || p == "http").unwrap_or_else(|| "http".into());
        let host = Self::header(req, "Host").unwrap_or("localhost").trim();
        let host: String = host.chars().filter(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(*c)).collect();
        format!("{proto}://{host}")
    }

    /// The claude.ai connector: OAuth discovery and endpoints, and MCP over HTTP at /mcp.
    /// `None`: not one of these paths.
    fn connector(&self, req: &mut Request, method: &Method, path: &str, url: &str) -> Option<Reply> {
        let ua = Self::header(req, "User-Agent").unwrap_or("-").chars().take(80).collect::<String>();
        let r = self.connector_inner(req, method, path, url)?;
        // One line per connector request (never tokens or bodies), for `podman logs`.
        eprintln!("connector: {method} {path} -> {} ({ua})", r.status_code().0);
        Some(r)
    }

    fn connector_inner(&self, req: &mut Request, method: &Method, path: &str, url: &str) -> Option<Reply> {
        let base = Self::base(req);
        let no_store = |r: Reply| r.with_header(header("Cache-Control", "no-store"));
        Some(match (method, path) {
            (Method::Get, p) if p.starts_with("/.well-known/oauth-protected-resource") => json_reply(200, &json!({
                "resource": format!("{base}/mcp"),
                "authorization_servers": [base],
                "bearer_methods_supported": ["header"],
                "scopes_supported": ["boards"],
                "resource_name": "Recolo",
            })),
            (Method::Get, p) if p.starts_with("/.well-known/oauth-authorization-server") || p.starts_with("/.well-known/openid-configuration") => json_reply(200, &json!({
                "issuer": base,
                "authorization_endpoint": format!("{base}/oauth/authorize"),
                "token_endpoint": format!("{base}/oauth/token"),
                "registration_endpoint": format!("{base}/oauth/register"),
                "response_types_supported": ["code"],
                "grant_types_supported": ["authorization_code", "refresh_token"],
                "code_challenge_methods_supported": ["S256"],
                "token_endpoint_auth_methods_supported": ["none", "client_secret_post", "client_secret_basic"],
                "scopes_supported": ["boards"],
            })),
            (_, p) if p.starts_with("/.well-known/") => error(404, "not found"),
            (Method::Post, "/oauth/register") => match Self::body_json(req) {
                Ok(v) => match self.oauth.register(&v) {
                    Ok(out) => no_store(json_reply(201, &out)),
                    Err((code, e)) => {
                        // Client metadata holds no secrets: log it, so a refusal can be understood.
                        eprintln!("connector: registration refused: {} (request: {v})", e["error_description"]);
                        json_reply(code, &e)
                    }
                },
                Err(r) => {
                    eprintln!("connector: registration with a body that isn't JSON");
                    r
                }
            },
            (Method::Get, "/oauth/authorize") => {
                let q = oauth::parse_form(url.split_once('?').map(|x| x.1).unwrap_or(""));
                match self.oauth.begin(&q) {
                    Ok((id, p)) => approve_page(&id, &p, None),
                    Err(e) => {
                        eprintln!("connector: authorization refused: {e}");
                        message_page(400, "Can't connect", &e)
                    }
                }
            }
            (Method::Post, "/oauth/authorize") => {
                let body = Self::body(req).unwrap_or_default();
                let f = oauth::parse_form(&String::from_utf8_lossy(&body));
                let id = f.get("request").cloned().unwrap_or_default();
                let Some(p) = self.oauth.pending(&id) else {
                    return Some(message_page(400, "This page expired", "Start connecting again from the app."));
                };
                if f.get("answer").map(String::as_str) != Some("allow") {
                    return Some(redirect(&self.oauth.finish(&id, None).unwrap_or(p.redirect_uri)));
                }
                // The device token typed in, or this browser's login to the Recolo web page.
                let typed = f.get("token").map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
                let device = match &typed {
                    Some(t) => self.tokens.check(t).or_else(|| {
                        self.tokens.reload();
                        self.tokens.check(t)
                    }),
                    None => self.device(req),
                };
                match device {
                    Some(d) => match self.oauth.finish(&id, Some(&d)) {
                        Some(to) => redirect(&to),
                        None => message_page(400, "This page expired", "Start connecting again from the app."),
                    },
                    None => {
                        std::thread::sleep(Duration::from_millis(600));
                        let why = if typed.is_some() { "That token isn't valid here." } else { "Enter one of your device tokens (or log in to the Recolo web page in this browser first)." };
                        approve_page(&id, &p, Some(why))
                    }
                }
            }
            (Method::Post, "/oauth/token") => {
                let body = Self::body(req).unwrap_or_default();
                let ctype = Self::header(req, "Content-Type").unwrap_or("");
                let f = if ctype.contains("json") {
                    serde_json::from_slice::<std::collections::HashMap<String, Value>>(&body)
                        .map(|m| m.into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect())
                        .unwrap_or_default()
                } else {
                    oauth::parse_form(&String::from_utf8_lossy(&body))
                };
                let basic = oauth::basic_auth(Self::header(req, "Authorization"));
                match self.oauth.token(&f, basic) {
                    Ok(v) => no_store(json_reply(200, &v)),
                    Err((code, e)) => {
                        eprintln!("connector: token refused: {} ({})", e["error_description"], f.get("grant_type").map(String::as_str).unwrap_or("no grant_type"));
                        no_store(json_reply(code, &e))
                    }
                }
            }
            (Method::Post, "/mcp") => self.mcp(req, &base),
            (_, "/mcp") => reply(405, b"POST JSON-RPC messages here (no event stream).".to_vec(), "text/plain").with_header(header("Allow", "POST")),
            _ => return None,
        })
    }

    /// /downloads/: the apps, mirrored from GitHub (no login: they're public builds).
    fn download(&self, method: &Method, path: &str) -> Reply {
        use crate::downloads::{describe, safe_name};
        let Some(d) = &self.downloads else {
            return message_page(404, "No downloads here", "This Recolo server doesn't offer the apps (RECOLO_DOWNLOADS=off).");
        };
        if !matches!(method, Method::Get | Method::Head) {
            return error(405, "GET only");
        }
        let name = percent_decode(path.trim_start_matches("/downloads").trim_start_matches('/'));
        if name.is_empty() {
            let files = d.ready();
            let m = d.state.lock().unwrap().clone();
            let size = |b: u64| if b >= 1 << 20 { format!("{:.0} MB", b as f64 / 1048576.0) } else { format!("{} KB", b.div_ceil(1024)) };
            let rows: String = files
                .iter()
                .map(|f| {
                    let (what, _) = describe(&f.name);
                    format!("<li><a href=\"/downloads/{n}\" download>{n}</a> <span class=s>{sz}</span><br><span class=s>{w}</span></li>", n = esc(&f.name), sz = size(f.size), w = esc(what))
                })
                .collect();
            let state = if files.is_empty() && m.error.is_empty() {
                "<p>Fetching the files from GitHub… (big files take a few minutes; reload in a moment)</p>".to_string()
            } else if !m.error.is_empty() {
                format!("<p class=e>Last check: {}</p>", esc(&m.error))
            } else {
                String::new()
            };
            let body = format!(
                "<h1>Get Recolo</h1><p class=s>The latest builds of <b>{repo}</b> ({tag}{commit}), mirrored on this server, so they download fast, at home even over your own network.</p>\
                 {state}<ul class=dl>{rows}</ul>\
                 <p class=s>Android: allow installing from your browser when asked. Linux: <code>sudo apt install ./recolo_*_amd64.deb</code>.</p>",
                repo = esc(&m.repo),
                tag = esc(&m.tag),
                commit = if m.commit.is_empty() { String::new() } else { format!(", {}", esc(&m.commit[..m.commit.len().min(7)])) },
            );
            return page(200, "Get Recolo", &body);
        }
        if !safe_name(&name) {
            return error(404, "no such file");
        }
        let Some(f) = d.ready().into_iter().find(|f| f.name == name) else {
            return error(404, "no such file (yet)");
        };
        match fs::File::open(d.dir.join(&f.name)) {
            Ok(file) => {
                let (_, ctype) = describe(&f.name);
                Response::new(StatusCode(200), vec![header("Content-Type", ctype)], Box::new(file) as Box<dyn Read + Send>, Some(f.size as usize), None)
                    .with_header(header("Content-Disposition", &format!("attachment; filename=\"{}\"", f.name)))
                    .with_header(header("Cache-Control", "no-cache"))
            }
            Err(_) => error(404, "no such file"),
        }
    }

    /// MCP over HTTP: JSON-RPC messages in, JSON answers out. Needs an OAuth access token (the
    /// claude.ai connector) or a device token. The tools see only boards shared with AI.
    fn mcp(&self, req: &mut Request, base: &str) -> Reply {
        let bearer = Self::header(req, "Authorization").and_then(|v| v.strip_prefix("Bearer ")).map(|t| t.trim().to_string());
        let who = bearer.as_deref().and_then(|t| self.oauth.check(t).map(|g| g.client_name).or_else(|| self.tokens.check(t)));
        if who.is_none() {
            let challenge = format!("Bearer resource_metadata=\"{base}/.well-known/oauth-protected-resource\", scope=\"boards\"");
            return json_reply(401, &json!({"error": "invalid_token", "error_description": "Connect Recolo first (OAuth), or send a device token"})).with_header(header("WWW-Authenticate", &challenge));
        }
        let msg = match Self::body_json(req) {
            Ok(v) => v,
            Err(_) => return json_reply(400, &json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}})),
        };
        let before: BTreeMap<String, u64> = self.store.list().map(|l| l.into_iter().map(|b| (b.id, b.updated)).collect()).unwrap_or_default();
        let answer = match &msg {
            Value::Array(batch) => {
                let r: Vec<Value> = batch.iter().filter_map(|m| recolo_mcp::handle_as(&self.store, m, false)).collect();
                (!r.is_empty()).then_some(Value::Array(r))
            }
            m => recolo_mcp::handle_as(&self.store, m, false),
        };
        // Tell open apps and pages about boards the AI changed.
        let after: BTreeMap<String, u64> = self.store.list().map(|l| l.into_iter().map(|b| (b.id, b.updated)).collect()).unwrap_or_default();
        if before.keys().ne(after.keys()) {
            self.boards_changed();
        }
        for (id, t) in &after {
            if before.get(id) != Some(t) {
                self.changed(id);
            }
        }
        match answer {
            Some(v) => json_reply(200, &v),
            None => reply(202, Vec::new(), "text/plain"),
        }
    }

    /// Answers one request.
    pub fn handle(&self, mut req: Request) {
        let url = req.url().to_string();
        let path = url.split('?').next().unwrap_or("").to_string();
        let method = req.method().clone();
        let parts: Vec<String> = path.trim_matches('/').split('/').map(percent_decode).collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();

        // Behind an HTTPS proxy (Cloudflare Tunnel, Caddy, …) that also lets plain http through:
        // send browsers to https, and refuse anything else, so tokens never travel unencrypted.
        if Self::header(&req, "X-Forwarded-Proto").is_some_and(|p| p.trim().eq_ignore_ascii_case("http")) {
            let host = Self::header(&req, "Host").unwrap_or("").trim().to_string();
            let r = if matches!(method, Method::Get | Method::Head) && !host.is_empty() && !host.contains(['/', '\\', ' ']) {
                reply(301, Vec::new(), "text/plain").with_header(header("Location", &format!("https://{host}{url}")))
            } else {
                error(403, "use https")
            };
            let _ = req.respond(r);
            return;
        }

        if path == "/downloads" || path.starts_with("/downloads/") {
            let r = self.download(&method, &path);
            let _ = req.respond(r);
            return;
        }
        if let Some(r) = self.connector(&mut req, &method, &path, &url) {
            let _ = req.respond(r);
            return;
        }

        if parts.first() != Some(&"api") {
            let r = self.static_file(&path);
            let _ = req.respond(r);
            return;
        }
        // Open routes.
        match (&method, &parts[1..]) {
            (Method::Get, ["ping"]) => {
                let device = self.device(&req);
                let _ = req.respond(json_reply(200, &json!({"app": "recolo-server", "version": env!("CARGO_PKG_VERSION"), "login": device.is_some(), "device": device})));
                return;
            }
            (Method::Post, ["login"]) => {
                let r = match Self::body_json(&mut req) {
                    Ok(v) => {
                        let token = v.get("token").and_then(Value::as_str).unwrap_or("").trim().to_string();
                        match self.tokens.check(&token).or_else(|| {
                            self.tokens.reload();
                            self.tokens.check(&token)
                        }) {
                            Some(name) => {
                                let secure = if Self::secure(&req) { "; Secure" } else { "" };
                                let cookie = format!("pb_session={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000{secure}");
                                json_reply(200, &json!({"device": name})).with_header(header("Set-Cookie", &cookie))
                            }
                            None => {
                                // Slow down guessing.
                                std::thread::sleep(Duration::from_millis(600));
                                error(401, "That token isn't valid. Make one on the server: recolo-server token add <name>")
                            }
                        }
                    }
                    Err(r) => r,
                };
                let _ = req.respond(r);
                return;
            }
            (Method::Post, ["logout"]) => {
                let _ = req.respond(json_reply(200, &json!({})).with_header(header("Set-Cookie", "pb_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0")));
                return;
            }
            (Method::Post, ["note"]) => {
                let r = self.note(&mut req).unwrap_or_else(|r| r);
                let _ = req.respond(r);
                return;
            }
            _ => {}
        }
        let Some(device) = self.device(&req) else {
            let _ = req.respond(error(401, "Log in first (a device token: recolo-server token add <name>)"));
            return;
        };
        if let (Method::Get, ["changes"]) = (&method, &parts[1..]) {
            let since: Option<u64> = url.split_once('?').and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix("since="))).and_then(|v| v.parse().ok());
            // No `since`: a client starting up just learns the current number.
            let v = match since {
                Some(n) => self.hub.since(n, Duration::from_secs(25)),
                None => self.hub.since(u64::MAX, Duration::ZERO),
            };
            let _ = req.respond(json_reply(200, &v).with_header(header("Cache-Control", "no-store")));
            return;
        }
        let r = self.api(&mut req, &method, &parts[1..], &device).unwrap_or_else(|r| r);
        let _ = req.respond(r);
    }

    fn api(&self, req: &mut Request, method: &Method, parts: &[&str], device: &str) -> Result<Reply, Reply> {
        let core = |e: recolo_core::Error| {
            let msg = e.to_string();
            error(if msg.starts_with("no board") { 404 } else { 400 }, &msg)
        };
        match (method, parts) {
            // Looking after the server (admin.rs checks that the device may).
            (Method::Get, ["admin"]) => Ok(json_reply(200, &self.admin_info(device)).with_header(header("Cache-Control", "no-store"))),
            (Method::Post, ["admin", action]) => {
                let args = Self::body_json(req)?;
                let v = self.admin_do(device, action, &args).map_err(|(code, e)| error(code, &e))?;
                Ok(json_reply(200, &v).with_header(header("Cache-Control", "no-store")))
            }
            (Method::Get, ["boards"]) => {
                let boards = self.store.list().map_err(core)?;
                Ok(json_reply(200, &json!({"boards": boards, "deleted": *self.deleted.lock().unwrap()})))
            }
            (Method::Get, ["boards", id]) => {
                if let Some(t) = self.deleted.lock().unwrap().get(*id).copied() {
                    if self.store.load(id).is_err() {
                        return Err(json_reply(410, &json!({"error": "deleted", "deleted": t})));
                    }
                }
                Ok(json_reply(200, &serde_json::to_value(self.store.load(id).map_err(core)?).unwrap_or_default()))
            }
            // A device sends its copy, gets back the merged board.
            (Method::Post, ["boards", id, "sync"]) => {
                let mut board: Board = serde_json::from_slice(&Self::body(req)?).map_err(|e| error(400, &format!("bad board: {e}")))?;
                board.id = id.to_string();
                let tomb = self.deleted.lock().unwrap().get(*id).copied();
                if let Some(t) = tomb {
                    if t >= board.updated {
                        return Err(json_reply(410, &json!({"error": "deleted", "deleted": t})));
                    }
                    // Changed after it was deleted elsewhere: it comes back.
                    self.unmark_deleted(id);
                }
                let was_new = self.store.load(id).is_err();
                let (merged, changed) = self.store.sync_in_changed(&board).map_err(core)?;
                if changed {
                    self.changed(id);
                }
                if was_new {
                    self.boards_changed();
                }
                Ok(json_reply(200, &serde_json::to_value(merged).unwrap_or_default()))
            }
            (Method::Delete, ["boards", id]) => {
                self.store.delete(id).map_err(core)?;
                self.mark_deleted(id);
                self.boards_changed();
                Ok(json_reply(200, &json!({})))
            }
            (Method::Get, ["boards", id, "assets"]) => {
                Store::check_id(id).map_err(core)?;
                let mut files: Vec<String> = fs::read_dir(self.store.assets_dir(id))
                    .map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| safe_asset(n)).collect())
                    .unwrap_or_default();
                files.sort();
                Ok(json_reply(200, &json!({"files": files})))
            }
            (Method::Get, ["boards", id, "assets", file]) => {
                if !safe_asset(file) {
                    return Err(error(400, "bad name"));
                }
                Store::check_id(id).map_err(core)?;
                let (ctype, inline) = asset_type(file);
                let mut r = file_reply(&self.store.assets_dir(id).join(file), ctype, Self::header(req, "Range"))?
                    .with_header(header("Cache-Control", "private, max-age=31536000, immutable"))
                    .with_header(header("X-Content-Type-Options", "nosniff"))
                    // Opened on its own, a file never runs as part of this site.
                    .with_header(header("Content-Security-Policy", "sandbox"));
                if !inline {
                    r = r.with_header(header("Content-Disposition", "attachment"));
                }
                Ok(r)
            }
            // How much of an unfinished upload is here already, and the largest file taken.
            (Method::Get, ["boards", id, "assets", file, "part"]) => {
                if !safe_asset(file) {
                    return Err(error(400, "bad name"));
                }
                Store::check_id(id).map_err(core)?;
                let have = fs::metadata(self.part_file(id, device, file)).map(|m| m.len()).unwrap_or(0);
                Ok(json_reply(200, &json!({"have": have, "max": self.max_file()})).with_header(header("Cache-Control", "no-store")))
            }
            (Method::Put, ["boards", id, "assets", file]) => {
                if !safe_asset(file) {
                    return Err(error(400, "bad name"));
                }
                Store::check_id(id).map_err(core)?;
                let part = self.part_file(id, device, file);
                if !self.receive(req, &part)? {
                    return Ok(json_reply(202, &json!({"name": file})));
                }
                // Names carry a content fingerprint: a picture that doesn't match it arrived
                // incomplete (a cut-off upload) and is refused, so the device sends it again.
                let matches = |p: &Path| recolo_core::name_fingerprint(file).is_none_or(|f| recolo_core::fingerprint_file(p).is_ok_and(|h| h == f));
                if !matches(&part) {
                    let _ = fs::remove_file(&part);
                    return Err(error(400, "the picture arrived incomplete (it doesn't match its name); send it again"));
                }
                let target = self.store.assets_dir(id).join(file);
                // An existing file with that name is the same picture, unless it's a broken copy.
                if target.is_file() && matches(&target) {
                    let _ = fs::remove_file(&part);
                } else {
                    fs::rename(&part, &target).map_err(|e| error(500, &e.to_string()))?;
                    // Devices waiting for this picture fetch it now.
                    self.changed(id);
                }
                Ok(json_reply(201, &json!({"name": file})))
            }
            // The web page uploading a file into a board (headers: x-name URI-encoded, x-x, x-y, x-parent;
            // big files in parts: x-upload (an id), x-offset, x-total).
            (Method::Post, ["boards", id, "upload"]) => {
                Store::check_id(id).map_err(core)?;
                let h = |k: &str| req.headers().iter().find(|x| x.field.as_str().as_str().eq_ignore_ascii_case(k)).map(|x| decode_uri(x.value.as_str()));
                let name = h("x-name").unwrap_or_else(|| "file".into());
                let num = |k: &str| h(k).and_then(|v| v.parse::<f64>().ok());
                let (x, y, parent) = (num("x-x"), num("x-y"), h("x-parent").filter(|p| !p.is_empty()));
                let upload = h("x-upload").unwrap_or_else(|| format!("{name}/{:?}", std::thread::current().id()));
                let part = self.part_file(id, device, &format!("upload/{upload}"));
                if !self.receive(req, &part)? {
                    return Ok(json_reply(202, &json!({})));
                }
                let done = ops::import_path(&self.store, id, &name, &part, true, x, y, parent, "web");
                let _ = fs::remove_file(&part);
                let c = done.map_err(core)?;
                self.changed(id);
                Ok(json_reply(200, &serde_json::to_value(c).unwrap_or_default()))
            }
            // A board as one file, to download.
            (Method::Get, ["boards", id, "export"]) => {
                let name = recolo_core::bundle_name(&self.store.load(id).map_err(core)?.name);
                let dir = self.store.root().join(".server").join("tmp");
                fs::create_dir_all(&dir).map_err(|e| error(500, &e.to_string()))?;
                let tmp = dir.join(format!("export-{}-{:?}", recolo_core::now_ms(), std::thread::current().id()));
                let made = self.store.export(id, &tmp).map_err(core);
                // Opened before it's removed: the file is gone once it has been sent.
                let r = made.and_then(|_| file_reply(&tmp, "application/octet-stream", None));
                let _ = fs::remove_file(&tmp);
                Ok(r?
                    .with_header(header("Content-Disposition", &format!("attachment; filename*=UTF-8''{}", encode_uri(&name))))
                    .with_header(header("X-Content-Type-Options", "nosniff"))
                    .with_header(header("Cache-Control", "no-store")))
            }
            // The web page sending an exported board (in parts like other uploads): a new board.
            (Method::Post, ["import"]) => {
                let upload = Self::header(req, "x-upload").unwrap_or("").to_string();
                let key = recolo_core::fingerprint(format!("{device}/{upload}/{:?}", upload.is_empty().then(|| std::thread::current().id())).as_bytes());
                let part = self.store.root().join(".server").join("tmp").join(format!(".part-{key}"));
                if !self.receive(req, &part)? {
                    return Ok(json_reply(202, &json!({})));
                }
                let done = self.store.import(&part, self.max_file());
                let _ = fs::remove_file(&part);
                let b = done.map_err(core)?;
                self.boards_changed();
                Ok(json_reply(200, &serde_json::to_value(b).unwrap_or_default()))
            }
            // The web page's commands (the same ones the desktop app runs).
            (Method::Post, ["cmd", cmd]) => {
                let args = Self::body_json(req)?;
                let caller = Caller { by: "web", local_files: false };
                let arg = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("");
                let out = if *cmd == "link_preview" {
                    let again = args.get("again").and_then(Value::as_bool).unwrap_or(false);
                    // Only pages on the internet, never the network this server stands in.
                    let c = recolo_sync::preview::link_preview(&self.store, arg("board"), arg("id"), again, true).map_err(core)?;
                    serde_json::to_value(c).unwrap_or_default()
                } else {
                    ops::dispatch(&self.store, caller, cmd, &args).map_err(core)?
                };
                match *cmd {
                    "create_board" | "rename_board" | "set_default_board" => self.boards_changed(),
                    "delete_board" => {
                        if let Some(b) = args.get("board").and_then(Value::as_str) {
                            self.mark_deleted(b);
                        }
                        self.boards_changed();
                    }
                    "list_boards" | "open_board" | "peek_boards" | "reminders" | "search" => {}
                    "make_sub_board" | "set_sub_of" => {
                        self.changed(arg("board"));
                        self.boards_changed();
                    }
                    _ => {
                        if let Some(b) = args.get("board").and_then(Value::as_str) {
                            self.changed(b);
                        }
                    }
                }
                let _ = device;
                Ok(json_reply(200, &out))
            }
            _ => Err(error(404, "no such API route")),
        }
    }

    /// The web page: files from the built frontend; unknown paths get index.html.
    fn static_file(&self, path: &str) -> Reply {
        let Some(root) = &self.web else {
            return reply(200, b"recolo-server is running. (No web page here: start it with --web <folder with the built frontend>.)".to_vec(), "text/plain; charset=utf-8");
        };
        let rel = percent_decode(path.trim_start_matches('/'));
        if rel.split(['/', '\\']).any(|p| p == "..") {
            return error(400, "bad path");
        }
        let mut file = root.join(&rel);
        if rel.is_empty() || !file.is_file() {
            file = root.join("index.html");
        }
        match fs::read(&file) {
            Ok(bytes) => {
                let cache = if rel.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
                reply(200, bytes, static_type(&file)).with_header(header("Cache-Control", cache))
            }
            Err(_) => error(404, "not found"),
        }
    }
}

/// Runs the server until the process ends.
pub fn serve(server: Arc<Server>, listen: &str) -> Result<(), String> {
    let http = tiny_http::Server::http(listen).map_err(|e| format!("can't listen on {listen}: {e}"))?;
    eprintln!("recolo-server {} on http://{listen} (boards in {})", env!("CARGO_PKG_VERSION"), server.store.root().display());
    for req in http.incoming_requests() {
        let s = server.clone();
        std::thread::spawn(move || s.handle(req));
    }
    Ok(())
}

/// For tests: serves on a free port of 127.0.0.1 in the background and returns its address.
#[doc(hidden)]
pub fn spawn(server: Arc<Server>) -> String {
    let http = tiny_http::Server::http("127.0.0.1:0").expect("listen");
    let addr = http.server_addr().to_ip().expect("ip").to_string();
    std::thread::spawn(move || {
        for req in http.incoming_requests() {
            let s = server.clone();
            std::thread::spawn(move || s.handle(req));
        }
    });
    addr
}

/// Everything but plain letters and digits as `%XX`, for a file name in a header.
fn encode_uri(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `%XX` escapes decoded (file names in upload headers).
fn decode_uri(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && s.is_char_boundary(i + 3) {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
