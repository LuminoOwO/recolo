//! Syncs a Recolo data folder with a `recolo-server`.
//!
//! One round (`sync_all`): every local board that changed since the last round is sent to the
//! server, which merges it and answers with the merged board; that is merged back locally
//! (`Store::sync_in_changed`), so edits made on either side meanwhile survive. Boards only the
//! server has are fetched; boards deleted on one side are deleted on the other. Pictures that a
//! board uses are uploaded or downloaded as needed (their names carry a content fingerprint, so a
//! name always means the same picture).
//!
//! What was in sync last time is remembered in a small state file per device (`State`), which is
//! how a board that's missing here is told apart: deleted here (→ delete on the server) or new
//! on the server (→ fetch it).

pub mod preview;

use recolo_core::{write_atomic, Board, Store};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub type Result<T> = std::result::Result<T, String>;

/// Biggest board or picture we read from the server.
const MAX_BODY: u64 = 64 * 1024 * 1024;

/// A recolo-server and this device's token for it.
pub struct Remote {
    base: String,
    auth: String,
    agent: ureq::Agent,
}

/// What `/api/changes` answered.
#[derive(Debug, Default)]
pub struct Changes {
    pub seq: u64,
    pub events: Vec<Value>,
    /// The server restarted or we were away too long: sync everything.
    pub reset: bool,
}

/// The server's answer to a board sent for syncing.
pub enum Synced {
    Merged(Board),
    /// Deleted on the server (at this time) after our last change.
    Deleted(u64),
}

#[derive(Deserialize)]
struct ServerBoard {
    id: String,
    updated: u64,
}

#[derive(Deserialize)]
struct ServerList {
    boards: Vec<ServerBoard>,
    #[serde(default)]
    deleted: BTreeMap<String, u64>,
}

/// Turns what someone typed ("recolo.example.com", "https://…/") into a base URL.
pub fn normalize_url(url: &str) -> Result<String> {
    let url = url.trim().trim_end_matches('/');
    if url.is_empty() {
        return Err("enter the server's address".into());
    }
    let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("the address must start with https:// (or http:// at home)".into());
    }
    if url[url.find("://").unwrap() + 3..].is_empty() || url.contains(char::is_whitespace) {
        return Err("that doesn't look like an address".into());
    }
    Ok(url)
}

fn net(e: ureq::Error) -> String {
    match e {
        ureq::Error::Timeout(_) => "the server didn't answer in time".into(),
        ureq::Error::HostNotFound => "server not found (check the address, or you're offline)".into(),
        ureq::Error::ConnectionFailed => "can't connect to the server (offline, or it's down)".into(),
        ureq::Error::Io(e) => format!("connection problem: {e}"),
        e => format!("connection problem: {e}"),
    }
}

