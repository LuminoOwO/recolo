//! OAuth 2.1 for the MCP endpoint, so claude.ai (and other MCP clients) can be connected like the
//! GitHub connector: the client registers itself (RFC 7591), sends the user to /oauth/authorize,
//! where they approve with a device token, and gets an access + refresh token for /mcp.
//!
//! - Only the authorization code flow with PKCE (S256) is accepted.
//! - Tokens are random; only SHA-256 hashes are stored (`<data>/.server/oauth.json`, mode 600).
//! - What an approved AI app ("grant") may see is decided by the boards' AI sharing rules, the
//!   same as for the local `recolo-mcp`. `recolo-server ai list|rm` shows and revokes grants.

use crate::auth::{changed_at, hash, random_token, FileStamp};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const ACCESS_LIFETIME_MS: u64 = 24 * 3600 * 1000;
/// A refresh token not used for this long expires (each use gives a new one).
const REFRESH_LIFETIME_MS: u64 = 90 * 24 * 3600 * 1000;
const CODE_LIFETIME: Duration = Duration::from_secs(300);
const PENDING_LIFETIME: Duration = Duration::from_secs(1800);
/// Anyone can register a client (that's how claude.ai works); approving still needs a device
/// token. This keeps the file small if something registers in a loop.
const MAX_CLIENTS: usize = 200;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Client {
    pub name: String,
    pub redirect_uris: Vec<String>,
    /// For clients that asked for a secret (client_secret_post / _basic); none for public ones.
    #[serde(default)]
    pub secret_hash: Option<String>,
    pub created: u64,
}

/// An AI app the user approved.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Grant {
    pub id: String,
    pub client_id: String,
    pub client_name: String,
    /// The device token the user approved with.
    pub device: String,
    pub created: u64,
    #[serde(default)]
    pub last_used: u64,
    access_hash: String,
    access_expires: u64,
    refresh_hash: String,
    refresh_expires: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    #[serde(default)]
    clients: BTreeMap<String, Client>,
    #[serde(default)]
    grants: Vec<Grant>,
}

/// An authorization request waiting for the user's answer on the approval page.
#[derive(Clone)]
pub struct Pending {
    pub client_id: String,
    pub client_name: String,
    pub redirect_uri: String,
    state: Option<String>,
    challenge: String,
    made: Instant,
}

struct Code {
    client_id: String,
    redirect_uri: String,
    challenge: String,
    device: String,
    made: Instant,
}

pub struct OAuth {
    file: PathBuf,
    saved: Mutex<Saved>,
    pending: Mutex<HashMap<String, Pending>>,
    codes: Mutex<HashMap<String, Code>>,
    /// The file's change time when last read or written (see `reload_if_changed`).
    seen: Mutex<Option<FileStamp>>,
}

/// An OAuth error answer: HTTP status + the JSON body (`error`, `error_description`).
pub type Fail = (u16, Value);

fn fail(code: u16, error: &str, desc: &str) -> Fail {
    (code, json!({"error": error, "error_description": desc}))
}

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Redirect addresses a client may register: https anywhere, http only to this machine.
fn redirect_ok(uri: &str) -> bool {
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"];
    (uri.starts_with("https://") || local.iter().any(|l| uri.starts_with(l))) && !uri.contains('#') && !uri.contains(char::is_whitespace)
}

/// Adds query parameters to a redirect address.
pub fn with_query(uri: &str, params: &[(&str, &str)]) -> String {
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    let q: Vec<String> = params.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect();
    format!("{uri}{}{}", if uri.contains('?') { '&' } else { '?' }, q.join("&"))
}

impl OAuth {
    pub fn open(data: &Path) -> OAuth {
        let file = data.join(".server").join("oauth.json");
        let seen = changed_at(&file);
        let saved = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        OAuth { file, saved: Mutex::new(saved), pending: Mutex::default(), codes: Mutex::default(), seen: Mutex::new(seen) }
    }

