//! Videos the engine can't play (most .mp4 files are H.264/AAC, which the Chromium build lacks)
//! converted to WebM (VP9 + Opus) with the system's ffmpeg, and the cache of those conversions.
//! Off by default; the app's settings (settings.json in the app's config folder) switch it on and
//! set when to convert, where the cache lives, and how long / how much it keeps.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct VideoSettings {
    /// Convert videos the app can't play with ffmpeg.
    pub transcode: bool,
    /// When: "button" (only when the user presses Convert), "play" (when the user plays it),
    /// "background" (as soon as a board shows it).
    pub when: String,
    /// Cache folder; empty means the default (the app's cache folder / video).
    pub cache_dir: String,
    /// Delete conversions that weren't played for this many days; 0 keeps them.
    pub keep_days: u32,
    /// Size limit of the cache in MB (least recently played go first); 0 means no limit.
    pub max_mb: u64,
    /// The ffmpeg program; empty means `ffmpeg` from PATH.
    pub ffmpeg: String,
}

impl Default for VideoSettings {
    fn default() -> Self {
        VideoSettings { transcode: false, when: "button".into(), cache_dir: String::new(), keep_days: 30, max_mb: 2048, ffmpeg: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub video: VideoSettings,
}

#[derive(Serialize)]
pub struct CacheInfo {
    /// ffmpeg's first `-version` line, or None when it can't be run.
    pub ffmpeg: Option<String>,
    pub cache_dir: String,
    pub default_cache_dir: String,
    pub files: usize,
    pub bytes: u64,
}

pub struct Video {
    file: PathBuf,
    default_cache: PathBuf,
    settings: Mutex<Settings>,
    running: Mutex<HashSet<String>>,
}

impl Video {
    pub fn new(config_dir: PathBuf, default_cache: PathBuf) -> Self {
        let file = config_dir.join("settings.json");
        let settings = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Video { file, default_cache, settings: Mutex::new(settings), running: Mutex::new(HashSet::new()) }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    pub fn save(&self, mut s: Settings) -> Result<(), String> {
        if !matches!(s.video.when.as_str(), "button" | "play" | "background") {
            s.video.when = "button".into();
        }
        s.video.cache_dir = s.video.cache_dir.trim().to_string();
        s.video.ffmpeg = s.video.ffmpeg.trim().to_string();
        let bytes = serde_json::to_vec_pretty(&s).map_err(|e| e.to_string())?;
        recolo_core::write_atomic(&self.file, &bytes).map_err(|e| e.to_string())?;
        *self.settings.lock().unwrap() = s;
        self.cleanup();
        Ok(())
    }

    pub fn cache_dir(&self) -> PathBuf {
        let s = self.settings.lock().unwrap();
        if s.video.cache_dir.is_empty() {
            self.default_cache.clone()
        } else {
            expand_home(&s.video.cache_dir)
        }
    }

    fn ffmpeg(&self) -> String {
        let s = self.settings.lock().unwrap();
        if s.video.ffmpeg.is_empty() { "ffmpeg".into() } else { s.video.ffmpeg.clone() }
    }

    pub fn ffmpeg_version(&self) -> Option<String> {
        let out = Command::new(self.ffmpeg()).arg("-hide_banner").arg("-version").stdin(Stdio::null()).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("ffmpeg").to_string())
    }

    /// The converted copy of `src`, if there is one (the key changes when the file does).
    pub fn cached(&self, src: &Path) -> Option<PathBuf> {
        let p = self.cache_dir().join(format!("{}.webm", key(src)?));
        p.is_file().then_some(p)
    }

    /// Marks a conversion as just played (the cache drops the least recently played first).
    pub fn touch(p: &Path) {
        if let Ok(f) = fs::File::options().write(true).open(p) {
            let _ = f.set_modified(SystemTime::now());
        }
    }

    /// Converts `src` to WebM in the cache, calling `progress(0..=1)` along the way.
    pub fn convert(&self, src: &Path, progress: impl Fn(f64)) -> Result<PathBuf, String> {
        if !self.settings.lock().unwrap().video.transcode {
            return Err("Converting videos is switched off in the settings".into());
        }
        let k = key(src).ok_or_else(|| format!("{} can't be read", src.display()))?;
        let dir = self.cache_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
        let out = dir.join(format!("{k}.webm"));
        if out.is_file() {
            Self::touch(&out);
            return Ok(out);
        }
        if !self.running.lock().unwrap().insert(k.clone()) {
            return Err("already converting".into());
        }
        let r = self.run_ffmpeg(src, &dir, &k, &out, &progress);
        self.running.lock().unwrap().remove(&k);
        if r.is_ok() {
            self.cleanup();
        }
        r.map(|_| out)
    }

    fn run_ffmpeg(&self, src: &Path, dir: &Path, k: &str, out: &Path, progress: &dyn Fn(f64)) -> Result<(), String> {
        let tmp = dir.join(format!("{k}.part.webm"));
        let mut child = Command::new(self.ffmpeg())
            .args(["-hide_banner", "-nostdin", "-y", "-i"])
            .arg(src)
            // First video and first audio stream, if there are any; realtime VP9 is fast enough
            // to wait for, Opus for the sound.
            .args(["-map", "0:v:0?", "-map", "0:a:0?", "-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8"])
            .args(["-row-mt", "1", "-b:v", "0", "-crf", "34", "-c:a", "libopus", "-b:a", "96k"])
            .args(["-progress", "pipe:1", "-nostats"])
            .arg(&tmp)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("can't run ffmpeg ({}): {e}", self.ffmpeg()))?;
        // stderr: the input's duration (for the progress) and the last lines (for errors).
        let duration = Arc::new(Mutex::new(0f64));
        let tail = Arc::new(Mutex::new(Vec::<String>::new()));
        let err = child.stderr.take().expect("stderr");
        let (d2, t2) = (duration.clone(), tail.clone());
        let reader = std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                if let Some(rest) = line.trim().strip_prefix("Duration: ") {
                    if let Some(secs) = parse_hms(rest.split(',').next().unwrap_or("")) {
                        *d2.lock().unwrap() = secs;
                    }
                }
                let mut t = t2.lock().unwrap();
                t.push(line);
                if t.len() > 12 {
                    t.remove(0);
                }
            }
        });
        let stdout = child.stdout.take().expect("stdout");
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
                let d = *duration.lock().unwrap();
                if d > 0.0 {
                    progress((us / 1e6 / d).clamp(0.0, 1.0));
                }
            }
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        let _ = reader.join();
        if !status.success() {
            let _ = fs::remove_file(&tmp);
            let t = tail.lock().unwrap();
            let msg = t.iter().rev().find(|l| !l.trim().is_empty()).cloned().unwrap_or_default();
            return Err(format!("ffmpeg couldn't convert it: {msg}"));
        }
        fs::rename(&tmp, out).map_err(|e| e.to_string())?;
        progress(1.0);
        Ok(())
    }

    /// Conversions in the cache: (path, size, last played), oldest first.
    fn entries(&self) -> Vec<(PathBuf, u64, SystemTime)> {
        let mut v: Vec<_> = fs::read_dir(self.cache_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".webm") && !e.file_name().to_string_lossy().ends_with(".part.webm"))
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                Some((e.path(), m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)))
            })
            .collect();
        v.sort_by_key(|(_, _, t)| *t);
        v
    }

    /// Drops conversions not played for `keep_days`, then the least recently played ones until the
    /// cache fits `max_mb`.
    pub fn cleanup(&self) {
        let (days, max_mb) = {
            let s = self.settings.lock().unwrap();
            (s.video.keep_days, s.video.max_mb)
        };
        let mut entries = self.entries();
        if days > 0 {
            let cutoff = SystemTime::now() - Duration::from_secs(u64::from(days) * 86_400);
            entries.retain(|(p, _, t)| {
                let old = *t < cutoff;
                if old {
                    let _ = fs::remove_file(p);
                }
                !old
            });
        }
        if max_mb > 0 {
            let limit = max_mb * 1024 * 1024;
            let mut total: u64 = entries.iter().map(|(_, s, _)| s).sum();
            for (p, size, _) in &entries {
                if total <= limit {
                    break;
                }
                if fs::remove_file(p).is_ok() {
                    total -= size;
                }
            }
        }
    }

    pub fn info(&self) -> CacheInfo {
        let e = self.entries();
        CacheInfo {
            ffmpeg: self.ffmpeg_version(),
            cache_dir: self.cache_dir().display().to_string(),
            default_cache_dir: self.default_cache.display().to_string(),
            files: e.len(),
            bytes: e.iter().map(|(_, s, _)| s).sum(),
        }
    }

    /// Deletes every finished conversion (not the ones being made right now).
    pub fn clear(&self) -> usize {
        self.entries().into_iter().filter(|(p, _, _)| fs::remove_file(p).is_ok()).count()
    }
}