impl Remote {
    pub fn new(url: &str, token: &str) -> Result<Remote> {
        let token = token.trim();
        if token.is_empty() {
            return Err("enter this device's token (make one on the server: recolo-server token add <name>)".into());
        }
        // No limit on a whole request: a big photo over mobile data can take minutes. Instead give
        // up when connecting takes too long or the connection goes silent.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_resolve(Some(Duration::from_secs(20)))
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_per_read(Some(Duration::from_secs(60)))
            .timeout_per_write(Some(Duration::from_secs(60)))
            .timeout_recv_response(Some(Duration::from_secs(90)))
            .user_agent(concat!("recolo/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Ok(Remote { base: normalize_url(url)?, auth: format!("Bearer {token}"), agent })
    }

    pub fn url(&self) -> &str {
        &self.base
    }

    fn answer(resp: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<(u16, Vec<u8>)> {
        let mut resp = resp.map_err(net)?;
        let code = resp.status().as_u16();
        let body = resp.body_mut().with_config().limit(MAX_BODY).read_to_vec().map_err(net)?;
        if code == 401 {
            return Err("the server doesn't accept this device's token (removed, or mistyped)".into());
        }
        Ok((code, body))
    }

    fn fail(what: &str, code: u16, body: &[u8]) -> String {
        let msg = serde_json::from_slice::<Value>(body).ok().and_then(|v| v["error"].as_str().map(String::from));
        match msg {
            Some(m) => format!("{what}: {m} ({code})"),
            None if code == 502 || code == 503 || code == 504 => format!("{what}: the server is unreachable behind its proxy ({code})"),
            None => format!("{what}: the server answered {code}"),
        }
    }

    fn get(&self, path: &str) -> Result<(u16, Vec<u8>)> {
        Self::answer(self.agent.get(format!("{}{path}", self.base)).header("Authorization", &self.auth).call())
    }

    fn send(&self, method: &str, path: &str, body: &[u8], ctype: &str) -> Result<(u16, Vec<u8>)> {
        let url = format!("{}{path}", self.base);
        let r = match method {
            "POST" => self.agent.post(url).header("Authorization", &self.auth).header("Content-Type", ctype).send(body),
            "PUT" => self.agent.put(url).header("Authorization", &self.auth).header("Content-Type", ctype).send(body),
            _ => self.agent.delete(url).header("Authorization", &self.auth).call(),
        };
        Self::answer(r)
    }

    fn json<T: serde::de::DeserializeOwned>(what: &str, body: &[u8]) -> Result<T> {
        serde_json::from_slice(body).map_err(|e| format!("{what}: unexpected answer from the server ({e})"))
    }

    /// Checks that this is a recolo-server and that it accepts the token. Returns the device name.
    pub fn check(&self) -> Result<String> {
        let (code, body) = self.get("/api/ping")?;
        let v: Value = serde_json::from_slice(&body).map_err(|_| format!("{} isn't a Recolo server (answered {code})", self.base))?;
        if v["app"] != "recolo-server" && v["app"] != "pinboard-server" {
            return Err(format!("{} isn't a Recolo server", self.base));
        }
        if v["login"] != true {
            return Err("the server doesn't accept this device's token (removed, or mistyped)".into());
        }
        Ok(v["device"].as_str().unwrap_or("this device").to_string())
    }

    /// Looking after the server (Settings → Server): what there is to see, or (`action`) a change.
    pub fn admin(&self, action: Option<&str>, args: &Value) -> Result<Value> {
        let (code, body) = match action {
            None => self.get("/api/admin")?,
            Some(a) if a.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') => {
                self.send("POST", &format!("/api/admin/{a}"), args.to_string().as_bytes(), "application/json")?
            }
            Some(_) => return Err("unknown action".into()),
        };
        match code {
            200 => Self::json("the server's settings", &body),
            404 if action.is_none() => Err("Your server is older than this app and can't be set up from here yet. Update it first.".into()),
            _ => Err(serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or_else(|| Self::fail("the server's settings", code, &body))),
        }
    }

    fn boards(&self) -> Result<ServerList> {
        let (code, body) = self.get("/api/boards")?;
        if code != 200 {
            return Err(Self::fail("listing boards", code, &body));
        }
        Self::json("listing boards", &body)
    }

    /// A board from the server (`None` if it's gone).
    pub fn board(&self, id: &str) -> Result<Option<Board>> {
        let (code, body) = self.get(&format!("/api/boards/{}", enc(id)))?;
        match code {
            200 => Self::json("fetching a board", &body).map(Some),
            404 | 410 => Ok(None),
            _ => Err(Self::fail("fetching a board", code, &body)),
        }
    }

    pub fn sync(&self, board: &Board) -> Result<Synced> {
        let bytes = serde_json::to_vec(board).map_err(|e| e.to_string())?;
        let (code, body) = self.send("POST", &format!("/api/boards/{}/sync", enc(&board.id)), &bytes, "application/json")?;
        match code {
            200 => Self::json("syncing a board", &body).map(Synced::Merged),
            410 => Ok(Synced::Deleted(serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["deleted"].as_u64()).unwrap_or(0))),
            _ => Err(Self::fail(&format!("syncing '{}'", board.name), code, &body)),
        }
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let (code, body) = self.send("DELETE", &format!("/api/boards/{}", enc(id)), b"", "")?;
        match code {
            200 | 404 => Ok(()),
            _ => Err(Self::fail("deleting a board", code, &body)),
        }
    }

    fn assets(&self, id: &str) -> Result<BTreeSet<String>> {
        let (code, body) = self.get(&format!("/api/boards/{}/assets", enc(id)))?;
        match code {
            200 => Ok(Self::json::<Value>("listing pictures", &body)?["files"]
                .as_array()
                .map(|a| a.iter().filter_map(|f| f.as_str().map(String::from)).collect())
                .unwrap_or_default()),
            404 => Ok(BTreeSet::new()),
            _ => Err(Self::fail("listing pictures", code, &body)),
        }
    }

    /// Fetches a file into `path`, piece by piece; what an interrupted round left is continued.
    fn get_asset(&self, id: &str, file: &str, path: &Path, until: Instant) -> Result<Moved> {
        let dir = path.parent().ok_or("no folder")?;
        let part = dir.join(format!(".part-{file}"));
        let io = |e: std::io::Error| format!("{file}: {e}");
        fs::create_dir_all(dir).map_err(io)?;
        loop {
            let have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            let resp = self
                .agent
                .get(format!("{}/api/boards/{}/assets/{}", self.base, enc(id), enc(file)))
                .header("Authorization", &self.auth)
                .header("Range", format!("bytes={have}-{}", have + PART - 1))
                .call()
                .map_err(net)?;
            let code = resp.status().as_u16();
            // "bytes 0-99/1234": how big the whole file is. An older server sends all of it (200).
            let total = resp.headers().get("content-range").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit('/').next()?.parse::<u64>().ok());
            match code {
                200 | 206 => {
                    let mut f = fs::OpenOptions::new().create(true).write(true).append(code == 206).truncate(code == 200).open(&part).map_err(io)?;
                    let start = if code == 206 { have } else { 0 };
                    if let Err(e) = std::io::copy(&mut resp.into_body().into_reader(), &mut f) {
                        // Whatever arrived is good; go on from there next time.
                        return Err(format!("downloading {file}: {e}"));
                    }
                    let now = f.metadata().map_err(io)?.len();
                    if code == 206 && total.is_some_and(|t| now < t) {
                        if now == start {
                            return Err(format!("downloading {file}: nothing arrived"));
                        }
                        if Instant::now() >= until {
                            return Ok(Moved::Partly);
                        }
                        continue;
                    }
                }
                // Asked for more than there is: all here already, or leftovers of something else.
                416 => {}
                404 => return Ok(Moved::NotThere),
                _ => {
                    let (code, body) = Self::answer(Ok(resp))?;
                    return Err(Self::fail(&format!("downloading {file}"), code, &body));
                }
            }
            if recolo_core::name_fingerprint(file).is_some_and(|fp| recolo_core::fingerprint_file(&part).map(|h| h != fp).unwrap_or(true)) {
                let _ = fs::remove_file(&part);
                return Err(format!("downloading {file}: it arrived damaged; trying again"));
            }
            fs::rename(&part, path).map_err(io)?;
            return Ok(Moved::Done);
        }
    }

