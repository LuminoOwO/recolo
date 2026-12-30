//! Device tokens: one per device or browser, made with `recolo-server token add <name>`.
//! Only a SHA-256 hash of each token is stored (`<data>/.server/tokens.json`).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Token {
    pub name: String,
    /// SHA-256 of the token, hex.
    pub hash: String,
    pub created: u64,
    #[serde(default)]
    pub last_used: u64,
    /// May look after the server from its settings (see admin.rs). Set on the server only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub admin: bool,
    /// May only hand in notes (`POST /api/note`): for voice assistants and automations, whose
    /// makers get to see the token.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub notes_only: bool,
}

pub struct Tokens {
    file: PathBuf,
    list: Mutex<Vec<Token>>,
    /// The file's change time when last read: `token add/rm` from the command line (another
    /// process) takes effect on the next request.
    seen: Mutex<Option<FileStamp>>,
}

/// A file's identity + change time + size: differs after every save (saves write a new file and
/// rename it into place, so the inode changes even within one timestamp tick). None: no file.
pub type FileStamp = (u64, Option<std::time::SystemTime>, u64);

pub fn changed_at(f: &Path) -> Option<FileStamp> {
    let m = fs::metadata(f).ok()?;
    #[cfg(unix)]
    let ino = std::os::unix::fs::MetadataExt::ino(&m);
    #[cfg(not(unix))]
    let ino = 0;
    Some((ino, m.modified().ok(), m.len()))
}

pub fn hash(token: &str) -> String {
    Sha256::digest(token.trim().as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// `n` random characters (letters and digits) from the system's random source.
pub fn random_token(n: usize) -> std::io::Result<String> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut out = String::with_capacity(n);
    let mut f = fs::File::open("/dev/urandom")?;
    while out.len() < n {
        let mut b = [0u8; 64];
        f.read_exact(&mut b)?;
        // 57 letters: skip bytes ≥ 228 (= 4 × 57) so every character is equally likely.
        out.extend(b.iter().filter(|x| (**x as usize) < 4 * ALPHABET.len()).map(|x| ALPHABET[*x as usize % ALPHABET.len()] as char));
    }
    out.truncate(n);
    Ok(out)
}

/// A new device token: "pb_" + 40 random characters.
fn new_token() -> std::io::Result<String> {
    Ok(format!("pb_{}", random_token(40)?))
}

impl Tokens {
    pub fn open(data: &Path) -> Tokens {
        let file = data.join(".server").join("tokens.json");
        let seen = changed_at(&file);
        let list = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Tokens { file, list: Mutex::new(list), seen: Mutex::new(seen) }
    }

    fn save(&self, list: &[Token]) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(list).map_err(|e| e.to_string())?;
        recolo_core::write_atomic(&self.file, &bytes).map_err(|e| e.to_string())?;
        *self.seen.lock().unwrap() = changed_at(&self.file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.file, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    /// Makes a token for `name` and returns it (shown once; only its hash is kept).
    pub fn add(&self, name: &str) -> Result<String, String> {
        self.make(name, false)
    }

    /// A token that can hand in notes and nothing else.
    pub fn add_notes_only(&self, name: &str) -> Result<String, String> {
        self.make(name, true)
    }

    fn make(&self, name: &str, notes_only: bool) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("give the token a name, e.g. the device it's for".into());
        }
        self.reload_if_changed();
        let mut list = self.list.lock().unwrap();
        if list.iter().any(|t| t.name.eq_ignore_ascii_case(name)) {
            return Err(format!("there is already a token called '{name}' (remove it first)"));
        }
        let token = new_token().map_err(|e| format!("no random numbers: {e}"))?;
        list.push(Token { name: name.into(), hash: hash(&token), created: recolo_core::now_ms(), last_used: 0, admin: false, notes_only });
        self.save(&list)?;
        Ok(token)
    }

    pub fn remove(&self, name: &str) -> Result<(), String> {
        self.reload_if_changed();
        let mut list = self.list.lock().unwrap();
        let before = list.len();
        list.retain(|t| !t.name.eq_ignore_ascii_case(name.trim()));
        if list.len() == before {
            return Err(format!("no token called '{name}'"));
        }
        self.save(&list)
    }

    /// Makes a device an admin, or an ordinary device again (only the command line calls this).
    pub fn set_admin(&self, name: &str, on: bool) -> Result<(), String> {
        self.reload_if_changed();
        let mut list = self.list.lock().unwrap();
        let t = list.iter_mut().find(|t| t.name.eq_ignore_ascii_case(name.trim())).ok_or(format!("no token called '{}'", name.trim()))?;
        if on && t.notes_only {
            return Err(format!("the token '{}' can only hand in notes", t.name));
        }
        t.admin = on;
        self.save(&list)
    }

    pub fn is_admin(&self, name: &str) -> bool {
        self.reload_if_changed();
        self.list.lock().unwrap().iter().any(|t| t.admin && t.name.eq_ignore_ascii_case(name.trim()))
    }

    pub fn list(&self) -> Vec<Token> {
        self.reload_if_changed();
        self.list.lock().unwrap().clone()
    }

    /// The name of the device this token belongs to, if it's valid (and notes when it was used).
    /// Tokens that can only hand in notes don't count: whatever asks here gives full access.
    pub fn check(&self, token: &str) -> Option<String> {
        self.find(token, false)
    }

    /// The same for handing in a note: every token may.
    pub fn check_note(&self, token: &str) -> Option<String> {
        self.find(token, true)
    }

    fn find(&self, token: &str, for_note: bool) -> Option<String> {
        if token.trim().is_empty() {
            return None;
        }
        let h = hash(token);
        self.reload_if_changed();
        let mut list = self.list.lock().unwrap();
        let t = list.iter_mut().find(|t| t.hash == h && (for_note || !t.notes_only))?;
        let name = t.name.clone();
        let now = recolo_core::now_ms();
        // Saving on every request would be wasteful; once an hour is enough for "last used".
        if now.saturating_sub(t.last_used) > 3_600_000 {
            t.last_used = now;
            // Still holding the list: saved later, it could bring back a token removed meanwhile.
            let _ = self.save(&list);
        }
        Some(name)
    }

    /// Re-reads the file (tokens added with the CLI while the server runs).
    pub fn reload(&self) {
        let seen = changed_at(&self.file);
        let l = fs::read(&self.file).ok().and_then(|b| serde_json::from_slice::<Vec<Token>>(&b).ok()).unwrap_or_default();
        *self.list.lock().unwrap() = l;
        *self.seen.lock().unwrap() = seen;
    }

    /// Re-reads the file if it changed since (a token added or removed from the command line).
    pub fn reload_if_changed(&self) {
        if changed_at(&self.file) != *self.seen.lock().unwrap() {
            self.reload();
        }
    }
}
