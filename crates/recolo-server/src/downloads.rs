//! The apps to download, from your own server: the server mirrors the files of a GitHub release
//! (by default the newest real release of LuminoOwO/recolo) into `<data>/.server/downloads`
//! and serves them at /downloads/. Devices at home then download over the LAN, independent of
//! how fast GitHub is.
//!
//! Settings (environment): RECOLO_DOWNLOADS=off to switch it off, RECOLO_RELEASES_REPO
//! (owner/name), RECOLO_RELEASES_TAG (default `latest`: the newest release; or a tag such as `dev`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(30 * 60);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct File {
    pub name: String,
    pub size: u64,
    /// GitHub's `updated_at` of the asset: a different value means a new build.
    pub updated: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Mirror {
    pub repo: String,
    pub tag: String,
    #[serde(default)]
    pub title: String,
    /// The release's version (0.25.1), if it's the newest release that's mirrored.
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub commit: String,
    #[serde(default)]
    pub files: Vec<File>,
    /// Last check (ms) and what went wrong, if anything.
    #[serde(default)]
    pub checked: u64,
    #[serde(default)]
    pub error: String,
}

pub struct Downloads {
    pub dir: PathBuf,
    api: String,
    repo: String,
    tag: String,
    agent: ureq::Agent,
    pub state: Mutex<Mirror>,
    busy: Mutex<()>,
}

/// A file name that's safe to serve (what GitHub allows for assets, no paths).
pub fn safe_name(n: &str) -> bool {
    !n.is_empty() && !n.starts_with('.') && n.len() < 200 && n.chars().all(|c| c.is_ascii_alphanumeric() || "._-+".contains(c))
}