/// Cache key of a file: its path, size and modification time, hashed (FNV-1a, 64 bit).
pub fn key(src: &Path) -> Option<String> {
    let m = fs::metadata(src).ok()?;
    let mtime = m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    let text = format!("{}|{}|{}", src.display(), m.len(), mtime);
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    Some(format!("{h:016x}"))
}

fn parse_hms(s: &str) -> Option<f64> {
    let mut parts = s.trim().split(':');
    let (h, m, sec) = (parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?, parts.next()?.parse::<f64>().ok()?);
    Some(h * 3600.0 + m * 60.0 + sec)
}

fn expand_home(p: &str) -> PathBuf {
    match (p.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(p),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_and_keys() {
        assert_eq!(parse_hms("00:01:02.50"), Some(62.5));
        assert_eq!(parse_hms("N/A"), None);
        let d = std::env::temp_dir().join(format!("pb-video-test-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join("a.mp4");
        fs::write(&f, b"one").unwrap();
        let k1 = key(&f).unwrap();
        assert_eq!(k1, key(&f).unwrap());
        fs::write(&f, b"longer").unwrap();
        assert_ne!(k1, key(&f).unwrap(), "a changed file gets a new key");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn cleanup_keeps_the_cache_under_its_limit() {
        let root = std::env::temp_dir().join(format!("pb-video-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let v = Video::new(root.join("config"), root.join("cache"));
        let mut s = v.settings();
        assert!(!s.video.transcode, "off by default");
        s.video.max_mb = 1;
        s.video.keep_days = 0;
        fs::create_dir_all(v.cache_dir()).unwrap();
        for (i, name) in ["old", "mid", "new"].iter().enumerate() {
            let p = v.cache_dir().join(format!("{name}.webm"));
            fs::write(&p, vec![0u8; 600 * 1024]).unwrap();
            let f = fs::File::options().write(true).open(&p).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(100 - i as u64 * 10)).unwrap();
        }
        v.save(s).unwrap(); // saving runs the cleanup
        let left: Vec<_> = fs::read_dir(v.cache_dir()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(left, vec!["new.webm"], "least recently played go first until it fits 1 MB");
        assert_eq!(v.settings().video.max_mb, 1, "settings saved");
        assert_eq!(Video::new(root.join("config"), root.join("cache")).settings().video.max_mb, 1, "and read back");
        fs::remove_dir_all(&root).unwrap();
    }
}