    fn save(&self, s: &Saved) {
        if let Ok(bytes) = serde_json::to_vec_pretty(s) {
            if recolo_core::write_atomic(&self.file, &bytes).is_ok() {
                *self.seen.lock().unwrap() = changed_at(&self.file);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(&self.file, fs::Permissions::from_mode(0o600));
                }
            }
        }
    }

    /// Re-reads the file if it changed since (`ai rm` from the command line is another process).
    fn reload(&self) {
        let now = changed_at(&self.file);
        if now == *self.seen.lock().unwrap() {
            return;
        }
        let s = fs::read(&self.file).ok().and_then(|b| serde_json::from_slice::<Saved>(&b).ok()).unwrap_or_default();
        *self.saved.lock().unwrap() = s;
        *self.seen.lock().unwrap() = now;
    }

    /// Dynamic client registration (RFC 7591).
    pub fn register(&self, req: &Value) -> Result<Value, Fail> {
        let uris: Vec<String> = req["redirect_uris"].as_array().map(|a| a.iter().filter_map(|u| u.as_str().map(String::from)).collect()).unwrap_or_default();
        if uris.is_empty() || !uris.iter().all(|u| redirect_ok(u)) {
            return Err(fail(400, "invalid_redirect_uri", "redirect_uris must be https (or http://localhost)"));
        }
        let method = req["token_endpoint_auth_method"].as_str().unwrap_or("none");
        if !["none", "client_secret_post", "client_secret_basic"].contains(&method) {
            return Err(fail(400, "invalid_client_metadata", "token_endpoint_auth_method must be none, client_secret_post or client_secret_basic"));
        }
        let name: String = req["client_name"].as_str().unwrap_or("An AI app").chars().filter(|c| !c.is_control()).take(80).collect();
        let id = format!("pbc_{}", random_token(24).map_err(|e| fail(500, "server_error", &e.to_string()))?);
        let secret = if method == "none" { None } else { Some(random_token(40).map_err(|e| fail(500, "server_error", &e.to_string()))?) };
        let now = recolo_core::now_ms();
        {
            let mut s = self.saved.lock().unwrap();
            if s.clients.len() >= MAX_CLIENTS {
                // Drop the oldest clients nobody approved.
                let used: std::collections::HashSet<String> = s.grants.iter().map(|g| g.client_id.clone()).collect();
                let mut unused: Vec<(u64, String)> = s.clients.iter().filter(|(k, _)| !used.contains(*k)).map(|(k, c)| (c.created, k.clone())).collect();
                unused.sort();
                for (_, k) in unused.iter().take(s.clients.len() + 1 - MAX_CLIENTS) {
                    s.clients.remove(k);
                }
                if s.clients.len() >= MAX_CLIENTS {
                    return Err(fail(400, "invalid_client_metadata", "too many registered clients"));
                }
            }
            s.clients.insert(id.clone(), Client { name: name.clone(), redirect_uris: uris.clone(), secret_hash: secret.as_deref().map(hash), created: now });
            let copy = Saved { clients: s.clients.clone(), grants: s.grants.clone() };
            drop(s);
            self.save(&copy);
        }
        let mut out = json!({
            "client_id": id,
            "client_id_issued_at": now / 1000,
            "client_name": name,
            "redirect_uris": uris,
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": method,
        });
        if let Some(s) = secret {
            out["client_secret"] = json!(s);
            out["client_secret_expires_at"] = json!(0);
        }
        Ok(out)
    }

    /// Checks an authorization request; returns an id for the approval page (it carries the
    /// request, so the page's form can't be pointed at another client or address).
    pub fn begin(&self, q: &HashMap<String, String>) -> Result<(String, Pending), String> {
        self.reload();
        let client_id = q.get("client_id").map(String::as_str).unwrap_or("");
        let client = self.saved.lock().unwrap().clients.get(client_id).cloned().ok_or("This app isn't registered with this Recolo (unknown client_id). Try connecting again.")?;
        let redirect_uri = match q.get("redirect_uri") {
            Some(r) if client.redirect_uris.contains(r) => r.clone(),
            None if client.redirect_uris.len() == 1 => client.redirect_uris[0].clone(),
            _ => return Err("The app asked to come back to an address it didn't register (redirect_uri).".into()),
        };
        if q.get("response_type").map(String::as_str) != Some("code") {
            return Err("Only response_type=code is supported.".into());
        }
        let challenge = q.get("code_challenge").cloned().unwrap_or_default();
        if challenge.len() < 43 || q.get("code_challenge_method").map(String::as_str) != Some("S256") {
            return Err("The app must use PKCE (code_challenge with S256).".into());
        }
        let p = Pending { client_id: client_id.into(), client_name: client.name, redirect_uri, state: q.get("state").cloned(), challenge, made: Instant::now() };
        let id = random_token(32).map_err(|e| e.to_string())?;
        let mut pend = self.pending.lock().unwrap();
        pend.retain(|_, v| v.made.elapsed() < PENDING_LIFETIME);
        pend.insert(id.clone(), p.clone());
        Ok((id, p))
    }

    pub fn pending(&self, id: &str) -> Option<Pending> {
        self.pending.lock().unwrap().get(id).filter(|p| p.made.elapsed() < PENDING_LIFETIME).cloned()
    }

    /// The user's answer: the address to send the browser back to (with a code, or an error).
    pub fn finish(&self, id: &str, device: Option<&str>) -> Option<String> {
        let p = self.pending.lock().unwrap().remove(id)?;
        if p.made.elapsed() >= PENDING_LIFETIME {
            return None;
        }
        let mut params: Vec<(&str, String)> = Vec::new();
        match device {
            Some(device) => {
                let code = random_token(40).ok()?;
                let mut codes = self.codes.lock().unwrap();
                codes.retain(|_, c| c.made.elapsed() < CODE_LIFETIME);
                codes.insert(hash(&code), Code { client_id: p.client_id.clone(), redirect_uri: p.redirect_uri.clone(), challenge: p.challenge.clone(), device: device.into(), made: Instant::now() });
                params.push(("code", code));
            }
            None => {
                params.push(("error", "access_denied".into()));
                params.push(("error_description", "The user said no".into()));
            }
        }
        if let Some(s) = &p.state {
            params.push(("state", s.clone()));
        }
        let refs: Vec<(&str, &str)> = params.iter().map(|(k, v)| (*k, v.as_str())).collect();
        Some(with_query(&p.redirect_uri, &refs))
    }

    fn client_auth(&self, f: &HashMap<String, String>, basic: Option<(String, String)>) -> Result<String, Fail> {
        let (id, secret) = match basic {
            Some((id, secret)) => (id, Some(secret)),
            None => (f.get("client_id").cloned().unwrap_or_default(), f.get("client_secret").cloned()),
        };
        let client = self.saved.lock().unwrap().clients.get(&id).cloned().ok_or_else(|| fail(401, "invalid_client", "unknown client_id"))?;
        if let Some(h) = &client.secret_hash {
            if secret.as_deref().map(hash).as_deref() != Some(h.as_str()) {
                return Err(fail(401, "invalid_client", "wrong client secret"));
            }
        }
        Ok(id)
    }

    fn issue(&self, s: &mut Saved, client_id: &str, device: &str, keep_id: Option<String>, created: Option<u64>) -> Result<Value, Fail> {
        let access = format!("pba_{}", random_token(40).map_err(|e| fail(500, "server_error", &e.to_string()))?);
        let refresh = format!("pbr_{}", random_token(40).map_err(|e| fail(500, "server_error", &e.to_string()))?);
        let now = recolo_core::now_ms();
        let name = s.clients.get(client_id).map(|c| c.name.clone()).unwrap_or_else(|| "An AI app".into());
        let id = match keep_id {
            Some(id) => id,
            None => random_token(8).map_err(|e| fail(500, "server_error", &e.to_string()))?.to_lowercase(),
        };
        s.grants.push(Grant {
            id,
            client_id: client_id.into(),
            client_name: name,
            device: device.into(),
            created: created.unwrap_or(now),
            last_used: now,
            access_hash: hash(&access),
            access_expires: now + ACCESS_LIFETIME_MS,
            refresh_hash: hash(&refresh),
            refresh_expires: now + REFRESH_LIFETIME_MS,
        });
        Ok(json!({"access_token": access, "token_type": "Bearer", "expires_in": ACCESS_LIFETIME_MS / 1000, "refresh_token": refresh, "scope": "boards"}))
    }

    /// The token endpoint: an authorization code (with its PKCE verifier) or a refresh token.
    pub fn token(&self, f: &HashMap<String, String>, basic: Option<(String, String)>) -> Result<Value, Fail> {
        self.reload();
        let client_id = self.client_auth(f, basic)?;
        let get = |k: &str| f.get(k).map(String::as_str).unwrap_or("");
        match get("grant_type") {
            "authorization_code" => {
                let code = self.codes.lock().unwrap().remove(&hash(get("code"))).ok_or_else(|| fail(400, "invalid_grant", "unknown or used code"))?;
                if code.made.elapsed() >= CODE_LIFETIME || code.client_id != client_id {
                    return Err(fail(400, "invalid_grant", "the code expired or belongs to another client"));
                }
                if f.contains_key("redirect_uri") && get("redirect_uri") != code.redirect_uri {
                    return Err(fail(400, "invalid_grant", "redirect_uri doesn't match"));
                }
                if b64url(&Sha256::digest(get("code_verifier").as_bytes())) != code.challenge {
                    return Err(fail(400, "invalid_grant", "PKCE code_verifier doesn't match"));
                }
                let mut s = self.saved.lock().unwrap();
                let out = self.issue(&mut s, &client_id, &code.device, None, None)?;
                let copy = Saved { clients: s.clients.clone(), grants: s.grants.clone() };
                drop(s);
                self.save(&copy);
                Ok(out)
            }
            "refresh_token" => {
                let h = hash(get("refresh_token"));
                let now = recolo_core::now_ms();
                let mut s = self.saved.lock().unwrap();
                let i = s.grants.iter().position(|g| g.refresh_hash == h && g.client_id == client_id).ok_or_else(|| fail(400, "invalid_grant", "unknown refresh token (revoked?)"))?;
                let g = s.grants.remove(i);
                if g.refresh_expires < now {
                    let copy = Saved { clients: s.clients.clone(), grants: s.grants.clone() };
                    drop(s);
                    self.save(&copy);
                    return Err(fail(400, "invalid_grant", "the refresh token expired"));
                }
                let out = self.issue(&mut s, &client_id, &g.device, Some(g.id), Some(g.created))?;
                let copy = Saved { clients: s.clients.clone(), grants: s.grants.clone() };
                drop(s);
                self.save(&copy);
                Ok(out)
            }
            other => Err(fail(400, "unsupported_grant_type", &format!("grant_type '{other}' isn't supported"))),
        }
    }

    /// The grant behind an access token, if it's valid (notes when it was used, hourly).
    pub fn check(&self, token: &str) -> Option<Grant> {
        if !token.starts_with("pba_") {
            return None;
        }
        let h = hash(token);
        let now = recolo_core::now_ms();
        self.reload();
        let mut s = self.saved.lock().unwrap();
        let g = s.grants.iter().find(|g| g.access_hash == h).cloned().filter(|g| g.access_expires > now)?;
        if now.saturating_sub(g.last_used) > 3_600_000 {
            if let Some(x) = s.grants.iter_mut().find(|x| x.access_hash == h) {
                x.last_used = now;
            }
            let copy = Saved { clients: s.clients.clone(), grants: s.grants.clone() };
            drop(s);
            self.save(&copy);
        }
        Some(g)
    }

    pub fn grants(&self) -> Vec<Grant> {
        self.reload();
        self.saved.lock().unwrap().grants.clone()
    }

    /// Revokes one grant (by id) or all ("all"); returns how many.
    pub fn revoke(&self, which: &str) -> usize {
        self.reload();
        let mut s = self.saved.lock().unwrap();
        let before = s.grants.len();
        s.grants.retain(|g| which != "all" && !g.id.eq_ignore_ascii_case(which));
        let n = before - s.grants.len();
        let copy = Saved { clients: s.clients.clone(), grants: s.grants.clone() };
        drop(s);
        self.save(&copy);
        n
    }
}

/// Parses `a=1&b=x%20y` (forms and query strings; `+` is a space).
pub fn parse_form(s: &str) -> HashMap<String, String> {
    let dec = |v: &str| crate::web::percent_decode(&v.replace('+', " "));
    s.split('&').filter(|kv| !kv.is_empty()).map(|kv| kv.split_once('=').unwrap_or((kv, ""))).map(|(k, v)| (dec(k), dec(v))).collect()
}

/// `Authorization: Basic base64(id:secret)` → (id, secret).
pub fn basic_auth(header: Option<&str>) -> Option<(String, String)> {
    let b = header?.strip_prefix("Basic ")?;
    let raw = base64::engine::general_purpose::STANDARD.decode(b.trim()).ok()?;
    let s = String::from_utf8(raw).ok()?;
    let (id, secret) = s.split_once(':')?;
    Some((crate::web::percent_decode(id), crate::web::percent_decode(secret)))
}