impl Downloads {
    /// None when switched off (RECOLO_DOWNLOADS=off).
    pub fn from_env(data: &Path) -> Option<Arc<Downloads>> {
        if recolo_core::env("DOWNLOADS").is_some_and(|v| ["off", "0", "false", "no"].contains(&v.trim().to_lowercase().as_str())) {
            return None;
        }
        let repo = recolo_core::env("RELEASES_REPO").filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "LuminoOwO/recolo".into());
        let tag = recolo_core::env("RELEASES_TAG").filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "latest".into());
        let api = recolo_core::env("RELEASES_API").filter(|r| !r.trim().is_empty()).unwrap_or_else(|| "https://api.github.com".into());
        Some(Arc::new(Downloads::new(data, &api, repo.trim(), tag.trim())))
    }

    pub fn new(data: &Path, api: &str, repo: &str, tag: &str) -> Downloads {
        let dir = data.join(".server").join("downloads");
        let mut state: Mirror = fs::read(dir.join("mirror.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        state.repo = repo.into();
        state.tag = tag.into();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_per_read(Some(Duration::from_secs(60)))
            .user_agent(concat!("recolo-server/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Downloads { dir, api: api.trim_end_matches('/').into(), repo: repo.into(), tag: tag.into(), agent, state: Mutex::new(state), busy: Mutex::new(()) }
    }

    /// Checks for new builds now and then every 30 minutes, in the background.
    pub fn start(self: &Arc<Self>) {
        let d = self.clone();
        std::thread::spawn(move || loop {
            match d.check() {
                Ok(n) if n > 0 => eprintln!("downloads: {n} new file(s) from {} ({})", d.repo, d.tag),
                Ok(_) => {}
                Err(e) => eprintln!("downloads: {e}"),
            }
            std::thread::sleep(EVERY);
        });
    }

    fn save(&self, m: &Mirror) {
        if let Ok(b) = serde_json::to_vec_pretty(m) {
            let _ = recolo_core::write_atomic(&self.dir.join("mirror.json"), &b);
        }
    }

    /// One check: mirror what's new in the release, drop what's gone. Returns how many files
    /// were fetched.
    pub fn check(&self) -> Result<usize, String> {
        // One at a time: the regular check and one asked for from the settings.
        let Ok(_busy) = self.busy.try_lock() else { return Ok(0) };
        let result = self.check_inner();
        let mut m = self.state.lock().unwrap();
        m.checked = recolo_core::now_ms();
        m.error = result.as_ref().err().cloned().unwrap_or_default();
        let copy = m.clone();
        drop(m);
        self.save(&copy);
        result
    }

    fn check_inner(&self) -> Result<usize, String> {
        // "latest": the newest real release (GitHub leaves pre-releases out); else a release by its tag.
        let url = if self.tag == "latest" {
            format!("{}/repos/{}/releases/latest", self.api, self.repo)
        } else {
            format!("{}/repos/{}/releases/tags/{}", self.api, self.repo, self.tag)
        };
        let mut r = self.agent.get(&url).header("Accept", "application/vnd.github+json").call().map_err(|e| format!("can't reach GitHub: {e}"))?;
        let code = r.status().as_u16();
        let body = r.body_mut().with_config().limit(4 << 20).read_to_vec().map_err(|e| e.to_string())?;
        if code != 200 {
            return Err(format!("GitHub answered {code} for release '{}' of {}", self.tag, self.repo));
        }
        let rel: Value = serde_json::from_slice(&body).map_err(|e| format!("unexpected answer from GitHub: {e}"))?;
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let mut fetched = 0;
        let mut files = Vec::new();
        // Small files first: the phone app is ready long before a big desktop package.
        let mut assets = rel["assets"].as_array().cloned().unwrap_or_default();
        assets.sort_by_key(|a| a["size"].as_u64().unwrap_or(u64::MAX));
        for a in assets {
            let (Some(name), Some(size), Some(link)) = (a["name"].as_str(), a["size"].as_u64(), a["browser_download_url"].as_str()) else { continue };
            if !safe_name(name) {
                continue;
            }
            let f = File { name: name.into(), size, updated: a["updated_at"].as_str().unwrap_or("").into() };
            let have = self.state.lock().unwrap().files.contains(&f) && fs::metadata(self.dir.join(name)).is_ok_and(|m| m.len() == size);
            if !have {
                self.fetch(link, name, size)?;
                fetched += 1;
            }
            files.push(f);
            // Show each file as soon as it's there (big files take a while).
            let mut m = self.state.lock().unwrap();
            m.files.retain(|x| x.name != name);
            m.files.push(files.last().unwrap().clone());
        }
        // Files no longer in the release go away.
        if let Ok(dir) = fs::read_dir(&self.dir) {
            for e in dir.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n != "mirror.json" && !files.iter().any(|f| f.name == n) {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
        let mut m = self.state.lock().unwrap();
        m.files = files;
        m.title = rel["name"].as_str().unwrap_or("").into();
        let v = rel["tag_name"].as_str().unwrap_or("").trim_start_matches('v');
        m.version = if self.tag == "latest" && v.starts_with(|c: char| c.is_ascii_digit()) { v.into() } else { String::new() };
        m.commit = rel["target_commitish"].as_str().unwrap_or("").chars().take(12).collect();
        Ok(fetched)
    }

    /// Downloads one file to a temporary name, checks its size, then puts it in place.
    fn fetch(&self, link: &str, name: &str, size: u64) -> Result<(), String> {
        let tmp = self.dir.join(format!(".{name}.part"));
        let mut r = self.agent.get(link).call().map_err(|e| format!("{name}: {e}"))?;
        if r.status().as_u16() != 200 {
            return Err(format!("{name}: GitHub answered {}", r.status().as_u16()));
        }
        let mut out = fs::File::create(&tmp).map_err(|e| format!("{name}: {e}"))?;
        let mut reader = r.body_mut().with_config().limit(4 << 30).reader();
        let mut buf = vec![0u8; 1 << 16];
        let mut got = 0u64;
        loop {
            let n = reader.read(&mut buf).map_err(|e| {
                let _ = fs::remove_file(&tmp);
                format!("{name}: {e}")
            })?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| format!("{name}: {e}"))?;
            got += n as u64;
        }
        out.sync_all().map_err(|e| e.to_string())?;
        if got != size {
            let _ = fs::remove_file(&tmp);
            return Err(format!("{name}: got {got} of {size} bytes"));
        }
        fs::rename(&tmp, self.dir.join(name)).map_err(|e| format!("{name}: {e}"))
    }

    /// The files ready to download (name, size).
    pub fn ready(&self) -> Vec<File> {
        let m = self.state.lock().unwrap();
        m.files.iter().filter(|f| fs::metadata(self.dir.join(&f.name)).is_ok_and(|x| x.len() == f.size)).cloned().collect()
    }
}

/// What kind of file, for the page and the Content-Type.
pub fn describe(name: &str) -> (&'static str, &'static str) {
    let n = name.to_lowercase();
    if n.ends_with(".deb") {
        ("Linux (Debian, Ubuntu, Mint): sudo apt install ./recolo_…_amd64.deb", "application/vnd.debian.binary-package")
    } else if n.ends_with(".apk") {
        ("Android", "application/vnd.android.package-archive")
    } else if n.ends_with(".rpm") {
        ("Linux (Fedora, openSUSE)", "application/x-rpm")
    } else if n.ends_with(".exe") || n.ends_with(".msi") {
        ("Windows", "application/octet-stream")
    } else if n.ends_with(".tar.xz") || n.ends_with(".tar.gz") || n.ends_with(".tgz") {
        ("Linux, any distribution (unpack, run install.sh)", "application/gzip")
    } else if n.ends_with(".zip") {
        ("Archive", "application/zip")
    } else {
        ("", "application/octet-stream")
    }
}