    /// Sends a file; big ones in parts, continuing what the server has already.
    fn put_asset(&self, id: &str, file: &str, path: &Path, until: Instant) -> Result<Moved> {
        let io = |e: std::io::Error| format!("{file}: {e}");
        let url = format!("/api/boards/{}/assets/{}", enc(id), enc(file));
        let total = fs::metadata(path).map_err(io)?.len();
        let whole = || -> Result<Moved> {
            let (code, body) = self.send("PUT", &url, &fs::read(path).map_err(io)?, "application/octet-stream")?;
            if code != 200 && code != 201 {
                return Err(Self::fail(&format!("uploading {file}"), code, &body));
            }
            Ok(Moved::Done)
        };
        if total <= PART {
            return whole();
        }
        let (code, body) = self.get(&format!("{url}/part"))?;
        if code != 200 {
            return whole(); // an older server
        }
        let v: Value = Self::json("asking about an upload", &body)?;
        if v["max"].as_u64().is_some_and(|m| total > m) {
            return Err(format!("{file} is too large for the server ({} MB; it takes up to {} MB, RECOLO_MAX_FILE_MB)", total >> 20, v["max"].as_u64().unwrap_or(0) >> 20));
        }
        let mut have = v["have"].as_u64().filter(|h| *h < total).unwrap_or(0);
        let mut f = fs::File::open(path).map_err(io)?;
        loop {
            f.seek(SeekFrom::Start(have)).map_err(io)?;
            let mut buf = Vec::with_capacity(PART.min(total - have) as usize);
            (&mut f).take(PART).read_to_end(&mut buf).map_err(io)?;
            let r = self
                .agent
                .put(format!("{}{url}", self.base))
                .header("Authorization", &self.auth)
                .header("Content-Type", "application/octet-stream")
                .header("x-offset", have.to_string())
                .header("x-total", total.to_string())
                .send(&buf[..]);
            let (code, body) = Self::answer(r)?;
            match code {
                200 | 201 => return Ok(Moved::Done),
                202 => have += buf.len() as u64,
                _ => return Err(Self::fail(&format!("uploading {file}"), code, &body)),
            }
            if Instant::now() >= until {
                return Ok(Moved::Partly);
            }
        }
    }

