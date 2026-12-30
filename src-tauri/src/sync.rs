//! Keeps the boards in sync with a recolo-server (Settings → Sync).
//!
//! A worker thread runs sync rounds (`recolo_sync::sync_all`): at start, a few seconds after a
//! board file changes here (the app, `recolo`, an AI assistant), when the server says something
//! changed (long poll), every few minutes anyway, and again with a growing pause while offline.
//! The address and token are per device (`sync.json` in the app's config folder, only readable
//! by the user); so is what was in sync last time (`sync-state.json`).

use recolo_core::Store;
use recolo_sync::{Remote, Report, State};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Deserialize, Default, Clone)]
struct Config {
    server: String,
    token: String,
}

/// What the Settings window shows.
#[derive(Serialize, Clone, Default)]
pub struct Status {
    /// "off" (not set up), "syncing", "ok", "offline", "error".
    pub state: String,
    pub server: String,
    pub device: String,
    pub message: String,
    /// Last round without problems (ms since 1970), 0 = never.
    pub last_ok: u64,
    pub last: Option<Report>,
}

struct Inner {
    app: AppHandle,
    store: Store,
    config_file: PathBuf,
    state_file: PathBuf,
    config: Mutex<Option<Config>>,
    status: Mutex<Status>,
    kick: Sender<()>,
    /// Bumped when the server or token changes, so the change listener starts over.
    generation: AtomicU64,
    /// Fingerprint of the board files after our last round (to spot changes made since).
    files_seen: AtomicU64,
    /// How many rounds have ended (for `now_and_wait`).
    rounds: AtomicU64,
}

#[derive(Clone)]
pub struct Sync(Arc<Inner>);

const EVERY: Duration = Duration::from_secs(300);

/// Only one round at a time in this process: the widgets sync too (`once`).
static ROUND: Mutex<()> = Mutex::new(());

/// The app's sync, once the app runs in this process.
#[cfg(target_os = "android")]
static RUNNING: std::sync::OnceLock<Sync> = std::sync::OnceLock::new();

/// A pin was changed by a widget: the open page shows it.
#[cfg(target_os = "android")]
pub fn changed(board: &str) {
    if let Some(s) = RUNNING.get() {
        let _ = s.0.app.emit("board-changed", board);
    }
}

/// Syncs for the homescreen widgets and waits until it's done (a minute at most): through the app if
/// it runs, else one round of our own.
#[cfg(target_os = "android")]
pub fn once(root: &Path, config_dir: &Path) -> Result<(), String> {
    if let Some(s) = RUNNING.get() {
        let before = s.0.rounds.load(Ordering::Relaxed);
        s.now();
        for _ in 0..300 {
            std::thread::sleep(Duration::from_millis(200));
            if s.0.rounds.load(Ordering::Relaxed) != before {
                break;
            }
        }
        let st = s.status();
        return if st.state == "offline" { Err(st.message) } else { Ok(()) };
    }
    let Ok(bytes) = fs::read(config_dir.join("sync.json")) else { return Ok(()) };
    let c: Config = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let remote = Remote::new(&c.server, &c.token)?;
    let store = Store::open(root).map_err(|e| e.to_string())?;
    let file = config_dir.join("sync-state.json");
    let _one = ROUND.lock().unwrap_or_else(|p| p.into_inner());
    // A round takes a limited number of pictures along.
    for _ in 0..20 {
        let mut state = State::load(&file, remote.url(), root);
        let result = recolo_sync::sync_all(&store, &remote, &mut state);
        let _ = state.save(&file);
        if !result?.more {
            break;
        }
    }
    Ok(())
}

