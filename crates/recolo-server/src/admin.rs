//! Looking after the server from the app or the web page (Settings → Server): devices, connected AI
//! apps, the file limit, the app downloads, updating the server. Only for devices that are admins, and a device only
//! becomes one on the server itself (`recolo-server token admin <name>`): a lost phone's token
//! can't make more tokens, and an admin can't be removed from afar.

use crate::web::Server;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::Arc;

/// (HTTP status, message)
pub type Fail = (u16, String);

/// Files and bytes below a folder.
fn usage(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|e| match e.file_type() {
                    Ok(t) if t.is_dir() => usage(&e.path()),
                    Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
                    _ => 0,
                })
                .sum()
        })
        .unwrap_or(0)
}

impl Server {
    /// What Settings → Server shows. Devices that aren't admins only learn that.
    pub fn admin_info(&self, device: &str) -> Value {
        let version = env!("CARGO_PKG_VERSION");
        if !self.tokens.is_admin(device) {
            return json!({"admin": false, "device": device, "version": version});
        }
        let devices: Vec<Value> = self
            .tokens
            .list()
            .iter()
            .map(|t| json!({"name": t.name, "created": t.created, "last_used": t.last_used, "admin": t.admin, "notes_only": t.notes_only, "me": t.name == device}))
            .collect();
        let ai: Vec<Value> = self
            .oauth
            .grants()
            .iter()
            .map(|g| json!({"id": g.id, "name": g.client_name, "device": g.device, "created": g.created, "last_used": g.last_used}))
            .collect();
        let downloads = self.downloads.as_ref().map(|d| {
            let m = d.state.lock().unwrap().clone();
            json!({"title": m.title, "tag": m.tag, "files": m.files.len(), "checked": m.checked, "error": m.error, "version": m.version})
        });
        let root = self.store.root();
        let mirror = usage(&root.join(".server").join("downloads"));
        json!({
            "admin": true, "device": device, "version": version,
            "started": self.started, "updates": self.restart.is_some(),
            "devices": devices, "ai": ai, "downloads": downloads,
            "boards": self.store.list().map(|b| b.len()).unwrap_or(0),
            "bytes": usage(root).saturating_sub(mirror), "download_bytes": mirror,
            "max_file_mb": self.max_file_mb(), "max_file_fixed": recolo_core::env("MAX_FILE_MB").is_some(),
        })
    }

    pub fn admin_do(&self, device: &str, action: &str, args: &Value) -> Result<Value, Fail> {
        if !self.tokens.is_admin(device) {
            return Err((403, format!("'{device}' isn't an admin (on the server: recolo-server token admin \"{device}\")")));
        }
        let bad = |e: String| (400, e);
        let text = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let done = match action {
            "add-device" => {
                let name = text("name");
                if name.chars().count() > 60 || name.chars().any(char::is_control) {
                    return Err(bad("choose a shorter, plain name".into()));
                }
                let notes_only = args.get("notes_only").and_then(Value::as_bool).unwrap_or(false);
                let token = if notes_only { self.tokens.add_notes_only(&name) } else { self.tokens.add(&name) }.map_err(bad)?;
                json!({"name": name, "token": token})
            }
            "remove-device" => {
                let name = text("name");
                if self.tokens.is_admin(&name) {
                    return Err((403, format!("'{name}' is an admin: remove it on the server (recolo-server token rm \"{name}\")")));
                }
                self.tokens.remove(&name).map_err(bad)?;
                json!({})
            }
            "remove-ai" => match self.oauth.revoke(&text("id")) {
                0 => return Err(bad("that AI app isn't connected any more".into())),
                n => json!({"removed": n}),
            },
            "max-file" => {
                let mb = args.get("mb").and_then(Value::as_u64).ok_or_else(|| bad("how many MB?".into()))?;
                self.set_max_file_mb(mb).map_err(bad)?;
                json!({"max_file_mb": self.max_file_mb()})
            }
            "check-downloads" => {
                let d = self.downloads.clone().ok_or_else(|| bad("this server doesn't offer the apps (RECOLO_DOWNLOADS=off)".into()))?;
                std::thread::spawn(move || {
                    let _ = Arc::clone(&d).check();
                });
                json!({})
            }
            "update" => {
                let restart = self.restart.ok_or_else(|| (409, "this server isn't set up to update itself (see docs/server.md)".to_string()))?;
                std::thread::spawn(move || {
                    // Time for the answer to get out.
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    restart();
                });
                json!({})
            }
            _ => return Err((404, "unknown action".into())),
        };
        eprintln!("admin: {action} by '{device}'{}", ["name", "id"].iter().map(|k| text(k)).find(|v| !v.is_empty()).map(|v| format!(": {v:?}")).unwrap_or_default());
        Ok(done)
    }
}