    /// Waits for changes on the server (up to ~25 s). `None` asks for the current number only.
    pub fn changes(&self, since: Option<u64>) -> Result<Changes> {
        let path = match since {
            Some(n) => format!("/api/changes?since={n}"),
            None => "/api/changes".into(),
        };
        let r = self
            .agent
            .get(format!("{}{path}", self.base))
            .header("Authorization", &self.auth)
            .config()
            .timeout_global(Some(Duration::from_secs(45)))
            .build()
            .call();
        let (code, body) = Self::answer(r)?;
        if code != 200 {
            return Err(Self::fail("waiting for changes", code, &body));
        }
        let v: Value = Self::json("waiting for changes", &body)?;
        Ok(Changes {
            seq: v["seq"].as_u64().unwrap_or(0),
            events: v["events"].as_array().cloned().unwrap_or_default(),
            reset: v["reset"] == true,
        })
    }
}

/// Files bigger than this travel in parts of this size (proxies cap a request, Cloudflare at 100 MB).
const PART: u64 = if cfg!(test) { 64 << 10 } else { 32 << 20 };
/// How long one round moves files before it lets other changes through (see `Report::more`).
const FILES_FOR: Duration = Duration::from_secs(20);

/// How moving one file went.
#[derive(PartialEq, Debug)]
enum Moved {
    Done,
    /// Time's up; the next round goes on where this one stopped.
    Partly,
    NotThere,
}

/// Percent-encodes a path segment (board ids and picture names are mostly safe already).
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// What this device last saw in sync, per board.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Known {
    /// The local board's `rev` right after the last sync.
    pub local_rev: u64,
    /// The server's `updated` for the board at the last sync.
    pub server_updated: u64,
}

/// This device's sync memory. It belongs to one server and one data folder; if either changes,
/// it starts over (which only means one full merge round, nothing is lost).
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct State {
    pub server: String,
    pub root: PathBuf,
    #[serde(default)]
    pub boards: BTreeMap<String, Known>,
    /// When the last round finished without problems (ms).
    #[serde(default)]
    pub last_ok: u64,
}

impl State {
    pub fn load(file: &Path, server: &str, root: &Path) -> State {
        let s: Option<State> = fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok());
        match s {
            Some(s) if s.server == server && s.root == root => s,
            _ => State { server: server.into(), root: root.into(), ..Default::default() },
        }
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(file, &bytes).map_err(|e| e.to_string())
    }
}

/// What a round did.
#[derive(Debug, Default, Serialize, Clone)]
pub struct Report {
    /// Boards whose local copy changed (the window should redraw them).
    pub changed: Vec<String>,
    /// Boards appeared or disappeared here.
    pub list_changed: bool,
    pub sent: usize,
    pub received: usize,
    pub deleted_here: usize,
    pub deleted_there: usize,
    pub pictures_up: usize,
    pub pictures_down: usize,
    /// Big files are still on their way: start the next round right away.
    pub more: bool,
    /// Things that didn't work this round (they're tried again next round).
    pub problems: Vec<String>,
    /// Pictures a board uses that no device has sent to the server yet (not a problem here).
    pub waiting: Vec<String>,
    /// When this round stops moving files.
    #[serde(skip)]
    until: Option<Instant>,
}

/// One sync round between `store` and the server. Network errors that stop the whole round
/// (offline, wrong token) are the `Err`; problems with single boards or pictures go into the
/// report and are retried next round.
pub fn sync_all(store: &Store, remote: &Remote, state: &mut State) -> Result<Report> {
    let mut report = Report { until: Some(Instant::now() + FILES_FOR), ..Default::default() };
    let server = remote.boards()?;
    let on_server: BTreeMap<&str, u64> = server.boards.iter().map(|b| (b.id.as_str(), b.updated)).collect();
    let local = store.list().map_err(|e| e.to_string())?;
    let here: BTreeSet<String> = local.iter().map(|b| b.id.clone()).collect();

    for summary in &local {
        let id = summary.id.as_str();
        let board = match store.load(id) {
            Ok(b) => b,
            Err(e) => {
                report.problems.push(format!("{id}: {e}"));
                continue;
            }
        };
        // Deleted on another device after our last change: delete it here too (to the trash).
        if let Some(&t) = server.deleted.get(id) {
            if t >= board.updated {
                delete_here(store, id, state, &mut report);
                continue;
            }
        }
        let known = state.boards.get(id).copied();
        let there = on_server.get(id).copied();
        if let (Some(k), Some(u)) = (known, there) {
            if k.local_rev == board.rev && k.server_updated == u {
                continue; // nothing changed on either side
            }
        }
        if let Err(e) = sync_board(store, remote, state, &mut report, board) {
            report.problems.push(e);
        }
    }

    for sb in &server.boards {
        if here.contains(&sb.id) {
            continue;
        }
        if state.boards.contains_key(&sb.id) {
            // We had it and it's gone here: deleted on this device.
            match remote.delete(&sb.id) {
                Ok(()) => {
                    state.boards.remove(&sb.id);
                    report.deleted_there += 1;
                }
                Err(e) => report.problems.push(e),
            }
            continue;
        }
        // New on the server: fetch it.
        match remote.board(&sb.id) {
            Ok(Some(b)) => match store.sync_in_changed(&b) {
                Ok((stored, _)) => {
                    report.received += 1;
                    report.list_changed = true;
                    report.changed.push(stored.id.clone());
                    let ok = sync_pictures(store, remote, &stored, &mut report);
                    state.boards.insert(stored.id.clone(), Known { local_rev: if ok { stored.rev } else { 0 }, server_updated: b.updated });
                }
                Err(e) => report.problems.push(format!("{}: {e}", sb.id)),
            },
            Ok(None) => {}
            Err(e) => report.problems.push(e),
        }
    }
    // Forget boards that are gone on both sides.
    state.boards.retain(|id, _| here.contains(id) || on_server.contains_key(id.as_str()));
    if report.problems.is_empty() {
        state.last_ok = recolo_core::now_ms();
    }
    Ok(report)
}