impl Sync {
    pub fn start(app: AppHandle, root: &Path, config_dir: &Path) -> Sync {
        let (tx, rx) = channel::<()>();
        let config_file = config_dir.join("sync.json");
        let config: Option<Config> = fs::read(&config_file).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let status = Status { state: if config.is_some() { "syncing" } else { "off" }.into(), server: config.as_ref().map(|c| c.server.clone()).unwrap_or_default(), ..Default::default() };
        let inner = Arc::new(Inner {
            app,
            store: Store::open(root).expect("data folder"),
            config_file,
            state_file: config_dir.join("sync-state.json"),
            config: Mutex::new(config),
            status: Mutex::new(status),
            kick: tx,
            generation: AtomicU64::new(0),
            files_seen: AtomicU64::new(0),
            rounds: AtomicU64::new(0),
        });
        let s = Sync(inner);
        #[cfg(target_os = "android")]
        let _ = RUNNING.set(s.clone());

        // The worker: one round at a time.
        let w = s.clone();
        std::thread::spawn(move || {
            let mut pause = EVERY;
            while !matches!(rx.recv_timeout(pause), Err(RecvTimeoutError::Disconnected)) {
                // Several kicks at once (a burst of edits): one round.
                std::thread::sleep(Duration::from_millis(300));
                while rx.try_recv().is_ok() {}
                pause = w.round(pause);
                w.0.rounds.fetch_add(1, Ordering::Relaxed);
            }
        });

        // Local changes: the board files' times, looked at every few seconds (works on phones too,
        // and for changes made by `recolo` or an AI assistant while the app runs).
        let l = s.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(3));
            if l.0.config.lock().unwrap().is_none() {
                continue;
            }
            let now = files_fingerprint(l.0.store.root());
            if now != l.0.files_seen.load(Ordering::Relaxed) {
                l.0.files_seen.store(now, Ordering::Relaxed);
                let _ = l.0.kick.send(());
            }
        });

        // Changes on the server: long poll.
        let r = s.clone();
        std::thread::spawn(move || r.listen());

        let _ = s.0.kick.send(());
        s
    }

    fn remote(&self) -> Option<Remote> {
        let c = self.0.config.lock().unwrap().clone()?;
        Remote::new(&c.server, &c.token).ok()
    }

    fn set_status(&self, f: impl FnOnce(&mut Status)) {
        let st = {
            let mut st = self.0.status.lock().unwrap();
            f(&mut st);
            st.clone()
        };
        let _ = self.0.app.emit("sync-status", st);
    }

    /// One sync round; returns how long to wait before the next one at the latest.
    fn round(&self, pause: Duration) -> Duration {
        let Some(remote) = self.remote() else {
            return EVERY;
        };
        let server = remote.url().to_string();
        self.set_status(|s| s.state = "syncing".into());
        let one = ROUND.lock().unwrap_or_else(|p| p.into_inner());
        let mut state = State::load(&self.0.state_file, &server, self.0.store.root());
        let result = recolo_sync::sync_all(&self.0.store, &remote, &mut state);
        // Settings changed while the round ran: don't keep its results.
        if self.remote().map(|r| r.url().to_string()) != Some(server) {
            return Duration::from_secs(1);
        }
        let _ = state.save(&self.0.state_file);
        drop(one);
        self.0.files_seen.store(files_fingerprint(self.0.store.root()), Ordering::Relaxed);
        match result {
            Ok(report) => {
                for id in &report.changed {
                    let _ = self.0.app.emit("board-changed", id);
                }
                if report.list_changed {
                    let _ = self.0.app.emit("boards-changed", ());
                }
                let problems = report.problems.clone();
                let more = report.more;
                self.set_status(|s| {
                    s.state = if !problems.is_empty() { "error" } else if more { "syncing" } else { "ok" }.into();
                    s.message = problems.first().cloned().unwrap_or_default();
                    s.last_ok = state.last_ok;
                    s.last = Some(report);
                });
                match (problems.is_empty(), more) {
                    (true, true) => Duration::from_millis(200),
                    (true, false) => EVERY,
                    _ => Duration::from_secs(60),
                }
            }
            Err(e) => {
                let offline = e.contains("connect") || e.contains("not found") || e.contains("in time") || e.contains("unreachable");
                self.set_status(|s| {
                    s.state = if offline { "offline" } else { "error" }.into();
                    s.message = e;
                    s.last_ok = state.last_ok;
                });
                // Try again soon, then less and less often.
                let next = if pause >= EVERY { Duration::from_secs(15) } else { (pause * 2).min(EVERY) };
                next.max(Duration::from_secs(15))
            }
        }
    }

    /// Waits for changes on the server and kicks a round when there are some.
    fn listen(&self) {
        loop {
            let generation = self.0.generation.load(Ordering::Relaxed);
            let Some(remote) = self.remote() else {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            };
            let mut since = None;
            let mut failures = 0u32;
            while self.0.generation.load(Ordering::Relaxed) == generation {
                match remote.changes(since) {
                    Ok(c) => {
                        // Back after being away (offline, server restarted): catch up right away.
                        let back = failures > 0;
                        failures = 0;
                        if back || (since.is_some() && (c.reset || !c.events.is_empty())) {
                            let _ = self.0.kick.send(());
                        }
                        since = Some(c.seq);
                    }
                    Err(_) => {
                        // Offline or the server is away; the worker reports it. Wait a bit, start over.
                        failures += 1;
                        since = None;
                        std::thread::sleep(Duration::from_secs((3 * failures as u64).min(30)));
                    }
                }
            }
        }
    }

    pub fn status(&self) -> Status {
        self.0.status.lock().unwrap().clone()
    }

    /// Checks the address and token with the server, then saves them and syncs.
    pub fn connect(&self, server: &str, token: &str) -> Result<Status, String> {
        let remote = Remote::new(server, token)?;
        let device = remote.check()?;
        let c = Config { server: remote.url().to_string(), token: token.trim().to_string() };
        save_private(&self.0.config_file, &serde_json::to_vec_pretty(&c).map_err(|e| e.to_string())?)?;
        *self.0.config.lock().unwrap() = Some(c.clone());
        self.0.generation.fetch_add(1, Ordering::Relaxed);
        self.set_status(|s| {
            *s = Status { state: "syncing".into(), server: c.server, device, ..Default::default() };
        });
        let _ = self.0.kick.send(());
        Ok(self.status())
    }

    /// Stops syncing on this device (the boards stay here and on the server).
    pub fn disconnect(&self) -> Result<Status, String> {
        *self.0.config.lock().unwrap() = None;
        self.0.generation.fetch_add(1, Ordering::Relaxed);
        for f in [&self.0.config_file, &self.0.state_file] {
            if f.exists() {
                fs::remove_file(f).map_err(|e| format!("{}: {e}", f.display()))?;
            }
        }
        self.set_status(|s| *s = Status { state: "off".into(), ..Default::default() });
        Ok(self.status())
    }

    /// Settings → Server, on the server this device syncs with.
    pub fn admin(&self, action: Option<&str>, args: &serde_json::Value) -> Result<serde_json::Value, String> {
        self.remote().ok_or("connect to your server first")?.admin(action, args)
    }

    pub fn now(&self) {
        let _ = self.0.kick.send(());
    }
}

/// A cheap fingerprint of all board files (names, sizes, change times).
fn files_fingerprint(root: &Path) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut mix = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x100000001b3);
    };
    let Ok(dir) = fs::read_dir(root.join("boards")) else { return 0 };
    let mut entries: Vec<_> = dir.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        for b in e.file_name().to_string_lossy().bytes() {
            mix(b as u64);
        }
        if let Ok(m) = fs::metadata(e.path().join("board.json")) {
            mix(m.len());
            mix(m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_nanos() as u64).unwrap_or(0));
        }
    }
    h
}

/// Writes a file only the user can read (it holds the device token): a private temporary file,
/// then renamed over the old one.
fn save_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let dir = path.parent().ok_or("no folder")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    f.write_all(bytes).and_then(|_| f.sync_all()).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}