fn delete_here(store: &Store, id: &str, state: &mut State, report: &mut Report) {
    match store.delete(id) {
        Ok(()) => {
            state.boards.remove(id);
            report.deleted_here += 1;
            report.list_changed = true;
        }
        Err(e) => report.problems.push(format!("{id}: {e}")),
    }
}

fn sync_board(store: &Store, remote: &Remote, state: &mut State, report: &mut Report, board: Board) -> Result<()> {
    let id = board.id.clone();
    match remote.sync(&board)? {
        Synced::Deleted(t) => {
            if t >= board.updated {
                delete_here(store, &id, state, report);
            }
            Ok(())
        }
        Synced::Merged(merged) => {
            report.sent += 1;
            let (stored, changed) = store.sync_in_changed(&merged).map_err(|e| format!("{id}: {e}"))?;
            if changed {
                report.received += 1;
                report.changed.push(id.clone());
            }
            let ok = sync_pictures(store, remote, &stored, report);
            // `stored.rev` differs from what the server has if we merged in something new here; the
            // next round sends it. Pictures that failed: try again next round (rev 0 never matches).
            state.boards.insert(id, Known { local_rev: if ok { stored.rev } else { 0 }, server_updated: merged.updated });
            Ok(())
        }
    }
}

/// Uploads pictures the board uses that the server lacks, downloads the ones missing here.
/// Returns false if something failed (it's tried again next round).
fn sync_pictures(store: &Store, remote: &Remote, board: &Board, report: &mut Report) -> bool {
    let used: BTreeSet<&str> = board.pins.iter().filter_map(|p| p.asset.as_deref()).filter(|a| safe_name(a)).collect();
    if used.is_empty() {
        return true;
    }
    let dir = store.assets_dir(&board.id);
    let there = match remote.assets(&board.id) {
        Ok(t) => t,
        Err(e) => {
            report.problems.push(e);
            return false;
        }
    };
    let mut ok = true;
    let until = report.until.unwrap_or_else(|| Instant::now() + FILES_FOR);
    for name in used {
        let path = dir.join(name);
        let here = path.exists();
        let result = if here && !there.contains(name) {
            if Instant::now() >= until {
                report.more = true;
                ok = false;
                continue;
            }
            match remote.put_asset(&board.id, name, &path, until) {
                Ok(Moved::Done) => {
                    report.pictures_up += 1;
                    Ok(())
                }
                Ok(_) => {
                    report.more = true;
                    ok = false;
                    Ok(())
                }
                Err(e) => Err(e),
            }
        } else if !here && there.contains(name) {
            if Instant::now() >= until {
                report.more = true;
                ok = false;
                continue;
            }
            match remote.get_asset(&board.id, name, &path, until) {
                Ok(Moved::Done) => {
                    report.pictures_down += 1;
                    Ok(())
                }
                Ok(Moved::Partly) => {
                    report.more = true;
                    ok = false;
                    Ok(())
                }
                Ok(Moved::NotThere) => {
                    report.waiting.push(name.to_string());
                    ok = false;
                    Ok(())
                }
                Err(e) => Err(e),
            }
        } else {
            if !here {
                // Neither here nor on the server yet: the device that added it sends it (and the
                // server tells us). Not this device's problem; look again next round.
                report.waiting.push(name.to_string());
                ok = false;
            }
            Ok(())
        };
        if let Err(e) = result {
            report.problems.push(e);
            ok = false;
        }
    }
    ok
}

fn safe_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\'])
}

#[cfg(test)]
mod tests;
